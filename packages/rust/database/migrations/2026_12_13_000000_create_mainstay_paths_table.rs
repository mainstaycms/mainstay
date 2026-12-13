use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_paths", |table| {
            table.id();
            table.string("locale");
            table.string("path");
            table.string("type");
            table.foreign_id("entry_id");
            table.unique(["locale", "path"]);
            table.unique(["type", "entry_id", "locale"]);
        })
        .await
}
