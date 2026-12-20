// Package sessions signs accounts in and out of the admin.
package sessions

import (
	"strings"

	"go.laravel.com/auth"
	"go.laravel.com/date"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/handlers/admin"
	"mainstay/identity"
	"mainstay/services"
)

// The one answer to a sign-in that fails, whichever way it did.
const (
	credentialsRefused = "These credentials do not match our records."
	incomplete         = "Enter your email and password."
	throttled          = "Too many sign-in attempts. Try again in a minute."
)

type signInForm struct {
	Email    string `json:"email"`
	Password string `json:"password"`
	Remember string `json:"remember"`
}

func Create(r *web.Request) *web.Response {
	if auth.Check(r) {
		return web.Redirect(admin.RootPath)
	}

	return admin.Render(r, "login", "Sign in", nil)
}

func Store(r *web.Request) *web.Response {
	form := admin.Form[signInForm](r)
	email := identity.NormalizedEmail(form.Email)
	if !identity.IsEmail(email) || identity.IsBlank(form.Password) {
		return admin.Redirect(r, admin.LoginPath, incomplete, form.Email)
	}

	app := services.From(r)
	key := identity.ThrottleKey(email, r.IP())
	if !app.Throttle.Take(date.Now(r), key) {
		return admin.Redirect(r, admin.LoginPath, throttled, form.Email)
	}

	account, err := actions.FindAccountByEmail(r, email)
	if err != nil {
		return web.Fail(err)
	}
	signedIn, err := verified(r, account, form.Password)
	if err != nil {
		return web.Fail(err)
	}
	if signedIn == nil {
		return admin.Redirect(r, admin.LoginPath, credentialsRefused, form.Email)
	}

	app.Throttle.Clear(key)
	if err := auth.Login(r, signedIn, wantsRemembering(form.Remember)); err != nil {
		return web.Fail(err)
	}

	return web.Redirect(whereNext(r))
}

func Destroy(r *web.Request) *web.Response {
	if err := auth.Logout(r); err != nil {
		return web.Fail(err)
	}

	return web.Redirect(admin.LoginPath)
}

// verified is the account when the password is its own, with its hash made
// again if it was made with other parameters, and nil in every other case. An
// email no account has costs the work of a check all the same.
func verified(r *web.Request, account *actions.Account, password string) (*actions.Account, error) {
	hasher := services.From(r).Hasher
	if account == nil || !account.HasPassword() {
		return nil, hasher.Spend(r, password)
	}

	matches, current, err := hasher.Check(r, password, *account.Password)
	if err != nil || !matches {
		return nil, err
	}
	if current {
		return account, nil
	}

	rehashed, err := hasher.Make(r, password)
	if err != nil {
		return nil, err
	}
	if err := (actions.Accounts{}).UpdatePassword(r, account, rehashed); err != nil {
		return nil, err
	}

	return actions.FindAccount(r, account.ID)
}

// whereNext is the admin address the guest asked for, and the root where there
// was none.
func whereNext(r *web.Request) string {
	if intended, found := r.Session().Pull[string](admin.IntendedKey); found && admin.IsAdminAddress(intended) {
		return intended
	}

	return admin.RootPath
}

func wantsRemembering(value string) bool {
	switch strings.ToLower(value) {
	case "1", "true", "on", "yes":
		return true
	}

	return false
}
