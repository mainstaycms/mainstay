use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_tokens", |table| {
            table.id();
            table
                .foreign_id("user_id")
                .references("mainstay_users")
                .cascade_on_delete();
            table.string("name");
            // The SHA-384 of the secret in hex; the secret itself is never stored...
            table.string("token").unique();
            table.json("capabilities");
        })
        .await
}
