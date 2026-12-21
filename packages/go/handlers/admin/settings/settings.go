// Package settings is the admin's settings screen. Every setting is a plugin's,
// and this app has no plugin with one, so the screen holds a form of no field.
package settings

import (
	"go.laravel.com/auth"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/handlers/admin"
	"mainstay/services"
)

const saved = "Saved."

// Show is the screen, and to an account that may not manage settings the
// admin's not-found, as a path no screen has is.
func Show(r *web.Request) *web.Response {
	if refused, err := refuses(r); refused || err != nil {
		return answerRefusal(r, err)
	}

	return admin.Frame(r, admin.Screen{
		Title:    "General",
		Crumbs:   []admin.Crumb{{Label: "Settings", Href: services.AdminPrefix + "/settings"}, {Label: "General"}},
		Template: "settings", Data: func(body admin.Body) any { return body },
	})
}

// Update writes nothing, there being no setting to write, and says it saved.
func Update(r *web.Request) *web.Response {
	if refused, err := refuses(r); refused || err != nil {
		return answerRefusal(r, err)
	}

	return admin.Answered(r, services.AdminPrefix+"/settings", admin.Answer{Status: saved})
}

func refuses(r *web.Request) (bool, error) {
	holdings, found, err := actions.HoldingsOf(r, auth.User[actions.Account](r).ID)

	return !found || !holdings.MayManageSettings(), err
}

func answerRefusal(r *web.Request, err error) *web.Response {
	if err != nil {
		return web.Fail(err)
	}

	return admin.NotFound(r)
}
