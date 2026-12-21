// Package access decides what a caller may read and create, and which
// capabilities an account may put on a token. It is the only place that does, and it does no I/O.
package access

import (
	"context"
	"net/http"
	"slices"

	"go.laravel.com/web"

	"mainstay/content"
)

// Account is what an account may do: its role's capabilities, and what it was
// granted and denied besides.
type Account struct {
	ID                    int64
	Role, Grants, Denials []string
}

// Caller is who a request is from. The zero value is nobody.
type Caller struct {
	hasToken bool
	account  Account
	// token limits the account to these capabilities.
	token []string
}

// TokenCaller is a caller who sent a stored token.
func TokenCaller(account Account, capabilities []string) Caller {
	return Caller{hasToken: true, account: account, token: capabilities}
}

// HasToken says the caller sent a stored token, and so is not nobody.
func (c Caller) HasToken() bool {
	return c.hasToken
}

// View is the type as the caller reads it, without the internal fields they may
// not see, and false where they may not read the type at all. Whatever answers a
// request works from this view, so what is not in it cannot be served or sorted by.
func (c Caller) View(declared content.Type) (content.Type, bool) {
	if !c.hasToken && !declared.Public {
		return content.Type{}, false
	}
	seesInternal := content.Edit
	if declared.IsTaxonomy() {
		seesInternal = content.Manage
	}
	if !c.may(seesInternal, declared) {
		return declared.WithoutInternalFields(), true
	}

	return declared, true
}

// Views is every type the caller may read, each as they read it, in
// declaration order.
func (c Caller) Views(declared content.Types) content.Types {
	views := content.Types{}
	for _, candidate := range declared {
		if view, mayRead := c.View(candidate); mayRead {
			views = append(views, view)
		}
	}

	return views
}

// How many levels of relations a read may follow.
const (
	nobodyDepth = 1
	tokenDepth  = 3
)

// MaxDepth is the deepest the caller may read, whatever their token holds.
func (c Caller) MaxDepth() int {
	if c.hasToken {
		return tokenDepth
	}

	return nobodyDepth
}

// AuthorizeCreate refuses nobody with a 401, and with a 403 a token that,
// through its account, may not both edit and publish the type. Who passes may
// edit it, so sees every field.
func (c Caller) AuthorizeCreate(declared content.Type) error {
	return c.require(declared, content.Edit, content.Publish)
}

// AuthorizeGlobalWrite is AuthorizeCreate's judgment of a global, which no
// account owns: whoever holds both verbs writes it.
func (c Caller) AuthorizeGlobalWrite(declared content.Type) error {
	return c.require(declared, content.Edit, content.Publish)
}

// AuthorizeUpdate is AuthorizeCreate's judgment of an entry that is there: each
// verb apart, and edit_others as well where the entry is not the caller's own.
func (c Caller) AuthorizeUpdate(declared content.Type, owner *int64) error {
	verbs := []string{content.Edit, content.EditPublished, content.Publish}
	if !c.owns(owner) {
		verbs = append(verbs, content.EditOthers)
	}

	return c.require(declared, verbs...)
}

// AuthorizeDelete asks for delete, and delete_others where the entry is not the
// caller's own. Neither edit nor publish matters to a delete.
func (c Caller) AuthorizeDelete(declared content.Type, owner *int64) error {
	verbs := []string{content.Delete}
	if !c.owns(owner) {
		verbs = append(verbs, content.DeleteOthers)
	}

	return c.require(declared, verbs...)
}

// AuthorizeDraft asks what saving, reading and discarding a draft need: edit,
// edit_published where the draft is of a live entry, and edit_others where the
// entry, or the draft of a new one, is another account's. A global's draft needs
// edit alone.
func (c Caller) AuthorizeDraft(declared content.Type, ofLiveEntry bool, owner *int64) error {
	verbs := []string{content.Edit}
	if ofLiveEntry {
		verbs = append(verbs, content.EditPublished)
	}
	if !declared.IsGlobal() && !c.owns(owner) {
		verbs = append(verbs, content.EditOthers)
	}

	return c.require(declared, verbs...)
}

// AuthorizePublish asks for publish, and edit_others where the draft's entry, or
// the draft of a new one, is another account's.
func (c Caller) AuthorizePublish(declared content.Type, owner *int64) error {
	verbs := []string{content.Publish}
	if !declared.IsGlobal() && !c.owns(owner) {
		verbs = append(verbs, content.EditOthers)
	}

	return c.require(declared, verbs...)
}

// AccountID is the account the caller's token belongs to, and false for nobody.
func (c Caller) AccountID() (int64, bool) {
	return c.account.ID, c.hasToken
}

// owns says the entry was created by the caller's account, whichever of its
// tokens did. An entry with no owner is nobody's.
func (c Caller) owns(owner *int64) bool {
	return c.hasToken && owner != nil && *owner == c.account.ID
}

// A term needs manage for every write, whoever created it.
func (c Caller) require(declared content.Type, verbs ...string) error {
	if declared.IsTaxonomy() {
		verbs = []string{content.Manage}
	}
	if !c.hasToken {
		return Unauthenticated()
	}
	for _, verb := range verbs {
		if !c.may(verb, declared) {
			return web.Errorf(http.StatusForbidden, "This needs %s.", declared.Capability(verb))
		}
	}

	return nil
}

func (c Caller) may(verb string, declared content.Type) bool {
	own, every := declared.Capability(verb), declared.AllCapability(verb)

	return c.hasToken &&
		containsAny(c.token, content.Every, own, every) &&
		c.account.holds(own, every)
}

// holds says whether the account has any of the names of one permission. A
// denial of any of them beats every grant. The names never include "*", which
// counts only in a role.
func (a Account) holds(names ...string) bool {
	if containsAny(a.Denials, names...) {
		return false
	}

	return slices.Contains(a.Role, content.Every) || containsAny(a.Role, names...) || containsAny(a.Grants, names...)
}

// Works says the account may work in the type: edit an entry type or a global,
// manage a taxonomy, by the type's own name or that of every type of its shape.
// It is what the admin offers the type for.
func (a Account) Works(declared content.Type) bool {
	verb := content.Edit
	if declared.IsTaxonomy() {
		verb = content.Manage
	}

	return a.holds(declared.Capability(verb), declared.AllCapability(verb))
}

func containsAny(held []string, names ...string) bool {
	return slices.ContainsFunc(names, func(name string) bool { return slices.Contains(held, name) })
}

type callerKey struct{}

func WithCaller(ctx context.Context, caller Caller) context.Context {
	return context.WithValue(ctx, callerKey{}, caller)
}

// CallerOf is nobody unless WithCaller said otherwise.
func CallerOf(ctx context.Context) Caller {
	caller, _ := ctx.Value(callerKey{}).(Caller)

	return caller
}

// UnlistedRequestID is the request id of an answer to a handle nobody may read.
// The framework gives every response an id of its own unless one is set, which
// would tell two such answers apart.
const UnlistedRequestID = "unlisted"

// Unlisted is the 401 nobody is answered for a handle it may not read, a
// private type's and one no type has alike, the same down to its headers.
func Unlisted() error {
	refusal := Unauthenticated().(*web.Error)
	refusal.Header.Set("X-Request-Id", UnlistedRequestID)

	return refusal
}

// Unauthenticated is the one 401, so its answer says nothing about why.
func Unauthenticated() error {
	return &web.Error{
		Status:  http.StatusUnauthorized,
		Message: "Unauthenticated.",
		Header:  http.Header{"Www-Authenticate": {"Bearer"}},
	}
}
