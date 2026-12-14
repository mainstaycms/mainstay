use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_media", |table| {
            table.id();
            // The SHA-256 of the file as uploaded, which every file served is named by.
            table.string("hash").unique();
            table.string("type");
            table.string("name");
            table.big_integer("bytes");
            table.big_integer("width").nullable();
            table.big_integer("height").nullable();
            table.big_integer("focal_x");
            table.big_integer("focal_y");
            // Each a JSON object by locale.
            table.text("alt");
            table.text("title");
            table.text("description");
            table.string("visibility");
            table.timestamp("deleted_at").nullable();
        })
        .await
}
