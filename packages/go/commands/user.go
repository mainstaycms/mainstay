package commands

import (
	"context"
	"errors"
	"flag"
	"strings"
	"unicode/utf8"

	laravel "go.laravel.com"
	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/identity"
	"mainstay/services"
)

const (
	minPasswordLength = 8
	maxNameLength     = 255
)

// User makes an account that can sign in to the admin. It is how the first one
// is made: nothing on the web creates one, so a new server has no page that
// whoever reaches it first can claim.
type User struct {
	name, role string
}

func (*User) Name() string { return "mainstay:user" }
func (*User) Description() string {
	return "Make an account that can sign in to the admin, asking for its password"
}

func (*User) Arguments() []laravel.Argument {
	return []laravel.Argument{{Name: "email", Description: "The email the account signs in with", Required: true}}
}

func (u *User) Flags(flags *flag.FlagSet) {
	flags.StringVar(&u.name, "name", "", "The `name` the admin shows; asked for when left out")
	flags.StringVar(&u.role, "role", "", "The `role` the account holds, such as administrator or editor")
}

// Run asks for the password twice, and never takes it as an argument, which
// would leave it in the shell's history.
func (u *User) Run(ctx context.Context, c *console.Console) error {
	email := identity.NormalizedEmail(c.Args[0])
	if !identity.IsEmail(email) {
		return errors.New("that is not an email address")
	}
	if u.role == "" {
		return errors.New("name the role the account holds with --role, for the first one --role=administrator")
	}
	if err := actions.CheckRole(ctx, u.role); err != nil {
		return err
	}
	if existing, err := actions.FindAccountByEmail(ctx, email); err != nil || existing != nil {
		return errors.Join(err, errAlreadyHasAccount(existing != nil, email))
	}

	name := strings.TrimSpace(u.name)
	if name == "" {
		asked, err := c.Ask(ctx, "Name", console.Required())
		if err != nil {
			return err
		}
		name = strings.TrimSpace(asked)
	}
	if name == "" || utf8.RuneCountInString(name) > maxNameLength {
		return errors.New("a name is 1 to 255 characters")
	}

	password, err := c.Secret(ctx, "Password", console.Required())
	if err != nil {
		return err
	}
	again, err := c.Secret(ctx, "Password again", console.Required())
	if err != nil {
		return err
	}
	if password != again || utf8.RuneCountInString(password) < minPasswordLength {
		return errors.New("a password is at least 8 characters, typed twice the same")
	}

	hashed, err := services.From(ctx).Hasher.Make(ctx, password)
	if err != nil {
		return err
	}
	if _, err := actions.CreateAccount(ctx, email, name, u.role, hashed); err != nil {
		return err
	}
	c.Successf("%s can sign in as %s.", email, u.role)

	return nil
}

func errAlreadyHasAccount(exists bool, email string) error {
	if !exists {
		return nil
	}

	return errors.New(email + " already has an account")
}
