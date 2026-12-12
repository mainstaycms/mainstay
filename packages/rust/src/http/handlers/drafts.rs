//! Drafts: saved, read and discarded. Publishing is `draft_publications`.

use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, StatusCode};
use laravel::config::Section;
use laravel::http::{IntoResponse, Response};
use laravel::prelude::*;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::access::caller::Caller;
use crate::config::content::Content;
use crate::content::content_type::ContentType;
use crate::content::declared_type;
use crate::content::draft::save::{self, Save, Target};
use crate::content::draft::view::{self, View};
use crate::content::draft::{self, Draft, DraftOf, Subject};
use crate::content::embed;
use crate::content::listing::DEFAULT_DEPTH;
use crate::content::locale::requested_locale;
use crate::content::payload::moment;
use crate::content::readable::Readable;
use crate::content::refusal::Refusal;
use crate::content::store;
use crate::content::submission;
use crate::content::value::{reread, trimmed, whole_number};
use crate::http::handlers::entries::EntryId;
use crate::http::json_body::raw_body;

/// No entry and no draft has it.
const NO_ID: i64 = -1;

#[laravel::query]
pub struct SubjectParameters {
    #[serde(rename = "type")]
    handle: Option<String>,
    entry: Option<String>,
    locale: Option<String>,
}

#[laravel::query]
pub struct DraftParameters {
    locale: Option<String>,
}

/// The draft of an entry, or of a global without one. The caller is judged before the draft is
/// looked for, so whether one is pending is no answer to one who may not read it.
// `Caller` stands before `Query`, so that a bad token is refused before a bad query string.
pub async fn index(
    caller: Caller,
    Query(parameters): Query<SubjectParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let content_type = drafted_type(parameters.handle.as_deref().unwrap_or_default())?;
    let (subject, of) = match parameters.entry.as_deref() {
        None if content_type.is_global() => (Subject::Global, DraftOf::Global),
        None => return Err(Refusal::unprocessable("name the entry whose draft to read").into()),
        Some(_) if content_type.is_global() => {
            return Err(Refusal::unprocessable("a global's draft is read without an entry").into());
        }
        Some(entry) => {
            let id = queried_entry(entry)?.ok_or_else(draft::gone)?;

            live_entry(&caller, content_type, id).await?
        }
    };
    let readable = caller.save_draft(content_type, of)?.readable;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;
    let draft = draft::find_for(content_type, subject).await?.ok_or_else(draft::gone)?;

    read(&caller, readable, draft, subject, locale).await
}

pub async fn show(
    Params(id): Params<EntryId>,
    caller: Caller,
    Query(parameters): Query<DraftParameters>,
    content: Section<Content>,
) -> laravel::Result<Json<Value>> {
    let found = Found::by_id(&caller, id).await?;
    let readable = caller.save_draft(found.content_type, found.of)?.readable;
    let locale = requested_locale(parameters.locale.as_deref(), &content.locales)?;

    read(&caller, readable, found.draft, found.subject, locale).await
}

// The body is taken raw, and last, so the caller is judged before it is. It is read first, though:
// it is what names the type, so one too large is a `413` before anything else about the save.
pub async fn store(
    caller: Caller,
    headers: HeaderMap,
    content: Section<Content>,
    body: Body,
) -> laravel::Result<Response> {
    let no_type = || Refusal::not_found("the body names no type");
    let bytes = raw_body(&headers, body).await?.json().ok_or_else(no_type)?;
    let is_object = serde_json::from_slice::<&RawValue>(&bytes).is_ok_and(|body| body.get().starts_with('{'));

    if !is_object {
        return Err(no_type().into());
    }

    let members = submission::members_of(&bytes)?;
    let handle = given_type(members.get("type").copied())?.ok_or_else(no_type)?;
    let content_type = drafted_type(&handle)?;
    let entry = given_id(members.get("entry").copied(), "entry")?;
    let started = given_id(members.get("draft").copied(), "draft")?;

    let (target, of) = match (started, entry) {
        (Some(_), Some(_)) => {
            return Err(Refusal::unprocessable("a draft is saved by `entry` or by `draft`, not both").into());
        }
        (None, Some(_)) if content_type.is_global() => {
            return Err(Refusal::unprocessable("a global's draft is saved without an entry").into());
        }
        (Some(id), None) => {
            caller.read(content_type)?;
            let draft = draft::find(id)
                .await?
                .filter(|draft| draft.content_type == content_type.handle)
                .ok_or_else(draft::gone)?;
            let (_, of) = reached(&caller, content_type, &draft).await?;

            (Target::Draft(id), of)
        }
        (None, Some(id)) => {
            let (_, of) = live_entry(&caller, content_type, id).await?;

            (Target::Entry(id), of)
        }
        (None, None) if content_type.is_global() => (Target::Global, DraftOf::Global),
        (None, None) => (Target::NewEntry, DraftOf::NewEntry(None)),
    };
    let drafter = caller.save_draft(content_type, of)?;

    let saved = save::save(&Save {
        readable: drafter.readable,
        target,
        account_id: drafter.account_id,
        body: &bytes,
        locales: &content.locales,
    })
    .await?;

    Ok(match saved {
        Some((view, locale)) => Json(payload(&caller, content_type, view, &locale).await?).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

/// Nothing live changes. No body is read, and no query parameter looked at.
pub async fn destroy(Params(id): Params<EntryId>, caller: Caller) -> laravel::Result<StatusCode> {
    let found = Found::by_id(&caller, id).await?;
    caller.save_draft(found.content_type, found.of)?;

    draft::discard(found.draft.id).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// A draft named by its id, with what it is a draft of.
pub struct Found {
    pub draft: Draft,
    pub content_type: &'static ContentType,
    pub subject: Subject,
    pub of: DraftOf,
}

impl Found {
    /// A `404` to everyone where there is no such draft, or its entry is trashed.
    pub async fn by_id(caller: &Caller, id: EntryId) -> laravel::Result<Self> {
        let draft = draft::find(id.0.ok_or_else(draft::gone)?)
            .await?
            .ok_or_else(draft::gone)?;
        let content_type = declared_type(&draft.content_type)?;
        let (subject, of) = reached(caller, content_type, &draft).await?;

        Ok(Self {
            draft,
            content_type,
            subject,
            of,
        })
    }
}

/// What the draft changes and whose it is: a `404` where its entry is not there to be written,
/// which nobody on a private type is told as a `401`.
async fn reached(caller: &Caller, content_type: &ContentType, draft: &Draft) -> laravel::Result<(Subject, DraftOf)> {
    match draft.subject(content_type).ok_or_else(draft::gone)? {
        Subject::Entry(id) => match store::owner_of(content_type, id).await? {
            Some(owner) => Ok((Subject::Entry(id), DraftOf::Entry(owner))),
            None => {
                caller.read(content_type)?;

                Err(draft::gone())
            }
        },
        Subject::NewEntry => Ok((Subject::NewEntry, DraftOf::NewEntry(Some(draft.owner)))),
        Subject::Global => Ok((Subject::Global, DraftOf::Global)),
    }
}

async fn live_entry(caller: &Caller, content_type: &ContentType, id: i64) -> laravel::Result<(Subject, DraftOf)> {
    caller.read(content_type)?;
    let owner = store::owner_of(content_type, id)
        .await?
        .ok_or_else(|| Refusal::not_found(format!("there is no such {}", content_type.handle)))?;

    Ok((Subject::Entry(id), DraftOf::Entry(owner)))
}

/// A handle no type has is a `404`; a taxonomy has no drafts.
fn drafted_type(handle: &str) -> Result<&'static ContentType, Refusal> {
    let content_type = declared_type(handle)?;

    if content_type.is_taxonomy() {
        return Err(Refusal::unprocessable("a term has no draft"));
    }

    Ok(content_type)
}

/// The `type` of a save, stripped as every string is; `None` where blank, null or absent.
fn given_type(written: Option<&RawValue>) -> Result<Option<String>, Refusal> {
    let not_a_string = || Refusal::unprocessable("type must be a string");

    match written.map(RawValue::get) {
        None | Some("null") => Ok(None),
        Some(text) if text.starts_with('"') => {
            let handle: String = serde_json::from_str(text).map_err(|_| not_a_string())?;

            Ok(Some(trimmed(&handle).to_owned()).filter(|handle| !handle.is_empty()))
        }
        Some(_) => Err(not_a_string()),
    }
}

/// The `entry` or `draft` of a save: a JSON number whose value as written is whole, or `None` where
/// blank, null or absent.
fn given_id(written: Option<&RawValue>, member: &str) -> Result<Option<i64>, Refusal> {
    let not_whole = || Refusal::unprocessable(format!("{member} must be a whole number"));
    let Some(written) = written else {
        return Ok(None);
    };
    let text = written.get();

    match text.as_bytes().first() {
        Some(b'n') => Ok(None),
        Some(b'"') if reread::<String>(written).is_ok_and(|text| trimmed(&text).is_empty()) => Ok(None),
        Some(b'-' | b'0'..=b'9') => whole_number(text)
            .or_else(|| is_past_every_id(text).then_some(NO_ID))
            .map(Some)
            .ok_or_else(not_whole),
        _ => Err(not_whole()),
    }
}

/// Whether a number is whole and past the 64 bits ids are counted in, which names nothing.
fn is_past_every_id(number: &str) -> bool {
    number
        .parse::<f64>()
        .is_ok_and(|number| number.fract() == 0.0 && number.abs() >= i64::MAX as f64)
        || number.parse::<f64>().is_ok_and(f64::is_infinite)
}

/// `entry` of a query string, `-?[0-9]+`; `None` for one past every id.
fn queried_entry(entry: &str) -> Result<Option<i64>, Refusal> {
    let digits = entry.strip_prefix('-').unwrap_or(entry);

    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Refusal::unprocessable("entry must be a whole number"));
    }

    Ok(entry.parse().ok())
}

async fn read(
    caller: &Caller,
    readable: Readable<'static>,
    draft: Draft,
    subject: Subject,
    locale: &str,
) -> laravel::Result<Json<Value>> {
    let content_type = readable.content_type;
    let missing = || Refusal::not_found(format!("the draft has nothing in `{locale}`"));
    let written = view::written_locales(readable, subject).await?;
    let live = view::live(readable, subject, written, locale).await?;
    let view = view::of(readable, draft, subject, live, locale).ok_or_else(missing)?;

    Ok(Json(payload(caller, content_type, view, locale).await?))
}

/// The draft as the API serves it. Where nothing is live yet, its entry has no id and null stamps.
async fn payload(
    caller: &Caller,
    content_type: &'static ContentType,
    view: View,
    locale: &str,
) -> laravel::Result<Value> {
    let mut entry = embed::payload(content_type, view.entry, locale, DEFAULT_DEPTH, |target| {
        caller.readable(target)
    })
    .await?;

    if let (false, Value::Object(members)) = (view.is_live, &mut entry) {
        members.remove("id");
        members.insert("createdAt".to_owned(), Value::Null);
        members.insert("updatedAt".to_owned(), Value::Null);
    }

    Ok(json!({
        "id": view.id,
        "entryId": view.entry_id,
        "entry": entry,
        "fields": view.shared,
        "locales": view.localized,
        "updatedAt": moment(view.updated_at),
    }))
}
