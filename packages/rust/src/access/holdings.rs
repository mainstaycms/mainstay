//! What a stored account holds, read as it is now.

use laravel::db::{self, Json, col};

use super::capability::Account;
use super::{ROLES_TABLE, USERS_TABLE};

/// The role, grants and denials of the account with this id, `None` where there is none.
pub async fn of(user_id: i64) -> laravel::Result<Option<Account>> {
    let rows = db::table(USERS_TABLE)
        .join(ROLES_TABLE, col("mainstay_roles.id").eq(col("mainstay_users.role_id")))
        .filter(col("mainstay_users.id").eq(user_id))
        .select([
            "mainstay_users.grants",
            "mainstay_users.denials",
            "mainstay_roles.capabilities",
        ])
        .into_query()
        .select()
        .await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let names = |column| row.try_get::<Json<Vec<String>>>(column).map(|json| json.0);

    Ok(Some(Account {
        role: names("capabilities")?,
        grants: names("grants")?,
        denials: names("denials")?,
    }))
}
