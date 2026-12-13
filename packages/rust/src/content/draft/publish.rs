//! Putting a draft live: each locale it holds is written as a create, an update or a global's write
//! writes it, in one transaction with the draft's own deletion.

use std::collections::BTreeMap;

use laravel::db::{self, Values, col};
use laravel::validation::InvalidInput;
use serde_json::value::{RawValue, to_raw_value};

use super::super::change::{Adding, Change};
use super::super::content_type::ContentType;
use super::super::global;
use super::super::paths::{self, Build};
use super::super::readable::Readable;
use super::super::refusal::Refusal;
use super::super::store::{self, Entry, WRITE_ATTEMPTS};
use super::super::submission::Submission;
use super::{Draft, Held, Subject, discard, find_locked, gone, hold};

/// What one locale of the draft writes.
struct Step<'a> {
    locale: &'a str,
    change: Change,
}

pub struct Published {
    pub entry: Entry,
    /// The first locale written, which is what is answered.
    pub locale: String,
}

/// Writes the draft live and deletes it, or writes nothing at all. `publisher` is the type as the
/// caller reads it, which is how the answer is read; `locales` are the content locales, in order.
///
/// Publishes of one draft take turns on its row, and the one that waited finds it gone, so a draft
/// is written once.
pub async fn publish(publisher: Readable<'_>, draft: &Draft, locales: &[String]) -> laravel::Result<Published> {
    db::default_connection()?
        .transaction_with_attempts(WRITE_ATTEMPTS, async |_| {
            write_held_draft(publisher, draft, locales).await
        })
        .await
}

/// To be called inside the publish's transaction. The draft's row is held first, then what it
/// changes, and only then is anything read: on MySQL a plain read sees what was committed when the
/// transaction first read, which must not be older than a writer waited for.
async fn write_held_draft(publisher: Readable<'_>, found: &Draft, locales: &[String]) -> laravel::Result<Published> {
    let content_type = publisher.content_type;
    // The writes themselves see every field, since what is written is the draft's.
    let writer = Readable::new(content_type, true);
    let subject = found.subject(content_type).ok_or_else(gone)?;

    if !hold(found.id).await? {
        return Err(gone());
    }

    let written = match subject {
        Subject::Entry(id) => {
            if !store::hold(content_type, id).await? {
                return Err(gone());
            }

            store::written_locales(content_type, id).await?
        }
        // A global never written has no row to hold, and nothing to read either.
        Subject::Global if global::hold(content_type).await? => global::written_locales(content_type).await?,
        Subject::Global | Subject::NewEntry => Vec::new(),
    };
    let mut draft = find_locked(found.id).await?.ok_or_else(gone)?;
    draft.held.forget_written(&written);

    if !publisher.shows_internal() && draft.held.holds_internal(content_type) {
        return Err(Refusal::forbidden("this token may not publish what this draft holds").into());
    }

    let steps = steps(content_type, &draft.held, &written, locales)?;
    let answered = steps.first().ok_or_else(gone)?.locale;
    // Said by the write itself for a global, which another may have made since it was looked for.
    let mut is_made_here = matches!(subject, Subject::NewEntry);
    let mut id = match subject {
        Subject::Entry(id) => Some(id),
        Subject::NewEntry | Subject::Global => None,
    };

    for step in &steps {
        id = Some(match (subject, id) {
            (Subject::Global, _) => {
                let (record, is_new) = global::write(writer, step.locale, &step.change).await?;
                is_made_here |= is_new;

                record.id
            }
            (_, Some(id)) => {
                store::apply(content_type, step.locale, id, &step.change).await?;

                id
            }
            (_, None) => create(content_type, step, draft.owner.0).await?,
        });
    }

    let id = id.ok_or_else(gone)?;

    // Once, from what every step left: a path between two steps is one nobody asked for.
    let writes: Vec<(&str, &Change)> = steps.iter().map(|step| (step.locale, &step.change)).collect();
    paths::rebuild(content_type, id, Build::Updated(&writes)).await?;

    if is_made_here {
        stamp_as_created(content_type, id).await?;
    }

    discard(draft.id).await?;

    let entry = match subject {
        Subject::Global => global::find(publisher, answered).await?,
        Subject::Entry(_) | Subject::NewEntry => store::find(publisher, answered, id).await?,
    };

    Ok(Published {
        entry: entry.ok_or_else(|| store::not_found(content_type, answered))?,
        locale: answered.to_owned(),
    })
}

/// The new entry, owned by the account that started the draft.
async fn create(content_type: &ContentType, step: &Step<'_>, owner: Option<i64>) -> laravel::Result<i64> {
    let owner = owner.ok_or_else(|| laravel::Error::msg("a new entry's draft has no account"))?;
    let values = [&step.change.new_record, &step.change.new_translation]
        .into_iter()
        .flatten()
        .flatten()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();

    store::insert(content_type, step.locale, &values, owner).await
}

/// The writes of the other locales stamp the record again; what this publish made was last written
/// when it was made.
async fn stamp_as_created(content_type: &ContentType, id: i64) -> laravel::Result<()> {
    db::table(content_type.main_table())
        .filter(col("id").eq(id))
        .update(Values::new().set("updated_at", col("created_at")))
        .await?;

    Ok(())
}

/// What to write, locale by locale in content locale order, with the shared fields in the first.
/// Every value is judged by the rules of the write it becomes before any is written, so a refusal
/// names every field at fault.
fn steps<'a>(
    content_type: &ContentType,
    held: &Held,
    written: &[String],
    locales: &'a [String],
) -> laravel::Result<Vec<Step<'a>>> {
    // Not named: a publisher may not read the draft.
    if held.locales.keys().any(|locale| !locales.contains(locale)) {
        return Err(Refusal::unprocessable("the draft holds a locale the site no longer has").into());
    }

    let mut held_locales: Vec<&String> = locales
        .iter()
        .filter(|locale| held.locales.contains_key(*locale))
        .collect();

    if held_locales.is_empty() {
        held_locales.extend(locales.iter().find(|locale| written.contains(locale)));
    }

    let mut errors = InvalidInput::new();
    let mut written: Vec<&str> = written.iter().map(String::as_str).collect();
    let mut steps = Vec::new();

    for (position, locale) in held_locales.into_iter().enumerate() {
        let mut data: BTreeMap<String, Box<RawValue>> = BTreeMap::new();

        for field in content_type.all_fields() {
            // The shared fields go with the first locale.
            if !field.is_localized && position > 0 {
                continue;
            }

            let Some(value) = held.get(field, locale) else {
                continue;
            };

            data.insert(field.name.to_owned(), to_raw_value(value)?);
        }

        let adding = match (written.is_empty(), written.contains(&locale.as_str())) {
            (true, _) => Adding::Record,
            (false, false) => Adding::Translation,
            (false, true) => Adding::Nothing,
        };
        let submission = Submission::holding(data.iter().map(|(name, value)| (name.clone(), &**value)).collect());
        let change = submission.read_change(content_type, adding, &mut errors);

        written.push(locale);
        steps.push(Step { locale, change });
    }

    if errors.is_empty() {
        Ok(steps)
    } else {
        Err(errors.into())
    }
}
