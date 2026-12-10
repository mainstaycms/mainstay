//! Turns entries into payloads, replacing each reference the read may follow by the target's own
//! payload. A level of relations is read at once, one query per target type, however many references
//! there are. A reference stays as stored whatever the reason: depth, a type the reader may not
//! read, a target trashed, not written in the locale or never there.

use std::collections::HashMap;

use serde_json::Value;

use super::content_type::ContentType;
use super::declared_entry_type;
use super::field::FieldKind;
use super::payload::entry_payload;
use super::readable::Readable;
use super::relation::{Relation, Target, ids_by_type};
use super::store::{self, Entry};

type Level = Vec<(&'static ContentType, Entry)>;

/// The payloads of entries of one type, in their order, with relations followed `depth` levels deep.
/// `reader` is how the caller reads a type, `None` where it may not.
pub async fn payloads(
    content_type: &'static ContentType,
    entries: Vec<Entry>,
    locale: &str,
    depth: u64,
    reader: impl Fn(&'static ContentType) -> Option<Readable<'static>>,
) -> laravel::Result<Vec<Value>> {
    let mut levels: Vec<Level> = vec![entries.into_iter().map(|entry| (content_type, entry)).collect()];

    for _ in 0..depth {
        let wanted = ids_by_type(levels.last().into_iter().flatten().flat_map(targets_of));

        if wanted.is_empty() {
            break;
        }

        let mut found = Level::new();

        for (handle, ids) in wanted {
            let Some(readable) = reader(declared_entry_type(handle)?) else {
                continue;
            };
            let entries = store::find_many(readable, locale, &ids).await?;

            found.extend(entries.into_iter().map(|entry| (readable.content_type, entry)));
        }

        levels.push(found);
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

                (target, payload_of(content_type, entry, locale, &embedded))
            })
            .collect();
    }

    Ok(levels
        .into_iter()
        .flatten()
        .map(|(content_type, entry)| payload_of(content_type, entry, locale, &embedded))
        .collect())
}

/// As [`payloads`], for one entry.
pub async fn payload(
    content_type: &'static ContentType,
    entry: Entry,
    locale: &str,
    depth: u64,
    reader: impl Fn(&'static ContentType) -> Option<Readable<'static>>,
) -> laravel::Result<Value> {
    payloads(content_type, vec![entry], locale, depth, reader)
        .await?
        .pop()
        .ok_or_else(|| laravel::Error::msg("an entry has a payload"))
}

/// A field the reader may not see is not in the entry, so nothing behind it is read.
fn targets_of((content_type, entry): &(&'static ContentType, Entry)) -> impl Iterator<Item = Target> {
    content_type
        .all_fields()
        .filter_map(|field| match field.kind {
            FieldKind::Relation(relation) => Some((relation, entry.fields.get(field.name)?)),
            _ => None,
        })
        .flat_map(|(relation, stored)| relation.targets(stored))
}

fn payload_of(content_type: &ContentType, mut entry: Entry, locale: &str, embedded: &HashMap<Target, Value>) -> Value {
    for field in content_type.all_fields() {
        let FieldKind::Relation(relation) = field.kind else {
            continue;
        };

        match entry.fields.get_mut(field.name) {
            Some(Value::Array(references)) => references
                .iter_mut()
                .for_each(|reference| embed(relation, reference, embedded)),
            Some(reference) => embed(relation, reference, embedded),
            None => {}
        }
    }

    entry_payload(entry, content_type, locale)
}

fn embed(relation: Relation, reference: &mut Value, embedded: &HashMap<Target, Value>) {
    if let Some(payload) = relation.target(reference).and_then(|target| embedded.get(&target)) {
        *reference = payload.clone();
    }
}
