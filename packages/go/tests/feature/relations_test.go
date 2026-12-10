package feature_test

import (
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/content"
	"mainstay/tests"
)

// More than a statement of any of the databases takes as parameters.
const longList = 70_000

// idList is count ids from first on as a JSON list.
func idList(first int64, count int) string {
	ids := make([]string, count)
	for index := range ids {
		ids[index] = strconv.FormatInt(first+int64(index), 10)
	}

	return "[" + strings.Join(ids, ",") + "]"
}

// refList is count writers from first on as a list column holds them.
func refList(t *testing.T, first int64, count int) string {
	t.Helper()
	refs := make([]content.Ref, count)
	for index := range refs {
		refs[index] = content.Ref{Type: "writer", ID: first + int64(index)}
	}
	encoded, err := json.Marshal(refs)
	if err != nil {
		t.Fatal(err)
	}

	return string(encoded)
}

func send(client *laraveltest.Client, method, path, body string, status int) string {
	response := client.PostBody(apiRoot+path, "application/json", []byte(body))
	if method == "PATCH" {
		response = client.PatchBody(apiRoot+path, "application/json", []byte(body))
	}

	return response.AssertStatus(status).Body
}

// writtenID creates an entry and returns its id.
func writtenID(t *testing.T, client *laraveltest.Client, path, body string) int64 {
	t.Helper()
	var payload struct{ ID int64 }
	if err := json.Unmarshal([]byte(send(client, "POST", path, body, 201)), &payload); err != nil {
		t.Fatal(err)
	}

	return payload.ID
}

func TestACreateCannotNameTheEntryItIsAboutToBe(t *testing.T) {
	client := writer(t)
	first := writtenID(t, client, "/entries/writer", `{"data":{"title":"a"}}`)

	refused := send(client, "POST", "/entries/writer", fmt.Sprintf(`{"data":{"title":"b","mentor":%d}}`, first+1), 422)
	if !strings.Contains(refused, `"mentor"`) {
		t.Error(refused)
	}
}

func TestAReadsQueriesDoNotGrowWithItsReferences(t *testing.T) {
	var queries []string
	client := seeded(t, tests.NewListening(t, func(_ context.Context, query db.ExecutedQuery) {
		queries = append(queries, query.SQL)
	})).WithHeader("Authorization", "Bearer "+adminSecret)

	first := writtenID(t, client, "/entries/writer", `{"data":{"title":"a"}}`)
	writers := []string{strconv.FormatInt(first, 10)}
	for range 20 {
		writers = append(writers, strconv.FormatInt(writtenID(t, client, "/entries/writer",
			fmt.Sprintf(`{"data":{"title":"b","mentor":%d}}`, first)), 10))
	}
	few := writtenID(t, client, "/entries/tale", fmt.Sprintf(`{"data":{"title":"few","editors":[%d]}}`, first))
	many := writtenID(t, client, "/entries/tale",
		fmt.Sprintf(`{"data":{"title":"many","editors":[%s],"source":%d}}`, strings.Join(writers, ","), first))

	count := func(id int64) int {
		queries = nil
		client.GetJSON(apiRoot + "/entries/tale/" + strconv.FormatInt(id, 10) + "?depth=3").AssertOK()

		return len(queries)
	}
	// The entry with one writer names one level less: its writer has no mentor.
	if one, all := count(few), count(many); all > one+2 {
		t.Errorf("%d queries for one reference and %d for %d: %q", one, all, len(writers), queries)
	}

	queries = nil
	client.GetJSON(apiRoot + "/entries/tale?depth=3").AssertOK()
	if len(queries) > 8 {
		t.Errorf("%d queries to list two entries to depth 3: %q", len(queries), queries)
	}
}

func TestAListLongerThanAStatementTakesParametersIsWrittenAndRead(t *testing.T) {
	client := writer(t)
	first := writtenID(t, client, "/entries/writer", `{"data":{"title":"a"}}`)
	tale := writtenID(t, client, "/entries/tale", fmt.Sprintf(`{"data":{"title":"t","editors":[%d]}}`, first))
	path := "/entries/tale/" + strconv.FormatInt(tale, 10)

	// Only the first writer is there, so the check looks for every id and finds one.
	for _, method := range []string{"POST", "PATCH"} {
		at := map[string]string{"POST": "/entries/tale", "PATCH": path}[method]
		refused := send(client, method, at, `{"data":{"title":"t","editors":`+idList(first, longList)+`}}`, 422)
		if !strings.Contains(refused, fmt.Sprintf("editors names writer %d, which is not there", first+1)) {
			t.Errorf("%s: %s", method, refused)
		}
	}

	if _, err := db.Table("tale").Where("id", "=", tale).Update(client.Context(), db.Values{"editors": refList(t, first, longList)}); err != nil {
		t.Fatal(err)
	}
	read := client.GetJSON(apiRoot + path).AssertOK().Body
	if !strings.Contains(read, `"title":"a"`) || !strings.Contains(read, strconv.FormatInt(first+longList-1, 10)) {
		t.Errorf("the list was not read whole: %.200s", read)
	}
	// What the entry holds is written back without a look.
	send(client, "PATCH", path, `{"data":{"editors":`+idList(first, longList)+`}}`, 200)
}

func TestAnInternalRelationIsNeitherServedNorFollowedForWhoMayNotSeeIt(t *testing.T) {
	var queries []string
	client := seeded(t, tests.NewListening(t, func(_ context.Context, query db.ExecutedQuery) {
		queries = append(queries, query.SQL)
	}))
	admin := client.WithHeader("Authorization", "Bearer "+adminSecret)
	writer := writtenID(t, admin, "/entries/writer", `{"data":{"title":"hidden source"}}`)
	tale := writtenID(t, admin, "/entries/tale", fmt.Sprintf(`{"data":{"title":"t","source":%d}}`, writer))

	queries = nil
	read := client.GetJSON(apiRoot + "/entries/tale/" + strconv.FormatInt(tale, 10)).AssertOK().Body

	if strings.Contains(read, "source") {
		t.Errorf("the internal relation was served: %s", read)
	}
	if len(queries) != 1 {
		t.Errorf("want the entry's query alone: %q", queries)
	}
}

func TestALocalizedReferenceIsHeldOnlyInTheLocaleItIsWrittenIn(t *testing.T) {
	client := writer(t)
	first := writtenID(t, client, "/entries/writer", `{"data":{"title":"a"}}`)
	second := writtenID(t, client, "/entries/writer", `{"data":{"title":"b"}}`)
	put := func(lead int64, locale string, status int) {
		t.Helper()
		client.PutBody(apiRoot+"/globals/vault", "application/json",
			fmt.Appendf(nil, `{"data":{"lead":%d},"locale":%q}`, lead, locale)).AssertStatus(status)
	}
	// Decoded, since the order of an answer's keys is not fixed.
	dutch := func() (read map[string]any) {
		t.Helper()
		if err := json.Unmarshal([]byte(client.GetJSON(apiRoot+"/globals/vault?locale=nl").AssertOK().Body), &read); err != nil {
			t.Fatal(err)
		}

		return read
	}
	put(first, "en", 200)
	put(second, "nl", 200)
	client.DeleteJSON(apiRoot + "/entries/writer/" + strconv.FormatInt(first, 10)).AssertStatus(204)

	before := dutch()
	put(first, "nl", 422)
	if after := dutch(); !maps.Equal(after, before) {
		t.Errorf("the refused write changed the global from %v to %v", before, after)
	}
	put(first, "en", 200)
}
