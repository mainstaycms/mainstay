//! Paths: every entry of a routed type answers to one in each locale it is written in, kept in
//! `mainstay_paths`. The table's unique index on the locale and path decides which of two writes
//! takes one; nothing is looked up beforehand.

pub mod route;

use std::collections::HashMap;

use laravel::db::{self, Builder, Values, col};
use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use super::change::Change;
use super::content_type::ContentType;
use super::field::Field;
use super::store::WRITE_ATTEMPTS;
use super::table::{TRASHED_COLUMN, column_name};
use crate::config::content::Content;
use route::{LONGEST_PATH, Route};

pub const PATHS_TABLE: &str = "mainstay_paths";

/// Which of an entry's locales to build a path for, and which of them have to get one. A locale
/// that need not gets one where it can: an entry from before its type had a route has none, and
/// two such locales could never be put right one at a time if each stood in the other's way.
#[derive(Clone, Copy, Debug)]
pub enum Build<'a> {
    /// After a create: every locale written has to.
    Created,
    /// After these writes, each the change made in its locale. A locale has to where it already
    /// has a path, where a write adds it, and where a write gives a field its path is built from.
    Updated(&'a [(&'a str, &'a Change)]),
    /// Only the locales without a path, none of which has to.
    Missing,
}

struct Held {
    id: i64,
    path: String,
}

/// Gives the entry its paths as they follow from what is stored, after a write.
/// To be called inside the write's transaction, with the entry's row held.
///
/// # Errors
///
/// A `422` keyed by the fields at fault where a path can't be had. The transaction is then to be
/// rolled back.
pub async fn rebuild(content_type: &ContentType, id: i64, after: Build<'_>) -> laravel::Result<()> {
    if let Some(route) = content_type.route {
        build(content_type, route, id, after).await?;
    }

    Ok(())
}

/// Takes the entry's paths away, in every locale. To be called inside the write's transaction,
/// with the entry's row held.
pub async fn release(content_type: &ContentType, id: i64) -> laravel::Result<()> {
    if content_type.route.is_none() {
        return Ok(());
    }

    // By their own ids: on MySQL a delete by a range of the index locks the gaps around it.
    let held: Vec<i64> = held_by(content_type, id).pluck("id").await?;

    if !held.is_empty() {
        db::table(PATHS_TABLE).filter(col("id").is_in(held)).delete().await?;
    }

    Ok(())
}

/// The type and id of the entry at the path in the locale.
pub async fn find(path: &str, locale: &str) -> laravel::Result<Option<(String, i64)>> {
    if !route::is_path(path) {
        return Ok(None);
    }

    let rows = db::table(PATHS_TABLE)
        .filter(col("locale").eq(locale))
        .filter(col("path").eq(path))
        .select(["type", "entry_id"])
        .into_query()
        .select()
        .await?;

    rows.first()
        .map(|row| Ok((row.try_get("type")?, row.try_get("entry_id")?)))
        .transpose()
}

/// Brings the stored paths in step with the declared routes, for `mainstay:sync`: a type without a
/// route loses its paths, and an entry of a routed type gets those it lacks. Answers a line for
/// each path that could not be given.
pub async fn fill_in(types: &[ContentType]) -> laravel::Result<Vec<String>> {
    let routed: Vec<&str> = types
        .iter()
        .filter(|content_type| content_type.route.is_some())
        .map(|content_type| content_type.handle)
        .collect();
    let stale = db::table(PATHS_TABLE);
    let stale = if routed.is_empty() {
        stale
    } else {
        stale.filter(col("type").is_not_in(routed))
    };
    stale.delete().await?;

    let mut left_out = Vec::new();

    for content_type in types {
        let Some(route) = content_type.route else { continue };

        for id in lacking_a_path(content_type).await? {
            let without = db::default_connection()?
                .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
                    // A write that changes nothing, to hold the row as other writers do.
                    let held = db::table(content_type.main_table())
                        .filter(col("id").eq(id) & col(TRASHED_COLUMN).is_null())
                        .update(Values::new().set("updated_at", col("updated_at")))
                        .await?;

                    if held == 0 {
                        return Ok(Vec::new());
                    }

                    build(content_type, route, id, Build::Missing).await
                })
                .await?;

            left_out.extend(without.into_iter().map(|locale| {
                format!(
                    "{} {id} has no path in {locale}: its values are no path, or the path is taken",
                    content_type.handle
                )
            }));
        }
    }

    Ok(left_out)
}

async fn lacking_a_path(content_type: &ContentType) -> laravel::Result<Vec<i64>> {
    let main = content_type.main_table();
    let locales = content_type.locales_table();
    let is_its_path = col(format!("{PATHS_TABLE}.type")).eq(content_type.handle)
        & col(format!("{PATHS_TABLE}.entry_id")).eq(col(format!("{locales}.parent_id")))
        & col(format!("{PATHS_TABLE}.locale")).eq(col(format!("{locales}.locale")));

    db::table(locales.as_str())
        .join(main.as_str(), content_type.locales_join())
        .left_join(PATHS_TABLE, is_its_path)
        .filter(col(format!("{PATHS_TABLE}.id")).is_null())
        .filter(col(format!("{main}.{TRASHED_COLUMN}")).is_null())
        .filter(col(format!("{locales}.locale")).is_in(content_locales()))
        .distinct()
        .order_by(col(format!("{locales}.parent_id")).asc())
        .pluck(format!("{locales}.parent_id"))
        .await
}

/// Answers the locales left without a path they would have had.
async fn build(content_type: &ContentType, route: Route, id: i64, which: Build<'_>) -> laravel::Result<Vec<String>> {
    let locales = content_locales();
    let mut values = placeholder_values(content_type, route, id).await?;
    let held = held_paths(content_type, id).await?;
    let mut changes = Vec::new();
    let mut without = Vec::new();
    let mut errors = InvalidInput::new();

    for locale in &locales {
        let Some(values) = values.remove(locale) else {
            continue;
        };
        let Some(pattern) = route.pattern(locale) else {
            continue;
        };
        let held = held.get(locale);
        let is_required = match which {
            Build::Created => true,
            Build::Updated(writes) => held.is_some() || is_owed(content_type, pattern, locale, writes),
            Build::Missing if held.is_some() => continue,
            Build::Missing => false,
        };

        let built = match route::build(pattern, &values) {
            Ok(path) if path.len() > LONGEST_PATH => Err("is longer than 255 characters"),
            Ok(path) if route::is_answered_elsewhere(&path, locale, &locales) => Err("is answered by something else"),
            Ok(path) => Ok(path),
            // A value from before the route: a write's own are judged as the body is read.
            Err(_) => Err("is not one a path can be"),
        };

        match built {
            Ok(path) if held.is_some_and(|held| held.path == path) => {}
            Ok(path) => changes.push((locale.clone(), path, held.map(|held| held.id), is_required)),
            Err(problem) if is_required => refuse(&mut errors, route, &format!("the path {problem}")),
            Err(_) => without.push(locale.clone()),
        }
    }

    if !errors.is_empty() {
        return Err(errors.into());
    }

    // Writers that take several paths take them in one order, so they wait on each other in turn.
    changes.sort();

    for (locale, path, held, is_required) in changes {
        let row = Values::new()
            .set("locale", locale.as_str())
            .set("path", path)
            .set("type", content_type.handle)
            .set("entry_id", id);
        let written = match held {
            Some(held) => db::table(PATHS_TABLE).filter(col("id").eq(held)).update(row).await,
            None if is_required => db::table(PATHS_TABLE).insert(row).await,
            // A refused insert would end the transaction on PostgreSQL, so this one is passed over.
            None => db::table(PATHS_TABLE).insert_or_ignore(row).await.inspect(|inserted| {
                if *inserted == 0 {
                    without.push(locale.clone());
                }
            }),
        };

        if let Err(error) = written {
            if !db::is_unique_violation(&error) {
                return Err(error);
            }

            // Neither the path nor its locale is named: a publisher may not read the draft it
            // was built from.
            let mut errors = InvalidInput::new();
            refuse(&mut errors, route, "the path is already taken");

            return Err(errors.into());
        }
    }

    Ok(without)
}

/// Whether the writes added the locale, or gave a field its path is built from.
fn is_owed(content_type: &ContentType, pattern: &'static str, locale: &str, writes: &[(&str, &Change)]) -> bool {
    let names = Route::Everywhere(pattern).placeholders();

    writes.iter().any(|(written, change)| {
        let is_here = *written == locale;
        let gives_a_part = content_type
            .all_fields()
            .filter(|field| names.contains(&field.name) && (is_here || !field.is_localized))
            .any(|field| change.given.contains_key(field.name));

        is_here && change.new_translation.is_some() || gives_a_part
    })
}

/// A fault of a whole path is reported on every field the patterns name, or on `uri` where they
/// name none.
fn refuse(errors: &mut InvalidInput, route: Route, problem: &str) {
    let mut fields = route.placeholders();

    if fields.is_empty() {
        fields.push("uri");
    }

    for field in fields {
        errors.add(field, problem);
    }
}

/// What the placeholders are replaced by, in each locale the entry is written in.
async fn placeholder_values(
    content_type: &ContentType,
    route: Route,
    id: i64,
) -> laravel::Result<HashMap<String, Map<String, Value>>> {
    let names = route.placeholders();
    let fields: Vec<Field> = content_type
        .all_fields()
        .filter(|field| names.contains(&field.name))
        .collect();
    let locales = content_type.locales_table();
    let mut columns = vec![format!("{locales}.locale")];
    columns.extend(fields.iter().map(|field| content_type.qualified(*field)));

    let rows = db::table(content_type.main_table())
        .join(locales.as_str(), content_type.locales_join())
        .filter(col(format!("{}.id", content_type.main_table())).eq(id))
        .select(columns)
        .into_query()
        .select()
        .await?;

    rows.iter()
        .map(|row| {
            let values = fields
                .iter()
                .map(|field| {
                    let value: Option<String> = row.try_get(column_name(*field).as_str())?;

                    Ok((field.name.to_owned(), value.into()))
                })
                .collect::<laravel::Result<_>>()?;

            Ok((row.try_get("locale")?, values))
        })
        .collect()
}

fn held_by(content_type: &ContentType, id: i64) -> Builder {
    db::table(PATHS_TABLE)
        .filter(col("type").eq(content_type.handle))
        .filter(col("entry_id").eq(id))
}

async fn held_paths(content_type: &ContentType, id: i64) -> laravel::Result<HashMap<String, Held>> {
    let rows = held_by(content_type, id)
        .select(["id", "locale", "path"])
        .into_query()
        .select()
        .await?;

    rows.iter()
        .map(|row| {
            let held = Held {
                id: row.try_get("id")?,
                path: row.try_get("path")?,
            };

            Ok((row.try_get("locale")?, held))
        })
        .collect()
}

fn content_locales() -> Vec<String> {
    laravel::config().section::<Content>().locales.clone()
}
