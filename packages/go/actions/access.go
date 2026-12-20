package actions

import (
	"context"
	"fmt"
	"strings"

	"go.laravel.com/db"
	"go.laravel.com/schema"

	"mainstay/access"
	"mainstay/content"
)

// The access tables. Their prefix is one no content type may claim.
const (
	rolesTable  = "mainstay_roles"
	usersTable  = "mainstay_users"
	tokensTable = "mainstay_tokens"
	resetsTable = "mainstay_password_resets"
	// SessionsTable is where the framework keeps the admin's sessions.
	SessionsTable = "mainstay_sessions"
)

// createAccessTables creates those that are missing, each after the one it
// refers to.
func createAccessTables(ctx context.Context) ([]string, error) {
	tables := []struct {
		name   string
		define func(*schema.Blueprint)
	}{
		{rolesTable, func(table *schema.Blueprint) {
			table.ID()
			table.String("name").Unique()
			table.JSON("capabilities")
		}},
		{usersTable, func(table *schema.Blueprint) {
			table.ID()
			table.String("email").Unique()
			table.String("name")
			table.ForeignID("role_id")
			table.JSON("grants")
			table.JSON("denials")
			table.String("password").Nullable()
			table.RememberToken()
			table.Timestamps()
			table.Foreign("role_id").References(rolesTable, "id")
		}},
		{tokensTable, func(table *schema.Blueprint) {
			table.ID()
			table.ForeignID("user_id")
			table.String("name")
			table.String("token_hash").Unique()
			table.JSON("capabilities")
			table.Foreign("user_id").References(usersTable, "id").CascadeOnDelete()
		}},
		{resetsTable, func(table *schema.Blueprint) {
			table.ID()
			table.ForeignID("user_id").Unique()
			table.String("token_hash").Unique()
			table.Timestamp("created_at")
			table.Foreign("user_id").References(usersTable, "id").CascadeOnDelete()
		}},
		// The columns the framework's database session store reads and writes.
		{SessionsTable, func(table *schema.Blueprint) {
			table.String("id").Primary()
			table.BigInteger("user_id").Nullable().Index()
			table.String("ip_address").Length(45).Nullable()
			table.Text("user_agent").Nullable()
			table.LongText("payload")
			table.Timestamp("last_activity").Index()
		}},
	}

	done, err := addIdentityColumns(ctx)
	if err != nil {
		return nil, err
	}
	for _, wanted := range tables {
		exists, err := schema.HasTable(ctx, wanted.name)
		if err != nil {
			return nil, err
		}
		if exists {
			continue
		}
		if err := schema.Create(ctx, wanted.name, wanted.define); err != nil {
			return nil, fmt.Errorf("creating %s: %w", wanted.name, err)
		}
		done = append(done, "Created table "+wanted.name)
	}

	return done, nil
}

// addIdentityColumns gives accounts made before sign-in the columns it needs.
func addIdentityColumns(ctx context.Context) ([]string, error) {
	exists, err := schema.HasTable(ctx, usersTable)
	if err != nil || !exists {
		return nil, err
	}
	has, err := schema.HasColumn(ctx, usersTable, "password")
	if err != nil || has {
		return nil, err
	}
	err = schema.Alter(ctx, usersTable, func(table *schema.Blueprint) {
		table.String("password").Nullable()
		table.RememberToken()
		table.Timestamps()
	})
	if err != nil {
		return nil, fmt.Errorf("adding the sign-in columns to %s: %w", usersTable, err)
	}

	return []string{"Added the sign-in columns to table " + usersTable}, nil
}

// FindCaller is the caller a secret stands for, and false where no stored token
// has it. The role, grants and denials are read as they are now.
func FindCaller(ctx context.Context, secret string) (access.Caller, bool, error) {
	type row struct {
		AccountID int64             `db:"account_id"`
		Role      db.JSON[[]string] `db:"role_capabilities"`
		Grants    db.JSON[[]string] `db:"grants"`
		Denials   db.JSON[[]string] `db:"denials"`
		Token     db.JSON[[]string] `db:"token_capabilities"`
	}
	var rows []row
	err := db.Table(tokensTable).
		Join(usersTable, usersTable+".id", "=", tokensTable+".user_id").
		Join(rolesTable, rolesTable+".id", "=", usersTable+".role_id").
		Where(tokensTable+".token_hash", "=", access.HashSecret(secret)).
		Select(
			usersTable+".id as account_id",
			rolesTable+".capabilities as role_capabilities",
			usersTable+".grants",
			usersTable+".denials",
			tokensTable+".capabilities as token_capabilities",
		).
		GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return access.Caller{}, false, err
	}

	found := rows[0]
	account := access.Account{ID: found.AccountID, Role: found.Role.V, Grants: found.Grants.V, Denials: found.Denials.V}

	return access.TokenCaller(account, found.Token.V), true, nil
}

// MintToken stores a new token of the account with that email and returns its
// secret, which nothing can recover afterwards.
func MintToken(ctx context.Context, types content.Types, email, name string, capabilities []string) (string, error) {
	name, err := access.TokenName(name)
	if err != nil {
		return "", err
	}
	userID, account, err := findAccount(ctx, strings.ToLower(email))
	if err != nil {
		return "", err
	}
	capabilities, err = access.TokenCapabilities(types, account, capabilities)
	if err != nil {
		return "", err
	}

	secret := access.NewSecret()
	if err := insertToken(ctx, userID, name, secret, capabilities); err != nil {
		return "", fmt.Errorf("storing the token: %w", err)
	}

	return secret, nil
}

func findAccount(ctx context.Context, email string) (int64, access.Account, error) {
	type row struct {
		ID      int64             `db:"id"`
		Email   string            `db:"email"`
		Role    db.JSON[[]string] `db:"role_capabilities"`
		Grants  db.JSON[[]string] `db:"grants"`
		Denials db.JSON[[]string] `db:"denials"`
	}
	var rows []row
	err := db.Table(usersTable).
		Join(rolesTable, rolesTable+".id", "=", usersTable+".role_id").
		Where(usersTable+".email", "=", email).
		Select(
			usersTable+".id",
			usersTable+".email",
			rolesTable+".capabilities as role_capabilities",
			usersTable+".grants",
			usersTable+".denials",
		).
		GetInto(ctx, &rows)
	if err != nil {
		return 0, access.Account{}, err
	}
	// MySQL's collation also matches an address that differs in accents.
	if len(rows) == 0 || rows[0].Email != email {
		return 0, access.Account{}, fmt.Errorf("there is no account %q", email)
	}

	found := rows[0]

	return found.ID, access.Account{ID: found.ID, Role: found.Role.V, Grants: found.Grants.V, Denials: found.Denials.V}, nil
}

func insertToken(ctx context.Context, userID int64, name, secret string, capabilities []string) error {
	return db.Table(tokensTable).Insert(ctx, db.Values{
		"user_id":      userID,
		"name":         name,
		"token_hash":   access.HashSecret(secret),
		"capabilities": db.NewJSON(capabilities),
	})
}

// replaceAccess replaces every role, account and token with the seed's.
func replaceAccess(ctx context.Context, seed content.Seed) error {
	for _, table := range []string{tokensTable, usersTable, rolesTable} {
		if _, err := db.Table(table).Delete(ctx); err != nil {
			return err
		}
	}

	roleIDs := map[string]int64{}
	for _, role := range seed.Roles {
		id, err := db.Table(rolesTable).InsertGetID(ctx, db.Values{
			"name": role.Name, "capabilities": db.NewJSON(role.Capabilities),
		})
		if err != nil {
			return fmt.Errorf("role %s: %w", role.Name, err)
		}
		roleIDs[role.Name] = id
	}

	userIDs := map[string]int64{}
	for _, user := range seed.Users {
		id, err := db.Table(usersTable).InsertGetID(ctx, db.Values{
			"email": user.Email, "name": user.Name, "role_id": roleIDs[user.Role],
			"grants": db.NewJSON(user.Grants), "denials": db.NewJSON(user.Denials),
		})
		if err != nil {
			return fmt.Errorf("user %s: %w", user.Email, err)
		}
		userIDs[user.Email] = id
	}

	for _, token := range seed.Tokens {
		if err := insertToken(ctx, userIDs[token.User], token.Key, token.Secret, token.Capabilities); err != nil {
			return fmt.Errorf("token %s: %w", token.Key, err)
		}
	}

	return nil
}
