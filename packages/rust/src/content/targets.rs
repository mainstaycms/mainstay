//! Holds what a write adds to its relation, terms, image and file fields to targets that are there:
//! entries of the type named, not trashed, in any locale, and items of the media library, not
//! trashed, of a kind the field takes.

use std::collections::{BTreeSet, HashSet};
use std::mem::discriminant;

use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use super::blocks;
use super::content_type::ContentType;
use super::declared_entry_type;
use super::field::FieldKind;
use super::media;
use super::relation::{Target, ids_by_type};
use super::store;

/// A `422` naming each field of `given` that adds a reference to no live entry, or an item the
/// field does not take, those of the blocks in a content among them. A reference or an id in
/// `held`, what the field already holds, is not looked at again, wherever in a content it is.
/// `unborn` is the entry a create has inserted and not yet answered, which no reference of its own
/// can have meant.
///
/// To be called inside the write's transaction, once it holds what it writes.
pub async fn refuse_missing(
    content_type: &ContentType,
    given: &Map<String, Value>,
    held: &Map<String, Value>,
    unborn: Option<Target>,
) -> laravel::Result<()> {
    let mut added: Vec<(&str, Target)> = Vec::new();
    let mut chosen: Vec<(&str, FieldKind, i64)> = Vec::new();

    for field in content_type.all_fields() {
        let Some(value) = given.get(field.name) else {
            continue;
        };
        let mut held_targets = HashSet::new();
        let mut held_items = HashSet::new();

        for (inner, stored) in held
            .get(field.name)
            .into_iter()
            .flat_map(|held| blocks::held(field, held))
        {
            if let Some(relation) = inner.kind.relation() {
                held_targets.extend(relation.targets(stored));
            } else if inner.kind.is_media() {
                held_items.extend(stored.as_i64().map(|id| (discriminant(&inner.kind), id)));
            }
        }

        for (inner, value) in blocks::held(field, value) {
            if let Some(relation) = inner.kind.relation() {
                let new = relation.targets(value).filter(|target| !held_targets.contains(target));
                added.extend(new.map(|target| (field.name, target)));
            } else if inner.kind.is_media() {
                let new = value
                    .as_i64()
                    .filter(|id| !held_items.contains(&(discriminant(&inner.kind), *id)));
                chosen.extend(new.map(|id| (field.name, inner.kind, id)));
            }
        }
    }

    let mut there = HashSet::new();

    for (handle, ids) in ids_by_type(added.iter().map(|(_, target)| *target)) {
        let live = store::live_ids(declared_entry_type(handle)?, &ids).await?;

        there.extend(live.into_iter().map(|id| (handle, id)));
    }

    if let Some(unborn) = unborn {
        there.remove(&unborn);
    }

    let ids: BTreeSet<i64> = chosen.iter().map(|(_, _, id)| *id).collect();
    let items = media::find(&ids.into_iter().collect::<Vec<_>>()).await?;
    let unfit: BTreeSet<&str> = chosen
        .iter()
        .filter(|(_, kind, id)| !items.get(id).is_some_and(|item| item.fits(*kind)))
        .map(|(name, _, _)| *name)
        .collect();
    let missing: BTreeSet<&str> = added
        .iter()
        .filter(|(_, target)| !there.contains(target))
        .map(|(name, _)| *name)
        .collect();
    let mut errors = InvalidInput::new();

    for name in unfit {
        errors.add(name, "the value names no item of the library this field takes");
    }

    for name in missing {
        errors.add(name, "the value names an entry that is not there");
    }

    if errors.is_empty() { Ok(()) } else { Err(errors.into()) }
}
