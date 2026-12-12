use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_drafts", |table| {
            table.id();
            table.string("type");
            // Null for an entry not published yet, of which a type holds any number, and 0 for a
            // global, since no unique index would hold two nulls apart.
            table.foreign_id("entry_id").nullable();
            table.foreign_id("owner_id").nullable();
            table.long_text("changes");
            table.timestamp("updated_at");
            table.unique(["type", "entry_id"]);
        })
        .await
}
