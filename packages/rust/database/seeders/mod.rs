use std::collections::HashMap;

use laravel::db::{self, Json, Values, seeder, values};
use laravel::prelude::*;
use serde_json::{Map, Value};

use crate::access::{ROLES_TABLE, TOKENS_TABLE, USERS_TABLE, token};
use crate::config::content::Content;
use crate::content;
use crate::content::content_type::ContentType;
use crate::content::seed::{SeedEntry, SeedFile, column_value};
use crate::content::table::column_name;

/// Replace every entry, role, account and token with those of the contract's seed file, so a rerun leaves the same state. The tables
/// are `mainstay:sync`'s to create.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let seed = read_seed_file().await?;

    // `db:seed` runs this in a transaction of its own, so a failure leaves the entries as they were...
    for content_type in content::types() {
        db::table(content_type.locales_table()).delete().await?;
        db::table(content_type.main_table()).delete().await?;

        for entry in seed.entries.get(content_type.handle).into_iter().flatten() {
            insert(content_type, entry).await?;
        }
    }

    replace_accounts(&seed).await
}

/// The seed's token secrets are public, so this is for the contract suite, never a real site.
async fn replace_accounts(seed: &SeedFile) -> laravel::Result<()> {
    for table in [TOKENS_TABLE, USERS_TABLE, ROLES_TABLE] {
        db::table(table).delete().await?;
    }

    let mut role_ids = HashMap::new();
    let mut user_ids = HashMap::new();

    for role in &seed.roles {
        let row = values! { name: role.name.clone(), capabilities: Json(role.capabilities.clone()) };

        role_ids.insert(&role.name, db::table(ROLES_TABLE).insert_get_id(row, "id").await?);
    }

    for user in &seed.users {
        let role_id = *role_ids
            .get(&user.role)
            .ok_or_else(|| laravel::Error::msg(format!("the seed has no role `{}`", user.role)))?;
        let row = values! {
            email: user.email.clone(),
            name: user.name.clone(),
            role_id: role_id,
            grants: Json(user.grants.clone()),
            denials: Json(user.denials.clone()),
        };

        user_ids.insert(&user.email, db::table(USERS_TABLE).insert_get_id(row, "id").await?);
    }

    for seeded in &seed.tokens {
        let user_id = *user_ids
            .get(&seeded.user)
            .ok_or_else(|| laravel::Error::msg(format!("the seed has no account for token `{}`", seeded.key)))?;

        db::table(TOKENS_TABLE)
            .insert(values! {
                user_id: user_id,
                name: seeded.key.clone(),
                token: token::hash(seeded.secret.as_bytes()),
                capabilities: Json(seeded.capabilities.clone()),
            })
            .await?;
    }

    Ok(())
}

// ponytail: the ids are the seed's, so PostgreSQL's sequences stay behind them; set them when entries can be written.
async fn insert(content_type: &ContentType, entry: &SeedEntry) -> laravel::Result<()> {
    let stamped = Values::new()
        .set("id", entry.id)
        .set("created_at", entry.created_at)
        .set("updated_at", entry.updated_at);
    let main = with_fields(stamped, content_type, false, &entry.fields)?;

    db::table(content_type.main_table()).insert(main).await?;

    for (locale, translation) in &entry.translations {
        let keyed = Values::new().set("parent_id", entry.id).set("locale", locale.as_str());
        let row = with_fields(keyed, content_type, true, translation)?;

        db::table(content_type.locales_table()).insert(row).await?;
    }

    Ok(())
}

fn with_fields(
    row: Values,
    content_type: &ContentType,
    is_localized: bool,
    values: &Map<String, Value>,
) -> laravel::Result<Values> {
    content_type
        .fields_with_title()
        .filter(|field| field.is_localized == is_localized)
        .try_fold(row, |row, field| {
            let value = column_value(values, field).map_err(laravel::Error::msg)?;

            Ok(row.set(column_name(field), value))
        })
}

async fn read_seed_file() -> laravel::Result<SeedFile> {
    let config = laravel::config();
    let content_config = config.section::<Content>();
    let path = &content_config.seed_file;
    let json = std::fs::read_to_string(path).with_context(|| format!("the seed file `{path}` can't be read"))?;

    SeedFile::parse(&json, content::types(), &content_config.locales)
        .map_err(|problem| laravel::Error::msg(format!("the seed file `{path}` is invalid: {problem}")))
}
