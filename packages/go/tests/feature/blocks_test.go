package feature_test

import (
	"context"
	"encoding/json"
	"fmt"
	"reflect"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/tests"
)

const layouts = "/entries/layout"

func panel(id, data string, inside ...string) string {
	node := `{"type":"block","attrs":{"id":"` + id + `","type":"panel","data":{` + data + `}}`
	if len(inside) > 0 {
		node += `,"content":[` + strings.Join(inside, ",") + `]`
	}

	return node + `}`
}

func layout(nodes ...string) string {
	return `{"data":{"title":"t","content":{"type":"doc","content":[` + strings.Join(nodes, ",") + `]}}}`
}

func TestTextInAndAroundABlockIsStoredByteForByte(t *testing.T) {
	client := writer(t)
	const paragraph = `{ "content" : [ {"text":" aA  ","type":"text"} ], "type":"paragraph" }`

	id := writtenID(t, client, layouts, layout(paragraph, panel(" a ", `"note":"  n  "`, paragraph)))

	stored, err := db.Table("layout_locales").Where("parent_id", "=", id).Pluck[string](client.Context(), "content")
	if err != nil {
		t.Fatal(err)
	}
	want := `{"type":"doc","content":[` + paragraph + `,{"type":"block","attrs":{"id":"a","type":"panel","data":{"note":"n","writer":null,"picture":null,"body":null}},"content":[` + paragraph + `]}]}`
	if stored[0] != want {
		t.Errorf("stored %s, want %s", stored[0], want)
	}
}

func TestAnIDStoredTwiceReadsAndOnlyAContentLeftOutIsRefusedForIt(t *testing.T) {
	client := writer(t)
	id := writtenID(t, client, layouts, layout(panel("a", "")))
	path := layouts + "/" + strconv.FormatInt(id, 10)
	twice := `{"type":"doc","content":[` + panel("a", "") + `,` + panel("b", "", panel("a", "")) + `]}`
	if _, err := db.Table("layout_locales").Where("parent_id", "=", id).Update(client.Context(), db.Values{"content": twice}); err != nil {
		t.Fatal(err)
	}

	read := client.GetJSON(apiRoot + path).AssertOK().Body
	if found := strings.Count(read, `"id":"a"`); found != 1 {
		t.Errorf("%d blocks read the id stored twice: %s", found, read)
	}
	for _, refused := range []string{
		send(client, "PATCH", path, `{"data":{"title":"u"}}`, 422),
		send(client, "POST", "/drafts", fmt.Sprintf(`{"type":"layout","entry":%d,"data":{"title":"u"}}`, id), 422),
	} {
		if !strings.Contains(refused, `"content"`) {
			t.Error(refused)
		}
	}
	// A content the draft holds does not stand in for the one stored.
	send(client, "POST", "/drafts", fmt.Sprintf(`{"type":"layout","entry":%d,"data":{"content":{"type":"doc","content":[%s]}}}`, id, panel("z", "")), 200)
	send(client, "POST", "/drafts", fmt.Sprintf(`{"type":"layout","entry":%d,"data":{"title":"u"}}`, id), 422)
	send(client, "PATCH", path, `{"data":{"content":{"type":"doc","content":[`+panel("a", "")+`]}}}`, 200)
	send(client, "PATCH", path, `{"data":{"title":"u"}}`, 200)
}

func TestAStoredValueNoWriteTakesNowReadsAndOneOfAnotherKindReadsAsNull(t *testing.T) {
	client := writer(t)
	id := writtenID(t, client, layouts, layout(panel("a", "")))
	stored := `{"type":"doc","content":[` + panel("a", `"note":"`+strings.Repeat("x", 300)+`","writer":"nobody","gone":1`) + `,` + panel(strings.Repeat("i", 300), "") + `]}`
	if _, err := db.Table("layout_locales").Where("parent_id", "=", id).Update(client.Context(), db.Values{"content": stored}); err != nil {
		t.Fatal(err)
	}

	read := client.GetJSON(apiRoot + layouts + "/" + strconv.FormatInt(id, 10)).AssertOK().Body
	for _, want := range []string{strings.Repeat("x", 300), `"writer":null`, `"picture":null`} {
		if !strings.Contains(read, want) {
			t.Errorf("no %s in %s", want, read)
		}
	}
	// An id longer than a write takes is replaced, so the read can be written back.
	if strings.Contains(read, "gone") || strings.Contains(read, strings.Repeat("i", 256)) {
		t.Error(read)
	}
}

func TestAReadsQueriesDoNotGrowWithItsBlocks(t *testing.T) {
	var queries []string
	client := seeded(t, tests.NewListening(t, func(_ context.Context, query db.ExecutedQuery) {
		queries = append(queries, query.SQL)
	})).WithHeader("Authorization", "Bearer "+adminSecret)

	write := func(count int) string {
		panels := make([]string, count)
		for index := range panels {
			writer := writtenID(t, client, "/entries/writer", `{"data":{"title":"a"}}`)
			panels[index] = panel("", fmt.Sprintf(`"writer":%d`, writer))
		}

		return layouts + "/" + strconv.FormatInt(writtenID(t, client, layouts, layout(panels...)), 10)
	}
	count := func(path string) int {
		queries = nil
		client.GetJSON(apiRoot + path).AssertOK()

		return len(queries)
	}
	if one, many := count(write(1)), count(write(20)); one != many {
		t.Errorf("%d queries for one block and %d for twenty: %q", one, many, queries)
	}
}

// onlyID is the id of the one row of a table.
func onlyID(t *testing.T, client *laraveltest.Client, table string) int64 {
	t.Helper()
	ids, err := db.Table(table).Pluck[int64](client.Context(), "id")
	if err != nil || len(ids) != 1 {
		t.Fatal(ids, err)
	}

	return ids[0]
}

// Documents as deep as any and blocks as deep as any are taken, saved as a
// draft, published and answered, one embedding the other.
func TestTheDeepestContentIsAnsweredAndADeeperOneRefused(t *testing.T) {
	client := writer(t)
	// 4500 nodes with the root and the paragraph.
	quoted := strings.Repeat(`{"type":"blockquote","content":[`, 4498) + `{"type":"paragraph"}` + strings.Repeat(`]}`, 4498)
	deep := writtenID(t, client, "/entries/writer", `{"data":{"title":"a","content":{"type":"doc","content":[`+quoted+`]}}}`)

	// A content of n panels in each other is 2n+3 levels deep.
	nested := func(panels int) string {
		node := panel("", fmt.Sprintf(`"writer":%d`, deep))
		for range panels - 1 {
			node = panel("", "", node)
		}

		return layout(node)
	}
	// An answer this deep is past what the test's own JSON reader takes.
	send(client, "POST", layouts, nested(1022), 201)
	id := onlyID(t, client, "layout")
	read := client.GetJSON(apiRoot + layouts + "/" + strconv.FormatInt(id, 10) + "?depth=3").AssertOK().Body
	if !strings.Contains(read, quoted) {
		t.Errorf("no document in %d bytes", len(read))
	}
	client.GetJSON(apiRoot + layouts + "?depth=3").AssertOK()

	content := strings.TrimSuffix(strings.TrimPrefix(nested(1022), `{"data":{"title":"t",`), `}}`)
	send(client, "POST", "/drafts", fmt.Sprintf(`{"type":"layout","entry":%d,"data":{"title":"u",%s}}`, id, content), 200)
	send(client, "POST", "/drafts/"+strconv.FormatInt(onlyID(t, client, "mainstay_drafts"), 10)+"/publish", "", 200)

	send(client, "POST", layouts, nested(1023), 422)
	send(client, "POST", layouts, layout(strings.Repeat(`{"type":"block","content":[`, 10_000)+strings.Repeat(`]}`, 10_000)), 422)
}

func TestABlocksDataMayBeNoneAndItsMarksAreAnsweredBack(t *testing.T) {
	client := writer(t)
	for _, data := range []string{`null`, `[]`, `"  "`} {
		written := send(client, "POST", layouts, layout(`{"type":"block","attrs":{"type":"panel","data":`+data+`},"marks":[]}`), 201)
		for _, want := range []string{`"note":null`, `"marks":[]`} {
			if !strings.Contains(written, want) {
				t.Errorf("data %s: no %s in %s", data, want, written)
			}
		}
	}
}

// A database edited by hand may hold what no write stores, and a read answers it.
func TestContentStoredPastWhatTheEncoderAnswersReadsAsNull(t *testing.T) {
	client := writer(t)
	send(client, "POST", layouts, layout(panel("", "")), 201)
	address := apiRoot + layouts + "/" + strconv.FormatInt(onlyID(t, client, "layout"), 10)

	columns := func(levels int) string {
		return `{"type":"doc","content":[` + strings.Repeat(`{"type":"block","attrs":{"type":"panel","data":{}},"content":[`, levels) +
			strings.Repeat(`]}`, levels) + `]}`
	}
	// The last is no JSON at all.
	for stored, answered := range map[string]string{columns(3000): `"note":null`, columns(6000): `"content":null`, `{not json`: `"content":null`, `42`: `"content":null`} {
		if _, err := db.Table("layout_locales").Update(client.Context(), db.Values{"content": stored}); err != nil {
			t.Fatal(err)
		}
		if read := client.GetJSON(address).AssertOK().Body; !strings.Contains(read, answered) {
			t.Errorf("no %s for %d bytes stored", answered, len(stored))
		}
	}
}

// notDocuments is text a rich text column may hold that is no document, as no
// write stores it.
var notDocuments = []string{`42`, `"x"`, `[]`, `{not json`, ``, `{}`, `{"a":1}`, `{"type":"paragraph","content":[]}`, `{"type":"doc"}`, `{"type":"doc","content":5}`}

func TestWhatIsNoDocumentOrNoBlockReadsAsAWriteWouldHaveMadeIt(t *testing.T) {
	client := writer(t)
	id := writtenID(t, client, layouts, layout(panel("a", "")))
	address := apiRoot + layouts + "/" + strconv.FormatInt(id, 10)
	store := func(stored string) {
		t.Helper()
		if _, err := db.Table("layout_locales").Where("parent_id", "=", id).Update(client.Context(), db.Values{"content": stored}); err != nil {
			t.Fatal(err)
		}
	}

	// A lone surrogate, which PHP and Rust do not parse either.
	for _, stored := range append(notDocuments, `{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"\udc00"}]}]}`) {
		store(stored)
		client.GetJSON(address).AssertOK().AssertJSONPath("content", nil)
		client.GetJSON(apiRoot+layouts).AssertOK().AssertJSONPath("data.0.content", nil)
	}

	const kept = `{"type":"doc","content":[{"type":"block","attrs":{"data":{"body":null,"note":null,"picture":null,"writer":null},"id":"kept","type":"panel"}}]}`
	for _, stored := range []string{
		// A rich text field holding no document, and data that is no object.
		`{"type":"doc","content":[` + panel("kept", `"body":42`) + `]}`,
		`{"type":"doc","content":[` + panel("kept", `"body":{"type":"paragraph"}`) + `]}`,
		`{"type":"doc","content":[{"type":"block","attrs":{"id":"kept","type":"panel","data":5}}]}`,
		`{"type":"doc","content":[{"type":"block","attrs":{"id":"kept","type":"panel","data":"x"}}]}`,
		// A type with spaces around it names no block.
		`{"type":"doc","content":[` + panel("kept", "") + `,{"type":"block","attrs":{"id":"b","type":" panel ","data":{}}}]}`,
		// A member named twice is the last, as everywhere, the undeclared key in it dropped.
		`{"type":"doc","content":[{"type":"block","attrs":{"id":"a","type":"panel","data":{"note":"n"}},"attrs":{"id":"kept","type":"panel","data":{"undeclared":1}}}]}`,
	} {
		store(stored)
		// Decoded, since the order of an answer's keys is not fixed.
		var read, want struct{ Content any }
		if err := json.Unmarshal([]byte(client.GetJSON(address).AssertOK().Body), &read); err != nil {
			t.Fatal(err)
		}
		if err := json.Unmarshal([]byte(`{"content":`+kept+`}`), &want); err != nil {
			t.Fatal(err)
		}
		if !reflect.DeepEqual(read, want) {
			t.Errorf("stored %s, read %v", stored, read.Content)
		}
	}

	// An id that is no string is a new one.
	store(`{"type":"doc","content":[{"type":"block","attrs":{"id":5,"type":"panel","data":{}}}]}`)
	var read struct {
		Content struct {
			Content []struct{ Attrs struct{ ID string } }
		}
	}
	if err := json.Unmarshal([]byte(client.GetJSON(address).AssertOK().Body), &read); err != nil {
		t.Fatal(err)
	}
	if blocks := read.Content.Content; len(blocks) != 1 || blocks[0].Attrs.ID == "" {
		t.Errorf("read %+v", read)
	}
}
