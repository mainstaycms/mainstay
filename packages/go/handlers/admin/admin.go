// Package admin holds what the admin's identity pages share: rendering a page
// with its form token, and answering a form with a redirect that carries a
// message. The admin's own screens are later slices.
package admin

import (
	"bytes"
	"html/template"
	"net/url"
	"strings"

	"go.laravel.com/auth"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/services"
)

// What a refused form leaves in the session for the page that follows.
const (
	noticeKey   = "notice"
	oldEmailKey = "old_email"
	// IntendedKey holds the admin address a guest asked for.
	IntendedKey = "intended"
)

// maxIntendedLength bounds what a guest's address may add to the session.
const maxIntendedLength = 2048

const (
	LoginPath          = services.AdminPrefix + "/login"
	ForgotPasswordPath = services.AdminPrefix + "/forgot-password"
	RootPath           = services.AdminPrefix
)

// ResetPath is the form that chooses a password with a link's token.
func ResetPath(token, email string) string {
	return services.AdminPrefix + "/reset-password/" + url.PathEscape(token) + "?email=" + url.QueryEscape(email)
}

// Page is what a template shows.
type Page struct {
	Title   string
	Prefix  string
	Token   string
	Notice  string
	Email   string
	Account *actions.Account
	// ResetToken is the token of the link that opened the page.
	ResetToken string
}

// Render answers with a page. A page holds a form token and, in its address, a
// link's token, so none is kept by a cache or sent on as a referrer.
func Render(r *web.Request, name, title string, change func(*Page)) *web.Response {
	data := Page{Title: title, Prefix: services.AdminPrefix, Token: r.Session().Token()}
	data.Notice, _ = r.Session().Value[string](noticeKey)
	data.Email, _ = r.Session().Value[string](oldEmailKey)
	if auth.Check(r) {
		data.Account = auth.User[actions.Account](r)
	}
	if change != nil {
		change(&data)
	}

	var body bytes.Buffer
	if err := pages.ExecuteTemplate(&body, name, data); err != nil {
		return web.Fail(err)
	}

	return web.HTML(body.String()).
		WithHeader("Cache-Control", "no-store").
		WithHeader("Referrer-Policy", "no-referrer")
}

// Show is the admin's root: the page of the account signed in.
func Show(r *web.Request) *web.Response {
	return Render(r, "dashboard", "Mainstay", nil)
}

// Redirect answers a form with a redirect to a page of the admin, which shows
// the notice once. The email is what the person typed, to fill the form again.
func Redirect(r *web.Request, to, notice, typedEmail string) *web.Response {
	r.Session().Flash(noticeKey, notice)
	if typedEmail != "" {
		r.Session().Flash(oldEmailKey, truncated(typedEmail))
	}

	return web.Redirect(to)
}

// RememberIntended keeps the address a guest asked for, to go back to once
// signed in.
func RememberIntended(r *web.Request) {
	if address := r.URL.RequestURI(); len(address) <= maxIntendedLength && IsAdminAddress(address) {
		r.Session().Put(IntendedKey, address)
	}
}

// IsAdminAddress says the address is a path of the admin, and so never another site's.
func IsAdminAddress(address string) bool {
	rest, found := strings.CutPrefix(address, services.AdminPrefix)

	return found && !strings.ContainsAny(address, "\\\r\n") &&
		(rest == "" || strings.HasPrefix(rest, "/") && !strings.HasPrefix(rest, "//") || strings.HasPrefix(rest, "?"))
}

// Form reads a form into a struct of strings. What cannot be read is as if it
// was left out, so no body is a fault.
func Form[T any](r *web.Request) T {
	form, err := r.Bind[T]()
	if err != nil {
		var empty T

		return empty
	}

	return form
}

func truncated(text string) string {
	const longest = 255
	if runes := []rune(text); len(runes) > longest {
		return string(runes[:longest])
	}

	return text
}

var pages = template.Must(template.New("pages").Parse(`
{{define "top"}}<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="csrf-token" content="{{.Token}}"><title>{{.Title}}</title></head><body>
<h1>{{.Title}}</h1>{{if .Notice}}<p role="status">{{.Notice}}</p>{{end}}{{end}}
{{define "bottom"}}</body></html>{{end}}

{{define "login"}}{{template "top" .}}
<form method="post" action="{{.Prefix}}/login">
<input type="hidden" name="_token" value="{{.Token}}">
<p><label>Email <input type="email" name="email" value="{{.Email}}" autocomplete="username"></label></p>
<p><label>Password <input type="password" name="password" autocomplete="current-password"></label></p>
<p><label><input type="checkbox" name="remember" value="1"> Keep me signed in</label></p>
<p><button type="submit">Sign in</button></p>
</form>
<p><a href="{{.Prefix}}/forgot-password">Forgot your password?</a></p>
{{template "bottom" .}}{{end}}

{{define "forgot-password"}}{{template "top" .}}
<form method="post" action="{{.Prefix}}/forgot-password">
<input type="hidden" name="_token" value="{{.Token}}">
<p><label>Email <input type="email" name="email" autocomplete="username"></label></p>
<p><button type="submit">Email me a link</button></p>
</form>
<p><a href="{{.Prefix}}/login">Back to sign in</a></p>
{{template "bottom" .}}{{end}}

{{define "reset-password"}}{{template "top" .}}
<form method="post" action="{{.Prefix}}/reset-password">
<input type="hidden" name="_token" value="{{.Token}}">
<input type="hidden" name="token" value="{{.ResetToken}}">
<p><label>Email <input type="email" name="email" value="{{.Email}}" autocomplete="username"></label></p>
<p><label>New password <input type="password" name="password" autocomplete="new-password"></label></p>
<p><label>Again <input type="password" name="password_confirmation" autocomplete="new-password"></label></p>
<p><button type="submit">Save password</button></p>
</form>
{{template "bottom" .}}{{end}}

{{define "dashboard"}}{{template "top" .}}
<p>Signed in as {{.Account.Name}}.</p>
<form method="post" action="{{.Prefix}}/logout">
<input type="hidden" name="_token" value="{{.Token}}">
<button type="submit">Sign out</button>
</form>
{{template "bottom" .}}{{end}}
`))
