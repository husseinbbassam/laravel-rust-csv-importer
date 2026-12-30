use app::http::handlers::{api_imports, imports};
use app::jobs::ImportProducts;
use app::models::{Import, ImportStatus};
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::{queue, storage};

fn csv(name: &str) -> Attachment {
    Attachment::from_data("sku,name,price,currency,stock,barcode\nA,Tea,2.50,EUR,1,\n", name)
}

#[laravel::test]
async fn the_form_stores_the_file_and_queues_an_import(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let disk = storage::fake("local")?;

    let response = app
        .post("/imports")
        .form([("supplier", "Acme")])
        .attach("file", csv("May prices.csv"))
        .await;

    let import = Import::query().first_or_fail().await?;
    response.assert_redirect_to_route(imports::show, &import);
    assert_eq!(
        (import.supplier.as_str(), import.file_name.as_str()),
        ("acme", "May prices.csv")
    );
    assert_eq!(import.status, ImportStatus::Pending);
    disk.assert_exists(&import.file_path).await;
    queue.assert_pushed_where::<ImportProducts>(|job| job.import.id == import.id);

    app.get("/").await.assert_ok().assert_see("May prices.csv");
    app.get(format!("/imports/{}", import.id))
        .await
        .assert_ok()
        .assert_see("pending");

    Ok(())
}

#[laravel::test]
async fn the_api_accepts_an_upload_without_exposing_paths(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let _disk = storage::fake("local")?;

    let response = app
        .post("/api/imports")
        .form([("supplier", "acme")])
        .attach("file", csv("prices.csv"))
        .await;

    let import = Import::query().first_or_fail().await?;
    response
        .assert_status(202)
        .assert_header("location", &route!(api_imports::show, &import)?)
        .assert_json(json!({ "id": import.id, "status": "pending" }))
        .assert_json_missing_path("file_path");

    app.get("/api/imports")
        .await
        .assert_ok()
        .assert_json_path("data.0.id", import.id);

    Ok(())
}

#[laravel::test]
async fn unsuitable_uploads_are_refused(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let disk = storage::fake("local")?;
    let upload = |supplier: &'static str, file: Attachment| {
        app.post("/api/imports")
            .form([("supplier", supplier)])
            .attach("file", file)
    };

    upload("acme", csv("prices.exe"))
        .await
        .assert_status(422)
        .assert_invalid(&["file"]);
    upload("../acme", csv("prices.csv"))
        .await
        .assert_status(422)
        .assert_invalid(&["supplier"]);
    app.post("/api/imports")
        .await
        .assert_status(422)
        .assert_invalid(&["supplier", "file"]);
    upload("acme", Attachment::fake("prices.csv", 102 * 1024))
        .await
        .assert_status(413);

    queue.assert_nothing_pushed();
    disk.assert_missing("uploads").await;
    app.assert_database_empty("imports").await;

    Ok(())
}

#[laravel::test]
async fn uploaded_names_are_escaped(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let _disk = storage::fake("local")?;

    app.post("/imports")
        .form([("supplier", "acme")])
        .attach("file", csv("<b>x.csv"))
        .await
        .assert_redirect();

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see_html("<b>x.csv")
        .assert_see("<b>x.csv");

    Ok(())
}
