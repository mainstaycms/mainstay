package feature_test

import (
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"testing"
	"testing/iotest"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"
)

const (
	authorSecret       = "mst_FakeAuthor"
	authorSecondSecret = "mst_FakeAuthorSecond"
	viewerSecret       = "mst_FakeViewer"
	drafterSecret      = "mst_FakeDrafter"
)

func as(client *laraveltest.Client, secret string) *laraveltest.Client {
	return client.WithHeader("Authorization", "Bearer "+secret)
}

func entryPath(id any) string {
	return samples + "/" + strings.TrimSpace(toString(id))
}

func toString(id any) string {
	switch id := id.(type) {
	case float64:
		return strconv.FormatInt(int64(id), 10)
	case int64:
		return strconv.FormatInt(id, 10)
	}

	return id.(string)
}

func patch(client *laraveltest.Client, id any, body string) *webtest.Response {
	return client.PatchBody(entryPath(id), "application/json", []byte(body))
}

func payloadOf(t *testing.T, response *webtest.Response) map[string]any {
	t.Helper()
	var payload map[string]any
	if err := json.Unmarshal([]byte(response.Body), &payload); err != nil {
		t.Fatal(err)
	}

	return payload
}

// createdBy writes a sample as the secret's account, in both locales.
func createdBy(t *testing.T, client *laraveltest.Client, secret string) map[string]any {
	t.Helper()
	entry := created(t, as(client, secret), `{"data":{"title":"One","code":"c","count":1}}`)
	patch(as(client, secret), entry["id"], `{"data":{"title":"Een"},"locale":"nl"}`).AssertOK()

	return entry
}

func TestAnUpdateWritesOnlyTheFieldsItGives(t *testing.T) {
	client := writer(t)
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 7, 0, time.UTC))
	entry := created(t, client, `{"data":{"title":"One","code":"c","count":1,"notes":"n"}}`)

	client.TravelTo(time.Date(2027, 3, 4, 5, 7, 8, 0, time.UTC))
	patch(client, entry["id"], `{"data":{"count":2,"notes":null}}`).AssertOK().AssertExactJSON(map[string]any{
		"id": entry["id"], "type": "sample", "locale": "en", "uri": nil,
		"createdAt": "2027-03-04T05:06:07Z", "updatedAt": "2027-03-04T05:07:08Z",
		"title": "One", "content": nil, "code": "c", "count": 2, "score": nil, "weight": 1.5, "active": false,
		"day": nil, "at": nil, "notes": nil,
	})
}

func TestAnUpdateThatAddsATranslationGivesWhatIsLeftOutItsCreateValue(t *testing.T) {
	client := writer(t)
	entry := created(t, client, `{"data":{"title":"One","weight":4,"notes":"n"}}`)

	patch(client, entry["id"], `{"data":{"title":"Een"},"locale":"nl"}`).AssertOK().
		AssertJSONPath("locale", "nl").AssertJSONPath("title", "Een").AssertJSONPath("notes", nil).AssertJSONPath("weight", 4)
	client.GetJSON(entryPath(entry["id"])).AssertOK().AssertJSONPath("notes", "n")
}

func TestARefusedUpdateChangesNothing(t *testing.T) {
	client := writer(t)
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 7, 0, time.UTC))
	entry := created(t, client, `{"data":{"title":"One","count":1}}`)
	client.TravelTo(time.Date(2027, 3, 4, 5, 9, 9, 0, time.UTC))
	before := rows(t, client)

	for body, status := range map[string]int{
		`{"data":{"count":2,"score":"x"}}`:               422,
		`{"data":{"count":2,"bogus":1}}`:                 422,
		`{"data":{"count":2},"locale":"nl"}`:             422, // adds a translation, which needs a title
		`{"data":{"count":2,"title":" "},"locale":"nl"}`: 422,
		`{"data":{"count":2},"locale":"de"}`:             422,
		`{"data":{"count":2}`:                            422,
		`{"data":[]}`:                                    422,
	} {
		patch(client, entry["id"], body).AssertStatus(status)
	}

	if got := rows(t, client); got != before {
		t.Errorf("rows %v, were %v", got, before)
	}
	client.GetJSON(entryPath(entry["id"])).AssertOK().AssertJSONPath("count", 1).AssertJSONPath("updatedAt", "2027-03-04T05:06:07Z")
	client.GetJSON(entryPath(entry["id"]) + "?locale=nl").AssertStatus(404)
}

func TestAnUpdateJudgesTheCallerByTheEntrysOwnerBeforeItLooksAtTheBody(t *testing.T) {
	client := seededClient(t)
	others := createdBy(t, client, adminSecret)
	own := createdBy(t, client, authorSecret)
	const garbage = `{not json`

	// The author's two tokens share its entries; edit_others is the admin's alone.
	patch(as(client, authorSecret), own["id"], `{"data":{"count":2}}`).AssertOK()
	patch(as(client, authorSecondSecret), own["id"], `{"data":{"count":3}}`).AssertOK()
	patch(as(client, adminSecret), own["id"], `{"data":{"count":4}}`).AssertOK()
	patch(as(client, authorSecret), others["id"], garbage).AssertStatus(403)
	patch(as(client, authorSecondSecret), others["id"], `{"data":{"count":5}}`).AssertStatus(403)
	patch(as(client, drafterSecret), others["id"], garbage).AssertStatus(403)
	patch(as(client, viewerSecret), others["id"], garbage).AssertStatus(403)
	patch(client, others["id"], garbage).AssertStatus(401)
	patch(as(client, "mst_nope"), others["id"], garbage).AssertStatus(401)
	as(client, adminSecret).GetJSON(entryPath(others["id"])).AssertOK().AssertJSONPath("count", 1)
}

func TestAnEntryWithNoOwnerIsAnotherAccountsToEveryAccount(t *testing.T) {
	client := seededClient(t)
	entry := createdBy(t, client, authorSecret)
	if _, err := db.Table("sample").Where("id", "=", entry["id"]).Update(client.Context(), db.Values{"owner_id": nil}); err != nil {
		t.Fatal(err)
	}

	patch(as(client, authorSecret), entry["id"], `{"data":{"count":2}}`).AssertStatus(403)
	as(client, authorSecret).DeleteJSON(entryPath(entry["id"])).AssertStatus(403)
	patch(as(client, adminSecret), entry["id"], `{"data":{"count":2}}`).AssertOK()
}

func TestADeleteNeedsDeleteAndNothingElse(t *testing.T) {
	client := seededClient(t)
	entry := createdBy(t, client, authorSecret)
	others := createdBy(t, client, adminSecret)

	client.DeleteJSON(entryPath(entry["id"])).AssertStatus(401)
	as(client, viewerSecret).DeleteJSON(entryPath(entry["id"])).AssertStatus(403)
	as(client, drafterSecret).DeleteJSON(entryPath(entry["id"])).AssertStatus(403)
	as(client, authorSecret).DeleteJSON(entryPath(others["id"])).AssertStatus(403)
	as(client, authorSecondSecret).DeleteJSON(entryPath(entry["id"])).AssertStatus(204)
	as(client, adminSecret).DeleteJSON(entryPath(others["id"])).AssertStatus(204)
}

func TestATrashedEntryIsGoneEverywhereAndStaysGone(t *testing.T) {
	client := writer(t)
	entry := createdBy(t, client, adminSecret)
	listing := samples + "?perPage=100&where=" + `{"id":` + toString(entry["id"]) + `}`

	client.DeleteJSON(entryPath(entry["id"])+"?locale=nl", map[string]any{"locale": "en"}).AssertStatus(204)

	for _, locale := range []string{"en", "nl"} {
		client.GetJSON(entryPath(entry["id"]) + "?locale=" + locale).AssertStatus(404)
		client.GetJSON(listing+"&locale="+locale).AssertOK().AssertJSONPath("meta.total", 0)
	}
	client.DeleteJSON(entryPath(entry["id"])).AssertStatus(404)
	patch(client, entry["id"], `{"data":{"count":9}}`).AssertStatus(404)
	patch(client, entry["id"], `{"data":{"title":"Nope"},"locale":"nl"}`).AssertStatus(404)
	client.GetJSON(entryPath(entry["id"])).AssertStatus(404)
}

func TestAnIDPastSixtyFourBitsOrNotWholeIsNotFoundNeverAnError(t *testing.T) {
	client := writer(t)

	for _, id := range []string{"0", "9223372036854775807", "9223372036854775808", "18446744073709551616", "99999999999999999999999999"} {
		patch(client, id, `{"data":{"count":1}}`).AssertStatus(404)
		client.DeleteJSON(entryPath(id)).AssertStatus(404)
		as(client, viewerSecret).DeleteJSON(entryPath(id)).AssertStatus(404)
	}
	for _, id := range []string{"abc", "-1", "1.5", "1e2", "%2B1"} {
		patch(client, id, `{"data":{"count":1}}`).AssertStatus(404)
		client.DeleteJSON(entryPath(id)).AssertStatus(404)
	}
}

func TestAnEntryNotInTheDefaultLocaleIsNotFoundToAnUpdateThatNamesNone(t *testing.T) {
	client := seededClient(t)
	entry := created(t, as(client, adminSecret), `{"data":{"title":"Een"},"locale":"nl"}`)

	for _, secret := range []string{adminSecret, viewerSecret} {
		patch(as(client, secret), entry["id"], `{"data":{"title":"One"}}`).AssertStatus(404)
		patch(as(client, secret), entry["id"], `{"data":{"title":"One"},"locale":null}`).AssertStatus(404)
		patch(as(client, secret), entry["id"], `{"data":{"title":"One"},"locale":" "}`).AssertStatus(404)
	}
	patch(as(client, viewerSecret), entry["id"], `{"data":{"title":"One"},"locale":"en"}`).AssertStatus(403)
	patch(client, entry["id"], `{"data":{"title":"One"},"locale":"en"}`).AssertStatus(401)
	patch(as(client, adminSecret), entry["id"], `{"data":{"title":"One"},"locale":"en"}`).AssertOK()
}

func TestABodyThatCannotBeReadNamesNoLocaleSoItIsThatNotFoundToo(t *testing.T) {
	client := seededClient(t)
	dutchOnly := created(t, as(client, adminSecret), `{"data":{"title":"Een"},"locale":"nl"}`)
	inBoth := createdBy(t, client, adminSecret)

	for _, body := range []string{``, `{not json`, `[]`, `{}`, `{"data":5}`, `{"data":{},"locale":" "}`, `{"locale":"\ud800"}`, `{"locale":"nl","locale":"nl"}`} {
		for _, secret := range []string{viewerSecret, authorSecret, adminSecret} {
			patch(as(client, secret), dutchOnly["id"], body).AssertStatus(404)
		}
		patch(as(client, viewerSecret), inBoth["id"], body).AssertStatus(403)
	}
	for _, request := range []*webtest.Response{
		as(client, viewerSecret).PatchBody(entryPath(dutchOnly["id"]), "text/plain", []byte(`{"data":{"title":"x"}}`)),
		as(client, viewerSecret).PatchBody(entryPath(dutchOnly["id"]), "application/json", []byte(strings.Repeat(" ", 2<<20))),
	} {
		request.AssertStatus(404)
	}
	// Nobody on a type that is not public is told nothing about the entry.
	client.PatchBody(entryPath(dutchOnly["id"]), "application/json", []byte(`{"data":{}}`)).AssertStatus(401)
	// A locale that is named, even a bad one, is not that 404.
	for _, locale := range []string{`"de"`, `5`} {
		patch(as(client, viewerSecret), dutchOnly["id"], `{"data":{"title":"x"},"locale":`+locale+`}`).AssertStatus(403)
	}
}

func TestAnUpdateTakesABodyOfOneMiBAndNoMoreAfterItJudgesTheCaller(t *testing.T) {
	client := seededClient(t)
	entry := createdBy(t, client, adminSecret)
	exactly := `{"data":{"count":2},"x":"` + strings.Repeat("a", 1<<20-len(`{"data":{"count":2},"x":""}`)) + `"}`
	tooLarge := exactly + " "

	patch(as(client, adminSecret), entry["id"], exactly).AssertOK()
	patch(as(client, adminSecret), entry["id"], tooLarge).AssertStatus(413)
	patch(as(client, viewerSecret), entry["id"], tooLarge).AssertStatus(403)
	patch(client, entry["id"], tooLarge).AssertStatus(401)
}

func TestADeleteReadsNoBodyAndNoQuery(t *testing.T) {
	client := writer(t)
	entry := created(t, client, `{"data":{"title":"One"}}`)

	client.DeleteJSON(entryPath(entry["id"])+"?locale=de&where=%zz", map[string]any{"data": 1}).AssertStatus(204)
}

func TestAPathNoRouteHasIsNotFoundWhateverTheBody(t *testing.T) {
	client := seededClient(t)

	for _, path := range []string{samples + "/1/extra", "/api/mainstay/nothing/here"} {
		client.PatchBody(path, "application/json", []byte(`{not json`)).AssertStatus(404)
		client.PostBody(path, "application/json", []byte(`{not json`)).AssertStatus(404)
		as(client, adminSecret).DeleteJSON(path).AssertStatus(404)
	}
}

func TestADeleteNeverReadsItsBody(t *testing.T) {
	client := writer(t)
	bodies := map[string]io.Reader{
		"malformed":  strings.NewReader(`{not json`),
		"too large":  strings.NewReader(strings.Repeat("x", 2<<20)),
		"unreadable": iotest.ErrReader(errors.New("the body was read")),
	}

	for name, body := range bodies {
		entry := created(t, client, `{"data":{"title":"One"}}`)
		request := httptest.NewRequest(http.MethodDelete, entryPath(entry["id"]), body)
		request.Header.Set("Content-Type", "application/json")

		if status := client.Do(request).Status; status != http.StatusNoContent {
			t.Errorf("a delete with a %s body answered %d, want 204", name, status)
		}
	}
}

func TestACreateRecordsItsAccountAsTheOwner(t *testing.T) {
	client := seededClient(t)
	entry := createdBy(t, client, authorSecret)

	owner, err := db.Table("mainstay_users").Where("email", "=", "author@example.test").Value[int64](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}
	stored, err := db.Table("sample").Where("id", "=", entry["id"]).Value[int64](client.Context(), "owner_id")
	if err != nil || stored != owner {
		t.Fatalf("owner %v, want %v, %v", stored, owner, err)
	}
}
