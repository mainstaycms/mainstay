// Package publications puts drafts live.
package publications

import (
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

// Store publishes the draft the path names. No body and no query is read.
func Store(r *web.Request) *web.Response {
	declared, draft, subject, err := handlers.RouteDraft(r)
	if err != nil {
		return web.Fail(err)
	}
	caller := access.CallerOf(r)
	if err := caller.AuthorizePublish(declared, subject.Owner); err != nil {
		return web.Fail(err)
	}
	seen, mayRead := caller.View(declared)
	if !mayRead {
		return web.Fail(access.Unauthenticated())
	}

	published, err := actions.PublishDraft(r, seen, declared, services.From(r).Locales, draft.ID)
	if err != nil {
		return handlers.WriteRefusal(err)
	}

	return handlers.Payload(r, seen, published.Locale, content.DefaultDepth, published.Entry)
}
