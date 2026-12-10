package feature_test

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/schema"

	"mainstay/actions"
	"mainstay/bootstrap"
	"mainstay/content"
	"mainstay/services"
)

// What a test transaction would hide: creates on connections of their own, and a
// write that has to be taken back. So these commit, in tables of a type nothing
// else declares, which they drop. On SQLite they take a file of their own.
type CommittedProbe struct {
	Count *int64 `json:"count"`
}

var committedProbe = content.MustDeclare[CommittedProbe](content.Options{Plural: "committed_probes"})

func committed(t *testing.T) context.Context {
	t.Helper()

	return committedTypes(t, committedProbe)
}

// committedTypes is committed with these types' tables, which it drops again.
func committedTypes(t *testing.T, probes ...content.Type) context.Context {
	t.Helper()

	return committedClient(t, probes...).Context()
}

// committedClient is committedTypes for requests: the app serves these types.
func committedClient(t *testing.T, probes ...content.Type) *laraveltest.Client {
	t.Helper()
	environment := map[string]string{"APP_ENV": "testing", "OTEL_SDK_DISABLED": "true"}
	if url := os.Getenv("DATABASE_URL"); strings.HasPrefix(url, "sqlite:") {
		environment["DATABASE_URL"] = "sqlite:" + filepath.Join(t.TempDir(), "committed.sqlite")
	}
	client := laraveltest.New(t, bootstrap.Options(), laraveltest.Env(environment))
	services.From(client.Context()).Types = content.Types(probes)
	ctx := client.Context()

	drop := func() {
		// A test's context is over by the time its cleanups run.
		ctx := context.WithoutCancel(ctx)
		for _, probe := range probes {
			for _, table := range []string{probe.LocalesTable(), probe.Table()} {
				if err := schema.DropIfExists(ctx, table); err != nil {
					t.Error(err)
				}
			}
		}
	}
	drop()
	t.Cleanup(drop)
	if _, err := actions.Sync(ctx, content.Types(probes)); err != nil {
		t.Fatal(err)
	}

	return client
}

func create(ctx context.Context) (int64, error) {
	entry, err := actions.CreateEntry(ctx, committedProbe, content.Create{Locale: "en", Values: map[string]any{"title": "t"}}, 1)

	return entry.ID, err
}

func TestConcurrentCreatesGetDistinctIDs(t *testing.T) {
	ctx := committed(t)

	const writers = 40
	ids := make([]int64, writers)
	var group sync.WaitGroup
	for index := range writers {
		group.Go(func() {
			var err error
			if ids[index], err = create(ctx); err != nil {
				t.Error(err)
			}
		})
	}
	group.Wait()

	distinct := map[int64]bool{}
	for _, id := range ids {
		distinct[id] = true
	}
	if len(distinct) != writers {
		t.Errorf("%d distinct ids of %d: %v", len(distinct), writers, ids)
	}
}

func TestAFailedCreateLeavesNoEntry(t *testing.T) {
	ctx := committed(t)
	if err := schema.DropIfExists(ctx, committedProbe.LocalesTable()); err != nil {
		t.Fatal(err)
	}

	if _, err := create(ctx); err == nil {
		t.Fatal("want an error without a locales table")
	}

	count, err := db.Table(committedProbe.Table()).Count(ctx)
	if err != nil || count != 0 {
		t.Errorf("%d entries left, %v", count, err)
	}
}

// Long lists written side by side keep SQLite's one writer busy past the five
// seconds a connection waits for its turn.
func TestACreateOutwaitsAWriterThatHoldsSQLiteLong(t *testing.T) {
	ctx := committed(t)
	if db.From(ctx).Dialect() != db.SQLite {
		t.Skip("only SQLite makes a writer of another row wait")
	}

	held := make(chan struct{})
	var group sync.WaitGroup
	group.Go(func() {
		if err := db.Transaction(ctx, func(context.Context) error {
			close(held)
			time.Sleep(6 * time.Second)

			return nil
		}); err != nil {
			t.Error(err)
		}
	})
	<-held
	if _, err := create(ctx); err != nil {
		t.Error(err)
	}
	group.Wait()
}
