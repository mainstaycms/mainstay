// Package access decides what a caller may read and which capabilities an
// account may put on a token. It is the only place that does, and it does no I/O.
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

// View is the type as the caller reads it, without the internal fields they may
// not see, and false where they may not read the type at all. Whatever answers a
// request works from this view, so what is not in it cannot be served or sorted by.
func (c Caller) View(declared content.Type) (content.Type, bool) {
	if !c.hasToken && !declared.Public {
		return content.Type{}, false
	}
	if !c.mayEdit(declared) {
		return declared.WithoutInternalFields(), true
	}

	return declared, true
}

func (c Caller) mayEdit(declared content.Type) bool {
	own, every := declared.Capability(content.Edit), content.EntriesCapability(content.Edit)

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

// Unauthenticated is the one 401, so its answer says nothing about why.
func Unauthenticated() error {
	return &web.Error{
		Status:  http.StatusUnauthorized,
		Message: "Unauthenticated.",
		Header:  http.Header{"Www-Authenticate": {"Bearer"}},
	}
}
