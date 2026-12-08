use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mainstay_users", |table| {
            table.id();
            table.string("email").unique();
            table.string("name");
            table.foreign_id("role_id").references("mainstay_roles");
            table.json("grants");
            table.json("denials");
        })
        .await
}
