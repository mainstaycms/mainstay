package feature_test

import (
	"context"
	"encoding/json"
	"fmt"
	"slices"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/schema"

	"mainstay/actions"
	"mainstay/content"
)

// What the races of a global need: connections of their own, whose writes
// commit, and requests that run side by side.
type RaceBanner struct {
	A     *int64  `json:"a"`
	B     *int64  `json:"b"`
	C     *int64  `json:"c"`
	Level int64   `json:"level" default:"1"`
	Note  *string `json:"note" cms:"localized"`
}

var raceBanner = content.MustDeclareGlobal[RaceBanner](content.Options{})

const raceWriters = 50

// raceGlobal is a client of the app that serves raceBanner, and a token that
// writes it. Its rows are removed by name when the test ends.
type raceGlobal struct {
	client *laraveltest.Client
	ctx    context.Context
}

func newRaceGlobal(t *testing.T) raceGlobal {
	t.Helper()
	client := committedClient(t, raceBanner)
	ctx := client.Context()

	const email = "race-writer@example.test"
	roleID, err := db.Table("mainstay_roles").InsertGetID(ctx, db.Values{
		"name": "race_writer", "capabilities": db.NewJSON([]string{"edit_race_banner", "publish_race_banner"}),
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		ctx := context.WithoutCancel(ctx)
		// The token goes with its account.
		if _, err := db.Table("mainstay_users").Where("email", "=", email).Delete(ctx); err != nil {
			t.Error(err)
		}
		if _, err := db.Table("mainstay_roles").Where("name", "=", "race_writer").Delete(ctx); err != nil {
			t.Error(err)
		}
	})
	if err := db.Table("mainstay_users").Insert(ctx, db.Values{
		"email": email, "name": "Race writer", "role_id": roleID, "grants": db.NewJSON([]string{}), "denials": db.NewJSON([]string{}),
	}); err != nil {
		t.Fatal(err)
	}
	secret, err := actions.MintToken(ctx, content.Types{raceBanner}, email, "race", []string{"edit_race_banner", "publish_race_banner"})
	if err != nil {
		t.Fatal(err)
	}

	return raceGlobal{client: client.WithHeader("Authorization", "Bearer "+secret), ctx: ctx}
}

type written struct {
	Status    int
	ID        int64   `json:"id"`
	Locale    string  `json:"locale"`
	UpdatedAt string  `json:"updatedAt"`
	Note      *string `json:"note"`
	Level     int64   `json:"level"`
}

func (g raceGlobal) put(body string) written {
	response := g.client.PutBody(apiRoot+"/globals/race_banner", "application/json", []byte(body))
	answer := written{Status: response.Status}
	if err := json.Unmarshal([]byte(response.Body), &answer); err != nil {
		answer.Status = -1
	}

	return answer
}

// putAll sends every body at once, from a gate that opens when all are ready.
func (g raceGlobal) putAll(bodies []string) []written {
	jobs := make([]func() error, len(bodies))
	answers := make([]written, len(bodies))
	for index, body := range bodies {
		jobs[index] = func() error {
			answers[index] = g.put(body)

			return nil
		}
	}
	inParallel(jobs)

	return answers
}

func (g raceGlobal) expectAllWritten(t *testing.T, answers []written) {
	t.Helper()
	for index, answer := range answers {
		if answer.Status != 200 {
			t.Fatalf("request %d answered %d, want 200", index, answer.Status)
		}
	}
}

// unwrite takes the global back to unwritten, which no request can.
func (g raceGlobal) unwrite(t *testing.T) {
	t.Helper()
	for _, table := range []string{raceBanner.LocalesTable(), raceBanner.Table()} {
		if _, err := db.Table(table).Delete(g.ctx); err != nil {
			t.Fatal(err)
		}
	}
}

func (g raceGlobal) count(t *testing.T, table string) int {
	t.Helper()
	count, err := db.Table(table).Count(g.ctx)
	if err != nil {
		t.Fatal(err)
	}

	return count
}

func (g raceGlobal) read(t *testing.T, locale string) map[string]any {
	t.Helper()
	response := g.client.GetJSON(apiRoot + "/globals/race_banner?locale=" + locale).AssertOK()
	var payload map[string]any
	if err := json.Unmarshal([]byte(response.Body), &payload); err != nil {
		t.Fatal(err)
	}

	return payload
}

func TestFirstWritesRacingMakeOneGlobalWithOneIDAndEachLocaleOnce(t *testing.T) {
	global := newRaceGlobal(t)

	for round := range 6 {
		global.unwrite(t)
		var bodies []string
		given := map[string][]string{}
		for index := range raceWriters {
			locale := []string{"en", "nl"}[index%2]
			note := fmt.Sprintf("%s-%d", locale, index)
			given[locale] = append(given[locale], note)
			bodies = append(bodies, fmt.Sprintf(`{"data":{"note":%q},"locale":%q}`, note, locale))
		}

		answers := global.putAll(bodies)
		global.expectAllWritten(t, answers)

		ids := map[int64]bool{}
		for index, answer := range answers {
			ids[answer.ID] = true
			if answer.Level != 1 || answer.Locale != []string{"en", "nl"}[index%2] {
				t.Fatalf("round %d: %+v", round, answer)
			}
		}
		if len(ids) != 1 {
			t.Fatalf("round %d: ids %v, want one", round, ids)
		}
		if got := [2]int{global.count(t, raceBanner.Table()), global.count(t, raceBanner.LocalesTable())}; got != [2]int{1, 2} {
			t.Fatalf("round %d: rows %v, want the record once and each locale once", round, got)
		}
		for locale, notes := range given {
			if note := global.read(t, locale)["note"]; !slices.Contains(notes, fmt.Sprint(note)) {
				t.Fatalf("round %d: %s holds %v, which no request gave in it", round, locale, note)
			}
		}
	}
}

func TestRequestsAddingOneLocaleAtOnceWriteItOnceAndAllSucceed(t *testing.T) {
	global := newRaceGlobal(t)

	for range 4 {
		global.unwrite(t)
		global.expectAllWritten(t, []written{global.put(`{"data":{"a":1},"locale":"en"}`)})

		bodies := make([]string, raceWriters)
		for index := range bodies {
			bodies[index] = fmt.Sprintf(`{"data":{"note":"n%d"},"locale":"nl"}`, index)
		}
		global.expectAllWritten(t, global.putAll(bodies))

		if got := [2]int{global.count(t, raceBanner.Table()), global.count(t, raceBanner.LocalesTable())}; got != [2]int{1, 2} {
			t.Fatalf("rows %v, want the record once and each locale once", got)
		}
	}
}

func TestWritesOfDifferentFieldsRacingAllSurviveAndOfOneFieldKeepOneValue(t *testing.T) {
	global := newRaceGlobal(t)
	global.expectAllWritten(t, []written{global.put(`{"data":{},"locale":"en"}`)})

	for range 4 {
		global.expectAllWritten(t, global.putAll(slices.Repeat([]string{
			`{"data":{"a":1}}`, `{"data":{"b":2}}`, `{"data":{"c":3}}`, `{"data":{"note":"n"}}`,
		}, raceWriters/4)))
		stored := global.read(t, "en")
		for field, want := range map[string]any{"a": 1.0, "b": 2.0, "c": 3.0, "note": "n"} {
			if stored[field] != want {
				t.Fatalf("%s is %v, want %v, in %v", field, stored[field], want, stored)
			}
		}
	}

	var bodies []string
	for index := range raceWriters {
		bodies = append(bodies, fmt.Sprintf(`{"data":{"a":%d}}`, index+10))
	}
	global.expectAllWritten(t, global.putAll(bodies))
	if a := global.read(t, "en")["a"].(float64); a < 10 || a >= 10+raceWriters {
		t.Errorf("a is %v, which no request gave", a)
	}
}

// What a writer that waited for the record's row finds when it gets it: a stamp
// later than the clock it read before it waited.
func TestAWriteThatWaitedForTheRecordIsNotStampedBeforeTheWriterItWaitedFor(t *testing.T) {
	global := newRaceGlobal(t)
	global.expectAllWritten(t, []written{global.put(`{"data":{},"locale":"en"}`)})
	update, err := raceBanner.ParseGlobalWrite([]byte(`{"data":{"a":1}}`), raceLocales, []string{"en"})
	if err != nil {
		t.Fatal(err)
	}

	heldStamp := time.Now().UTC().Truncate(time.Second).Add(time.Hour)
	holding, release := make(chan struct{}), make(chan struct{})
	held := make(chan error, 1)
	go func() {
		held <- db.Transaction(global.ctx, func(ctx context.Context) error {
			record := db.Table(raceBanner.Table()).Where("site_id", "=", 1)
			if _, err := record.Update(ctx, db.Values{"updated_at": heldStamp}); err != nil {
				return err
			}
			close(holding)
			<-release

			return nil
		})
	}()
	<-holding

	waited := make(chan error, 1)
	go func() {
		_, err := actions.WriteGlobal(global.ctx, raceBanner, update)
		waited <- err
	}()
	time.Sleep(500 * time.Millisecond)
	close(release)
	if err := <-held; err != nil {
		t.Fatal(err)
	}
	if err := <-waited; err != nil {
		t.Fatal(err)
	}

	stored, err := actions.FindGlobal(global.ctx, raceBanner, "en")
	if err != nil {
		t.Fatal(err)
	}
	if !stored.UpdatedAt.Equal(heldStamp) || stored.Values["a"] != int64(1) {
		t.Fatalf("updatedAt %s, want %s that it waited for, and a written: %v", stored.UpdatedAt, heldStamp, stored.Values)
	}
}

func TestAFirstWriteThatFailsLeavesTheGlobalNeverWritten(t *testing.T) {
	global := newRaceGlobal(t)
	update, err := raceBanner.ParseGlobalWrite([]byte(`{"data":{"a":1},"locale":"nl"}`), raceLocales, nil)
	if err != nil {
		t.Fatal(err)
	}
	if err := schema.DropIfExists(global.ctx, raceBanner.LocalesTable()); err != nil {
		t.Fatal(err)
	}

	if _, err := actions.WriteGlobal(global.ctx, raceBanner, update); err == nil {
		t.Fatal("want an error without a locales table")
	}

	if count := global.count(t, raceBanner.Table()); count != 0 {
		t.Errorf("%d records left by a write that failed", count)
	}
}
