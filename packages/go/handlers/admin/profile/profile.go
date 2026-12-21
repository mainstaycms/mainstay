// Package profile is the account page: the account signed in changes its own
// name, email and password.
package profile

import (
	"errors"
	"strconv"
	"strings"
	"unicode/utf8"

	"go.laravel.com/auth"
	"go.laravel.com/date"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/handlers/admin"
	"mainstay/identity"
	"mainstay/services"
)

const (
	accountPath = services.AdminPrefix + "/account"
	// rememberCookie is the framework's, which a new password replaces.
	rememberCookie = "remember_web"

	maxFieldLength    = 255
	minPasswordLength = 8
)

// What a refusal says. A wrong current password and a locked check say the same.
const (
	saved             = "Saved."
	wrongCurrent      = "That is not your current password."
	notConfirmed      = "The new password and its confirmation are not the same."
	tooShort          = "A new password has at least 8 characters."
	nameRequired      = "Enter a name of at most 255 characters."
	emailInvalid      = "Enter an email address of at most 255 characters."
	emailTaken        = "Another account has that email."
	unreadableDetails = "The name or the email holds characters that cannot be kept."
)

type form struct {
	Name                 string `json:"name"`
	Email                string `json:"email"`
	Password             string `json:"password"`
	PasswordConfirmation string `json:"password_confirmation"`
	CurrentPassword      string `json:"current_password"`
}

// field is one labelled input of the form.
type field struct {
	ID, Name, Type, Label, Value, Hint, Autocomplete string
	Required                                         bool
	MaxLength                                        int
}

type screen struct {
	admin.Body
	Role                                            string
	Name, Email                                     field
	Password, PasswordConfirmation, CurrentPassword field
}

// Show is the page: the account's values, or what the last try typed, and
// password inputs that hold nothing.
func Show(r *web.Request) *web.Response {
	account := auth.User[actions.Account](r)
	role, err := actions.RoleNameOf(r, account.ID)
	if err != nil {
		return web.Fail(err)
	}
	name, email := account.Name, account.Email
	if typedName, typedEmail, typed := admin.Typed(r); typed {
		name, email = typedName, typedEmail
	}

	return admin.Frame(r, admin.Screen{
		Title: "Account settings", Crumbs: []admin.Crumb{{Label: "Account settings"}},
		SaveForm: "settings-form", Template: "account",
		Data: func(body admin.Body) any {
			return screen{
				Body: body, Role: capitalised(role),
				Name:  field{ID: "settings-name", Name: "name", Type: "text", Label: "Name", Value: name, Required: true, MaxLength: maxFieldLength, Autocomplete: "name"},
				Email: field{ID: "settings-email", Name: "email", Type: "email", Label: "Email", Value: email, Required: true, MaxLength: maxFieldLength, Autocomplete: "username"},
				Password: field{ID: "settings-password", Name: "password", Type: "password", Label: "New password", Autocomplete: "new-password",
					Hint: "Leave empty to keep the one you have. A new one signs you out everywhere else."},
				PasswordConfirmation: field{ID: "settings-password-confirmation", Name: "password_confirmation", Type: "password", Label: "New password again", Autocomplete: "new-password"},
				CurrentPassword: field{ID: "settings-current", Name: "current_password", Type: "password", Label: "Current password", Autocomplete: "current-password",
					Hint: "Needed to change your email or your password."},
			}
		},
	})
}

func capitalised(word string) string {
	if word == "" {
		return word
	}

	return strings.ToUpper(word[:1]) + word[1:]
}

// Update changes the account whole or not at all, and answers with a redirect
// to the page, which says what happened.
func Update(r *web.Request) *web.Response {
	account := auth.User[actions.Account](r)
	sent := admin.Form[form](r)
	name, email := identity.Trimmed(sent.Name), identity.NormalizedEmail(sent.Email)
	typed := admin.Answer{TypedName: name, TypedEmail: identity.TrimmedEmail(sent.Email)}
	refuse := func(alert string) *web.Response {
		typed.Alert = alert

		return admin.Answered(r, accountPath, typed)
	}

	newPassword, problem := chosenPassword(sent)
	if problem != "" {
		return refuse(problem)
	}

	asksCurrent := newPassword != nil || email != account.Email
	throttleKey := identity.AccountThrottleKey(account.ID, r.IP())
	if asksCurrent {
		right, err := currentPasswordIsRight(r, account, throttleKey, sent.CurrentPassword)
		if err != nil {
			return web.Fail(err)
		}
		if !right {
			return refuse(wrongCurrent)
		}
	}
	if problem := detailsProblem(name, email, newPassword); problem != "" {
		return refuse(problem)
	}

	change := actions.OwnChange{Name: name, Email: email}
	if newPassword != nil {
		hashed, err := services.From(r).Hasher.Make(r, *newPassword)
		if err != nil {
			return web.Fail(err)
		}
		change.NewHash = &hashed
	}
	if err := actions.ChangeOwn(r, account.ID, change); err != nil {
		if errors.Is(err, actions.ErrEmailTaken) {
			return refuse(emailTaken)
		}

		return web.Fail(err)
	}

	if asksCurrent {
		services.From(r).Throttle.Clear(throttleKey)
	}
	if newPassword != nil {
		if err := keepThisBrowserIn(r, account.ID); err != nil {
			return web.Fail(err)
		}
	}

	return admin.Answered(r, accountPath, admin.Answer{Status: saved})
}

// chosenPassword is the new password the form asks for, and what is wrong with
// how it was asked for. An empty or blank one, confirmed alike, leaves the
// password as it is.
func chosenPassword(sent form) (*string, string) {
	switch {
	case sent.Password == "":
		return nil, ""
	case sent.Password != sent.PasswordConfirmation:
		return nil, notConfirmed
	case identity.IsBlank(sent.Password):
		return nil, ""
	}

	return &sent.Password, ""
}

// currentPasswordIsRight counts the try, and says false without looking at the
// password once the account has had its five from this address in the minute,
// so a locked try is refused as a wrong one is.
func currentPasswordIsRight(r *web.Request, account *actions.Account, key, current string) (bool, error) {
	app := services.From(r)
	if !app.Throttle.Take(date.Now(r), key) || identity.IsBlank(current) || !account.HasPassword() {
		return false, nil
	}
	matches, _, err := app.Hasher.Check(r, current, *account.Password)

	return matches, err
}

func detailsProblem(name, email string, newPassword *string) string {
	switch {
	case !utf8.ValidString(name) || !utf8.ValidString(email) || strings.ContainsRune(name, 0):
		return unreadableDetails
	case name == "" || utf8.RuneCountInString(name) > maxFieldLength:
		return nameRequired
	case !identity.IsEmail(email):
		return emailInvalid
	case newPassword != nil && utf8.RuneCountInString(*newPassword) < minPasswordLength:
		return tooShort
	}

	return ""
}

// keepThisBrowserIn ends every other session of the account and signs this one
// in again under the new password, with its remember cookie if it held one.
func keepThisBrowserIn(r *web.Request, accountID int64) error {
	fresh, err := actions.FindAccount(r, accountID)
	if err != nil {
		return err
	}
	_, remembered := r.Cookie(rememberCookie)
	if err := auth.Login(r, fresh, remembered == nil); err != nil {
		return err
	}
	r.Session().DestroyOtherSessions(strconv.FormatInt(accountID, 10))

	return nil
}
