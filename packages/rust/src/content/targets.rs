//! Holds what a write adds to its relation fields to targets that are there: entries of the type
//! named, not trashed, in any locale.

use std::collections::HashSet;

use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use super::content_type::ContentType;
use super::declared_entry_type;
use super::field::FieldKind;
use super::relation::{Target, ids_by_type};
use super::store;

/// A `422` naming each field of `given` that adds a reference to no live entry. A reference in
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
            let FieldKind::Relation(relation) = field.kind else {
                return None;
            };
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

    for (name, targets) in added {
        if targets.iter().any(|target| !there.contains(target)) {
            errors.add(name, "the value names an entry that is not there");
        }
    }

    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}
