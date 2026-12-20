// Package invitations mails an account that has no password a link to choose
// its first.
package invitations

import (
	"net/http"
	"strconv"
	"strings"

	"go.laravel.com/auth"
	"go.laravel.com/config"
	"go.laravel.com/mail"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/handlers/admin"
	"mainstay/identity"
	"mainstay/services"
)

const (
	hasPassword = "This account has a password already. A forgotten one is reset from the sign-in page."
	notSent     = "The invitation could not be mailed. Try again."
)

// Store invites the account the path names. An account that may not manage
// accounts is answered a 404, as every screen of theirs is, before it learns
// whether the account exists.
func Store(r *web.Request) *web.Response {
	inviter := auth.User[actions.Account](r)
	holdings, found, err := actions.HoldingsOf(r, inviter.ID)
	if err != nil {
		return web.Fail(err)
	}
	if !found || !holdings.MayManageUsers() {
		return web.Abort(http.StatusNotFound)
	}

	id, found := accountID(r.PathValue("id"))
	if !found {
		return web.Abort(http.StatusNotFound)
	}
	invited, err := actions.FindAccount(r, id)
	if err != nil {
		return web.Fail(err)
	}
	if invited == nil {
		return web.Abort(http.StatusNotFound)
	}
	invitedHoldings, _, err := actions.HoldingsOf(r, invited.ID)
	if err != nil {
		return web.Fail(err)
	}
	if !holdings.Covers(services.From(r).Types, invitedHoldings) {
		return web.Abort(http.StatusForbidden)
	}
	if invited.HasPassword() {
		return admin.Redirect(r, admin.RootPath, hasPassword, "")
	}

	token, _, err := actions.IssueLink(r, invited.ID, 0)
	if err != nil {
		return web.Fail(err)
	}
	link := identity.Link(config.From(r).App.URL, services.AdminPrefix, token, invited.Email)
	if err := mail.To(mail.Addr(invited.Email, invited.Name)).Send(r, identity.InvitationMessage(link, inviter.Name)); err != nil {
		r.Report(err)

		return admin.Redirect(r, userPath(invited.ID), notSent, "")
	}

	return web.Redirect(userPath(invited.ID))
}

// accountID reads the digits of a path's id and nothing else: no sign, no
// space, and no number too large to be an account's.
func accountID(text string) (int64, bool) {
	if text == "" || strings.Trim(text, "0123456789") != "" {
		return 0, false
	}
	id, err := strconv.ParseInt(text, 10, 64)

	return id, err == nil
}

func userPath(id int64) string {
	return services.AdminPrefix + "/users/" + strconv.FormatInt(id, 10)
}
