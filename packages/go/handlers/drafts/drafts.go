// Package drafts saves, reads and discards drafts.
package drafts

import (
	"errors"
	"net/http"
	"regexp"
	"strconv"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

var wholeNumber = regexp.MustCompile(`^-?[0-9]+$`)

// Index is the draft of the entry or global the query names. The caller is
// judged before the draft is looked for, so a refusal says nothing about it.
func Index(r *web.Request) *web.Response {
	query, err := handlers.Query(r)
	if err != nil {
		return web.Fail(err)
	}
	declared, err := draftable(r, content.Trimmed(query.Get("type")))
	if err != nil {
		return web.Fail(err)
	}
	subject, err := querySubject(r, declared, content.Trimmed(query.Get("entry")))
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeDraft(declared, subject.IsLiveEntry(), subject.Owner); err != nil {
		return web.Fail(err)
	}
	locale, err := handlers.QueryLocale(r, query)
	if err != nil {
		return web.Fail(err)
	}
	draft, err := actions.FindSubjectDraft(r, declared, *subject.ID)
	if err != nil {
		return web.Fail(err)
	}

	return handlers.Draft(r, declared, draft, subject, locale)
}

func querySubject(r *web.Request, declared content.Type, entry string) (actions.Subject, error) {
	switch {
	case declared.IsGlobal() && entry != "":
		return actions.Subject{}, unprocessable("a global's draft is named without an entry")
	case declared.IsGlobal():
		return actions.GlobalSubject(r, declared)
	case !wholeNumber.MatchString(entry):
		return actions.Subject{}, unprocessable("entry must be the id of an entry")
	}
	if err := mayName(r, declared); err != nil {
		return actions.Subject{}, err
	}
	// Past 64 bits it is read as the largest or smallest, which no entry has.
	id, _ := strconv.ParseInt(entry, 10, 64)

	return actions.EntrySubject(r, declared, id)
}

// Show is a draft by its own id.
func Show(r *web.Request) *web.Response {
	declared, draft, subject, err := handlers.RouteDraft(r)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeDraft(declared, subject.IsLiveEntry(), subject.Owner); err != nil {
		return web.Fail(err)
	}
	query, err := handlers.Query(r)
	if err != nil {
		return web.Fail(err)
	}
	locale, err := handlers.QueryLocale(r, query)
	if err != nil {
		return web.Fail(err)
	}

	return handlers.Draft(r, declared, draft, subject, locale)
}

// Store saves into a draft. The body says which, so it is read first, and
// nothing but that is looked at before the caller is judged.
func Store(r *web.Request) *web.Response {
	body, err := handlers.ReadBody(r)
	if err != nil {
		return web.Fail(err)
	}
	var head content.DraftHead
	if handlers.RequireJSON(r) == nil {
		if head, err = content.ReadDraftHead(body); err != nil {
			return web.Fail(unprocessable(err.Error()))
		}
	}
	handle, err := head.Handle()
	if err != nil {
		return web.Fail(unprocessable(err.Error()))
	}
	declared, err := draftable(r, handle)
	if err != nil {
		return web.Fail(err)
	}
	entry, draft, err := namedDraft(declared, head)
	if err != nil {
		return web.Fail(err)
	}
	subject, err := savedSubject(r, declared, entry, draft)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeDraft(declared, subject.IsLiveEntry(), subject.Owner); err != nil {
		return web.Fail(err)
	}

	account, _ := access.CallerOf(r).AccountID()
	saved, err := actions.SaveDraft(r, declared, services.From(r).Locales, actions.Save{
		Draft: draft, Entry: entry, Body: body, Account: account,
	})
	if err != nil {
		return handlers.WriteRefusal(err)
	}
	if saved == nil {
		return web.NoContent()
	}

	return handlers.Draft(r, declared, saved.Draft, saved.Subject, saved.Locale)
}

func namedDraft(declared content.Type, head content.DraftHead) (entry, draft *int64, err error) {
	entry, draft, err = head.IDs()
	switch {
	case err != nil:
		err = unprocessable(err.Error())
	case entry != nil && draft != nil:
		err = unprocessable("a save names an entry or a draft, not both")
	case entry != nil && declared.IsGlobal():
		err = unprocessable("a global's draft is saved without an entry")
	}

	return entry, draft, err
}

// savedSubject is what the draft being saved is of. A new entry's first save is
// the caller's own.
func savedSubject(r *web.Request, declared content.Type, entry, draft *int64) (actions.Subject, error) {
	switch {
	case draft != nil:
		_, stored, err := handlers.FindDraft(r, *draft)
		if err == nil && stored.Type != declared.Handle {
			err = actions.NoDraft()
		}
		if err != nil {
			return actions.Subject{}, hidden(r, declared, err)
		}
		if err := mayName(r, declared); err != nil {
			return actions.Subject{}, err
		}

		return actions.SubjectOf(r, declared, stored)
	case entry != nil:
		if err := mayName(r, declared); err != nil {
			return actions.Subject{}, err
		}

		return actions.EntrySubject(r, declared, *entry)
	case declared.IsGlobal():
		return actions.GlobalSubject(r, declared)
	}

	subject := actions.Subject{}
	if account, authenticated := access.CallerOf(r).AccountID(); authenticated {
		subject.Owner = &account
	}

	return subject, nil
}

// draftable is the type of that handle, whole: a 404 for a handle no type has
// and a 422 for a taxonomy, whose terms are written live only.
func draftable(r *web.Request, handle string) (content.Type, error) {
	declared, found := services.From(r).Types.Find(handle)
	switch {
	case !found:
		return content.Type{}, web.Errorf(http.StatusNotFound, "There is no type %q.", handle)
	case declared.IsTaxonomy():
		return content.Type{}, unprocessable("a taxonomy has no drafts")
	}

	return declared, nil
}

// mayName is the 401 for nobody on a private type, so that what is there is not
// told apart from what is not.
func mayName(r *web.Request, declared content.Type) error {
	if _, mayRead := access.CallerOf(r).View(declared); !mayRead {
		return access.Unauthenticated()
	}

	return nil
}

// hidden answers a 404 as the 401 it is for nobody on a private type.
func hidden(r *web.Request, declared content.Type, err error) error {
	if refusal, ok := errors.AsType[*web.Error](err); ok && refusal.Status == http.StatusNotFound {
		if unauthenticated := mayName(r, declared); unauthenticated != nil {
			return unauthenticated
		}
	}

	return err
}

func unprocessable(message string) error {
	return web.Errorf(http.StatusUnprocessableEntity, "%s", message)
}

// Destroy discards a draft, changing nothing live. No body and no query is read.
func Destroy(r *web.Request) *web.Response {
	declared, draft, subject, err := handlers.RouteDraft(r)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeDraft(declared, subject.IsLiveEntry(), subject.Owner); err != nil {
		return web.Fail(err)
	}
	if err := actions.DiscardDraft(r, declared, draft.ID); err != nil {
		return web.Fail(err)
	}

	return web.NoContent()
}
