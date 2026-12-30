use laravel::prelude::*;
use laravel::storage::{self, FileResponse};

use crate::models::Import;

pub async fn show(import: Import) -> laravel::Result<FileResponse> {
    download(&import)
}

/// Download the rows an import rejected.
pub fn download(import: &Import) -> laravel::Result<FileResponse> {
    let path = import.report_path.as_deref().or_abort(404)?;

    Ok(storage::download(path)?.name(format!("import-{}-rejected.csv", import.id)))
}
