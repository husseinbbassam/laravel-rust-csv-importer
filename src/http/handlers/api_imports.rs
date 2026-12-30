use laravel::pagination::Paginator;
use laravel::prelude::*;

use super::imports::NewImport;
use crate::models::Import;

pub async fn index() -> laravel::Result<Json<Paginator<Import>>> {
    Ok(Json(Import::query().order_by(Import::id.desc()).paginate(20).await?))
}

pub async fn store(Valid(form): Valid<NewImport>) -> laravel::Result<Response> {
    let import = form.queue().await?;
    let location = route!(show, &import)?;

    Ok(Json(import)
        .with_status(StatusCode::ACCEPTED)
        .with_header("location", location))
}

pub async fn show(import: Import) -> Json<Import> {
    Json(import)
}
