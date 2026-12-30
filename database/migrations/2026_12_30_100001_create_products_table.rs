use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("supplier").length(40);
            table.string("sku").length(64);
            table.string("name");
            table.decimal("price", 14, 4);
            table.char("currency").length(3);
            table.integer("stock");
            table.string("barcode").length(14).nullable();
            table.foreign_id("import_id").constrained();
            table.timestamps_tz();

            table.unique(["supplier", "sku"]);
        })
        .await
}
