package feature_test

import (
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/tests"
)

const mcpEndpoint = apiRoot + "/mcp"

func mcpClient(t *testing.T, secret string) *laraveltest.Client {
	t.Helper()

	return asCaller(seededClient(t), secret)
}

// asCaller is the client sending what an MCP client does, as the token holding
// the secret, or as nobody. A test that sends as several callers seeds once: a
// second seed would wait on the first one's transaction.
func asCaller(client *laraveltest.Client, secret string) *laraveltest.Client {
	client = client.WithHeader("Accept", "application/json, text/event-stream")
	if secret == "" {
		return client
	}

	return client.WithHeader("Authorization", "Bearer "+secret)
}

func mcpPost(client *laraveltest.Client, body string) *webtest.Response {
	return client.PostBody(mcpEndpoint, "application/json", []byte(body))
}

// toolCall is the JSON-RPC result of a tools/call answered 200.
func toolCall(t *testing.T, client *laraveltest.Client, name, arguments string) map[string]any {
	t.Helper()
	response := mcpPost(client, `{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"`+name+`","arguments":`+arguments+`}}`).AssertOK()
	var answer struct {
		ID     int
		Result map[string]any
	}
	if err := json.Unmarshal([]byte(response.Body), &answer); err != nil {
		t.Fatal(err)
	}
	if answer.ID != 7 || answer.Result == nil {
		t.Fatalf("not a result: %s", response.Body)
	}

	return answer.Result
}

func sameJSON(t *testing.T, got any, want string) {
	t.Helper()
	encoded, err := json.Marshal(got)
	if err != nil {
		t.Fatal(err)
	}
	var wanted any
	if err := json.Unmarshal([]byte(want), &wanted); err != nil {
		t.Fatal(err)
	}
	reencoded, _ := json.Marshal(wanted)
	if string(encoded) != string(reencoded) {
		t.Errorf("tool answered\n%s\nthe route answered\n%s", encoded, reencoded)
	}
}

func TestAToolAnswersWhatItsRouteAnswersTheSameCaller(t *testing.T) {
	seeded := seededClient(t)
	for _, secret := range []string{"", "mst_FakeViewer", adminSecret} {
		client := asCaller(seeded, secret)
		for tool, route := range map[string][2]string{
			"get-entry":     {`{"type":"article","id":101,"depth":1}`, "/entries/article/101?depth=1"},
			"find-entries":  {`{"type":"article","sort":["-views","title"],"perPage":2,"locale":"nl"}`, "/entries/article?sort=-views,title&perPage=2&locale=nl"},
			"list-types":    {`{}`, "/types"},
			"get-global":    {`{"type":"footer"}`, "/globals/footer"},
			"describe-type": {`{"type":"memo"}`, "/types/memo"},
		} {
			result := toolCall(t, client, tool, route[0])
			rest := client.GetJSON(apiRoot + route[1])
			if rest.Status >= 400 {
				if result["isError"] != true || result["structuredContent"] != nil {
					t.Errorf("%s as %q: route answered %d, tool %v", tool, secret, rest.Status, result)
				}
				continue
			}
			want := rest.Body
			if tool == "list-types" {
				want = `{"types":` + gjsonData(t, want) + `}`
			}
			sameJSON(t, result["structuredContent"], want)
		}
	}
}

func gjsonData(t *testing.T, body string) string {
	t.Helper()
	var listed struct{ Data json.RawMessage }
	if err := json.Unmarshal([]byte(body), &listed); err != nil {
		t.Fatal(err)
	}

	return string(listed.Data)
}

func TestAWriteOverMCPIsStrippedAndStoredAsTheRouteDoes(t *testing.T) {
	client := mcpClient(t, adminSecret)

	result := toolCall(t, client, "create-entry", `{"type":"sample","data":{"title":"  Spaced  ","code":"   "}}`)
	if result["isError"] == true {
		t.Fatalf("refused: %v", result)
	}
	created := result["structuredContent"].(map[string]any)
	if created["title"] != "Spaced" || created["code"] != nil {
		t.Errorf("stored %v, want the title stripped and the blank code null", created)
	}
	client.GetJSON(samples+"/"+jsonID(created)).AssertOK().AssertJSONPath("title", "Spaced")
}

func jsonID(payload map[string]any) string {
	return strconv.Itoa(int(payload["id"].(float64)))
}

func TestAWriteTheRouteRefusesIsAResultAndWritesNothing(t *testing.T) {
	client := mcpClient(t, "mst_FakeViewer")
	before := rows(t, client)

	for _, arguments := range []string{`{"type":"sample","data":{"title":"x"}}`, `{"type":"nothing","data":{}}`, `{"type":"sample"}`, `{"type":["sample"],"data":{}}`} {
		result := toolCall(t, client, "create-entry", arguments)
		content, _ := result["content"].([]any)
		if result["isError"] != true || result["structuredContent"] != nil || len(content) == 0 {
			t.Errorf("%s: %v, want a refusal", arguments, result)
		}
	}
	if after := rows(t, client); after != before {
		t.Errorf("rows %v after refusals, were %v", after, before)
	}
}

func TestTheListingNamesOnlyTheTypesTheCallerMayRead(t *testing.T) {
	list := `{"jsonrpc":"2.0","id":1,"method":"tools/list"}`
	seeded := seededClient(t)
	nobody := mcpPost(asCaller(seeded, ""), list).AssertOK().Body
	admin := mcpPost(asCaller(seeded, adminSecret), list).AssertOK().Body

	for _, private := range []string{`"memo"`, `"vault"`, `"layout"`} {
		if strings.Contains(nobody, private) {
			t.Errorf("the listing to nobody names %s", private)
		}
		if !strings.Contains(admin, private) {
			t.Errorf("the listing to a token lacks %s", private)
		}
	}
	if strings.Count(nobody, `"inputSchema"`) != 14 {
		t.Errorf("nobody is listed %d tools, want 14", strings.Count(nobody, `"inputSchema"`))
	}
}

func TestATokenThatIsNotStoredIsRefusedBeforeTheBodyIsRead(t *testing.T) {
	client := mcpClient(t, "mst_nope")
	for _, body := range []string{`{nope`, ``, `[]`, `{"jsonrpc":"2.0","method":"notifications/initialized"}`} {
		mcpPost(client, body).AssertStatus(401).AssertHeader("WWW-Authenticate", "Bearer").AssertExactJSON(map[string]string{"message": "Unauthenticated."})
	}
}

func TestWhatIsNotOneRequestIsRefusedWithoutRunningAnything(t *testing.T) {
	client := mcpClient(t, adminSecret)
	before := rows(t, client)
	create := `{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create-entry","arguments":{"type":"sample","data":{"title":"x"}}}}`

	for body, code := range map[string]int{
		`[` + create + `]`: -32600, `5`: -32600, `null`: -32600, `"ping"`: -32600,
		`{"id":1,"method":"ping"}`: -32600, `{"jsonrpc":"2.0","id":{},"method":"ping"}`: -32600, `{"jsonrpc":"2.0","id":1,"method":5}`: -32600,
		``: -32700, `{"jsonrpc":`: -32700, `{"a":"\ud800"}`: -32700, create + ` ` + create: -32700,
		`{"jsonrpc":"2.0","id":1,"method":"ping","params":` + strings.Repeat("[", 1001) + strings.Repeat("]", 1001) + `}`: -32600,
	} {
		response := mcpPost(client, body).AssertStatus(400)
		var answer struct {
			ID    *int
			Error struct{ Code int }
		}
		if err := json.Unmarshal([]byte(response.Body), &answer); err != nil || answer.Error.Code != code {
			t.Errorf("%.40q: answered %s, want %d", body, response.Body, code)
		}
	}
	if after := rows(t, client); after != before {
		t.Errorf("rows %v after refusals, were %v", after, before)
	}
}

func TestANotificationIsAcceptedAndAMethodNobodyServesIsNotFound(t *testing.T) {
	client := mcpClient(t, "")
	mcpPost(client, `{"jsonrpc":"2.0","method":"tools/call","params":{"name":"create-entry"}}`).AssertStatus(202)
	mcpPost(client, `{"jsonrpc":"2.0","id":3,"method":"resources/read","params":[1]}`).AssertStatus(400)
	mcpPost(client, `{"jsonrpc":"2.0","id":3,"method":"resources/read"}`).AssertStatus(404).AssertJSONPath("error.code", -32601)
	client.GetJSON(mcpEndpoint).AssertStatus(405)
}

func TestABodyPastAMebibyteIsRefusedAndWritesNothing(t *testing.T) {
	client := mcpClient(t, adminSecret)
	before := rows(t, client)
	create := `{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create-entry","arguments":{"type":"sample","data":{"title":"x"}}}}`

	mcpPost(client, create[:len(create)-1]+strings.Repeat(" ", (1<<20)-len(create)+1)+"}").AssertStatus(413)
	mcpPost(client, create[:len(create)-1]+strings.Repeat(" ", (1<<20)-len(create))+"}").AssertOK()
	if after := rows(t, client); after[0] != before[0]+1 {
		t.Errorf("rows %v, want the body of exactly a mebibyte written and the longer one not", after)
	}
}

func TestPingAndInitializeOfA20260728RequestAreAnsweredAsTheInitializeFamilyDoes(t *testing.T) {
	client := mcpClient(t, "")
	for _, method := range []string{"ping", "initialize"} {
		body := `{"jsonrpc":"2.0","id":3,"method":"` + method + `","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}`
		modern := client.WithHeader("MCP-Protocol-Version", "2026-07-28").WithHeader("Mcp-Method", method)

		mcpPost(modern, body).AssertOK().AssertJSONPath("id", float64(3))
		mcpPost(client, body).AssertStatus(400).AssertJSONPath("error.code", float64(-32020))
	}
}

func TestABodyNotSentAsJSONIs415AndAnAcceptThatAsksForLessIsServed(t *testing.T) {
	ping := `{"jsonrpc":"2.0","id":1,"method":"ping"}`
	client := mcpClient(t, "")

	client.PostBody(mcpEndpoint, "text/plain", []byte(ping)).AssertStatus(415).AssertJSONPath("error.code", float64(-32600))
	for _, accept := range []string{"application/json", "*/*", "text/html", ""} {
		mcpPost(client.WithHeader("Accept", accept), ping).AssertOK().AssertHeader("Content-Type", "application/json")
	}
	mcpPost(client.WithHeader("Last-Event-ID", "1"), ping).AssertOK()
}

func TestAnIntegerPast64BitsIsRefusedByNameAndASortOfNonStringsIsRefused(t *testing.T) {
	client := mcpClient(t, adminSecret)

	for arguments, argument := range map[string]string{
		`{"type":"article","id":9223372036854775808}`:        "id:",
		`{"type":"article","id":-9223372036854775809}`:       "id:",
		`{"type":"article","sort":[1]}`:                      "sort:",
		`{"type":"article","sort":{}}`:                       "sort:",
		`{"type":"article","sort":[["title"]],"perPage":-1}`: "sort:",
	} {
		tool := "get-entry"
		if strings.Contains(arguments, "sort") {
			tool = "find-entries"
		}
		result := toolCall(t, client, tool, arguments)
		content, _ := result["content"].([]any)
		text, _ := content[0].(map[string]any)["text"].(string)
		if result["isError"] != true || !strings.HasPrefix(text, argument) {
			t.Errorf("%s: %v, want a refusal naming %s", arguments, result, argument)
		}
	}
	toolCall(t, client, "get-entry", `{"type":"article","id":101.0}`)
}

// routeAs is what the REST route answers a caller sending this request.
func routeAs(client *laraveltest.Client, method, path, body string) *webtest.Response {
	const json = "application/json"
	switch method {
	case "POST":
		return client.PostBody(apiRoot+path, json, []byte(body))
	case "PATCH":
		return client.PatchBody(apiRoot+path, json, []byte(body))
	case "PUT":
		return client.PutBody(apiRoot+path, json, []byte(body))
	case "DELETE":
		return client.DeleteJSON(apiRoot + path)
	}

	return client.GetJSON(apiRoot + path)
}

// sameAsRoute is the tool's result holding what the route answered: its body where the route has one, a refusal where it
// refuses, and nothing where it answers 204. Where the route's body holds stamps or ids of its own, its members are compared.
func sameAsRoute(t *testing.T, label string, result map[string]any, route *webtest.Response, whole bool) {
	t.Helper()
	switch {
	case route.Status >= 400:
		if result["isError"] != true || result["structuredContent"] != nil {
			t.Errorf("%s: the route answered %d, the tool %v", label, route.Status, result)
		}
	case route.Status == 204:
		if result["isError"] == true || result["structuredContent"] != nil {
			t.Errorf("%s: the route answered 204, the tool %v", label, result)
		}
	case result["isError"] == true:
		t.Errorf("%s: the route answered %d, the tool %v", label, route.Status, result)
	case whole:
		want := route.Body
		if strings.Contains(label, "list-types") {
			want = `{"types":` + gjsonData(t, want) + `}`
		}
		sameJSON(t, result["structuredContent"], want)
	default:
		var members map[string]any
		_ = json.Unmarshal([]byte(route.Body), &members)
		got, _ := result["structuredContent"].(map[string]any)
		for name := range members {
			if _, there := got[name]; !there {
				t.Errorf("%s: the route's %q is missing from %v", label, name, got)
			}
		}
	}
}

func TestEveryToolAnswersEveryClassOfCallerWhatItsRouteAnswers(t *testing.T) {
	seeded := seededClient(t)
	ctx := seeded.Context()
	minted := func(capabilities ...string) string {
		secret, err := actions.MintToken(ctx, tests.Types, "admin@example.test", "test", capabilities)
		if err != nil {
			t.Fatal(err)
		}

		return secret
	}
	editor, drafter, nothing := minted("edit_notes", "publish_notes", "delete_notes"), minted("edit_notes"), minted()
	admin := asCaller(seeded, adminSecret)
	created := admin.PostBody(apiRoot+"/entries/note", "application/json", []byte(`{"data":{"title":"T"}}`)).AssertStatus(201)
	var made struct{ ID int }
	_ = json.Unmarshal([]byte(created.Body), &made)
	entry := strconv.Itoa(made.ID)

	for who, secret := range map[string]string{"nobody": "", "viewer": "mst_FakeViewer", "admin": adminSecret, "editor": editor, "drafter": drafter, "nothing": nothing} {
		client := asCaller(seeded, secret)
		for _, read := range [][3]string{
			{"list-types", `{}`, "/types"},
			{"describe-type", `{"type":"memo"}`, "/types/memo"},
			{"find-entries", `{"type":"memo"}`, "/entries/memo"},
			{"find-entries", `{"type":"note","depth":0}`, "/entries/note?depth=0"},
			{"get-entry", `{"type":"article","id":101}`, "/entries/article/101"},
			{"get-entry", `{"type":"memo","id":1,"depth":2}`, "/entries/memo/1?depth=2"},
			{"get-entry-by-path", `{"path":"/nowhere"}`, "/path?uri=%2Fnowhere"},
			{"get-global", `{"type":"footer"}`, "/globals/footer"},
			{"get-draft", `{"type":"note","entry":` + entry + `}`, "/drafts?type=note&entry=" + entry},
		} {
			sameAsRoute(t, who+" "+read[0]+" "+read[2], toolCall(t, client, read[0], read[1]), routeAs(client, "GET", read[2], ""), true)
		}

		draft := func(caption string) string {
			return `{"type":"note","entry":` + entry + `,"data":{"title":"` + caption + `"}}`
		}
		var step int
		saved := func() string {
			step++
			response := routeAs(admin, "POST", "/drafts", draft(fmt.Sprintf("%s-%d", who, step)))
			var drafted struct{ ID int }
			_ = json.Unmarshal([]byte(response.Body), &drafted)

			return strconv.Itoa(drafted.ID)
		}
		for _, write := range []struct{ tool, arguments, method, path, body string }{
			{"save-draft", draft("a"), "POST", "/drafts", draft("a")},
			{"create-entry", `{"type":"note","data":{"title":"T"}}`, "POST", "/entries/note", `{"data":{"title":"T"}}`},
			{"update-entry", `{"type":"note","id":` + entry + `,"data":{"title":"u"}}`, "PATCH", "/entries/note/" + entry, `{"data":{"title":"u"}}`},
			{"save-global", `{"type":"footer","data":{"text":"h"}}`, "PUT", "/globals/footer", `{"data":{"text":"h"}}`},
		} {
			route := routeAs(client, write.method, write.path, write.body)
			sameAsRoute(t, who+" "+write.tool, toolCall(t, client, write.tool, write.arguments), route, false)
		}

		route := routeAs(client, "POST", "/drafts/"+saved()+"/publish", "")
		sameAsRoute(t, who+" publish-draft", toolCall(t, client, "publish-draft", `{"id":`+saved()+`}`), route, false)
		route = routeAs(client, "DELETE", "/drafts/"+saved(), "")
		sameAsRoute(t, who+" discard-draft", toolCall(t, client, "discard-draft", `{"id":`+saved()+`}`), route, false)

		spare := func() string {
			var made struct{ ID int }
			_ = json.Unmarshal([]byte(routeAs(admin, "POST", "/entries/note", `{"data":{"title":"spare"}}`).Body), &made)

			return strconv.Itoa(made.ID)
		}
		route = routeAs(client, "DELETE", "/entries/note/"+spare(), "")
		sameAsRoute(t, who+" trash-entry", toolCall(t, client, "trash-entry", `{"type":"note","id":`+spare()+`}`), route, false)
	}
	mcpPost(asCaller(seeded, "mst_nope"), `{"jsonrpc":"2.0","id":1,"method":"tools/list"}`).AssertStatus(401)
}

func TestATokenRevokedOrChangedIsJudgedAfreshByTheNextMessage(t *testing.T) {
	seeded := seededClient(t)
	ctx := seeded.Context()
	secret, err := actions.MintToken(ctx, tests.Types, "admin@example.test", "test", []string{"*"})
	if err != nil {
		t.Fatal(err)
	}
	client := asCaller(seeded, secret)
	create := `{"type":"note","data":{"title":"T"}}`
	listing := `{"jsonrpc":"2.0","id":1,"method":"tools/list"}`

	if toolCall(t, client, "create-entry", create)["isError"] == true {
		t.Fatal("a token of everything is refused a write")
	}
	if !strings.Contains(mcpPost(client, listing).AssertOK().Body, `"memo"`) {
		t.Fatal("the listing to a token of everything lacks memo")
	}

	hash := access.HashSecret(secret)
	if _, err := db.Table("mainstay_tokens").Where("token_hash", "=", hash).Update(ctx, db.Values{"capabilities": db.NewJSON([]string{"edit_memos"})}); err != nil {
		t.Fatal(err)
	}
	if toolCall(t, client, "create-entry", create)["isError"] != true {
		t.Error("a token cut down to edit_memos still writes a note")
	}

	if _, err := db.Table("mainstay_tokens").Where("token_hash", "=", hash).Delete(ctx); err != nil {
		t.Fatal(err)
	}
	mcpPost(client, listing).AssertStatus(401)
}

func TestNobodyNamingATypeItMayNotReadIsAnsweredAlikeByEveryTool(t *testing.T) {
	nobody := asCaller(seededClient(t), "")
	calls := []struct{ tool, arguments string }{
		{"describe-type", `{}`},
		{"find-entries", `{"locale":"de","depth":9,"sort":["nope"],"where":{"nope":1},"perPage":0}`},
		{"get-entry", `{"id":1,"locale":"de","depth":9}`},
		{"get-global", `{"locale":"de","depth":9}`},
		{"get-draft", `{"entry":1,"locale":"de"}`},
		{"save-draft", `{"entry":1,"draft":1,"data":{"title":"x"},"locale":"de"}`},
		{"create-entry", `{"data":{"title":"x"},"locale":"de"}`},
		{"update-entry", `{"id":1,"data":{"title":"x"}}`},
		{"trash-entry", `{"id":1}`},
		{"save-global", `{"data":{"title":"x"},"locale":"en"}`},
	}
	// The id differs in length, which the answer must not show.
	answer := func(tool, handle, arguments string) string {
		id := strings.Repeat("1", len(handle))
		body := `{"type":"` + handle + `",` + strings.TrimPrefix(arguments, "{")
		if arguments == "{}" {
			body = `{"type":"` + handle + `"}`
		}
		response := mcpPost(nobody, `{"jsonrpc":"2.0","id":`+id+`,"method":"tools/call","params":{"name":"`+tool+`","arguments":`+body+`}}`)

		return strings.Replace(whole(response), `"id":`+id, `"id":0`, 1)
	}

	for _, call := range calls {
		want := answer(call.tool, "nothing", call.arguments)
		if !strings.Contains(want, `"isError":true`) || !strings.Contains(want, "Unauthenticated.") {
			t.Fatalf("%s answered a missing type\n%s", call.tool, want)
		}
		for _, handle := range privateHandles() {
			if got := answer(call.tool, handle, call.arguments); got != want {
				t.Errorf("%s as %q answered\n%s\nwant\n%s", call.tool, handle, got, want)
			}
		}
	}
}

func TestATokenIsToldWhichTypeAToolNamesIsNotThere(t *testing.T) {
	admin := asCaller(seededClient(t), adminSecret)
	result := toolCall(t, admin, "describe-type", `{"type":"nothing"}`)
	if result["isError"] != true || !strings.Contains(fmt.Sprint(result["content"]), "There is no type") {
		t.Errorf("a token naming no type: %v", result)
	}
}

func TestAnArrayArgumentHoldsOnlyStrings(t *testing.T) {
	client := mcpClient(t, "")
	for _, sort := range []string{`[null]`, `[1]`, `["title",null]`, `[[]]`, `[{}]`, `[true]`, `"title"`, `{}`} {
		result := toolCall(t, client, "find-entries", `{"type":"article","sort":`+sort+`}`)
		if result["isError"] != true || !strings.Contains(fmt.Sprint(result["content"]), "sort: The sort field must be an array of strings.") {
			t.Errorf("sort %s: %v, want a refusal naming sort", sort, result)
		}
	}
	if result := toolCall(t, client, "find-entries", `{"type":"article","sort":["title"]}`); result["isError"] == true {
		t.Errorf("a sort of strings was refused: %v", result)
	}
}

func TestAnIntegerArgumentMayBeWrittenWithAnExponent(t *testing.T) {
	client := mcpClient(t, "")
	want := toolCall(t, client, "get-entry", `{"type":"article","id":101,"depth":1}`)
	for _, written := range []string{`1.01e2`, `101.0`, `1010e-1`, `1.01E+2`} {
		got := toolCall(t, client, "get-entry", `{"type":"article","id":`+written+`,"depth":1.0e0}`)
		sameJSON(t, got["structuredContent"], func() string { b, _ := json.Marshal(want["structuredContent"]); return string(b) }())
	}
	for _, written := range []string{`1e-1`, `1.5`, `1e19`, `9223372036854775808`, `1e999999999999`, `"101"`} {
		if result := toolCall(t, client, "get-entry", `{"type":"article","id":`+written+`}`); result["isError"] != true || !strings.Contains(fmt.Sprint(result["content"]), "id:") {
			t.Errorf("id %s: %v, want a refusal naming id", written, result)
		}
	}
}
