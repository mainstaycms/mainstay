package feature_test

import (
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"strings"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
)

// A draft's races need connections of their own, whose writes commit.
type RaceDraft struct {
	A      *int64       `json:"a"`
	B      *int64       `json:"b"`
	C      *int64       `json:"c"`
	D      *int64       `json:"d"`
	Weight float64      `json:"weight" default:"1.5"`
	Done   bool         `json:"done"`
	Next   *content.Ref `json:"next" to:"race_draft"`
}

var raceDraft = content.MustDeclare[RaceDraft](content.Options{Plural: "race_drafts"})

const draftWriters = 20

type drafting struct {
	t *testing.T
	// editor holds every capability of the type, publisher only publishes, and
	// others' entries too.
	editor, publisher *laraveltest.Client
	ctx               context.Context
}

type draftAnswer struct {
	Status int
	Body   string
	ID     int64          `json:"id"`
	Entry  map[string]any `json:"entry"`
	Fields []string       `json:"fields"`
}

func newDrafting(t *testing.T) drafting {
	t.Helper()
	client := committedClient(t, raceDraft)
	ctx := client.Context()

	const email = "race-drafter@example.test"
	capabilities := []string{"edit_race_drafts", "edit_published_race_drafts", "edit_others_race_drafts",
		"publish_race_drafts", "delete_race_drafts", "delete_others_race_drafts"}
	remove := func() {
		ctx := context.WithoutCancel(ctx)
		// Accounts go before their role.
		for _, row := range [][3]string{
			{"mainstay_drafts", "type", "race_draft"}, {"mainstay_users", "email", email}, {"mainstay_roles", "name", "race_drafter"},
		} {
			if _, err := db.Table(row[0]).Where(row[1], "=", row[2]).Delete(ctx); err != nil {
				t.Error(err)
			}
		}
	}
	remove()
	t.Cleanup(remove)

	roleID, err := db.Table("mainstay_roles").InsertGetID(ctx, db.Values{"name": "race_drafter", "capabilities": db.NewJSON(capabilities)})
	if err != nil {
		t.Fatal(err)
	}
	if err := db.Table("mainstay_users").Insert(ctx, db.Values{
		"email": email, "name": "Race drafter", "role_id": roleID, "grants": db.NewJSON([]string{}), "denials": db.NewJSON([]string{}),
	}); err != nil {
		t.Fatal(err)
	}
	with := func(held []string) *laraveltest.Client {
		secret, err := actions.MintToken(ctx, content.Types{raceDraft}, email, "race", held)
		if err != nil {
			t.Fatal(err)
		}

		return client.WithHeader("Authorization", "Bearer "+secret)
	}

	return drafting{t: t, ctx: ctx, editor: with(capabilities), publisher: with([]string{"publish_race_drafts", "edit_others_race_drafts"})}
}

func answered(response *webtest.Response) draftAnswer {
	answer := draftAnswer{}
	_ = json.Unmarshal([]byte(response.Body), &answer)
	answer.Status, answer.Body = response.Status, response.Body

	return answer
}

func (d drafting) save(body string) draftAnswer {
	return answered(d.editor.PostBody(apiRoot+"/drafts", "application/json", []byte(body)))
}

func (d drafting) publish(client *laraveltest.Client, id int64) draftAnswer {
	return answered(client.PostBody(fmt.Sprintf("%s/drafts/%d/publish", apiRoot, id), "application/json", nil))
}

// entry is a live entry, and the fields it was made with besides.
func (d drafting) entry() int64 {
	response := d.editor.PostBody(apiRoot+"/entries/race_draft", "application/json", []byte(`{"data":{"title":"t"}}`))
	if response.Status != 201 {
		d.t.Fatalf("creating: %d %s", response.Status, response.Body)
	}

	return answered(response).ID
}

func (d drafting) read(id int64) map[string]any {
	response := d.editor.GetJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, id))
	var payload map[string]any
	if err := json.Unmarshal([]byte(response.Body), &payload); err != nil {
		d.t.Fatal(err)
	}

	return payload
}

func (d drafting) drafts() int {
	count, err := db.Table("mainstay_drafts").Where("type", "=", "race_draft").Count(d.ctx)
	if err != nil {
		d.t.Fatal(err)
	}

	return count
}

func statuses(answers []draftAnswer) map[int]int {
	counted := map[int]int{}
	for _, answer := range answers {
		counted[answer.Status]++
	}

	return counted
}

func (d drafting) together(jobs ...func() draftAnswer) []draftAnswer {
	answers := make([]draftAnswer, len(jobs))
	run := make([]func() error, len(jobs))
	for index, job := range jobs {
		run[index] = func() error {
			answers[index] = job()

			return nil
		}
	}
	inParallel(run)

	return answers
}

func TestFirstSavesRacingMakeOneDraftHoldingEveryField(t *testing.T) {
	d := newDrafting(t)

	for range 4 {
		id := d.entry()
		jobs := []func() draftAnswer{}
		for index := range draftWriters {
			field := []string{"a", "b", "c", "d"}[index%4]
			jobs = append(jobs, func() draftAnswer {
				return d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{%q:%d}}`, id, field, index))
			})
		}
		answers := d.together(jobs...)
		if got := statuses(answers); got[200] != draftWriters {
			t.Fatalf("answered %v: %s", got, answers[0].Body)
		}
		ids := map[int64]bool{}
		for _, answer := range answers {
			ids[answer.ID] = true
		}
		held := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{}}`, id))
		slices.Sort(held.Fields)
		if len(ids) != 1 || !slices.Equal(held.Fields, []string{"a", "b", "c", "d"}) {
			t.Fatalf("ids %v, fields %v", ids, held.Fields)
		}
	}
}

func TestPublishesRacingWriteADraftOnce(t *testing.T) {
	d := newDrafting(t)

	for range 4 {
		draft := d.save(`{"type":"race_draft","data":{"title":"once"}}`)
		before, err := db.Table(raceDraft.Table()).Count(d.ctx)
		if err != nil {
			t.Fatal(err)
		}
		jobs := []func() draftAnswer{}
		for range draftWriters {
			jobs = append(jobs, func() draftAnswer { return d.publish(d.editor, draft.ID) })
		}
		if got := statuses(d.together(jobs...)); got[200] != 1 || got[404] != draftWriters-1 {
			t.Fatalf("answered %v", got)
		}
		after, err := db.Table(raceDraft.Table()).Count(d.ctx)
		if err != nil || after != before+1 {
			t.Fatalf("entries %d, then %d: %v", before, after, err)
		}
	}
}

func TestASaveRacingAPublishIsPublishedOrNotFound(t *testing.T) {
	d := newDrafting(t)

	for range 20 {
		id := d.entry()
		draft := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"a":1}}`, id))
		answers := d.together(
			func() draftAnswer { return d.publish(d.editor, draft.ID) },
			func() draftAnswer {
				return d.save(fmt.Sprintf(`{"type":"race_draft","draft":%d,"data":{"b":2}}`, draft.ID))
			},
			func() draftAnswer {
				return d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"c":3}}`, id))
			},
		)
		live := d.read(id)
		if answers[0].Status != 200 || answers[2].Status != 200 || live["a"] != 1.0 {
			t.Fatalf("publish %d, save %d, live %v", answers[0].Status, answers[2].Status, live)
		}
		if saved := answers[1].Status; saved != 404 && (saved != 200 || live["b"] != 2.0) {
			t.Fatalf("save by draft answered %d with b live as %v", saved, live["b"])
		}
		// The save naming the entry came before the publish, which wrote it, or
		// after it, which started the next draft.
		if live["c"] != 3.0 && d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{}}`, id)).Status != 200 {
			t.Fatalf("c is neither live nor held: %v", live)
		}
	}
}

func TestADeleteOrADiscardRacingAPublishLeavesNothingHalfDone(t *testing.T) {
	d := newDrafting(t)

	for range 20 {
		trashed, discarded := d.entry(), d.entry()
		first := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"a":1}}`, trashed))
		second := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"a":1}}`, discarded))

		answers := d.together(
			func() draftAnswer { return d.publish(d.editor, first.ID) },
			func() draftAnswer {
				return answered(d.editor.DeleteJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, trashed)))
			},
			func() draftAnswer { return d.publish(d.editor, second.ID) },
			func() draftAnswer {
				return answered(d.editor.DeleteJSON(fmt.Sprintf("%s/drafts/%d", apiRoot, second.ID)))
			},
		)

		if published := answers[0].Status; answers[1].Status != 204 || (published != 200 && published != 404) {
			t.Fatalf("publish %d, delete %d", published, answers[1].Status)
		}
		if gone := d.editor.GetJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, trashed)); gone.Status != 404 {
			t.Fatalf("the trashed entry answers %d", gone.Status)
		}
		published, thrown := answers[2].Status, answers[3].Status
		wrote := d.read(discarded)["a"] == 1.0
		if !(published == 200 && thrown == 404 && wrote) && !(published == 404 && thrown == 204 && !wrote) {
			t.Fatalf("publish %d, discard %d, written %t", published, thrown, wrote)
		}
	}
}

func TestARequiredFieldHeldEmptyIsRefusedButABooleanPublishesFalse(t *testing.T) {
	d := newDrafting(t)
	id := d.entry()
	// Live true first, so the false a null stands for differs and is held.
	if patched := answered(d.editor.PatchJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, id), map[string]any{"data": map[string]any{"done": true}})); patched.Status != 200 {
		t.Fatalf("%d %s", patched.Status, patched.Body)
	}
	draft := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"weight":" ","done":null}}`, id))
	if !slices.Equal(draft.Fields, []string{"weight", "done"}) {
		t.Fatalf("holds %v: %s", draft.Fields, draft.Body)
	}

	answer := d.publish(d.editor, draft.ID)
	var refusal struct {
		Errors map[string][]string `json:"errors"`
	}
	if err := json.Unmarshal([]byte(answer.Body), &refusal); err != nil {
		t.Fatal(err)
	}
	if got := slices.Sorted(maps.Keys(refusal.Errors)); answer.Status != 422 || !slices.Equal(got, []string{"weight"}) {
		t.Fatalf("%d %s", answer.Status, answer.Body)
	}
	if live := d.read(id); live["weight"] != 1.5 || d.drafts() != 1 {
		t.Fatalf("a refused publish wrote: %v", live)
	}

	d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"weight":2.5}}`, id))
	published := d.publish(d.editor, draft.ID)
	if live := d.read(id); published.Status != 200 || live["done"] != false {
		t.Fatalf("a boolean held empty publishes false: %d %s", published.Status, published.Body)
	}
}

func TestARefusedPublishTellsAPublisherNothingTheDraftHolds(t *testing.T) {
	d := newDrafting(t)
	target := d.entry()
	draft := d.save(fmt.Sprintf(`{"type":"race_draft","data":{"title":"t","next":%d}}`, target))
	d.editor.DeleteJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, target))

	answer := d.publish(d.publisher, draft.ID)

	if answer.Status != 422 || !strings.Contains(answer.Body, `"next"`) || strings.ContainsAny(answer.Body, "0123456789") {
		t.Fatalf("%d %s", answer.Status, answer.Body)
	}
}

func TestADraftKeepsADocumentByteForByteAtItsDeepest(t *testing.T) {
	d := newDrafting(t)
	// 4500 nodes deep, the most a document nests: the root, the quotes, the paragraph and its text.
	const quotes = 4497
	deep := `{"type":"doc","content":[` + strings.Repeat(`{"type":"blockquote","content":[`, quotes) +
		`{"type":"paragraph","content":[{"type":"text","text":"a\u0000b  ","marks":[{"type":"link","attrs":{"href":"/x"}}]}]}` +
		strings.Repeat(`]}`, quotes) + `]}`

	draft := d.save(`{"type":"race_draft","data":{"title":"t","content":` + deep + `}}`)
	if draft.Status != 200 || !strings.Contains(draft.Body, deep) {
		t.Fatalf("save answered %d, %d bytes", draft.Status, len(draft.Body))
	}
	published := d.publish(d.editor, draft.ID)
	if published.Status != 200 || !strings.Contains(published.Body, deep) {
		t.Fatalf("publish answered %d, %d bytes", published.Status, len(published.Body))
	}
}

type RaceNotice struct {
	A    *int64  `json:"a"`
	B    *int64  `json:"b"`
	Line *string `json:"line" cms:"localized"`
}

var raceNotice = content.MustDeclareGlobal[RaceNotice](content.Options{})

func TestAGlobalsFirstSavesAndAPublishRacingItsFirstPutKeepEveryField(t *testing.T) {
	client := committedClient(t, raceNotice)
	ctx := client.Context()

	const email = "race-notice@example.test"
	capabilities := []string{"edit_race_notice", "publish_race_notice"}
	remove := func() {
		ctx := context.WithoutCancel(ctx)
		for _, row := range [][3]string{
			{"mainstay_drafts", "type", "race_notice"}, {"mainstay_users", "email", email}, {"mainstay_roles", "name", "race_notice"},
		} {
			if _, err := db.Table(row[0]).Where(row[1], "=", row[2]).Delete(ctx); err != nil {
				t.Error(err)
			}
		}
	}
	remove()
	t.Cleanup(remove)

	roleID, err := db.Table("mainstay_roles").InsertGetID(ctx, db.Values{"name": "race_notice", "capabilities": db.NewJSON(capabilities)})
	if err != nil {
		t.Fatal(err)
	}
	if err := db.Table("mainstay_users").Insert(ctx, db.Values{
		"email": email, "name": "Race notice", "role_id": roleID, "grants": db.NewJSON([]string{}), "denials": db.NewJSON([]string{}),
	}); err != nil {
		t.Fatal(err)
	}
	secret, err := actions.MintToken(ctx, content.Types{raceNotice}, email, "race", capabilities)
	if err != nil {
		t.Fatal(err)
	}
	d := drafting{t: t, ctx: ctx, editor: client.WithHeader("Authorization", "Bearer "+secret)}

	for range 12 {
		for _, table := range []string{raceNotice.LocalesTable(), raceNotice.Table()} {
			if _, err := db.Table(table).Delete(ctx); err != nil {
				t.Fatal(err)
			}
		}
		if _, err := db.Table("mainstay_drafts").Where("type", "=", "race_notice").Delete(ctx); err != nil {
			t.Fatal(err)
		}

		saves := d.together(
			func() draftAnswer { return d.save(`{"type":"race_notice","data":{"a":1},"locale":"en"}`) },
			func() draftAnswer { return d.save(`{"type":"race_notice","data":{"line":"en"},"locale":"en"}`) },
			func() draftAnswer { return d.save(`{"type":"race_notice","data":{"line":"nl"},"locale":"nl"}`) },
		)
		if got := statuses(saves); got[200] != 3 || saves[0].ID != saves[1].ID || saves[0].ID != saves[2].ID {
			t.Fatalf("saves answered %v: %s", got, saves[0].Body)
		}

		answers := d.together(
			func() draftAnswer { return d.publish(d.editor, saves[0].ID) },
			func() draftAnswer {
				return answered(d.editor.PutBody(apiRoot+"/globals/race_notice", "application/json", []byte(`{"data":{"b":2},"locale":"en"}`)))
			},
		)
		if answers[0].Status != 200 || answers[1].Status != 200 {
			t.Fatalf("publish %d %s, put %d %s", answers[0].Status, answers[0].Body, answers[1].Status, answers[1].Body)
		}
		for _, locale := range []string{"en", "nl"} {
			var live map[string]any
			if err := json.Unmarshal([]byte(d.editor.GetJSON(apiRoot+"/globals/race_notice?locale="+locale).Body), &live); err != nil {
				t.Fatal(err)
			}
			if live["a"] != 1.0 || live["b"] != 2.0 || live["line"] != locale {
				t.Fatalf("%s reads %v", locale, live)
			}
		}
	}
}

func TestADraftBodyThatCannotBeReadOneWayIsRefusedAndOneTooLargeComesFirst(t *testing.T) {
	d := newDrafting(t)
	for body, status := range map[string]int{
		`{"type":"race_draft","type":"race_draft","data":{}}`:    422,
		`{"type":"nope","x":1,"x":2}`:                            422,
		`{"type":"\ud800","data":{}}`:                            422,
		`{"type":"race_draft","data":{},"x":"\udc00"}`:           422,
		`{"type":"race_draft","data":{"title":"a","title":"b"}}`: 422,
		`["\ud800"]`: 404,
		`{"type":"nope"}` + strings.Repeat(" ", 1<<20):                413,
		`{"type":"race_draft","entry":9223372036854775808,"data":{}}`: 404,
	} {
		if answer := d.save(body); answer.Status != status {
			t.Errorf("%.60s: %d %s, not %d", body, answer.Status, answer.Body, status)
		}
	}
}

func TestAnAddedLocaleWrittenLiveSinceIsNoLongerAdded(t *testing.T) {
	d := newDrafting(t)
	id := d.entry()
	draft := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"locale":"nl","data":{}}`, id))
	if !strings.Contains(draft.Body, `"locales":{"nl":[]}`) {
		t.Fatalf("%d %s", draft.Status, draft.Body)
	}
	query := func(path string) int { return d.editor.GetJSON(apiRoot + path).Status }
	// A bad locale is judged before the draft is looked for, and after the entry.
	if got := query(fmt.Sprintf("/drafts?type=race_draft&entry=%d&locale=de", d.entry())); got != 422 {
		t.Errorf("no draft: %d", got)
	}
	if got := query(fmt.Sprintf("/drafts?type=race_draft&entry=%d&locale=de", id+1000)); got != 404 {
		t.Errorf("no entry: %d", got)
	}

	d.editor.PatchJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, id), map[string]any{"locale": "nl", "data": map[string]any{"title": "live"}}).AssertOK()

	read := d.editor.GetJSON(fmt.Sprintf("%s/drafts/%d", apiRoot, draft.ID))
	if read.Status != 200 || !strings.Contains(read.Body, `"locales":{}`) {
		t.Fatalf("%d %s", read.Status, read.Body)
	}
	if answer := d.publish(d.editor, draft.ID); answer.Status != 200 {
		t.Fatalf("%d %s", answer.Status, answer.Body)
	}
}

func TestAPublishOfALocaleTheSiteNoLongerHasIsRefusedAndKeepsTheDraft(t *testing.T) {
	d := newDrafting(t)
	id := d.entry()
	draft := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"locale":"nl","data":{"title":"nl"}}`, id))

	services.From(d.ctx).Locales = content.NewLocales("en")
	answer := d.publish(d.editor, draft.ID)

	if answer.Status != 422 || d.drafts() != 1 {
		t.Fatalf("%d %s, %d drafts", answer.Status, answer.Body, d.drafts())
	}
}

// A publish reads what the entry holds only once it holds the entry, so a
// reference the writer it waited for took away is checked again.
func TestAPublishWaitsForTheEntryBeforeReadingWhatItHolds(t *testing.T) {
	d := newDrafting(t)
	gone, other, id := d.entry(), d.entry(), d.entry()
	patch := func(next int64) {
		d.editor.PatchJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, id), map[string]any{"data": map[string]any{"next": next}}).AssertOK()
	}
	patch(other)
	draft := d.save(fmt.Sprintf(`{"type":"race_draft","entry":%d,"data":{"next":%d}}`, id, gone))
	patch(gone)
	d.editor.DeleteJSON(fmt.Sprintf("%s/entries/race_draft/%d", apiRoot, gone))

	held, holder := make(chan struct{}), make(chan error, 1)
	go func() {
		holder <- db.Transaction(d.ctx, func(ctx context.Context) error {
			if _, err := db.Table(raceDraft.Table()).Where("id", "=", id).Update(ctx, db.Values{"next": other, "updated_at": time.Now().UTC()}); err != nil {
				return err
			}
			close(held)
			time.Sleep(time.Second)

			return nil
		})
	}()
	<-held
	answer := d.publish(d.editor, draft.ID)
	if err := <-holder; err != nil {
		t.Fatal(err)
	}

	if answer.Status != 422 || !strings.Contains(answer.Body, `"next"`) || d.read(id)["next"] == nil {
		t.Fatalf("publish %d %s, live %v", answer.Status, answer.Body, d.read(id))
	}
}
