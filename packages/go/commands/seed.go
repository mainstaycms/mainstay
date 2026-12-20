package commands

import (
	"context"
	"os"
	"path/filepath"

	laravel "go.laravel.com"
	"go.laravel.com/console"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
)

// Seed loads the entries, accounts and tokens of a seed file in the contract's
// format.
type Seed struct{}

func (*Seed) Name() string { return "mainstay:seed" }
func (*Seed) Description() string {
	return "Replace every entry, media item, account and token with those of a seed file"
}

func (*Seed) Arguments() []laravel.Argument {
	return []laravel.Argument{
		{Name: "file", Description: "Path of the seed JSON file", Required: true},
		{Name: "identity", Description: "Path of a file of accounts that sign in, loaded after the seed"},
	}
}

func (*Seed) Run(ctx context.Context, c *console.Console) error {
	data, err := os.ReadFile(c.Args[0])
	if err != nil {
		return err
	}

	types := services.From(ctx).Types
	seed, err := content.ParseSeed(data, services.From(ctx).Locales, types)
	if err != nil {
		return err
	}
	// Media files are named beside the seed, and nothing outside its folder is
	// read for one.
	beside, err := os.OpenRoot(filepath.Dir(c.Args[0]))
	if err != nil {
		return err
	}
	defer beside.Close()
	if err := actions.LoadSeed(ctx, types, seed, beside.FS()); err != nil {
		return err
	}

	if len(c.Args) > 1 {
		if err := loadIdentity(ctx, c.Args[1], seed); err != nil {
			return err
		}
	}

	c.Successf("Seeded %d types.", len(types))

	return nil
}

// loadIdentity adds the accounts of an identity file to what the seed stored.
func loadIdentity(ctx context.Context, path string, seed content.Seed) error {
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	seeded := make([]string, len(seed.Roles))
	for i, role := range seed.Roles {
		seeded[i] = role.Name
	}
	identity, err := content.ParseIdentity(data, seeded)
	if err != nil {
		return err
	}

	return actions.LoadIdentity(ctx, services.From(ctx).Hasher, identity)
}
