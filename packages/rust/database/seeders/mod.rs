use std::collections::HashMap;

use laravel::db::{self, Driver, Json, Values, seeder, values};
use laravel::prelude::*;
use serde_json::Map;

use crate::access::{ROLES_TABLE, TOKENS_TABLE, USERS_TABLE, token};
use crate::config::content::Content;
use crate::content;
use crate::content::content_type::ContentType;
use crate::content::draft::DRAFTS_TABLE;
use crate::content::paths::PATHS_TABLE;
use crate::content::seed::{SeedEntry, SeedFile};
use crate::content::{store, terms};

/// Replace every entry, draft, path, role, account and token with those of the contract's seed file, so a rerun leaves the same state. The tables
/// are `mainstay:sync`'s to create.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let seed = read_seed_file().await?;

    // `db:seed` runs this in a transaction of its own, so a failure leaves the entries as they were...
    db::table(DRAFTS_TABLE).delete().await?;
    db::table(PATHS_TABLE).delete().await?;

    // All the terms rows first: any type's entries below may write to any taxonomy's.
    for taxonomy in content::types()
        .iter()
        .filter(|content_type| content_type.is_taxonomy())
    {
        db::table(taxonomy.term_entries_table().name).delete().await?;
    }

    for content_type in content::types() {
        db::table(content_type.locales_table()).delete().await?;
        db::table(content_type.main_table()).delete().await?;

        let entries = seed.entries.get(content_type.handle).map_or(&[][..], Vec::as_slice);

        for entry in entries {
            insert(content_type, entry).await?;
        }

        if let Some(highest) = entries.iter().map(|entry| entry.id).max() {
            number_on_from(content_type, highest).await?;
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

async fn insert(content_type: &ContentType, entry: &SeedEntry) -> laravel::Result<()> {
    let stamped = Values::new()
        .set("id", entry.id)
        .set("created_at", entry.created_at)
        .set("updated_at", entry.updated_at);
    let main = store::with_fields(stamped, content_type, false, &entry.fields)?;

    db::table(content_type.main_table()).insert(main).await?;

    for (locale, translation) in &entry.translations {
        store::insert_translation(content_type, entry.id, locale, translation).await?;
    }

    terms::replace(content_type, entry.id, &entry.fields, &Map::new()).await?;

    Ok(())
}

/// An id given outright leaves PostgreSQL's sequence behind, so the next entry created would be
/// given one already taken. MySQL and SQLite move on by themselves.
async fn number_on_from(content_type: &ContentType, highest: i64) -> laravel::Result<()> {
    if db::default_connection()?.driver() != Driver::Postgres {
        return Ok(());
    }

    let table = content_type.main_table();

    db::query!("SELECT setval(pg_get_serial_sequence({table}, 'id'), {highest})")
        .statement()
        .await?;

    Ok(())
}

async fn read_seed_file() -> laravel::Result<SeedFile> {
    let config = laravel::config();
    let content_config = config.section::<Content>();
    let path = &content_config.seed_file;
    let json = std::fs::read_to_string(path).with_context(|| format!("the seed file `{path}` can't be read"))?;

    SeedFile::parse(&json, content::types(), &content_config.locales)
        .map_err(|problem| laravel::Error::msg(format!("the seed file `{path}` is invalid: {problem}")))
}
