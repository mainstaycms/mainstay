use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_password_reset_tokens", |table| {
            table.id();
            // One link per account: a new one replaces the last.
            table
                .foreign_id("user_id")
                .unique()
                .references("mainstay_users")
                .cascade_on_delete();
            // The SHA-384 of the token in hex; the token itself is never stored.
            table.string("token").length(96).unique();
            table.timestamp("created_at");
        })
        .await
}
