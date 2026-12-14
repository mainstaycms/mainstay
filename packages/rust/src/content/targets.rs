//! Holds what a write adds to its relation, terms, image and file fields to targets that are there:
//! entries of the type named, not trashed, in any locale, and items of the media library, not
//! trashed, of a kind the field takes.

use std::collections::HashSet;

use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::declared_entry_type;
use super::field::Field;
use super::media;
use super::relation::{Target, ids_by_type};
use super::store;

/// A `422` naming each field of `given` that adds a reference to no live entry, or an item the
/// field does not take. A reference or an id in
/// `held`, what the field already holds, is not looked at again. `unborn` is the entry a create has
/// inserted and not yet answered, which no reference of its own can have meant.
///
/// To be called inside the write's transaction, once it holds what it writes.
pub async fn refuse_missing(
    content_type: &ContentType,
    given: &Map<String, Value>,
    held: &Map<String, Value>,
    unborn: Option<Target>,
) -> laravel::Result<()> {
    let added: Vec<(&str, Vec<Target>)> = content_type
        .all_fields()
        .filter_map(|field| {
            let relation = field.kind.relation()?;
            let value = given.get(field.name)?;
            let held: HashSet<Target> = held
                .get(field.name)
                .into_iter()
                .flat_map(|stored| relation.targets(stored))
                .collect();
            let added = relation
                .targets(value)
                .filter(|target| !held.contains(target))
                .collect();

            Some((field.name, added))
        })
        .collect();

    let mut there = HashSet::new();

    for (handle, ids) in ids_by_type(added.iter().flat_map(|(_, targets)| targets).copied()) {
        let live = store::live_ids(declared_entry_type(handle)?, &ids).await?;

        there.extend(live.into_iter().map(|id| (handle, id)));
    }

    if let Some(unborn) = unborn {
        there.remove(&unborn);
    }

    let mut errors = InvalidInput::new();

    let chosen: Vec<(Field, i64)> = content_type
        .all_fields()
        .filter(|field| field.kind.is_media())
        .filter_map(|field| {
            let id = given.get(field.name)?.as_i64()?;
            let is_held = held.get(field.name).and_then(Value::as_i64) == Some(id);

            (!is_held).then_some((field, id))
        })
        .collect();
    let items = media::find(&chosen.iter().map(|(_, id)| *id).collect::<Vec<_>>()).await?;

    for (field, id) in chosen {
        if !items.get(&id).is_some_and(|item| item.fits(field.kind)) {
            errors.add(field.name, "the value names no item of the library this field takes");
        }
    }

    for (name, targets) in added {
        if targets.iter().any(|target| !there.contains(target)) {
            errors.add(name, "the value names an entry that is not there");
        }
    }

    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}
