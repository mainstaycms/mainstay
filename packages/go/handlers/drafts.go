package handlers

import (
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
)

// RouteDraft is the draft the path names, with its type and what it is of: a
// 404 for a draft that is not there or whose entry is trashed, and a 401 for
// nobody where the type is private. Who may reach it is for the route to say.
func RouteDraft(r *web.Request) (content.Type, actions.Draft, actions.Subject, error) {
	var none actions.Subject
	id, err := r.PathInt("id")
	if err != nil {
		return content.Type{}, actions.Draft{}, none, err
	}
	declared, draft, err := FindDraft(r, id)
	if err != nil {
		return content.Type{}, actions.Draft{}, none, err
	}
	if _, err := readable(r, declared); err != nil {
		return content.Type{}, actions.Draft{}, none, err
	}
	subject, err := actions.SubjectOf(r, declared, draft)

	return declared, draft, subject, err
}

// FindDraft is the draft with that id and its type, whole, and a 404 where there
// is none, or its type is no longer one that holds such a draft.
func FindDraft(r *web.Request, id int64) (content.Type, actions.Draft, error) {
	draft, err := actions.FindDraft(r, id)
	if err != nil {
		return content.Type{}, actions.Draft{}, err
	}
	declared, found := services.From(r).Types.Find(draft.Type)
	if !found || declared.IsTaxonomy() || declared.IsGlobal() != (!draft.IsNew() && *draft.EntryID == 0) {
		return content.Type{}, actions.Draft{}, actions.NoDraft()
	}

	return declared, draft, nil
}

// Draft serves a draft as it reads in a locale, for a caller who may save it,
// so who sees every field of its type.
func Draft(r *web.Request, declared content.Type, draft actions.Draft, subject actions.Subject, locale string) *web.Response {
	preview, err := actions.PreviewDraft(r, declared, draft, subject, locale)
	if err != nil {
		return web.Fail(err)
	}
	// Judged again here, so no path serves a field the caller does not see.
	seen, mayRead := access.CallerOf(r).View(declared)
	if !mayRead {
		return web.Fail(access.Unauthenticated())
	}
	payloads, err := Payloads(r, seen, locale, content.DefaultDepth, preview.Entry)
	if err != nil {
		return web.Fail(err)
	}

	answer := content.DraftAnswer{
		ID:        draft.ID,
		Entry:     preview.Trim(payloads[0]),
		UpdatedAt: content.Stamp(draft.UpdatedAt),
	}
	if subject.IsLiveEntry() {
		answer.EntryID = subject.ID
	}
	answer.Fields, answer.Locales = seen.HeldNames(draft.Held, subject.WrittenIn)

	return web.JSON(answer)
}
