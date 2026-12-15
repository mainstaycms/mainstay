package feature_test

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"

	"go.laravel.com/db"
)

// The databases' JSON types would reorder these members, rewrite these numbers
// or refuse this NUL.
const asWritten = `{"type":"doc","content":[{"content":[{"marks":[{"type":"em"},{"attrs":{"href":"/x?a=1&b=2"},"type":"link"}],"type":"text","text":" a\u0000b\u001f 😀 "}],"type":"paragraph"},{"type":"ordered_list","attrs":{"order":-9223372036854775808},"content":[{"type":"list_item","content":[{"type":"paragraph"}]}]}]}`

func TestADocumentIsStoredAndAnsweredAsWritten(t *testing.T) {
	client := writer(t)

	response := postJSON(client, `{"data":{"title":"t","content":`+asWritten+`}}`).AssertStatus(201)
	read := client.GetJSON(entryPath(payloadOf(t, response)["id"])).AssertOK()

	// The encoder writes a string's characters its own way, never a member's
	// place or a number's digits.
	const kept = `{"content":[{"marks":[{"type":"em"},{"attrs":{"href":"/x?a=1&b=2"},"type":"link"}],"type":"text","text":" a\u0000b\u001f 😀 "}],"type":"paragraph"},{"type":"ordered_list","attrs":{"order":-9223372036854775808}`
	for _, body := range []string{string(response.Body), string(read.Body)} {
		if !strings.Contains(body, kept) {
			t.Errorf("the document came back changed: %s", body)
		}
	}
}

func TestLargeDocumentsAreListedUnderEverySort(t *testing.T) {
	client := writer(t)
	large := `{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"` + strings.Repeat("x", 900_000) + `"}]}]}`
	for number := range 3 {
		postJSON(client, fmt.Sprintf(`{"data":{"title":"t%d","content":%s,"notes":"n"}}`, number, large)).AssertStatus(201)
	}

	for _, query := range []string{"", "?sort=-title", "?sort=notes,-id", "?sort=createdAt&perPage=100"} {
		client.GetJSON(samples+query).AssertOK().AssertJSONPath("meta.total", 3).AssertJSONCount("data", 3)
	}
	client.GetJSON(samples+"?sort=-title&perPage=2&page=2").AssertOK().AssertJSONPath("data.0.title", "t0").AssertJSONCount("data", 1)
}

func TestARefusedDocumentStoresNothingAndIsNoKeyToFilterOrSortBy(t *testing.T) {
	client := writer(t)

	refused := postJSON(client, `{"data":{"title":"t","content":{"type":"doc","content":[{"type":"script"}]}}}`).AssertStatus(422)
	if !strings.Contains(string(refused.Body), `"errors":{"content":`) {
		t.Errorf("body %s, want the fault on content", refused.Body)
	}
	if counted := rows(t, client); counted != [2]int{} {
		t.Errorf("rows %v, want none", counted)
	}

	for _, query := range []string{"?sort=content", "?sort=-content", `?where={"content":null}`, `?where={"content":{"!=":null}}`} {
		client.GetJSON(samples + query).AssertStatus(422)
	}
}

func TestAStoredValueThatIsNoDocumentReadsAsNullWhereverItIsRead(t *testing.T) {
	client := writer(t)
	const document = `{"type":"doc","content":[{"type":"paragraph"}]}`
	id := writtenID(t, client, "/entries/sample", `{"data":{"title":"t","content":`+document+`}}`)
	other := writtenID(t, client, "/entries/sample", `{"data":{"title":"u","content":`+document+`}}`)
	mentor := writtenID(t, client, "/entries/writer", `{"data":{"title":"m"}}`)
	pupil := writtenID(t, client, "/entries/writer", fmt.Sprintf(`{"data":{"title":"p","mentor":%d}}`, mentor))
	mood := writtenID(t, client, "/entries/mood", `{"data":{"title":"m"}}`)
	client.PutBody(apiRoot+"/globals/vault", "application/json", []byte(`{"data":{"body":`+document+`},"locale":"en"}`)).AssertOK()
	var draft struct{ ID int64 }
	if err := json.Unmarshal([]byte(send(client, "POST", "/drafts", fmt.Sprintf(`{"type":"sample","entry":%d,"data":{"title":"d"}}`, id), 200)), &draft); err != nil {
		t.Fatal(err)
	}
	update := func(table, column string, parent int64, stored string) {
		t.Helper()
		query := db.Table(table)
		if parent != 0 {
			query = query.Where("parent_id", "=", parent)
		}
		if _, err := query.Update(client.Context(), db.Values{column: stored}); err != nil {
			t.Fatal(err)
		}
	}

	for _, stored := range notDocuments {
		update("sample_locales", "content", id, stored)
		update("writer_locales", "content", mentor, stored)
		update("mood_locales", "content", mood, stored)
		update("vault_locales", "body", 0, stored)
		held, err := json.Marshal(map[string]any{"shared": map[string]string{}, "locales": map[string]any{"en": map[string]string{"content": stored}}})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := db.Table("mainstay_drafts").Where("id", "=", draft.ID).Update(client.Context(), db.Values{"changes": string(held)}); err != nil {
			t.Fatal(err)
		}

		client.GetJSON(entryPath(id)).AssertOK().AssertJSONPath("content", nil)
		client.GetJSON(samples).AssertOK().AssertJSONPath("data.0.content", nil).AssertJSONPath("data.1.content.type", "doc")
		client.GetJSON(fmt.Sprintf("%s/entries/writer/%d?depth=1", apiRoot, pupil)).AssertOK().AssertJSONPath("mentor.content", nil)
		client.GetJSON(fmt.Sprintf("%s/entries/mood/%d", apiRoot, mood)).AssertOK().AssertJSONPath("content", nil)
		client.GetJSON(apiRoot+"/globals/vault").AssertOK().AssertJSONPath("body", nil)
		client.GetJSON(fmt.Sprintf("%s/drafts/%d?locale=en", apiRoot, draft.ID)).AssertOK().AssertJSONPath("entry.content", nil)
	}

	client.GetJSON(entryPath(other)).AssertOK().AssertJSONPath("content.type", "doc")
}
