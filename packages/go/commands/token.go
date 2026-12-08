package commands

import (
	"context"
	"flag"

	laravel "go.laravel.com"
	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/services"
)

// Token mints an API token for an account.
type Token struct {
	capabilities []string
}

func (*Token) Name() string { return "mainstay:token" }
func (*Token) Description() string {
	return "Mint an API token for an account and show its secret once"
}

func (*Token) Arguments() []laravel.Argument {
	return []laravel.Argument{
		{Name: "email", Description: "Email of the account the token is for", Required: true},
		{Name: "name", Description: "What the token is for", Required: true},
	}
}

func (t *Token) Flags(flags *flag.FlagSet) {
	flags.Func("capability", "A `name` the token is limited to; repeat it for more", func(name string) error {
		t.capabilities = append(t.capabilities, name)

		return nil
	})
}

func (t *Token) Run(ctx context.Context, c *console.Console) error {
	secret, err := actions.MintToken(ctx, services.From(ctx).Types, c.Args[0], c.Args[1], t.capabilities)
	if err != nil {
		return err
	}

	c.Successf("Token created. Its secret is shown only now.")
	// --quiet must not leave a stored token whose secret was never shown.
	c.Verbosity = max(c.Verbosity, console.Normal)
	c.Line(secret)

	return nil
}
