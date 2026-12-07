use laravel::db::{self, Values, seeder};
use laravel::prelude::*;

use crate::config::content::Content;
use crate::content::content_type::ContentType;
use crate::content::seed::{SeedEntry, SeedFile};
use crate::content::table::column_name;
use crate::content::{self, LOCALE};

/// Replace every entry with the contract's seed file, so a rerun leaves the same state. The tables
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

    Ok(())
}

// ponytail: the ids are the seed's, so PostgreSQL's sequences stay behind them; set them when entries can be written.
async fn insert(content_type: &ContentType, entry: &SeedEntry) -> laravel::Result<()> {
    let mut main = Values::new()
        .set("id", entry.id)
        .set("created_at", entry.created_at)
        .set("updated_at", entry.updated_at);
    let mut localized = Values::new().set("parent_id", entry.id).set("locale", LOCALE);

    for field in content_type.fields_with_title() {
        let value = entry.column_value(field).map_err(laravel::Error::msg)?;

        if field.is_localized {
            localized = localized.set(column_name(field), value);
        } else {
            main = main.set(column_name(field), value);
        }
    }

    db::table(content_type.main_table()).insert(main).await?;
    db::table(content_type.locales_table()).insert(localized).await?;

    Ok(())
}

async fn read_seed_file() -> laravel::Result<SeedFile> {
    let path = laravel::config().section::<Content>().seed_file.clone();
    let json = std::fs::read_to_string(&path).with_context(|| format!("the seed file `{path}` can't be read"))?;

    SeedFile::parse(&json, content::types())
        .map_err(|problem| laravel::Error::msg(format!("the seed file `{path}` is invalid: {problem}")))
}
