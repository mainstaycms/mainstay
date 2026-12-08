package content

import (
	"fmt"
	"strings"
)

// SeedRole, SeedUser and SeedToken are the access part of a seed file.
type SeedRole struct {
	Name         string   `json:"name"`
	Capabilities []string `json:"capabilities"`
}

type SeedUser struct {
	Email   string   `json:"email"`
	Name    string   `json:"name"`
	Role    string   `json:"role"`
	Grants  []string `json:"grants"`
	Denials []string `json:"denials"`
}

type SeedToken struct {
	Key          string   `json:"key"`
	User         string   `json:"user"`
	Capabilities []string `json:"capabilities"`
	// Secret is stored only as its hash, and no error may repeat it.
	Secret string `json:"secret"`
}

// checkAccess refuses a user or token that refers to nothing in the file.
func checkAccess(roles []SeedRole, users []SeedUser, tokens []SeedToken) error {
	roleNames := map[string]bool{}
	for _, role := range roles {
		roleNames[role.Name] = true
	}

	emails := map[string]bool{}
	for _, user := range users {
		if user.Email != strings.ToLower(user.Email) {
			return fmt.Errorf("user %s: an email is stored in lower case", user.Email)
		}
		if !roleNames[user.Role] {
			return fmt.Errorf("user %s: there is no role %q", user.Email, user.Role)
		}
		emails[user.Email] = true
	}

	for _, token := range tokens {
		if !emails[token.User] {
			return fmt.Errorf("token %s: there is no user %q", token.Key, token.User)
		}
		if token.Secret == "" {
			return fmt.Errorf("token %s has no secret", token.Key)
		}
	}

	return nil
}
