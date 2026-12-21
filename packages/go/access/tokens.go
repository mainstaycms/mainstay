package access

import (
	"crypto/sha512"
	"encoding/hex"
	"errors"
	"fmt"
	"slices"
	"strings"
	"unicode/utf8"

	"go.laravel.com/str"

	"mainstay/content"
)

const (
	secretPrefix = "mst_"
	secretLength = 48
)

// NewSecret is a token's secret, random from crypto/rand.
func NewSecret() string {
	return secretPrefix + str.Random(secretLength)
}

// HashSecret is the only form in which a secret is stored or looked up.
func HashSecret(secret string) string {
	sum := sha512.Sum384([]byte(secret))

	return hex.EncodeToString(sum[:])
}

// TokenName is the trimmed name a token is stored under.
func TokenName(raw string) (string, error) {
	name := strings.TrimSpace(raw)
	if name == "" || !utf8.ValidString(name) || utf8.RuneCountInString(raw) > content.MaxTextLength {
		return "", fmt.Errorf("a token's name is 1 to %d characters", content.MaxTextLength)
	}

	return name, nil
}

// TokenCapabilities is the list to store on a new token of the account, and an
// error where it asks for a name there is not or one the account cannot hand out.
func TokenCapabilities(types content.Types, account Account, requested []string) ([]string, error) {
	known := types.Capabilities()
	var refused []error
	for _, name := range requested {
		switch {
		case !slices.Contains(known, name):
			refused = append(refused, fmt.Errorf("there is no capability %q", name))
		case !account.canHandOut(types, name):
			refused = append(refused, fmt.Errorf("the account cannot hand out %q", name))
		}
	}
	if len(refused) > 0 {
		return nil, errors.Join(refused...)
	}

	if slices.Contains(requested, content.Every) {
		return []string{content.Every}, nil
	}
	capabilities := append([]string{}, requested...)
	slices.Sort(capabilities)

	return slices.Compact(capabilities), nil
}

// canHandOut is asked only about names that exist.
func (a Account) canHandOut(types content.Types, name string) bool {
	if name == content.Every {
		return slices.Contains(a.Role, content.Every) && len(a.Denials) == 0
	}

	for _, declared := range types {
		for _, verb := range declared.Verbs() {
			own, every := declared.Capability(verb), declared.AllCapability(verb)
			if name == own {
				return a.holds(own, every)
			}
			// The verb on every type of a shape is not to be had while one of
			// them is denied.
			if name == every && slices.Contains(a.Denials, own) {
				return false
			}
		}
	}

	return a.holds(name)
}

// ManageUsers is what an account holds to invite others.
const ManageUsers = "manage_users"

// MayManageUsers says the account holds manage_users, as its role or a grant
// and with no denial.
func (a Account) MayManageUsers() bool {
	return a.holds(ManageUsers)
}

// ManageSettings is the capability to change the site's settings.
const ManageSettings = "manage_settings"

// MayManageSettings says the account holds manage_settings, as its role or a
// grant and with no denial.
func (a Account) MayManageSettings() bool {
	return a.holds(ManageSettings)
}

// Covers says the account could hand out every name the other holds in its role
// and grants, so inviting it gives nobody more than the inviter has.
func (a Account) Covers(types content.Types, other Account) bool {
	return !slices.ContainsFunc(slices.Concat(other.Role, other.Grants), func(name string) bool {
		return !a.canHandOut(types, name)
	})
}
