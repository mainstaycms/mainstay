package admin

import (
	"bytes"
	_ "embed"
	"encoding/json"
	"html/template"
	"net/http"
	"strings"
	"unicode/utf8"

	"go.laravel.com/auth"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/navigation"
	"mainstay/services"
)

// What a form's answer leaves for the page that follows: a status, an error and
// what was typed in the form.
const (
	statusKey  = "status"
	alertKey   = "alert"
	oldNameKey = "old_name"
)

//go:embed frame.html
var frameTemplates string

// markup is for the navigation's icons, constants of the app's own that are
// no input.
var frames = template.Must(template.New("frames").Funcs(template.FuncMap{
	"markup": func(shapes string) template.HTML { return template.HTML(shapes) },
}).Parse(frameTemplates))

// Crumb is one step of the trail above a screen; the last has no address.
type Crumb struct {
	Label, Href string
}

// Body is what a screen's template is given: the page's own, and the messages
// the last request left. A screen embeds it for what else it shows.
type Body struct {
	Prefix, Token string
	Account       *actions.Account
	Status, Alert string
}

// Screen is what the frame draws a screen of: its title and trail, the
// template that fills it and what that template shows.
type Screen struct {
	Status int
	// Title is "" for the dashboard.
	Title  string
	Crumbs []Crumb
	// IsNotFound is a screen no item of the navigation stands for, whatever its path.
	IsNotFound bool
	// SaveForm is the id of the form the trail's Save button submits.
	SaveForm string
	// Template names the screen's template; Data builds what it is given from
	// the page's own Body.
	Template string
	Data     func(Body) any
}

// frameView is what the frame template shows.
type frameView struct {
	Body
	Title, StylesheetPath, ScriptPath, Website, Initials, SaveForm string
	Crumbs                                                         []Crumb
	Navigation                                                     navigation.Navigation
	CommandsJSON                                                   template.JS
	Screen                                                         template.HTML
}

// Frame draws a screen in the admin's frame for the account signed in, and
// answers with it. A page holds a form token, so no cache keeps it.
func Frame(r *web.Request, screen Screen) *web.Response {
	account := auth.User[actions.Account](r)
	app := services.From(r)
	holdings, _, err := actions.HoldingsOf(r, account.ID)
	if err != nil {
		return web.Fail(err)
	}

	body := Body{Prefix: services.AdminPrefix, Token: r.Session().Token(), Account: account}
	body.Status, _ = r.Session().Value[string](statusKey)
	body.Alert, _ = r.Session().Value[string](alertKey)

	var inner bytes.Buffer
	if err := frames.ExecuteTemplate(&inner, screen.Template, screen.Data(body)); err != nil {
		return web.Fail(err)
	}
	current := r.URL.Path
	if screen.IsNotFound {
		current = ""
	}
	menu := navigation.Of(app.Types, holdings, services.AdminPrefix, current)
	commands, err := json.Marshal(menu.Commands)
	if err != nil {
		return web.Fail(err)
	}

	view := frameView{
		Body: body, Title: screen.Title, Crumbs: screen.Crumbs, SaveForm: screen.SaveForm,
		StylesheetPath: services.AssetsPath + "/mainstay.css", ScriptPath: services.AssetsPath + "/mainstay.js",
		Website:      r.Root() + homePath(app),
		Initials:     initialsOf(account.Name),
		Navigation:   menu,
		CommandsJSON: template.JS(commands), // json.Marshal escapes <, > and &, so it closes no script
		Screen:       template.HTML(inner.String()),
	}
	var page bytes.Buffer
	if err := frames.ExecuteTemplate(&page, "frame", view); err != nil {
		return web.Fail(err)
	}

	return web.HTML(page.String()).
		WithStatus(cmpStatus(screen.Status)).
		WithHeader("Cache-Control", "no-store").
		WithHeader("Referrer-Policy", "no-referrer")
}

func cmpStatus(status int) int {
	if status == 0 {
		return http.StatusOK
	}

	return status
}

// homePath is the site's home in the default locale: the root of its prefix.
func homePath(app *services.Services) string {
	if prefix := app.Addresses.Prefixes[app.Locales[0]]; prefix != "" {
		return prefix
	}

	return "/"
}

// initialsOf is the first letter of up to two words of a name.
func initialsOf(name string) string {
	words := strings.Fields(name)
	var initials []rune
	for _, word := range words[:min(2, len(words))] {
		letter, _ := utf8.DecodeRuneInString(word)
		initials = append(initials, letter)
	}

	return strings.ToUpper(string(initials))
}

// NotFound is the answer to a path under the admin that no screen answers the
// account: the same page whatever the path, so that nothing on it tells a
// screen the account may not open from one that is not there.
func NotFound(r *web.Request) *web.Response {
	return Frame(r, Screen{
		Status: http.StatusNotFound, IsNotFound: true, Title: "Not found", Crumbs: []Crumb{{Label: "Not found"}},
		Template: "missing", Data: func(body Body) any { return body },
	})
}

// Show is the admin's root: the dashboard.
func Show(r *web.Request) *web.Response {
	return Frame(r, Screen{
		Crumbs: []Crumb{{Label: "Dashboard"}}, Template: "dashboard", Data: func(body Body) any { return body },
	})
}

// Answer is what a form leaves for the page that follows it, shown once. What
// was typed fills the form again, so a refusal loses none of it.
type Answer struct {
	Status, Alert         string
	TypedName, TypedEmail string
}

// Answered redirects to a page of the admin carrying the answer.
func Answered(r *web.Request, to string, answer Answer) *web.Response {
	for key, value := range map[string]string{
		statusKey: answer.Status, alertKey: answer.Alert,
		oldNameKey: truncated(answer.TypedName), oldEmailKey: truncated(answer.TypedEmail),
	} {
		if value != "" {
			r.Session().Flash(key, value)
		}
	}

	return web.Redirect(to)
}

// Typed is the name and email the last request typed in a form, where it left
// any: what the form shows instead of what is stored.
func Typed(r *web.Request) (name, email string, typed bool) {
	name, hadName := r.Session().Value[string](oldNameKey)
	email, hadEmail := r.Session().Value[string](oldEmailKey)

	return name, email, hadName || hadEmail
}
