use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::http::handlers::{api_import_reports, api_imports, imports};

pub fn routes(route: &mut Router) {
    route.get("/imports", api_imports::index);
    route
        .post("/imports", api_imports::store)
        .middleware(LimitUploads::megabytes(imports::MAX_FORM_MEGABYTES));
    route.get("/imports/{import}", api_imports::show);
    route.get("/imports/{import}/report", api_import_reports::show);
}
