package feature_test

import (
	"errors"
	"fmt"
	"math"
	"net/url"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"

	"mainstay/actions"
	"mainstay/content"
)

func TestAListOfTermsLongerThanAStatementTakesParametersIsWrittenFilteredAndRead(t *testing.T) {
	client := writer(t)
	first := writtenID(t, client, "/entries/mood", `{"data":{"title":"calm"}}`)
	song := writtenID(t, client, "/entries/song", fmt.Sprintf(`{"data":{"title":"s","moods":[%d]}}`, first))
	path := "/entries/song/" + strconv.FormatInt(song, 10)

	refused := send(client, "PATCH", path, `{"data":{"moods":`+idList(first, longList)+`}}`, 422)
	if !strings.Contains(refused, fmt.Sprintf("moods names mood %d, which is not there", first+1)) {
		t.Error(refused)
	}

	list := strings.ReplaceAll(refList(t, first, longList), `"writer"`, `"mood"`)
	if _, err := db.Table("song").Where("id", "=", song).Update(client.Context(), db.Values{"moods": list}); err != nil {
		t.Fatal(err)
	}
	send(client, "PATCH", path, `{"data":{"moods":`+idList(first, longList)+`}}`, 200)
	for where, total := range map[string]int{
		fmt.Sprintf(`{"moods":%d}`, first):                      1,
		fmt.Sprintf(`{"moods":%d}`, first+1):                    0,
		fmt.Sprintf(`{"moods":{"in":%s}}`, idList(first, 1000)): 1,
		fmt.Sprintf(`{"moods":%d}`, int64(math.MaxInt64)):       0,
		fmt.Sprintf(`{"moods":{"=":%d,"in":[]}}`, first):        0,
	} {
		body := client.GetJSON(apiRoot + "/entries/song?depth=0&where=" + url.QueryEscape(where)).AssertOK().Body
		if !strings.Contains(body, fmt.Sprintf(`"total":%d`, total)) {
			t.Errorf("%.60s: want %d, got %.200s", where, total, body)
		}
	}
}

func TestAListingNeitherFiltersTermsByOtherThanTheirIDsNorSortsByThem(t *testing.T) {
	client := seededClient(t)

	for _, query := range []string{
		"where=" + url.QueryEscape(`{"moods":{"!=":1}}`),
		"where=" + url.QueryEscape(`{"moods":null}`),
		"where=" + url.QueryEscape(`{"moods":{"in":[1,null]}}`),
		"sort=moods",
	} {
		client.GetJSON(apiRoot + "/entries/song?" + query).AssertStatus(422).AssertJSONStructure([]string{"message"})
	}
}

type RaceMood struct{}

type RaceSong struct {
	Moods *[]content.Ref `json:"moods" of:"race_mood"`
}

var (
	raceMood = content.MustDeclareTaxonomy[RaceMood](content.Options{Plural: "race_moods"})
	raceSong = content.MustDeclare[RaceSong](content.Options{Plural: "race_songs"})
)

// A term trashed while entries are written to name it leaves each write stored or
// refused, never failed.
func TestAWriteRacingTheTrashingOfItsTermIsStoredOrRefused(t *testing.T) {
	ctx := committedTypes(t, raceMood, raceSong)
	created := func(declared content.Type) int64 {
		t.Helper()
		entry, err := actions.CreateEntry(ctx, declared, content.Create{Locale: "en", Values: map[string]any{"title": "t", "moods": []content.Ref{}}}, 1)
		if err != nil {
			t.Fatal(err)
		}

		return entry.ID
	}

	for range 6 {
		mood := created(raceMood)
		jobs := []func() error{func() error { return actions.TrashEntry(ctx, raceMood, mood) }}
		for range racers / 4 {
			song := created(raceSong)
			update, err := raceSong.ParseUpdate(fmt.Appendf(nil, `{"data":{"moods":[%d]}}`, mood), raceLocales, []string{"en"})
			if err != nil {
				t.Fatal(err)
			}
			jobs = append(jobs, func() error {
				_, err := actions.UpdateEntry(ctx, raceSong, song, update)

				return err
			})
		}
		for _, err := range inParallel(jobs) {
			if _, refused := errors.AsType[content.FieldErrors](err); err != nil && !refused {
				t.Error(err)
			}
		}
	}
}
