package feature_test

import (
	"fmt"
	"strings"
	"testing"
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
