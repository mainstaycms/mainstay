package content

import (
	"bytes"
	"encoding/json"
	"fmt"
	"strings"
)

// Identity is the accounts that sign in, loaded after the seed (contract
// fixtures/identity.json): its roles, and its accounts at their ids.
type Identity struct {
	Roles []SeedRole        `json:"roles"`
	Users []IdentityAccount `json:"users"`
}

// IdentityAccount holds the plain password the seed command hashes, or none for
// an account invited and not signed up yet.
type IdentityAccount struct {
	ID       int64   `json:"id"`
	Email    string  `json:"email"`
	Name     string  `json:"name"`
	Role     string  `json:"role"`
	Password *string `json:"password"`
	// Grants and Denials are the capability names the account holds or is
	// refused beside its role's; none where absent.
	Grants  []string `json:"grants"`
	Denials []string `json:"denials"`
}

// ParseIdentity reads an identity file, and refuses an account that refers to
// no role of either file: knownRoles are the names the seed already holds.
func ParseIdentity(data []byte, knownRoles []string) (Identity, error) {
	var identity Identity
	decoder := json.NewDecoder(bytes.NewReader(data))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(&identity); err != nil {
		return Identity{}, fmt.Errorf("reading the identity file: %w", err)
	}

	roles := map[string]bool{}
	for _, name := range knownRoles {
		roles[name] = true
	}
	for _, role := range identity.Roles {
		roles[role.Name] = true
	}
	ids := map[int64]bool{}
	for _, user := range identity.Users {
		switch {
		case user.ID < 1 || ids[user.ID]:
			return Identity{}, fmt.Errorf("account %s: %d is not a unique positive id", user.Email, user.ID)
		case user.Email != strings.ToLower(user.Email):
			return Identity{}, fmt.Errorf("account %s: an email is stored in lower case", user.Email)
		case !roles[user.Role]:
			return Identity{}, fmt.Errorf("account %s: there is no role %q", user.Email, user.Role)
		}
		ids[user.ID] = true
	}

	return identity, nil
}
