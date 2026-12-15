//! A draft as it is read: what is live now, with what the draft holds over it.

use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use super::super::blocks;
use super::super::document;
use super::super::field::FieldKind;
use super::super::global;
use super::super::readable::Readable;
use super::super::store::{self, Entry};
use super::{Draft, Held, Subject};

pub struct View {
    pub id: i64,
    pub entry_id: Option<i64>,
    /// What publishing would make live, in the locale read. Its id and stamps stand for nothing
    /// where nothing is live yet.
    pub entry: Entry,
    pub is_live: bool,
    pub shared: Vec<String>,
    pub localized: Map<String, Value>,
    pub updated_at: Timestamp,
}

/// What is live of a draft's subject, as one locale shows it.
pub struct Live {
    /// The locales it is written in.
    pub written: Vec<String>,
    /// In a locale it is not written in, the shared fields only.
    pub record: Option<Entry>,
}

impl Live {
    pub fn is_written_in(&self, locale: &str) -> bool {
        self.written.iter().any(|written| written == locale)
    }
}

pub async fn written_locales(readable: Readable<'_>, subject: Subject) -> laravel::Result<Vec<String>> {
    match subject {
        Subject::Entry(id) => store::written_locales(readable.content_type, id).await,
        Subject::Global => global::written_locales(readable.content_type).await,
        Subject::NewEntry => Ok(Vec::new()),
    }
}

pub async fn live(
    readable: Readable<'_>,
    subject: Subject,
    written: Vec<String>,
    locale: &str,
) -> laravel::Result<Live> {
    let is_written = written.iter().any(|written| written == locale);
    // The shared fields are the same whichever locale they are read through.
    let read_in = if is_written {
        Some(locale)
    } else {
        written.first().map(String::as_str)
    };
    let mut record = match (subject, read_in) {
        (Subject::Entry(id), Some(read_in)) => store::find(readable, read_in, id).await?,
        (Subject::Global, Some(read_in)) => global::find(readable, read_in).await?,
        _ => None,
    };

    if let Some(record) = record.as_mut().filter(|_| !is_written) {
        record.uri = None;

        for field in readable.fields().filter(|field| field.is_localized) {
            record.fields.remove(field.name);
        }
    }

    Ok(Live { written, record })
}

/// `None` where the draft has nothing in the locale: neither a locale that is written nor one the
/// draft adds. Or where the entry it changes is gone.
pub fn of(readable: Readable<'_>, mut draft: Draft, subject: Subject, live: Live, locale: &str) -> Option<View> {
    draft.held.forget_written(&live.written);

    let is_in_locale = live.is_written_in(locale) || draft.held.locales.contains_key(locale);
    let is_missing_entry = matches!(subject, Subject::Entry(_)) && live.record.is_none();

    if !is_in_locale || is_missing_entry {
        return None;
    }

    let is_live = live.record.is_some();
    let mut entry = live.record.unwrap_or_else(|| Entry {
        id: 0,
        created_at: Timestamp::UNIX_EPOCH,
        updated_at: Timestamp::UNIX_EPOCH,
        uri: None,
        fields: Map::new(),
    });

    overlay(&mut entry.fields, readable, &draft.held, locale);

    Some(View {
        id: draft.id,
        entry_id: match subject {
            Subject::Entry(id) => Some(id),
            Subject::NewEntry | Subject::Global => None,
        },
        entry,
        is_live,
        shared: draft.held.fields.keys().cloned().collect(),
        localized: draft
            .held
            .locales
            .into_iter()
            .map(|(locale, values)| (locale, json!(values.keys().collect::<Vec<_>>())))
            .collect(),
        updated_at: draft.updated_at,
    })
}

fn overlay(fields: &mut Map<String, Value>, readable: Readable<'_>, held: &Held, locale: &str) {
    for field in readable.fields() {
        if let Some(value) = held.get(field, locale) {
            let is_empty_list = value.is_null() && field.kind.relation().is_some_and(|relation| relation.is_many);
            let value = match field.kind {
                _ if is_empty_list => json!([]),
                // Read as the live content is, against the blocks declared now.
                FieldKind::RichText(_) if !document::is_stored(value) => Value::Null,
                FieldKind::RichText(named) if !named.is_empty() => blocks::read(value.clone(), named),
                _ => value.clone(),
            };

            fields.insert(field.name.to_owned(), value);
        }
    }
}
