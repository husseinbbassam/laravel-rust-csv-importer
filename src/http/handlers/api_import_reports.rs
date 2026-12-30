use laravel::storage::FileResponse;

use super::import_reports::download;
use crate::models::Import;

// Laravel Rust finds a route by its handler, so the web and API routes can't share one.
pub async fn show(import: Import) -> laravel::Result<FileResponse> {
    download(&import)
}
