package feature_test

import (
	"context"
	"errors"
	"net/http"
	"sync"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/schema"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/content"
)

// What the races of an update and a delete need: connections of their own, whose
// writes commit.
type RaceProbe struct {
	A    *int64  `json:"a"`
	B    *int64  `json:"b"`
	C    *int64  `json:"c"`
	D    *int64  `json:"d"`
	Note *string `json:"note" cms:"localized"`
}

var raceProbe = content.MustDeclare[RaceProbe](content.Options{Plural: "race_probes"})

var raceLocales = content.NewLocales("en", "nl")

const racers = 24

func newRaceEntry(t *testing.T, ctx context.Context) int64 {
	t.Helper()
	entry, err := actions.CreateEntry(ctx, raceProbe, content.Create{Locale: "en", Values: map[string]any{"title": "t"}}, 1)
	if err != nil {
		t.Fatal(err)
	}

	return entry.ID
}

func parsedUpdate(t *testing.T, body string, writtenIn ...string) content.Update {
	t.Helper()
	update, err := raceProbe.ParseUpdate([]byte(body), raceLocales, writtenIn)
	if err != nil {
		t.Fatal(err)
	}

	return update
}

// inParallel runs every job at once, from a gate that opens when all are ready,
// and returns what each answered.
func inParallel(jobs []func() error) []error {
	answers := make([]error, len(jobs))
	var ready, group sync.WaitGroup
	gate := make(chan struct{})
	ready.Add(len(jobs))
	for index, job := range jobs {
		group.Go(func() {
			ready.Done()
			<-gate
			answers[index] = job()
		})
	}
	ready.Wait()
	close(gate)
	group.Wait()

	return answers
}

func isNotFound(err error) bool {
	refusal, refused := errors.AsType[*web.Error](err)

	return refused && refusal.Status == http.StatusNotFound
}

func TestUpdatesOfDifferentFieldsRacingOnOneEntryAllSurvive(t *testing.T) {
	ctx := committedTypes(t, raceProbe)

	for range 6 {
		id := newRaceEntry(t, ctx)
		var jobs []func() error
		for range racers / 4 {
			for _, body := range []string{`{"data":{"a":1}}`, `{"data":{"b":2}}`, `{"data":{"c":3}}`, `{"data":{"note":"n"}}`} {
				update := parsedUpdate(t, body, "en")
				jobs = append(jobs, func() error {
					_, err := actions.UpdateEntry(ctx, raceProbe, id, update)

					return err
				})
			}
		}
		for _, err := range inParallel(jobs) {
			if err != nil {
				t.Fatal(err)
			}
		}

		entry, err := actions.FindEntry(ctx, raceProbe, "en", id)
		if err != nil {
			t.Fatal(err)
		}
		want := map[string]any{"a": int64(1), "b": int64(2), "c": int64(3), "note": "n"}
		for name, value := range want {
			if entry.Values[name] != value {
				t.Fatalf("%s is %v, want %v, in %v", name, entry.Values[name], value, entry.Values)
			}
		}
		if _, held := entry.Values["d"]; held {
			t.Fatalf("d is %v, which nothing wrote", entry.Values["d"])
		}
	}
}

func TestRequestsAddingOneTranslationAddItOnceAndAllSucceed(t *testing.T) {
	ctx := committedTypes(t, raceProbe)
	id := newRaceEntry(t, ctx)

	var jobs []func() error
	for range racers {
		update := parsedUpdate(t, `{"data":{"title":"Een","note":"n"},"locale":"nl"}`, "en")
		jobs = append(jobs, func() error {
			_, err := actions.UpdateEntry(ctx, raceProbe, id, update)

			return err
		})
	}
	for _, err := range inParallel(jobs) {
		if err != nil {
			t.Fatal(err)
		}
	}

	written, err := db.Table(raceProbe.LocalesTable()).Where("parent_id", "=", id).Where("locale", "=", "nl").Count(ctx)
	if err != nil || written != 1 {
		t.Fatalf("%d rows in nl, %v", written, err)
	}
}

func TestDeletesAndUpdatesRacingTrashOnceAndReviveNothing(t *testing.T) {
	ctx := committedTypes(t, raceProbe)

	for range 6 {
		id := newRaceEntry(t, ctx)
		var jobs []func() error
		for index := range racers {
			switch index % 3 {
			case 0:
				jobs = append(jobs, func() error { return actions.TrashEntry(ctx, raceProbe, id) })
			default:
				update := parsedUpdate(t, `{"data":{"a":1}}`, "en")
				jobs = append(jobs, func() error {
					_, err := actions.UpdateEntry(ctx, raceProbe, id, update)

					return err
				})
			}
		}

		answers := inParallel(jobs)
		trashed := 0
		for index, err := range answers {
			switch {
			case err == nil && index%3 == 0:
				trashed++
			case err == nil, isNotFound(err):
			default:
				t.Fatalf("job %d: %v", index, err)
			}
		}
		if trashed != 1 {
			t.Fatalf("%d deletes answered 204, want the one that trashed it", trashed)
		}
		if _, err := actions.FindEntryRecord(ctx, raceProbe, id); !isNotFound(err) {
			t.Fatalf("a trashed entry is there: %v", err)
		}
	}
}

func TestATrashedIDIsNeverGivenToAnotherEntry(t *testing.T) {
	ctx := committedTypes(t, raceProbe)
	first, highest := newRaceEntry(t, ctx), newRaceEntry(t, ctx)

	for _, id := range []int64{highest, first} {
		if err := actions.TrashEntry(ctx, raceProbe, id); err != nil {
			t.Fatal(err)
		}
	}

	next := newRaceEntry(t, ctx)
	if next <= highest {
		t.Fatalf("the entry after %d, the highest trashed, got %d", highest, next)
	}
}

func TestAnUpdateThatFailsLeavesNothingBehind(t *testing.T) {
	ctx := committedTypes(t, raceProbe)
	id := newRaceEntry(t, ctx)
	before, err := db.Table(raceProbe.Table()).Where("id", "=", id).Value[time.Time](ctx, "updated_at")
	if err != nil {
		t.Fatal(err)
	}
	if err := schema.DropIfExists(ctx, raceProbe.LocalesTable()); err != nil {
		t.Fatal(err)
	}

	update := parsedUpdate(t, `{"data":{"a":9,"title":"Een"},"locale":"nl"}`, "en")
	if _, err := actions.UpdateEntry(ctx, raceProbe, id, update); err == nil {
		t.Fatal("want an error without a locales table")
	}

	stored, err := db.Table(raceProbe.Table()).Where("id", "=", id).Select("a", "updated_at").First[struct {
		A         *int64    `db:"a"`
		UpdatedAt time.Time `db:"updated_at"`
	}](ctx)
	if err != nil || stored.A != nil || !stored.UpdatedAt.Equal(before) {
		t.Fatalf("%+v after a failed update, updated_at was %v, %v", stored, before, err)
	}
}

// A writer that waited for the row is stamped by the clock as it was after the
// wait, so it never carries a time before the one it waited for.
func TestAnUpdateThatWaitedForTheRowIsNotStampedBeforeTheWriterItWaitedFor(t *testing.T) {
	ctx := committedTypes(t, raceProbe)
	id := newRaceEntry(t, ctx)
	update := parsedUpdate(t, `{"data":{"a":1}}`, "en")

	holding, release := make(chan struct{}), make(chan struct{})
	var heldStamp time.Time
	held := make(chan error, 1)
	go func() {
		held <- db.Transaction(ctx, func(ctx context.Context) error {
			row := db.Table(raceProbe.Table()).Where("id", "=", id)
			if _, err := row.Update(ctx, db.Values{"updated_at": time.Now().UTC().Truncate(time.Second)}); err != nil {
				return err
			}
			close(holding)
			<-release
			heldStamp = time.Now().UTC().Truncate(time.Second)
			_, err := row.Update(ctx, db.Values{"updated_at": heldStamp})

			return err
		})
	}()
	<-holding

	waited := make(chan error, 1)
	go func() {
		_, err := actions.UpdateEntry(ctx, raceProbe, id, update)
		waited <- err
	}()
	time.Sleep(1100 * time.Millisecond)
	close(release)
	if err := <-held; err != nil {
		t.Fatal(err)
	}
	if err := <-waited; err != nil {
		t.Fatal(err)
	}

	entry, err := actions.FindEntry(ctx, raceProbe, "en", id)
	if err != nil {
		t.Fatal(err)
	}
	if entry.UpdatedAt.Before(heldStamp) {
		t.Fatalf("updatedAt went back from %s to %s", heldStamp, entry.UpdatedAt)
	}
}
