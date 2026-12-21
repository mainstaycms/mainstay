package actions

import (
	"context"
	"fmt"

	"go.laravel.com/date"
	"go.laravel.com/db"

	"mainstay/content"
	"mainstay/identity"
)

// LoadIdentity adds the roles and accounts of an identity file to what the seed
// stored, each account at its own id and each password hashed here with a salt
// of its own, in one transaction.
func LoadIdentity(ctx context.Context, hasher *identity.Hasher, file content.Identity) error {
	hashes := make([]*string, len(file.Users))
	for i, user := range file.Users {
		if user.Password == nil {
			continue
		}
		hashed, err := hasher.Make(ctx, *user.Password)
		if err != nil {
			return fmt.Errorf("hashing the password of %s: %w", user.Email, err)
		}
		hashes[i] = &hashed
	}

	return db.Transaction(ctx, func(ctx context.Context) error {
		roleIDs := map[string]int64{}
		for _, role := range file.Roles {
			id, err := db.Table(rolesTable).InsertGetID(ctx, db.Values{"name": role.Name, "capabilities": db.NewJSON(role.Capabilities)})
			if err != nil {
				return fmt.Errorf("role %s: %w", role.Name, err)
			}
			roleIDs[role.Name] = id
		}

		now := date.Now(ctx).UTC()
		for i, user := range file.Users {
			roleID, known := roleIDs[user.Role]
			if !known {
				var err error
				if roleID, err = roleIDByName(ctx, user.Role); err != nil {
					return fmt.Errorf("account %s: %w", user.Email, err)
				}
			}
			values := db.Values{
				"id": user.ID, "email": user.Email, "name": user.Name, "role_id": roleID,
				"grants": db.NewJSON(nonNil(user.Grants)), "denials": db.NewJSON(nonNil(user.Denials)),
				"created_at": now, "updated_at": now,
			}
			if hashes[i] != nil {
				values["password"] = *hashes[i]
			}
			if err := db.Table(usersTable).Insert(ctx, values); err != nil {
				return fmt.Errorf("account %s: %w", user.Email, err)
			}
		}

		for _, table := range []string{rolesTable, usersTable} {
			if err := advanceIDs(ctx, table); err != nil {
				return err
			}
		}

		return nil
	})
}

// nonNil is the list, or an empty one, so a column holds [] and never null.
func nonNil(names []string) []string {
	if names == nil {
		return []string{}
	}

	return names
}
