package feature_test

import (
	"context"
	"errors"
	"fmt"
	"testing"

	"go.laravel.com/db"

	"mainstay/actions"
)

const accountsRacing = 12

// Accounts changing to one address at once: one is saved and every other is
// refused as the address being taken, none fails otherwise.
func TestAccountsChangingToOneAddressAtOnceSaveOneAndAreRefusedTheRest(t *testing.T) {
	ctx := committedTypes(t)
	roleID, err := db.Table("mainstay_roles").InsertGetID(ctx, db.Values{"name": "racer", "capabilities": db.NewJSON([]string{})})
	if err != nil {
		t.Fatal(err)
	}
	ids := make([]int64, accountsRacing)
	for i := range ids {
		id, err := actions.CreateAccount(ctx, fmt.Sprintf("racer%d@example.test", i), fmt.Sprintf("Racer %d", i), "racer", "")
		if err != nil {
			t.Fatal(err)
		}
		ids[i] = id
	}
	t.Cleanup(func() {
		for _, id := range ids {
			if _, err := db.Table("mainstay_users").Where("id", "=", id).Delete(context.WithoutCancel(ctx)); err != nil {
				t.Error(err)
			}
		}
		if _, err := db.Table("mainstay_roles").Where("id", "=", roleID).Delete(context.WithoutCancel(ctx)); err != nil {
			t.Error(err)
		}
	})

	var jobs []func() error
	for i, id := range ids {
		jobs = append(jobs, func() error {
			return actions.ChangeOwn(ctx, id, actions.OwnChange{Name: fmt.Sprintf("Racer %d", i), Email: "taken-at-once@example.test"})
		})
	}

	saved := 0
	for _, err := range inParallel(jobs) {
		switch {
		case err == nil:
			saved++
		case !errors.Is(err, actions.ErrEmailTaken):
			t.Fatalf("a change failed instead of being refused: %v", err)
		}
	}
	if saved != 1 {
		t.Fatalf("%d of %d accounts racing for one address were saved, want 1", saved, accountsRacing)
	}
}
