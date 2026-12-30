use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use laravel::model::{row, update};
use laravel::queue::{Attempt, Queueable, job};
use laravel::{db, storage, task};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::catalogue::reader::{Line, OpenError, Reader};
use crate::catalogue::report::Report;
use crate::catalogue::row::{COLUMNS, ProductRow, validate};
use crate::models::{Import, ImportStatus, Product};

/// Eight values per row keeps a statement far below PostgreSQL's limit of 65,535 parameters.
const BATCH_ROWS: usize = 1_000;

/// Problems that a retry can't fix, worded for the person who uploaded the file.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("{0}")]
    UnusableFile(String),
    #[error("A newer file for this supplier has already been imported.")]
    Superseded,
}

/// Import one uploaded file into the product catalogue.
///
/// A worker may run this more than once for the same import, so every attempt starts from the first line and each
/// write gives the same result when repeated.
#[derive(Queueable)]
pub struct ImportProducts {
    pub import: Import,
}

/// Valid products, together with how far the file had been read when they were collected.
#[derive(Default)]
struct Batch {
    products: BTreeMap<String, ProductRow>,
    total_rows: i64,
    rejected_rows: i64,
}

#[job(
    name = "imports.products",
    tries = 3,
    backoff = [10.seconds(), 1.minutes()],
    timeout = 15.minutes(),
    fail_when_missing_models,
)]
impl ImportProducts {
    async fn handle(self, attempt: &Attempt) -> laravel::Result<()> {
        let mut import = self.import;

        if import.status == ImportStatus::Completed {
            return Ok(());
        }
        if import.is_superseded().await? {
            attempt.fail(ImportError::Superseded);
            return Ok(());
        }

        update!(import {
            status: ImportStatus::Processing,
            total_rows: 0,
            rejected_rows: 0,
            error: None::<String>,
            started_at: Some(laravel::now()),
            finished_at: None::<laravel::time::Timestamp>,
        })
        .await?;

        // Each attempt has its own report, so a cancelled attempt can't write into the next one's file.
        storage::make_directory("reports").await?;
        let report_path = format!("reports/{}-{}.csv", import.id, attempt.number());
        let source = local_path(&import.file_path)?;
        let report = local_path(&report_path)?;

        // The channel holds two batches: a slow database pauses the reader instead of filling memory. When this
        // attempt ends early the receiver is dropped, the next send fails, and the reader stops.
        let (sender, mut batches) = mpsc::channel(2);
        let reader = task::spawn_blocking(move || read_file(&source, &report, &sender));

        while let Some(batch) = batches.recv().await {
            save(&mut import, batch).await?;
        }

        if let Err(error) = reader.await? {
            match error.downcast_ref::<OpenError>() {
                Some(OpenError::Io(_)) | None => return Err(error),
                Some(unusable) => {
                    attempt.fail(ImportError::UnusableFile(unusable.to_string()));
                    return Ok(());
                }
            }
        }

        update!(import {
            status: ImportStatus::Completed,
            report_path: Some(report_path),
            finished_at: Some(laravel::now()),
        })
        .await?;

        Ok(())
    }

    async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        let mut import = self.import;
        // Internal errors go to the log and `failed_jobs`; they may hold details a visitor should not see.
        let message = match error.downcast_ref::<ImportError>() {
            Some(error) => error.to_string(),
            None => "The import stopped because of an internal error. It is safe to upload the file again.".to_owned(),
        };

        update!(import {
            status: ImportStatus::Failed,
            error: Some(message),
            finished_at: Some(laravel::now())
        })
        .await?;

        Ok(())
    }
}

fn local_path(path: &str) -> laravel::Result<PathBuf> {
    storage::path(path)?.ok_or_else(|| laravel::Error::msg("imports need a local storage disk"))
}

/// Read, check and batch the whole file. Runs on a blocking thread.
fn read_file(source: &Path, report: &Path, batches: &mpsc::Sender<Batch>) -> laravel::Result<()> {
    let mut reader = Reader::open(BufReader::new(File::open(source)?))?;
    let mut report = Report::new(BufWriter::new(File::create(report)?))?;
    let mut batch = Batch::default();

    while let Some(line) = reader.next_line()? {
        batch.total_rows += 1;

        match line {
            Line::Malformed { line, reason } => {
                batch.rejected_rows += 1;
                report.reject(line, &reason, &[const { String::new() }; COLUMNS.len()])?;
            }
            Line::Row(row) => match validate(&row) {
                // PostgreSQL refuses to upsert one key twice in a statement. The last line for a SKU wins, within a
                // batch as it does across batches.
                Ok(product) => {
                    batch.products.insert(product.sku.clone(), product);
                }
                Err(reasons) => {
                    batch.rejected_rows += 1;
                    report.reject(row.line, &reasons.join("; "), &row.cells)?;
                }
            },
        }

        if batch.products.len() == BATCH_ROWS {
            let next = Batch {
                products: BTreeMap::new(),
                ..batch
            };
            batches.blocking_send(std::mem::replace(&mut batch, next))?;
        }
    }

    report.finish()?;
    batches.blocking_send(batch)?;

    Ok(())
}

/// Save a batch and its progress together, so the counts never disagree with the products.
async fn save(import: &mut Import, batch: Batch) -> laravel::Result<()> {
    db::transaction(async |_| {
        if !batch.products.is_empty() {
            let rows = batch.products.into_values().map(|product| {
                row!(Product {
                    supplier: &import.supplier,
                    sku: product.sku,
                    name: product.name,
                    price: product.price,
                    currency: product.currency,
                    stock: product.stock,
                    barcode: product.barcode,
                    import_id: import.id,
                })
            });

            Product::upsert(
                rows,
                [Product::supplier, Product::sku],
                (
                    Product::name,
                    Product::price,
                    Product::currency,
                    Product::stock,
                    Product::barcode,
                    Product::import_id,
                ),
            )
            .await?;
        }

        update!(import {
            total_rows: batch.total_rows,
            rejected_rows: batch.rejected_rows
        })
        .await?;

        Ok(())
    })
    .await
}
