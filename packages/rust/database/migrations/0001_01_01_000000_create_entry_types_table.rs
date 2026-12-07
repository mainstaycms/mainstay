use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entry_types", |table| {
            table.string("handle").primary();
            table.string("label");
            table.integer("position");
            table.jsonb("fields");
        })
        .await
}
