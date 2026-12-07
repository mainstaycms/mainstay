use laravel::db::{self, Json, seeder};
use laravel::model::create;
use laravel::prelude::*;
use serde_json::Value;

use crate::config::content::Content;
use crate::content::seed::SeedFile;
use crate::models::{Entry, EntryType};

/// Replace every type and entry with the contract's seed file, so a rerun leaves the same state.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let seed = read_seed_file().await?;

    db::transaction(async |_| {
        db::table("entries").delete().await?;
        db::table("entry_types").delete().await?;

        for (position, declaration) in seed.types.iter().enumerate() {
            create!(EntryType {
                handle: declaration.handle.clone(),
                label: declaration.label.clone(),
                position: position as i32,
                fields: Json(declaration.fields.clone()),
            })
            .await?;
        }

        for (handle, entries) in &seed.entries {
            for entry in entries {
                create!(Entry {
                    entry_type: handle.clone(),
                    entry_id: entry.id,
                    fields: Value::Object(entry.fields.clone()),
                    created_at: entry.created_at,
                    updated_at: entry.updated_at,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await
}

async fn read_seed_file() -> laravel::Result<SeedFile> {
    let path = laravel::config().section::<Content>().seed_file.clone();
    let json = std::fs::read_to_string(&path).with_context(|| format!("the seed file `{path}` can't be read"))?;

    SeedFile::parse(&json)
        .map_err(|problem| laravel::Error::msg(format!("the seed file `{path}` is invalid: {problem}")))
}
