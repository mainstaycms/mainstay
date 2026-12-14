package actions

import (
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"net/http"
	"slices"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/schema"
	"go.laravel.com/web"

	"mainstay/content"
)

// Its prefix is one no content type may claim.
const draftsTable = "mainstay_drafts"

// globalSubject is the entry id of a global's draft. A draft of an entry not
// published yet has null, which no unique index holds equal to another.
const globalSubject = 0

// createDraftsTable creates it where it is missing. The unique index keeps one
// draft to an entry and to a global, however many first saves race. An id is
// never given twice, so a draft that is gone stays gone.
func createDraftsTable(ctx context.Context) ([]string, error) {
	exists, err := schema.HasTable(ctx, draftsTable)
	if err != nil || exists {
		return nil, err
	}
	err = schema.Create(ctx, draftsTable, func(table *schema.Blueprint) {
		table.ID()
		table.String("type")
		table.ForeignID("entry_id").Nullable()
		table.ForeignID("owner_id").Nullable()
		table.LongText("changes")
		table.DateTime("updated_at").Precision(6)
		table.Unique("type", "entry_id").Name(draftsTable + "_subject_unique")
	})
	if err != nil {
		return nil, fmt.Errorf("creating %s: %w", draftsTable, err)
	}

	return []string{"Created table " + draftsTable}, nil
}

// Draft is a stored draft.
type Draft struct {
	ID        int64
	Type      string
	EntryID   *int64
	OwnerID   *int64
	Held      content.Held
	UpdatedAt time.Time
}

// IsNew says the draft is of an entry not published yet.
func (d Draft) IsNew() bool {
	return d.EntryID == nil
}

// Subject is what a draft is of: an entry that is live, a global, written or
// not, or an entry not published yet.
type Subject struct {
	// ID is the live entry's, 0 for a global, and nil for an entry not
	// published yet.
	ID *int64
	// Owner is the account the entry, or the draft of a new one, belongs to.
	Owner *int64
	// WrittenIn is the locales that are live.
	WrittenIn []string
}

// IsLiveEntry says the subject is an entry there is.
func (s Subject) IsLiveEntry() bool {
	return s.ID != nil && *s.ID != globalSubject
}

// EntrySubject answers 404 where the entry is not there or is trashed.
func EntrySubject(ctx context.Context, declared content.Type, id int64) (Subject, error) {
	record, err := FindEntryRecord(ctx, declared, id)

	return Subject{ID: &id, Owner: record.Owner, WrittenIn: record.WrittenIn}, err
}

// GlobalSubject is the global, written or not.
func GlobalSubject(ctx context.Context, declared content.Type) (Subject, error) {
	written, err := GlobalLocales(ctx, declared)
	id := int64(globalSubject)

	return Subject{ID: &id, WrittenIn: written}, err
}

// SubjectOf is what a stored draft is of, and a 404 where its entry is trashed.
func SubjectOf(ctx context.Context, declared content.Type, draft Draft) (Subject, error) {
	switch {
	case declared.IsGlobal():
		return GlobalSubject(ctx, declared)
	case draft.IsNew():
		return Subject{Owner: draft.OwnerID}, nil
	}

	return EntrySubject(ctx, declared, *draft.EntryID)
}

// NoDraft is the 404 for a draft that is not there.
func NoDraft() error {
	return web.Errorf(http.StatusNotFound, "There is no such draft.")
}

func queryDraft(ctx context.Context, query *db.Query) (Draft, bool, error) {
	var rows []struct {
		ID        int64     `db:"id"`
		Type      string    `db:"type"`
		EntryID   *int64    `db:"entry_id"`
		OwnerID   *int64    `db:"owner_id"`
		Changes   string    `db:"changes"`
		UpdatedAt time.Time `db:"updated_at"`
	}
	err := query.Select("id", "type", "entry_id", "owner_id", "changes", "updated_at").GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return Draft{}, false, err
	}

	found := rows[0]
	draft := Draft{ID: found.ID, Type: found.Type, EntryID: found.EntryID, OwnerID: found.OwnerID, UpdatedAt: found.UpdatedAt}
	if err := json.Unmarshal([]byte(found.Changes), &draft.Held); err != nil {
		return Draft{}, false, fmt.Errorf("reading draft %d: %w", found.ID, err)
	}

	return draft, true, nil
}

func requireDraft(ctx context.Context, query *db.Query) (Draft, error) {
	draft, found, err := queryDraft(ctx, query)
	if err == nil && !found {
		err = NoDraft()
	}

	return draft, err
}

// FindDraft answers 404 where no draft has that id.
func FindDraft(ctx context.Context, id int64) (Draft, error) {
	return requireDraft(ctx, db.Table(draftsTable).Where("id", "=", id))
}

// FindSubjectDraft is the one draft of an entry or a global, and a 404 where it
// has none.
func FindSubjectDraft(ctx context.Context, declared content.Type, subjectID int64) (Draft, error) {
	return requireDraft(ctx, subjectDraft(declared, subjectID))
}

func subjectDraft(declared content.Type, subjectID int64) *db.Query {
	return db.Table(draftsTable).Where("type", "=", declared.Handle).Where("entry_id", "=", subjectID)
}

func lockDraft(ctx context.Context, id int64) (Draft, error) {
	return requireDraft(ctx, db.Table(draftsTable).Where("id", "=", id).LockForUpdate())
}

// liveOf reads what is live of a subject: in any locale, for the shared fields,
// and in the locale asked, each nil where there is none.
func liveOf(ctx context.Context, declared content.Type, subject Subject, locale string) (shared, localized *content.Entry, err error) {
	if len(subject.WrittenIn) == 0 {
		return nil, nil, nil
	}
	read := subject.WrittenIn[0]
	if slices.Contains(subject.WrittenIn, locale) {
		read = locale
	}

	var entry content.Entry
	if declared.IsGlobal() {
		entry, err = FindGlobal(ctx, declared, read)
	} else {
		entry, err = FindEntry(ctx, declared, read, *subject.ID)
	}
	if err != nil {
		return nil, nil, err
	}
	if read != locale {
		return &entry, nil, nil
	}

	return &entry, &entry, nil
}

// PreviewDraft is what publishing the draft would make live in the locale, and
// a 404 for a locale it has nothing in.
func PreviewDraft(ctx context.Context, declared content.Type, draft Draft, subject Subject, locale string) (content.Preview, error) {
	if _, adds := draft.Held.Locales[locale]; !adds && !slices.Contains(subject.WrittenIn, locale) {
		return content.Preview{}, web.Errorf(http.StatusNotFound, "The draft has nothing in %s.", locale)
	}
	shared, localized, err := liveOf(ctx, declared, subject, locale)
	if err != nil {
		return content.Preview{}, err
	}

	return declared.Preview(draft.Held, locale, shared, localized), nil
}

// Save is one request to save a draft.
type Save struct {
	// Draft names the draft by its id, and Entry the live entry whose draft it
	// is. With neither, a global's draft is saved, or a new entry's started.
	Draft, Entry *int64
	Body         []byte
	// Account starts the draft of an entry not published yet.
	Account int64
}

// SavedDraft is a draft as a save left it, with what it is of and the locale
// written.
type SavedDraft struct {
	Draft   Draft
	Subject Subject
	Locale  string
}

// SaveDraft merges a save into its draft, all or nothing, and returns nil where
// that leaves the draft changing nothing, which deletes it. The draft's row is
// held before anything is read, so saves of one draft merge one after another,
// and a publish of it comes wholly before or after.
func SaveDraft(ctx context.Context, declared content.Type, locales content.Locales, save Save) (*SavedDraft, error) {
	return db.TransactionValueWithAttempts(ctx, writeAttempts, func(ctx context.Context) (*SavedDraft, error) {
		draft, err := holdDraft(ctx, declared, save)
		if err != nil {
			return nil, err
		}
		subject, err := SubjectOf(ctx, declared, draft)
		if err != nil {
			return nil, err
		}

		// A new entry has no locale it must be written in.
		fallback := locales[0]
		if _, adds := draft.Held.Locales[fallback]; !draft.IsNew() && !adds &&
			!slices.Contains(subject.WrittenIn, fallback) && !content.NamesLocale(save.Body) {
			if declared.IsGlobal() {
				return nil, GlobalNotWrittenIn(declared, fallback)
			}

			return nil, EntryNotWrittenIn(declared, *subject.ID, fallback)
		}

		given, err := declared.ParseDraft(save.Body, locales)
		if _, invalid := errors.AsType[content.FieldErrors](err); invalid {
			return nil, err
		}
		if err != nil {
			return nil, web.Errorf(http.StatusUnprocessableEntity, "%s", err)
		}

		shared, localized, err := liveOf(ctx, declared, subject, given.Locale)
		if err != nil {
			return nil, err
		}
		held := nothingHeld
		if shared != nil {
			held = storedValues(ctx, declared, shared.ID, given.Locale)
		}
		if err := checkTargets(ctx, declared, given.Values, held); err != nil {
			return nil, err
		}

		draft.Held = declared.Merge(draft.Held, given, subject.WrittenIn, shared, localized)
		draft.UpdatedAt = writeTime(ctx)
		if !draft.IsNew() && draft.Held.IsEmpty() {
			return nil, deleteDraft(ctx, draft.ID)
		}
		if err := storeDraft(ctx, draft); err != nil {
			return nil, fmt.Errorf("saving draft %d: %w", draft.ID, err)
		}

		return &SavedDraft{Draft: draft, Subject: subject, Locale: given.Locale}, nil
	})
}

// holdDraft takes the row of the draft a save names, starting it where it may.
func holdDraft(ctx context.Context, declared content.Type, save Save) (Draft, error) {
	if save.Draft != nil {
		draft, err := lockDraft(ctx, *save.Draft)
		if err == nil && draft.Type != declared.Handle {
			err = NoDraft()
		}

		return draft, err
	}

	row := db.Values{"type": declared.Handle, "changes": "{}", "updated_at": writeTime(ctx)}
	var subjectID int64
	switch {
	case save.Entry != nil:
		subjectID = *save.Entry
	case declared.IsGlobal():
		subjectID = globalSubject
	default:
		row["owner_id"] = save.Account
		id, err := db.Table(draftsTable).InsertGetID(ctx, row)
		if err != nil {
			return Draft{}, fmt.Errorf("starting a %s draft: %w", declared.Handle, err)
		}

		return lockDraft(ctx, id)
	}

	// Whoever saves first starts the draft, and whoever races it finds it there:
	// the write that changes nothing takes the row either way.
	row["entry_id"] = subjectID
	if _, err := db.Table(draftsTable).Upsert(ctx, []db.Values{row}, []string{"type", "entry_id"}, []string{"type"}); err != nil {
		return Draft{}, fmt.Errorf("starting a %s draft: %w", declared.Handle, err)
	}

	return requireDraft(ctx, subjectDraft(declared, subjectID).LockForUpdate())
}

func storeDraft(ctx context.Context, draft Draft) error {
	changes, err := json.Marshal(draft.Held, json.Deterministic(true))
	if err != nil {
		return err
	}
	_, err = db.Table(draftsTable).Where("id", "=", draft.ID).
		Update(ctx, db.Values{"changes": string(changes), "updated_at": draft.UpdatedAt})

	return err
}

func deleteDraft(ctx context.Context, id int64) error {
	_, err := db.Table(draftsTable).Where("id", "=", id).Delete(ctx)

	return err
}

// DiscardDraft deletes the draft, and answers 404 where it is gone or its entry
// is trashed.
func DiscardDraft(ctx context.Context, declared content.Type, id int64) error {
	return db.TransactionWithAttempts(ctx, writeAttempts, func(ctx context.Context) error {
		draft, err := lockDraft(ctx, id)
		if err != nil {
			return err
		}
		if _, err := SubjectOf(ctx, declared, draft); err != nil {
			return err
		}

		return deleteDraft(ctx, id)
	})
}
