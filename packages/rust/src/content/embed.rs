//! Turns entries into payloads, replacing each reference the read may follow by the target's own
//! payload. A level of relations is read at once, one query per target type, however many references
//! there are. A reference stays as stored whatever the reason: depth, a type the reader may not
//! read, a target trashed, not written in the locale or never there.
//!
//! Images and files are no relation: every one in every payload is shown, whatever the depth, in one
//! query for them all. One trashed, unknown, or restricted and read without a token stays its id.

use std::collections::HashMap;

use serde_json::Value;

use super::blocks;
use super::content_type::ContentType;
use super::declared_entry_type;
use super::field::Field;
use super::media::{self, Item};
use super::payload::entry_payload;
use super::relation::{Relation, Target, ids_by_type};
use super::store::{self, Entry};
use crate::access::caller::Caller;
use crate::routes::media::address;

type Level = Vec<(&'static ContentType, Entry)>;

/// The payloads of entries of one type, in their order, with relations followed `depth` levels deep.
pub async fn payloads(
    content_type: &'static ContentType,
    entries: Vec<Entry>,
    locale: &str,
    depth: u64,
    caller: &Caller,
) -> laravel::Result<Vec<Value>> {
    let mut levels: Vec<Level> = vec![entries.into_iter().map(|entry| (content_type, entry)).collect()];

    for _ in 0..depth {
        let wanted = ids_by_type(levels.last().into_iter().flatten().flat_map(targets_of));

        if wanted.is_empty() {
            break;
        }

        let mut found = Level::new();

        for (handle, ids) in wanted {
            let Some(readable) = caller.readable(declared_entry_type(handle)?) else {
                continue;
            };
            let entries = store::find_many(readable, locale, &ids).await?;

            found.extend(entries.into_iter().map(|entry| (readable.content_type, entry)));
        }

        levels.push(found);
    }

    let mut chosen: Vec<i64> = levels
        .iter()
        .flatten()
        .flat_map(|(content_type, entry)| media_of(content_type, entry))
        .collect();
    chosen.sort_unstable();
    chosen.dedup();

    let mut items = media::find(&chosen).await?;
    if !caller.holds_token() {
        items.retain(|_, item| !item.is_restricted);
    }

    // Deepest first, so each level embeds payloads already whole.
    let mut embedded = HashMap::new();

    while levels.len() > 1 {
        embedded = levels
            .pop()
            .into_iter()
            .flatten()
            .map(|(content_type, entry)| {
                let target = (content_type.handle, entry.id);

                Ok((target, payload_of(content_type, entry, locale, &embedded, &items)?))
            })
            .collect::<laravel::Result<_>>()?;
    }

    levels
        .into_iter()
        .flatten()
        .map(|(content_type, entry)| payload_of(content_type, entry, locale, &embedded, &items))
        .collect()
}

/// As [`payloads`], for one entry.
pub async fn payload(
    content_type: &'static ContentType,
    entry: Entry,
    locale: &str,
    depth: u64,
    caller: &Caller,
) -> laravel::Result<Value> {
    payloads(content_type, vec![entry], locale, depth, caller)
        .await?
        .pop()
        .ok_or_else(|| laravel::Error::msg("an entry has a payload"))
}

/// What the entry's fields hold, those of its blocks among them. A field the reader may not see is
/// not in the entry, so nothing behind it is read.
fn held_by<'a>(content_type: &'a ContentType, entry: &'a Entry) -> impl Iterator<Item = (Field, &'a Value)> {
    content_type
        .all_fields()
        .filter_map(|field| Some((field, entry.fields.get(field.name)?)))
        .flat_map(|(field, value)| blocks::held(field, value))
}

fn targets_of((content_type, entry): &(&'static ContentType, Entry)) -> impl Iterator<Item = Target> {
    held_by(content_type, entry)
        .filter_map(|(field, value)| Some((field.kind.relation()?, value)))
        .flat_map(|(relation, stored)| relation.targets(stored))
}

/// The ids of the items the entry's fields hold.
fn media_of<'a>(content_type: &'a ContentType, entry: &'a Entry) -> impl Iterator<Item = i64> + 'a {
    held_by(content_type, entry)
        .filter(|(field, _)| field.kind.is_media())
        .filter_map(|(_, value)| value.as_i64())
}

fn payload_of(
    content_type: &ContentType,
    mut entry: Entry,
    locale: &str,
    embedded: &HashMap<Target, Value>,
    items: &HashMap<i64, Item>,
) -> laravel::Result<Value> {
    for field in content_type.all_fields() {
        let Some(value) = entry.fields.get_mut(field.name) else {
            continue;
        };

        for (field, value) in blocks::held_mut(field, value) {
            show(field, value, locale, embedded, items)?;
        }
    }

    Ok(entry_payload(entry, content_type, locale))
}

/// The value as read: an item in place of its id, the payloads embedded in place of their references.
fn show(
    field: Field,
    value: &mut Value,
    locale: &str,
    embedded: &HashMap<Target, Value>,
    items: &HashMap<i64, Item>,
) -> laravel::Result<()> {
    if field.kind.is_media() {
        if let Some(item) = value.as_i64().and_then(|id| items.get(&id))
            && let Some(shown) = item.payload(field.kind, locale, address)?
        {
            *value = shown;
        }
    } else if let Some(relation) = field.kind.relation() {
        match value {
            Value::Array(references) => references
                .iter_mut()
                .for_each(|reference| embed(relation, reference, embedded)),
            reference => embed(relation, reference, embedded),
        }
    }

    Ok(())
}

fn embed(relation: Relation, reference: &mut Value, embedded: &HashMap<Target, Value>) {
    if let Some(payload) = relation.target(reference).and_then(|target| embedded.get(&target)) {
        *reference = payload.clone();
    }
}
