package feature_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/paths"
)

// Paths are decided by the database between writes that commit.
type RoutedProbe struct {
	Section string `json:"section"`
	Slug    string `json:"slug" cms:"localized"`
}

var (
	routedProbe = content.MustDeclare[RoutedProbe](content.Options{Plural: "routed_probes", Route: content.Route{Every: "/{section}/{slug}"}})
	// The same table before its type had a route.
	unroutedProbe = func() content.Type {
		declared := routedProbe
		declared.Route = content.Route{}

		return declared
	}()
)

func routedContext(t *testing.T, declared content.Type) context.Context {
	t.Helper()

	return routedClient(t, declared).Context()
}

// routedClient is committedClient with none of the type's paths left over.
func routedClient(t *testing.T, declared content.Type) *laraveltest.Client {
	t.Helper()
	client := committedClient(t, declared)
	ctx := client.Context()
	forget := func() {
		if _, err := db.Table(paths.Table).Where("type", "=", declared.Handle).Delete(context.WithoutCancel(ctx)); err != nil {
			t.Error(err)
		}
	}
	forget()
	t.Cleanup(forget)

	return client
}

func createRouted(ctx context.Context, declared content.Type, locale, section, slug string) (content.Entry, error) {
	return actions.CreateEntry(ctx, declared, content.Create{
		Locale: locale, Values: map[string]any{"title": "t", "section": section, "slug": slug},
	}, 1)
}

func isTaken(err error) bool {
	faults, refused := errors.AsType[content.FieldErrors](err)

	return refused && faults["section"] != nil && faults["slug"] != nil
}

// onlyOneWins fails unless one job succeeded and the rest found the path taken.
func onlyOneWins(t *testing.T, jobs []func() error) {
	t.Helper()
	won := 0
	for _, err := range inParallel(jobs) {
		switch {
		case err == nil:
			won++
		case !isTaken(err):
			t.Fatal(err)
		}
	}
	if won != 1 {
		t.Fatalf("%d writes took the path", won)
	}
}

func TestWritesRacingForAPathGiveItToOne(t *testing.T) {
	ctx := routedContext(t, routedProbe)
	const writers = 20

	for round := range 5 {
		section := fmt.Sprintf("s%d", round)
		var creates, updates, translations []func() error
		for index := range writers {
			creates = append(creates, func() error {
				_, err := createRouted(ctx, routedProbe, "en", section, "goal")

				return err
			})
			entry, err := createRouted(ctx, routedProbe, "en", section, fmt.Sprintf("e%d", index))
			if err != nil {
				t.Fatal(err)
			}
			updates = append(updates, func() error {
				_, err := actions.UpdateEntry(ctx, routedProbe, entry.ID, content.Update{Locale: "en", Shared: map[string]any{}, Localized: map[string]any{"slug": "moved"}})

				return err
			})
			translations = append(translations, func() error {
				_, err := actions.UpdateEntry(ctx, routedProbe, entry.ID, content.Update{
					Locale: "nl", Shared: map[string]any{}, Localized: map[string]any{"title": "t", "slug": "added"},
					Translation: map[string]any{"title": "t", "slug": "added"},
				})

				return err
			})
		}
		onlyOneWins(t, creates)
		onlyOneWins(t, updates)
		onlyOneWins(t, translations)
	}
}

func TestAWriteRacingATrashFindsThePathTakenOrFree(t *testing.T) {
	ctx := routedContext(t, routedProbe)

	for round := range 10 {
		section := fmt.Sprintf("s%d", round)
		holder, err := createRouted(ctx, routedProbe, "en", section, "goal")
		if err != nil {
			t.Fatal(err)
		}
		jobs := []func() error{func() error { return actions.TrashEntry(ctx, routedProbe, holder.ID) }}
		for range 8 {
			jobs = append(jobs, func() error {
				if _, err := createRouted(ctx, routedProbe, "en", section, "goal"); err != nil && !isTaken(err) {
					return err
				}

				return nil
			})
		}
		if err := errors.Join(inParallel(jobs)...); err != nil {
			t.Fatal(err)
		}
	}
}

func TestSyncGivesEntriesOfATypeThatGainsARouteTheirPaths(t *testing.T) {
	ctx := routedContext(t, unroutedProbe)

	ids := []int64{}
	for _, values := range [][2]string{{"a", "one"}, {"a", "one"}, {"Not A Slug", "two"}} {
		entry, err := createRouted(ctx, unroutedProbe, "en", values[0], values[1])
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, entry.ID)
	}

	done, err := actions.Sync(ctx, content.Types{routedProbe})
	if err != nil {
		t.Fatal(err)
	}
	report := strings.Join(done, "\n")
	if want := fmt.Sprintf("No path in en for routed_probe %d, %d", ids[1], ids[2]); !strings.Contains(report, want) {
		t.Errorf("got %q, want %q in it", report, want)
	}
	uri := func(id int64) string {
		entry, err := actions.FindEntry(ctx, routedProbe, "en", id)
		if err != nil {
			t.Fatal(err)
		}
		if entry.URI == nil {
			return ""
		}

		return *entry.URI
	}
	if got := []string{uri(ids[0]), uri(ids[1]), uri(ids[2])}; got[0] != "/a/one" || got[1] != "" || got[2] != "" {
		t.Errorf("got %q", got)
	}

	// A write that leaves the path's fields alone takes the entry as it is, and
	// one that names them is held to them.
	update := func(id int64, update content.Update) error {
		update.Locale = "en"
		if update.Shared == nil {
			update.Shared = map[string]any{}
		}
		if update.Localized == nil {
			update.Localized = map[string]any{}
		}
		_, err := actions.UpdateEntry(ctx, routedProbe, id, update)

		return err
	}
	for _, id := range ids[1:] {
		if err := update(id, content.Update{Localized: map[string]any{"title": "renamed"}}); err != nil {
			t.Error(err)
		}
	}
	if err := update(ids[1], content.Update{Localized: map[string]any{"slug": "one"}}); !isTaken(err) {
		t.Errorf("got %v, want the path taken", err)
	}
	if err := update(ids[2], content.Update{Localized: map[string]any{"slug": "three"}}); !isTaken(err) {
		t.Errorf("got %v, want the stored section refused", err)
	}
	if err := update(ids[2], content.Update{Shared: map[string]any{"section": "b"}}); err != nil || uri(ids[2]) != "/b/two" {
		t.Errorf("got %v, %q", err, uri(ids[2]))
	}

	// A type that loses its route gives its paths back.
	if _, err := actions.Sync(ctx, content.Types{unroutedProbe}); err != nil {
		t.Fatal(err)
	}
	if count, err := db.Table(paths.Table).Where("type", "=", "routed_probe").Count(ctx); err != nil || count != 0 {
		t.Errorf("%d paths are left (%v)", count, err)
	}
}

// A path read beside the fields of another moment would answer for a slug the
// entry no longer has, so reads race a write that keeps moving it.
type PathRace struct {
	Section string `json:"section"`
	Slug    string `json:"slug" cms:"localized"`
}

var pathRace = content.MustDeclare[PathRace](content.Options{Plural: "path_races", Public: true, Route: content.Route{Every: "/{section}/{slug}"}})

type racedRead struct {
	Status int
	Slug   string  `json:"slug"`
	URI    *string `json:"uri"`
}

// raceReads moves the entry between /race/a and /race/b while read reads it, and
// answers every read.
func raceReads(t *testing.T, read func(client *laraveltest.Client, id int64) racedRead) []racedRead {
	t.Helper()
	client := routedClient(t, pathRace)
	ctx := client.Context()
	entry, err := createRouted(ctx, pathRace, "en", "race", "a")
	if err != nil {
		t.Fatal(err)
	}

	const moves, readers = 150, 4
	stop := make(chan struct{})
	var group sync.WaitGroup
	answers := make([][]racedRead, readers)
	for reader := range readers {
		group.Go(func() {
			for {
				select {
				case <-stop:
					return
				default:
					answers[reader] = append(answers[reader], read(client, entry.ID))
				}
			}
		})
	}
	for move := range moves {
		slug := []string{"b", "a"}[move%2]
		if _, err := actions.UpdateEntry(ctx, pathRace, entry.ID, content.Update{Locale: "en", Shared: map[string]any{}, Localized: map[string]any{"slug": slug}}); err != nil {
			t.Error(err)
		}
	}
	close(stop)
	group.Wait()

	return slices.Concat(answers...)
}

func readRace(client *laraveltest.Client, url string) racedRead {
	response := client.Get(url)
	answer := racedRead{Status: response.Status}
	if err := json.Unmarshal([]byte(response.Body), &answer); err != nil {
		answer.Status = -1
	}

	return answer
}

func TestAnEntryReadRacingAMoveAnswersThePathOfItsSlug(t *testing.T) {
	answers := raceReads(t, func(client *laraveltest.Client, id int64) racedRead {
		return readRace(client, fmt.Sprintf("%s/entries/path_race/%d", apiRoot, id))
	})
	for _, answer := range answers {
		if answer.Status != 200 || answer.URI == nil || *answer.URI != "/race/"+answer.Slug {
			t.Fatalf("answered %d, slug %q with uri %v, of %d reads", answer.Status, answer.Slug, deref(answer.URI), len(answers))
		}
	}
}

func TestAPathReadRacingAMoveAnswersOnlyThePathAsked(t *testing.T) {
	answers := raceReads(t, func(client *laraveltest.Client, _ int64) racedRead {
		return readRace(client, apiRoot+"/path?uri=/race/a")
	})
	found := 0
	for _, answer := range answers {
		switch {
		case answer.Status == 404:
		case answer.Status == 200 && deref(answer.URI) == "/race/a" && answer.Slug == "a":
			found++
		default:
			t.Fatalf("answered %d, slug %q with uri %v, of %d reads", answer.Status, answer.Slug, deref(answer.URI), len(answers))
		}
	}
	if found == 0 {
		t.Errorf("none of %d reads found the entry", len(answers))
	}
}

func deref(uri *string) string {
	if uri == nil {
		return "<nil>"
	}

	return *uri
}

// pathsOfTheTrashed counts the paths of a type whose entry is trashed.
func pathsOfTheTrashed(t *testing.T, ctx context.Context, declared content.Type) int {
	t.Helper()
	table := declared.Table()
	count, err := db.Table(paths.Table).Join(table, table+".id", "=", paths.Table+".entry_id").
		Where(paths.Table+".type", "=", declared.Handle).WhereNotNull(table + ".deleted_at").Count(ctx)
	if err != nil {
		t.Fatal(err)
	}

	return count
}

func TestASyncRacingTrashesBuildsNoPathForATrashedEntry(t *testing.T) {
	ctx := routedContext(t, unroutedProbe)
	const entries = 200
	ids := make([]int64, entries)
	for index := range ids {
		entry, err := createRouted(ctx, unroutedProbe, "en", "s", fmt.Sprintf("e%d", index))
		if err != nil {
			t.Fatal(err)
		}
		ids[index] = entry.ID
	}

	synced := make(chan error, 1)
	go func() {
		_, err := actions.Sync(ctx, content.Types{routedProbe})
		synced <- err
	}()
	// Once the sync builds, it has read every entry: trashing from the last id
	// down meets it in the middle, between its read and its write of each.
	building := paths.Of(routedProbe.Handle, "en")
	for {
		count, err := building.Count(ctx)
		if err != nil {
			t.Fatal(err)
		}
		if count > 0 || len(synced) > 0 {
			break
		}
		time.Sleep(time.Millisecond)
	}
	for _, id := range slices.Backward(ids) {
		if err := actions.TrashEntry(ctx, routedProbe, id); err != nil {
			t.Fatal(err)
		}
	}
	if err := <-synced; err != nil {
		t.Fatal(err)
	}
	if left := pathsOfTheTrashed(t, ctx, routedProbe); left != 0 {
		t.Errorf("%d trashed entries kept a path", left)
	}
}

func TestSyncGivesBackAPathATrashedEntryKept(t *testing.T) {
	ctx := routedContext(t, routedProbe)
	entry, err := createRouted(ctx, routedProbe, "en", "s", "kept")
	if err != nil {
		t.Fatal(err)
	}
	// What a sync that raced the trash used to leave.
	if _, err := db.Table(routedProbe.Table()).Where("id", "=", entry.ID).Update(ctx, db.Values{"deleted_at": time.Now()}); err != nil {
		t.Fatal(err)
	}

	if _, err := actions.Sync(ctx, content.Types{routedProbe}); err != nil {
		t.Fatal(err)
	}
	if left := pathsOfTheTrashed(t, ctx, routedProbe); left != 0 {
		t.Fatalf("%d trashed entries kept a path", left)
	}
	if _, err := createRouted(ctx, routedProbe, "en", "s", "kept"); err != nil {
		t.Errorf("the path is still taken: %v", err)
	}
}
