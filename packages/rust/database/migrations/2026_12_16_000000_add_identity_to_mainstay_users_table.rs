use laravel::db::AnyTransaction;

/// An account that has no password yet is one invited and not signed up; a database from before this holds only those.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("mainstay_users", |table| {
            // The Argon2id PHC string is 97 characters.
            table.string("password").nullable();
            table.remember_token();
        })
        .await
}
