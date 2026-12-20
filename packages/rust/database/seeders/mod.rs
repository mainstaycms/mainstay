use std::collections::HashMap;
use std::path::Path;

use laravel::db::{self, Driver, Json, Values, col, seeder, values};
use laravel::prelude::*;
use serde_json::Map;

use crate::access::{ROLES_TABLE, TOKENS_TABLE, USERS_TABLE, token};
use crate::config::content::Content;
use crate::content;
use crate::content::content_type::ContentType;
use crate::content::draft::DRAFTS_TABLE;
use crate::content::media::{self, MEDIA_TABLE, size};
use crate::content::paths::PATHS_TABLE;
use crate::content::seed::{SeedEntry, SeedFile};
use crate::content::{store, terms};
use crate::identity::fixtures::IdentityFile;
use crate::identity::links::LINKS_TABLE;
use crate::identity::password;

/// Replace every media item, entry, draft, path, role, account and token with those of the contract's seed file, so a rerun leaves the same state. The tables
/// are `mainstay:sync`'s to create.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let seed = read_seed_file().await?;

    // `db:seed` runs this in a transaction of its own, so a failure leaves the entries as they were...
    db::table(DRAFTS_TABLE).delete().await?;
    db::table(PATHS_TABLE).delete().await?;

    replace_media(&seed).await?;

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
            number_on_from(&content_type.main_table(), highest).await?;
        }
    }

    replace_accounts(&seed).await?;

    add_identity_accounts().await
}

/// The media first, which the entries name by id. Their files are content-addressed, so what an
/// earlier seed wrote is left.
async fn replace_media(seed: &SeedFile) -> laravel::Result<()> {
    db::table(MEDIA_TABLE).delete().await?;

    let config = laravel::config();
    let seed_file = Path::new(&config.section::<Content>().seed_file);
    let directory = seed_file.parent().unwrap_or(Path::new("."));
    let sizes = size::declared(content::every_field());

    for item in &seed.media {
        let file = directory.join(&item.file);
        let contents = std::fs::read(&file).with_context(|| format!("`{}` can't be read", file.display()))?;
        let trashed_at = item.trashed.then(store::now).transpose()?;

        media::add(item.to_new(contents, trashed_at), sizes.clone()).await?;
    }

    if let Some(highest) = seed.media.iter().map(|item| item.id).max() {
        number_on_from(MEDIA_TABLE, highest).await?;
    }

    Ok(())
}

/// The seed's token secrets are public, so this is for the contract suite, never a real site.
async fn replace_accounts(seed: &SeedFile) -> laravel::Result<()> {
    for table in [LINKS_TABLE, TOKENS_TABLE, USERS_TABLE, ROLES_TABLE] {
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
async fn number_on_from(table: &str, highest: i64) -> laravel::Result<()> {
    if db::default_connection()?.driver() != Driver::Postgres {
        return Ok(());
    }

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

    SeedFile::parse(&json, content::types(), content::blocks(), &content_config.locales)
        .map_err(|problem| laravel::Error::msg(format!("the seed file `{path}` is invalid: {problem}")))
}

/// The accounts that sign in to the admin, at the ids the file gives, each with a hash of its own made from its
/// plain password. Their roles are added to the seed's.
async fn add_identity_accounts() -> laravel::Result<()> {
    let path = laravel::config().section::<Content>().identity_file.clone();
    let json = std::fs::read_to_string(&path).with_context(|| format!("`{path}` can't be read"))?;
    let file: IdentityFile =
        serde_json::from_str(&json).with_context(|| format!("`{path}` is not an identity file"))?;

    let mut role_ids = HashMap::new();

    for role in &file.roles {
        let row = values! { name: role.name.clone(), capabilities: Json(role.capabilities.clone()) };

        role_ids.insert(
            role.name.clone(),
            db::table(ROLES_TABLE).insert_get_id(row, "id").await?,
        );
    }

    for user in &file.users {
        let role_id = match role_ids.get(&user.role) {
            Some(id) => *id,
            None => db::table(ROLES_TABLE)
                .filter(col("name").eq(user.role.as_str()))
                .value("id")
                .await?
                .ok_or_else(|| laravel::Error::msg(format!("no role `{}`", user.role)))?,
        };
        let hash = match &user.password {
            Some(plain) => Some(password::make(plain).await?),
            None => None,
        };

        db::table(USERS_TABLE)
            .insert(values! {
                id: user.id,
                email: user.email.clone(),
                name: user.name.clone(),
                role_id: role_id,
                grants: Json(Vec::<String>::new()),
                denials: Json(Vec::<String>::new()),
                password: hash,
            })
            .await?;
    }

    if let Some(highest) = file.users.iter().map(|user| user.id).max() {
        number_on_from(USERS_TABLE, highest).await?;
    }

    Ok(())
}
