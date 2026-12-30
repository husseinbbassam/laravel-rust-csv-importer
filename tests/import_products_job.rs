use app::jobs::{ImportError, ImportProducts};
use app::models::{Import, ImportStatus, Product};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{db, storage};

const HEADER: &str = "sku;name;price;currency;stock;barcode\n";

async fn import(contents: impl Into<String>) -> laravel::Result<Import> {
    let mut import = create!(Import {
        supplier: "acme",
        file_name: "prices.csv",
        file_path: "",
        status: ImportStatus::Pending,
    })
    .await?;
    let path = format!("uploads/{}.csv", import.id);

    storage::put(&path, contents.into()).await?;
    update!(import { file_path: path }).await?;

    Ok(import)
}

fn rows(count: usize) -> String {
    (1..=count).fold(HEADER.to_owned(), |file, n| {
        file + &format!("SKU-{n:05};Mug {n};1.234,56;EUR;{};\n", n % 50)
    })
}

/// Everything about the catalogue except which import wrote it and when.
async fn catalogue() -> laravel::Result<Vec<(String, String, String, i32)>> {
    let products = Product::query().order_by(Product::sku.asc()).get().await?;

    Ok(products
        .into_iter()
        .map(|p| (p.sku, p.name, p.price.to_string(), p.stock))
        .collect())
}

#[laravel::test]
async fn it_imports_valid_rows_and_reports_the_rest(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let import = import(format!(
        "{HEADER}A;Tea;1.234,56;eur;3;4006381333931\n=CMD();Mug;1.500;EUR;1;\nB;\"Lamp;5,00;EUR;1;\nA;Green tea;2,50;EUR;4;\n"
    ))
    .await?;

    app.job(ImportProducts { import: import.clone() })
        .await
        .assert_succeeded();

    let import = Import::find_or_fail(import.id).await?;
    assert_eq!(
        (import.status, import.total_rows, import.rejected_rows),
        (ImportStatus::Completed, 4, 2)
    );

    // The last line for a SKU wins.
    let product = Product::query().sole().await?;
    assert_eq!(
        (product.name.as_str(), product.price, product.stock),
        ("Green tea", "2.50".parse()?, 4)
    );
    assert_eq!(product.barcode, None);

    // The import's page links to the report, and the API serves the same one.
    app.get(format!("/imports/{}", import.id))
        .await
        .assert_ok()
        .assert_see("Download the rejected rows");
    app.get(format!("/api/imports/{}/report", import.id))
        .await
        .assert_ok()
        .assert_see("price is ambiguous");

    let report = app.get(format!("/imports/{}/report", import.id)).await;
    report
        .assert_ok()
        .assert_download(&format!("import-{}-rejected.csv", import.id))
        .assert_see("4,line has a quote that is never closed")
        .assert_see("3,\"sku may only have letters")
        .assert_see("price is ambiguous")
        .assert_see("'=CMD()");

    Ok(())
}

#[laravel::test]
async fn importing_the_same_file_again_changes_nothing(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let (first, second) = (import(rows(2_500)).await?, import(rows(2_500)).await?);

    app.job(ImportProducts { import: first }).await.assert_succeeded();
    let before = catalogue().await?;
    app.job(ImportProducts { import: second }).await.assert_succeeded();

    assert_eq!(before.len(), 2_500);
    assert_eq!(catalogue().await?, before);

    Ok(())
}

#[laravel::test]
async fn a_job_that_fails_halfway_can_be_retried(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let import = import(rows(2_500)).await?;

    // Make the database itself refuse a row in the second batch.
    db::query!(
        "CREATE FUNCTION refuse() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RAISE EXCEPTION ''database trouble''; END'"
    )
    .statement()
    .await?;
    db::query!(
        "CREATE TRIGGER refuse BEFORE INSERT ON products FOR EACH ROW WHEN (NEW.sku = 'SKU-01500') EXECUTE FUNCTION refuse()"
    )
    .statement()
    .await?;

    app.job(ImportProducts { import: import.clone() }).await.assert_failed();

    let halfway = Import::find_or_fail(import.id).await?;
    assert_eq!((halfway.status, halfway.total_rows), (ImportStatus::Processing, 1_000));
    app.assert_database_count("products", 1_000).await;

    db::query!("DROP TRIGGER refuse ON products").statement().await?;
    app.job(ImportProducts { import: halfway })
        .attempt(2)
        .await
        .assert_succeeded();

    let import = Import::find_or_fail(import.id).await?;
    assert_eq!(
        (import.status, import.total_rows, import.rejected_rows),
        (ImportStatus::Completed, 2_500, 0)
    );
    app.assert_database_count("products", 2_500).await;

    Ok(())
}

#[laravel::test]
async fn an_unusable_file_fails_with_a_reason_the_visitor_can_read(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let import = import("PK\u{3}\u{4} not a csv\n1,2,3\n").await?;

    app.job(ImportProducts { import: import.clone() })
        .await
        .assert_failed_with::<ImportError>();

    // Dispatching runs the whole lifecycle, including the job's `failed` hook.
    let _ = ImportProducts { import: import.clone() }.dispatch().await;

    let import = Import::find_or_fail(import.id).await?;
    assert_eq!(import.status, ImportStatus::Failed);
    app.get(format!("/imports/{}", import.id))
        .await
        .assert_ok()
        .assert_see("The header is missing these columns");
    app.get(format!("/imports/{}/report", import.id))
        .await
        .assert_status(404);
    app.assert_database_empty("products").await;

    Ok(())
}

#[laravel::test]
async fn an_older_import_never_overwrites_a_newer_one(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let older = import(format!("{HEADER}A;Tea;1,00;EUR;1;\n")).await?;
    let newer = import(format!("{HEADER}A;Tea;2,00;EUR;1;\n")).await?;

    app.job(ImportProducts { import: newer }).await.assert_succeeded();
    app.job(ImportProducts { import: older })
        .attempt(2)
        .await
        .assert_failed_with::<ImportError>();

    assert_eq!(Product::query().sole().await?.price, "2.00".parse()?);

    Ok(())
}
