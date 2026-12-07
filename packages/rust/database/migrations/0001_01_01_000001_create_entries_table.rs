use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("entries", |table| {
            table.id();
            table.string("entry_type");
            table.big_integer("entry_id");
            table.jsonb("fields");
            table.timestamps();
            table.unique(["entry_type", "entry_id"]);
        })
        .await
}
