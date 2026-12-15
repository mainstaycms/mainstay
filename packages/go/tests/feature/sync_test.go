package feature_test

import (
	"context"
	"os"
	"strings"
	"testing"

	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/schema"

	"mainstay/actions"
	"mainstay/bootstrap"
	"mainstay/content"
	"mainstay/site"
	"mainstay/tests"
)

// The type check reads each database's own names for the column types, so this
// is what catches one that is wrong.
func TestSyncHasNothingToDoOnASyncedDatabase(t *testing.T) {
	client := tests.New(t)

	done, err := actions.Sync(client.Context(), tests.Types)
	if err != nil || len(done) != 0 {
		t.Fatalf("got %v, %v, want nothing to do", done, err)
	}
	client.Command("mainstay:sync").AssertSuccessful()
}

// ownConnection is outside the test's transaction, which MySQL would commit at
// the first statement that changes a table.
func ownConnection(t *testing.T) context.Context {
	t.Helper()
	client := tests.New(t)

	conn, err := db.Open(db.Config{URL: config.From(client.Context()).Database.URL}, bootstrap.Options().Drivers...)
	if err != nil {
		t.Fatal(err)
	}
	ctx := conn.Context(client.Context())
	dropProbe := func() {
		// The client's context has ended by the time cleanup runs.
		ctx := context.WithoutCancel(ctx)
		for _, table := range []string{"probe_locales", "probe"} {
			if err := schema.DropIfExists(ctx, table); err != nil {
				t.Error(err)
			}
		}
	}
	dropProbe()
	t.Cleanup(func() {
		dropProbe()
		_ = conn.Close()
	})
	// On SQLite this is a database of its own, which lacks the access tables;
	// the tests count only the changes of their types.
	if _, err := actions.Sync(ctx, nil); err != nil {
		t.Fatal(err)
	}

	return ctx
}

func probe(fields ...content.Field) content.Types {
	return content.NewTypes(content.Type{Handle: "probe", Label: "Probe", Fields: fields})
}

func TestSyncAddsWhatIsMissingAndRefusesWhatDiffers(t *testing.T) {
	ctx := ownConnection(t)
	count := content.Field{Name: "count", Type: content.Integer}
	flag := content.Field{Name: "flag", Type: content.Boolean, Required: true}
	note := content.Field{Name: "note", Type: content.Textarea, Localized: true}

	synced := func(types content.Types, changes int) {
		t.Helper()
		done, err := actions.Sync(ctx, types)
		if err != nil || len(done) != changes {
			t.Fatalf("got %q, %v, want %d changes", done, err, changes)
		}
	}
	refused := func(types content.Types, reason string) {
		t.Helper()
		done, err := actions.Sync(ctx, types)
		if err == nil || !strings.Contains(err.Error(), reason) {
			t.Fatalf("got %q, %v, want an error about %q", done, err, reason)
		}
	}

	synced(probe(count), 2)
	// A required column fits a table without rows, even one another refers to.
	synced(probe(count, flag, note), 2)
	synced(probe(count, flag, note), 0)
	// What is no longer declared stays.
	synced(probe(count, flag), 0)

	if err := db.Table("probe").Insert(ctx, db.Values{"id": 1, "count": 1, "flag": true, "created_at": "2026-01-01 00:00:00", "updated_at": "2026-01-01 00:00:00"}); err != nil {
		t.Fatal(err)
	}

	extra := content.Field{Name: "extra", Type: content.Text}
	refused(probe(content.Field{Name: "count", Type: content.Text}, flag, extra), "probe.count")
	refused(probe(content.Field{Name: "count", Type: content.Integer, Required: true}, flag, extra), "probe.count")
	refused(probe(count, flag, content.Field{Name: "must", Type: content.Text, Required: true}, extra), "probe.must")
	refused(probe(content.Field{Name: "count", Type: content.Integer, Localized: true}, flag, extra), "localized")

	if added, err := schema.HasColumn(ctx, "probe", "extra"); err != nil || added {
		t.Errorf("a refused sync added a column (%v, %v)", added, err)
	}
	synced(probe(count, flag, note, extra), 1)
}

func TestSyncRefusesALocalesTableWithoutItsKeys(t *testing.T) {
	for reason, remove := range map[string]func(context.Context) error{
		"no foreign key": func(ctx context.Context) error {
			return schema.Alter(ctx, "probe_locales", func(table *schema.Blueprint) { table.DropForeign("probe_locales_parent") })
		},
		"no unique index": func(ctx context.Context) error {
			// MySQL keeps an index the foreign key can use.
			if err := schema.Alter(ctx, "probe_locales", func(table *schema.Blueprint) { table.Index("parent_id") }); err != nil {
				return err
			}

			return schema.Alter(ctx, "probe_locales", func(table *schema.Blueprint) { table.DropUnique("probe_locales_unique") })
		},
	} {
		t.Run(reason, func(t *testing.T) {
			ctx := ownConnection(t)
			if _, err := actions.Sync(ctx, probe()); err != nil {
				t.Fatal(err)
			}
			if err := remove(ctx); err != nil {
				t.Fatal(err)
			}

			done, err := actions.Sync(ctx, probe())
			if err == nil || !strings.Contains(err.Error(), reason) {
				t.Errorf("got %q, %v, want an error about %q", done, err, reason)
			}
		})
	}
}

func TestAFailedSyncLeavesNothingBehind(t *testing.T) {
	ctx := ownConnection(t)
	if db.From(ctx).Dialect() == db.MySQL {
		t.Skip("MySQL commits each statement that changes a table")
	}

	// A table with the locales index's name fails the sync after it has
	// created tables.
	if err := schema.Create(ctx, "probe_locales_unique", func(table *schema.Blueprint) { table.ID() }); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		// Only while it is a table: a sync that succeeds makes the name an index.
		ctx := context.WithoutCancel(ctx)
		if exists, err := schema.HasTable(ctx, "probe_locales_unique"); err == nil && exists {
			if err := schema.Drop(ctx, "probe_locales_unique"); err != nil {
				t.Error(err)
			}
		}
	})
	if done, err := actions.Sync(ctx, probe()); err == nil {
		t.Fatalf("got %q, want the sync to fail", done)
	}
	for _, table := range []string{"probe", "probe_locales"} {
		if exists, err := schema.HasTable(ctx, table); err != nil || exists {
			t.Errorf("a failed sync left %s (%v, %v)", table, exists, err)
		}
	}

	if err := schema.Drop(ctx, "probe_locales_unique"); err != nil {
		t.Fatal(err)
	}
	if done, err := actions.Sync(ctx, probe()); err != nil || len(done) != 2 {
		t.Errorf("got %q, %v, want both tables created", done, err)
	}
}

func TestTheSiteDeclaresTheContractTypes(t *testing.T) {
	data, err := os.ReadFile("../../../../contract/fixtures/seed.json")
	if err != nil {
		t.Fatal(err)
	}

	if _, err := content.ParseSeed(data, site.Locales, site.Types); err != nil {
		t.Error(err)
	}
	if _, err := content.ParseSeed(data, site.Locales, tests.Types); err == nil {
		t.Error("want a seed of other types refused")
	}
}

func TestASeededRichTextValueThatIsNoDocumentIsTakenAndADocumentIsHeldToTheSchema(t *testing.T) {
	data, err := os.ReadFile("../../../../contract/fixtures/seed.json")
	if err != nil {
		t.Fatal(err)
	}

	for lede, isRefused := range map[string]bool{
		`42`:             false,
		`"x"`:            false,
		`{}`:             false,
		`{"type":"doc"}`: false,
		`null`:           true,
		`{"type":"doc","content":[{"type":"image"}]}`: true,
	} {
		seed := strings.Replace(string(data), `"lede": 42`, `"lede": `+lede, 1)
		if _, err := content.ParseSeed([]byte(seed), site.Locales, site.Types); (err != nil) != isRefused {
			t.Errorf("lede %s: got %v, want refused %t", lede, err, isRefused)
		}
	}
}
