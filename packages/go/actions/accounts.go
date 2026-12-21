package actions

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/base64"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/date"
	"go.laravel.com/db"

	"mainstay/access"
	"mainstay/identity"
)

// Account is who signs in to the admin. The framework reads its ID, Password
// and RememberToken by name.
type Account struct {
	ID            int64   `db:"id" json:"id"`
	Name          string  `db:"name" json:"name"`
	Email         string  `db:"email" json:"email"`
	Password      *string `db:"password" json:"-"`
	RememberToken *string `db:"remember_token" json:"-"`
}

// Accounts finds the accounts the framework's sign-in works on. It is how the
// session loads an account on every request, so a deleted one is signed out.
type Accounts struct{}

var _ auth.Users[Account] = Accounts{}

func (Accounts) Find(ctx context.Context, id string) (*Account, error) {
	number, err := strconv.ParseInt(id, 10, 64)
	if err != nil {
		return nil, nil
	}

	return findSignInAccount(ctx, "id", number)
}

func (Accounts) FindForLogin(ctx context.Context, email string) (*Account, error) {
	return FindAccountByEmail(ctx, email)
}

func (Accounts) UpdatePassword(ctx context.Context, account *Account, hashed string) error {
	return storePassword(ctx, account.ID, hashed, false)
}

func (Accounts) UpdateRememberToken(ctx context.Context, account *Account, token string) error {
	if _, err := db.Table(usersTable).Where("id", "=", account.ID).Update(ctx, db.Values{"remember_token": token}); err != nil {
		return err
	}
	account.RememberToken = &token

	return nil
}

// FindAccountByEmail is the account with this email, which is already lower
// case. MySQL's collation also matches an email that differs in accents, which
// is another account's.
func FindAccountByEmail(ctx context.Context, email string) (*Account, error) {
	account, err := findSignInAccount(ctx, "email", email)
	if err != nil || account == nil || account.Email != email {
		return nil, err
	}

	return account, nil
}

func findSignInAccount(ctx context.Context, column string, value any) (*Account, error) {
	var rows []Account
	err := db.Table(usersTable).
		Select("id", "name", "email", "password", "remember_token").
		Where(column, "=", value).
		GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return nil, err
	}

	return &rows[0], nil
}

// FindAccount is the account with this id, or nil.
func FindAccount(ctx context.Context, id int64) (*Account, error) {
	return findSignInAccount(ctx, "id", id)
}

// HoldingsOf is what the account may do now: its role's capabilities, grants
// and denials.
func HoldingsOf(ctx context.Context, accountID int64) (access.Account, bool, error) {
	type row struct {
		Role    db.JSON[[]string] `db:"role_capabilities"`
		Grants  db.JSON[[]string] `db:"grants"`
		Denials db.JSON[[]string] `db:"denials"`
	}
	var rows []row
	err := db.Table(usersTable).
		Join(rolesTable, rolesTable+".id", "=", usersTable+".role_id").
		Where(usersTable+".id", "=", accountID).
		Select(rolesTable+".capabilities as role_capabilities", usersTable+".grants", usersTable+".denials").
		GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return access.Account{}, false, err
	}

	return access.Account{ID: accountID, Role: rows[0].Role.V, Grants: rows[0].Grants.V, Denials: rows[0].Denials.V}, true, nil
}

// storePassword writes a new hash and drops the account's sessions, which the
// hash's fingerprint ends anyway. A password chosen by a link also replaces the
// remember token, so no remember cookie signs in.
func storePassword(ctx context.Context, accountID int64, hashed string, endRemembered bool) error {
	now := date.Now(ctx).UTC()
	values := db.Values{"password": hashed, "updated_at": now}
	if endRemembered {
		values["remember_token"] = NewToken()
	}
	if _, err := db.Table(usersTable).Where("id", "=", accountID).Update(ctx, values); err != nil {
		return err
	}
	_, err := db.Table(SessionsTable).Where("user_id", "=", accountID).Delete(ctx)

	return err
}

// NewToken is a random URL-safe secret of 256 bits.
func NewToken() string {
	random := make([]byte, 32)
	if _, err := rand.Read(random); err != nil {
		panic(fmt.Errorf("no randomness: %w", err))
	}

	return base64.RawURLEncoding.EncodeToString(random)
}

// IssueLink stores a new link for the account, replacing its earlier one, and
// returns the token to mail. With a resendAfter it stores none, and says so,
// while the account's link is younger than that: the earlier one stays good.
func IssueLink(ctx context.Context, accountID int64, resendAfter time.Duration) (token string, issued bool, err error) {
	now := date.Now(ctx).UTC()
	links := db.Table(resetsTable).Where("user_id", "=", accountID)

	if resendAfter > 0 {
		fresh, err := db.Table(resetsTable).Where("user_id", "=", accountID).Where("created_at", ">", now.Add(-resendAfter)).Exists(ctx)
		if err != nil || fresh {
			return "", false, err
		}
	}
	if _, err := links.Delete(ctx); err != nil {
		return "", false, err
	}

	token = NewToken()
	err = db.Table(resetsTable).Insert(ctx, db.Values{
		"user_id": accountID, "token_hash": access.HashSecret(token), "created_at": now,
	})
	// Another request stored a link between the delete and the insert: the
	// unique key on the account leaves one good link, and this one is not it.
	if db.IsUniqueViolation(err) {
		return "", false, nil
	}

	return token, err == nil, err
}

// CheckLink says the token is the good link of the account behind the email.
// It is false for every other case, the same for an email no account has.
func CheckLink(ctx context.Context, email, token string) (bool, error) {
	account, err := FindAccountByEmail(ctx, email)
	if err != nil || account == nil {
		return false, err
	}

	return goodLink(ctx, account.ID, token)
}

func goodLink(ctx context.Context, accountID int64, token string) (bool, error) {
	var links []struct {
		TokenHash string `db:"token_hash"`
	}
	err := db.Table(resetsTable).
		Select("token_hash").
		Where("user_id", "=", accountID).
		Where("created_at", ">", date.Now(ctx).UTC().Add(-identity.LinkLifetime)).
		GetInto(ctx, &links)
	if err != nil || len(links) == 0 {
		return false, err
	}

	return subtle.ConstantTimeCompare([]byte(links[0].TokenHash), []byte(access.HashSecret(token))) == 1, nil
}

// ChoosePassword gives the account behind the email the new hashed password
// when the token is its good link, and uses the link up. It is false in every
// other case, and whoever of two requests with one link comes second.
func ChoosePassword(ctx context.Context, email, token, hashed string) (bool, error) {
	account, err := FindAccountByEmail(ctx, email)
	if err != nil || account == nil {
		return false, err
	}

	return db.TransactionValue(ctx, func(ctx context.Context) (bool, error) {
		good, err := goodLink(ctx, account.ID, token)
		if err != nil || !good {
			return false, err
		}
		used, err := db.Table(resetsTable).Where("user_id", "=", account.ID).Where("token_hash", "=", access.HashSecret(token)).Delete(ctx)
		if err != nil || used != 1 {
			return false, err
		}

		return true, storePassword(ctx, account.ID, hashed, true)
	})
}

// ErrNoSuchRole is a role name no role has.
var ErrNoSuchRole = errors.New("there is no such role")

// CreateAccount stores an account with a password already hashed, and returns its id.
func CreateAccount(ctx context.Context, email, name, roleName, hashed string) (int64, error) {
	roleID, err := roleIDByName(ctx, roleName)
	if err != nil {
		return 0, err
	}
	now := date.Now(ctx).UTC()

	return db.Table(usersTable).InsertGetID(ctx, db.Values{
		"email": email, "name": name, "role_id": roleID, "password": hashed,
		"grants": db.NewJSON([]string{}), "denials": db.NewJSON([]string{}),
		"created_at": now, "updated_at": now,
	})
}

// RoleNames lists the roles, for a message that names the ones there are.
func RoleNames(ctx context.Context) ([]string, error) {
	var rows []struct {
		Name string `db:"name"`
	}
	if err := db.Table(rolesTable).Select("name").OrderBy("name").GetInto(ctx, &rows); err != nil {
		return nil, err
	}
	names := make([]string, len(rows))
	for i, row := range rows {
		names[i] = row.Name
	}

	return names, nil
}

// CheckRole is an error naming the roles there are, when none has this name.
func CheckRole(ctx context.Context, name string) error {
	_, err := roleIDByName(ctx, name)

	return err
}

func roleIDByName(ctx context.Context, name string) (int64, error) {
	var rows []struct {
		ID   int64  `db:"id"`
		Name string `db:"name"`
	}
	if err := db.Table(rolesTable).Select("id", "name").Where("name", "=", name).GetInto(ctx, &rows); err != nil {
		return 0, err
	}
	if len(rows) == 0 || rows[0].Name != name {
		names, err := RoleNames(ctx)
		if err != nil {
			return 0, err
		}

		return 0, fmt.Errorf("%w: %q (there are %s)", ErrNoSuchRole, name, strings.Join(names, ", "))
	}

	return rows[0].ID, nil
}

// HasPassword says whether the account can sign in: an invited one has none.
func (a Account) HasPassword() bool {
	return a.Password != nil && *a.Password != ""
}

// ErrEmailTaken is an email another account holds.
var ErrEmailTaken = errors.New("another account has that email")

// OwnChange is what an account changes of itself. Email is as accounts store
// it, and NewHash, where there is one, a password already hashed.
type OwnChange struct {
	Name, Email string
	NewHash     *string
}

// ChangeOwn writes the change whole or not at all. A new password replaces the
// remember token, so no remember cookie of the account signs in but the one
// the caller then issues, and a new email ends the account's mailed link,
// which is kept for the account and would otherwise reset it under the new
// address. Sessions are the caller's to end.
func ChangeOwn(ctx context.Context, accountID int64, change OwnChange) error {
	return db.Transaction(ctx, func(ctx context.Context) error {
		current, err := FindAccount(ctx, accountID)
		if err != nil || current == nil {
			return err
		}
		other, err := FindAccountByEmail(ctx, change.Email)
		if err != nil {
			return err
		}
		if other != nil && other.ID != accountID {
			return ErrEmailTaken
		}

		values := db.Values{"name": change.Name, "email": change.Email, "updated_at": date.Now(ctx).UTC()}
		if change.NewHash != nil {
			values["password"] = *change.NewHash
			values["remember_token"] = NewToken()
		}
		if _, err := db.Table(usersTable).Where("id", "=", accountID).Update(ctx, values); err != nil {
			if db.IsUniqueViolation(err) {
				return ErrEmailTaken
			}

			return err
		}
		if current.Email != change.Email {
			_, err = db.Table(resetsTable).Where("user_id", "=", accountID).Delete(ctx)
		}

		return err
	})
}

// RoleNameOf is the name of the account's role.
func RoleNameOf(ctx context.Context, accountID int64) (string, error) {
	var rows []struct {
		Name string `db:"name"`
	}
	err := db.Table(usersTable).
		Join(rolesTable, rolesTable+".id", "=", usersTable+".role_id").
		Where(usersTable+".id", "=", accountID).
		Select(rolesTable+".name as name").
		GetInto(ctx, &rows)
	if err != nil || len(rows) == 0 {
		return "", err
	}

	return rows[0].Name, nil
}
