//! A save: the keys given are merged into the draft, each kept where it differs from what is live
//! and taken out where it does not.

use laravel::db::{self, Values};
use serde_json::{Map, Value};

use super::super::content_type::ContentType;
use super::super::field::CONTENT_FIELD_NAME;
use super::super::locale::requested_locale;
use super::super::readable::Readable;
use super::super::refusal::Refusal;
use super::super::store::{self, WRITE_ATTEMPTS};
use super::super::submission::Submission;
use super::super::targets;
use super::view::{self, Live, View};
use super::{DRAFTS_TABLE, GLOBAL_ENTRY, Held, Subject, find, find_for, gone, hold, row};

/// The draft a save goes into.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// One already started, by its own id.
    Draft(i64),
    /// A live entry's one draft, started where there is none.
    Entry(i64),
    /// The global's one draft, started where there is none.
    Global,
    /// A new draft of an entry not published yet.
    NewEntry,
}

pub struct Save<'a> {
    /// The type as one who may edit it reads it.
    pub readable: Readable<'a>,
    pub target: Target,
    /// Who owns the draft where this save starts it.
    pub account_id: i64,
    /// The body, already known to be a JSON object.
    pub body: &'a [u8],
    /// The content locales, the default first.
    pub locales: &'a [String],
}

/// The draft saved, read in the locale written, or `None` where the save leaves it changing nothing
/// and it is gone. A refused save writes nothing at all.
pub async fn save(save: &Save<'_>) -> laravel::Result<Option<(View, String)>> {
    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| merge_into_held_row(save).await)
        .await
}

/// To be called inside the save's transaction: its first statement holds the draft's row.
async fn merge_into_held_row(save: &Save<'_>) -> laravel::Result<Option<(View, String)>> {
    let readable = save.readable;
    let content_type = readable.content_type;
    let id = hold_target(save).await?;
    let mut draft = find(id).await?.ok_or_else(gone)?;
    let subject = draft.subject(content_type).ok_or_else(gone)?;
    let written = view::written_locales(readable, subject).await?;
    let default_locale = requested_locale(None, save.locales)?;
    let is_new_entry = matches!(subject, Subject::NewEntry);

    let is_in_default =
        written.iter().any(|locale| locale == default_locale) || draft.held.locales.contains_key(default_locale);
    if !is_new_entry && !is_in_default && !Submission::names_locale(save.body) {
        return Err(Refusal::not_found(format!("there is no {} in `{default_locale}`", content_type.handle)).into());
    }

    let submission = Submission::parse(save.body)?;
    let locale = requested_locale(submission.locale.as_deref(), save.locales)?;
    let values = submission.draft_values(content_type)?;
    let live = view::live(readable, subject, written, locale).await?;
    let nothing = Map::new();
    let live_fields = live.record.as_ref().map_or(&nothing, |record| &record.fields);

    if let Subject::Entry(entry_id) = subject
        && !values.contains_key(CONTENT_FIELD_NAME)
    {
        store::refuse_repeated_ids(content_type, entry_id, locale).await?;
    }

    targets::refuse_missing(content_type, &values, live_fields, None).await?;
    merge(&mut draft.held, content_type, values, &live, locale);

    if draft.held.is_empty() {
        row(id).delete().await?;

        return Ok(None);
    }

    draft.updated_at = store::now()?;
    let changes = serde_json::to_string(&draft.held)?;
    row(id)
        .update(
            Values::new()
                .set("changes", changes)
                .set("updated_at", draft.updated_at),
        )
        .await?;

    let view = view::of(readable, draft, subject, live, locale).ok_or_else(gone)?;

    Ok(Some((view, locale.to_owned())))
}

/// Holds the row the save goes into, making it where there is none, and answers its id.
async fn hold_target(save: &Save<'_>) -> laravel::Result<i64> {
    let content_type = save.readable.content_type;
    let started = |entry_id: Option<i64>| -> laravel::Result<Values> {
        let empty = serde_json::to_string(&Held::default())?;

        Ok(Values::new()
            .set("type", content_type.handle)
            .set("entry_id", entry_id)
            .set("owner_id", save.account_id)
            .set("changes", empty)
            .set("updated_at", store::now()?))
    };
    // One statement makes the row or holds the one there is, so racing first saves make one draft.
    let one_of = async |entry_id: i64, subject| -> laravel::Result<i64> {
        db::table(DRAFTS_TABLE)
            .upsert(started(Some(entry_id))?, ["type", "entry_id"], ["updated_at"])
            .await?;

        let draft = find_for(content_type, subject).await?.ok_or_else(gone)?;

        Ok(draft.id)
    };

    match save.target {
        Target::Draft(id) => {
            if !hold(id).await? {
                return Err(gone());
            }

            Ok(id)
        }
        Target::Entry(entry_id) => one_of(entry_id, Subject::Entry(entry_id)).await,
        Target::Global => one_of(GLOBAL_ENTRY, Subject::Global).await,
        Target::NewEntry => db::table(DRAFTS_TABLE).insert_get_id(started(None)?, "id").await,
    }
}

/// Each value that differs from what is live in the locale is held; one equal to it is taken out. A
/// locale that is not written stays in the draft, fields or none.
fn merge(held: &mut Held, content_type: &ContentType, values: Map<String, Value>, live: &Live, locale: &str) {
    for field in content_type.all_fields() {
        let Some(value) = values.get(field.name) else {
            continue;
        };
        let stored = live.record.as_ref().and_then(|record| record.fields.get(field.name));
        let is_live = stored.is_some_and(|stored| matches_stored(value, stored));
        let into = if field.is_localized {
            held.locales.entry(locale.to_owned()).or_default()
        } else {
            &mut held.fields
        };

        if is_live {
            into.remove(field.name);
        } else {
            into.insert(field.name.to_owned(), value.clone());
        }
    }

    if !live.is_written_in(locale) {
        held.locales.entry(locale.to_owned()).or_default();
    }

    held.forget_written(&live.written);
}

/// An empty list is written as null and read back as a list.
fn matches_stored(value: &Value, stored: &Value) -> bool {
    value == stored || (value.is_null() && stored.as_array().is_some_and(Vec::is_empty))
}
