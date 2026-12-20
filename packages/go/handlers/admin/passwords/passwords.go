// Package passwords is how an account that forgot its password, or was invited
// and has none, is mailed a link and chooses one.
package passwords

import (
	"unicode/utf8"

	"go.laravel.com/config"
	"go.laravel.com/mail"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/handlers/admin"
	"mainstay/identity"
	"mainstay/services"
)

const (
	askedFor          = "If that email has an account, a link to choose a new password is on its way."
	askedForNoEmail   = "Enter the email of your account."
	linkRefused       = "This link has expired or been used. Ask for another."
	choosePasswordFor = "Choose a password of at least 8 characters, and type it twice."
	passwordSaved     = "Your password is saved. Sign in with it."
	minPasswordLength = 8
)

type askForm struct {
	Email string `json:"email"`
}

type chooseForm struct {
	Token                string `json:"token"`
	Email                string `json:"email"`
	Password             string `json:"password"`
	PasswordConfirmation string `json:"password_confirmation"`
}

func Create(r *web.Request) *web.Response {
	return admin.Render(r, "forgot-password", "Forgot your password", nil)
}

// Store mails a link to the account the email names, and answers the same
// whether there is one, whether it has a password and whether a link went to it
// a moment ago.
func Store(r *web.Request) *web.Response {
	email := identity.NormalizedEmail(admin.Form[askForm](r).Email)
	if !identity.IsEmail(email) {
		return admin.Redirect(r, admin.ForgotPasswordPath, askedForNoEmail, "")
	}

	account, err := actions.FindAccountByEmail(r, email)
	if err != nil {
		return web.Fail(err)
	}
	if account != nil {
		if err := mailLink(r, account); err != nil {
			return web.Fail(err)
		}
	}

	return admin.Redirect(r, admin.ForgotPasswordPath, askedFor, "")
}

func mailLink(r *web.Request, account *actions.Account) error {
	token, issued, err := actions.IssueLink(r, account.ID, identity.LinkResendInterval)
	if err != nil || !issued {
		return err
	}

	link := identity.Link(config.From(r).App.URL, services.AdminPrefix, token, account.Email)
	if err := mail.To(mail.Addr(account.Email, account.Name)).Send(r, identity.ResetMessage(link)); err != nil {
		// The answer must not tell this account from one that has none.
		r.Report(err)
	}

	return nil
}

// Edit is the form that chooses a password, whatever the link's token: Update decides.
func Edit(r *web.Request) *web.Response {
	return admin.Render(r, "reset-password", "Choose a password", func(page *admin.Page) {
		page.ResetToken = r.PathValue("token")
		page.Email = r.URL.Query().Get("email")
	})
}

func Update(r *web.Request) *web.Response {
	form := admin.Form[chooseForm](r)
	email := identity.NormalizedEmail(form.Email)
	if form.Token == "" {
		return admin.Redirect(r, admin.ForgotPasswordPath, linkRefused, "")
	}
	back := admin.ResetPath(form.Token, identity.TrimmedEmail(form.Email))

	if email == "" || identity.IsBlank(form.Password) || utf8.RuneCountInString(form.Password) < minPasswordLength || form.Password != form.PasswordConfirmation {
		return admin.Redirect(r, back, choosePasswordFor, "")
	}

	good, err := actions.CheckLink(r, email, form.Token)
	if err != nil {
		return web.Fail(err)
	}
	if !good {
		return admin.Redirect(r, back, linkRefused, "")
	}

	hashed, err := services.From(r).Hasher.Make(r, form.Password)
	if err != nil {
		return web.Fail(err)
	}
	chosen, err := actions.ChoosePassword(r, email, form.Token, hashed)
	if err != nil {
		return web.Fail(err)
	}
	if !chosen {
		return admin.Redirect(r, back, linkRefused, "")
	}

	return admin.Redirect(r, admin.LoginPath, passwordSaved, "")
}
