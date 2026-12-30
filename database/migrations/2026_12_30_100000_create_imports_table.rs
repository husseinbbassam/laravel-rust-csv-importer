use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("imports", |table| {
            table.id();
            table.string("supplier").length(40);
            table.string("file_name");
            table.string("file_path");
            table.string("status").length(16);
            table.big_integer("total_rows").default(0);
            table.big_integer("rejected_rows").default(0);
            table.text("error").nullable();
            table.string("report_path").nullable();
            table.timestamp_tz("started_at").nullable();
            table.timestamp_tz("finished_at").nullable();
            table.timestamps_tz();

            table.index(["supplier", "id"]);
        })
        .await
}
