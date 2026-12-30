use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::http::handlers::{import_reports, imports};

pub fn routes(route: &mut Router) {
    route.get("/", imports::index);
    route
        .post("/imports", imports::store)
        .middleware(LimitUploads::megabytes(imports::MAX_FORM_MEGABYTES));
    route.get("/imports/{import}", imports::show);
    route.get("/imports/{import}/report", import_reports::show);

    route.fallback(async || laravel::abort(404));
}
