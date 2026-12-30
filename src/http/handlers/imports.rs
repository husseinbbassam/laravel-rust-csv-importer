use laravel::db;
use laravel::http::UploadedFile;
use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;

use crate::jobs::ImportProducts;
use crate::models::{Import, ImportStatus};

/// Leaves room for the form's other fields above the 100 MB file limit below.
pub const MAX_FORM_MEGABYTES: usize = 101;

#[laravel::input]
#[validate(anyone)]
pub struct NewImport {
    #[validate(
        required,
        regex(r"\A[A-Za-z0-9-]{1,40}\z").message("The supplier may only have letters, digits and dashes.")
    )]
    #[transform(lowercase)]
    supplier: String,
    #[validate(required, extensions("csv"), max_kilobytes(102400))]
    file: UploadedFile,
}

impl NewImport {
    /// Keep the file and queue its import. The job is only pushed once the import's row is committed.
    pub async fn queue(self) -> laravel::Result<Import> {
        let file_name: String = self
            .file
            .client_name()
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        let file_path = self.file.store("uploads").await?;

        db::transaction(async |_| {
            let import = create!(Import {
                supplier: &self.supplier,
                file_name: &file_name,
                file_path: &file_path,
                status: ImportStatus::Pending,
            })
            .await?;

            ImportProducts { import: import.clone() }.dispatch().await?;

            Ok(import)
        })
        .await
    }
}

pub async fn index() -> laravel::Result<View> {
    let imports = Import::query().order_by(Import::id.desc()).paginate(20).await?;

    Ok(view("imports.index", data! { imports }))
}

pub async fn store(Valid(form): Valid<NewImport>) -> laravel::Result<Redirect> {
    let import = form.queue().await?;

    Ok(redirect!(show, &import))
}

pub async fn show(import: Import) -> View {
    let running = !import.is_finished();

    view("imports.show", data! { import, running })
}
