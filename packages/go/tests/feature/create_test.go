package feature_test

import (
	"bytes"
	"encoding/json"
	"io"
	"math"
	"net/http"
	"net/http/httptest"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"
)

const samples = apiRoot + "/entries/sample"

func writer(t *testing.T) *laraveltest.Client {
	return seededClient(t).WithHeader("Authorization", "Bearer "+adminSecret)
}

func postJSON(client *laraveltest.Client, body string) *webtest.Response {
	return client.PostBody(samples, "application/json", []byte(body))
}

// rows counts what both tables of the written type hold.
func rows(t *testing.T, client *laraveltest.Client) [2]int {
	t.Helper()
	var counted [2]int
	for index, table := range []string{"sample", "sample_locales"} {
		count, err := db.Table(table).Count(client.Context())
		if err != nil {
			t.Fatal(err)
		}
		counted[index] = count
	}

	return counted
}

func created(t *testing.T, client *laraveltest.Client, body string) map[string]any {
	t.Helper()
	response := postJSON(client, body).AssertStatus(201)
	var payload map[string]any
	if err := json.Unmarshal([]byte(response.Body), &payload); err != nil {
		t.Fatal(err)
	}

	return payload
}

func TestACreateAnswersWhatItStoredAtTheTimeOfTheWrite(t *testing.T) {
	client := writer(t)
	client.TravelTo(time.Date(2027, 3, 4, 5, 6, 7, 890_000_000, time.UTC))

	payload := created(t, client, `{"data":{"title":" Hello\t","notes":"  "},"locale":" nl "}`)

	want := map[string]any{
		"id": payload["id"], "type": "sample", "locale": "nl", "uri": nil,
		"createdAt": "2027-03-04T05:06:07Z", "updatedAt": "2027-03-04T05:06:07Z",
		"title": "Hello", "content": nil, "code": nil, "count": nil, "score": nil, "weight": 1.5, "active": false,
		"day": nil, "at": nil, "notes": nil,
	}
	id := strconv.Itoa(int(payload["id"].(float64)))
	postJSON(client, `{"data":{"title":"x"}}`).AssertStatus(201)
	client.GetJSON(samples + "/" + id + "?locale=nl").AssertOK().AssertExactJSON(want)
	client.GetJSON(samples + "/" + id).AssertStatus(404)
}

func TestACreateRefusesTheCallerBeforeItLooksAtTheBody(t *testing.T) {
	client := seededClient(t)
	tooLarge := []byte(strings.Repeat(" ", 1<<20+1))

	for header, status := range map[string]int{"": 401, "Bearer mst_nope": 401, "Bearer mst_FakeViewer": 403, "Bearer mst_FakeDrafter": 403} {
		caller := client
		if header != "" {
			caller = client.WithHeader("Authorization", header)
		}
		for contentType, body := range map[string][]byte{
			"application/json":                  []byte("{not json"),
			"text/plain":                        tooLarge,
			"application/x-www-form-urlencoded": []byte("_method=PUT&data%5Btitle%5D=x"),
			"multipart/form-data":               []byte("x"),
			"":                                  []byte(`{"data":{"nope":1}}`),
		} {
			response := caller.PostBody(samples+"?_method=DELETE", contentType, body).AssertStatus(status)
			response.AssertExactJSONStructure([]string{"message"})
		}
		caller.PostBody(apiRoot+"/entries/nope", "application/json", []byte("{")).AssertStatus(map[bool]int{true: 401, false: 404}[header == "Bearer mst_nope"])
	}
	if got := rows(t, client); got != [2]int{} {
		t.Errorf("rows %v", got)
	}
}

func TestACreateRefusesWhatItCannotStoreAndWritesNothing(t *testing.T) {
	client := writer(t)

	for data, field := range map[string]string{
		`"title":"a\u0000b"`:                    "title",
		`"notes":"a\u0000b"`:                    "notes",
		`"count":5.0000000000000000001`:         "count",
		`"count":1e-400`:                        "count",
		`"count":1e400`:                         "count",
		`"count":1e999999999999999999999`:       "count",
		`"count":2147483648`:                    "count",
		`"count":-2147483649`:                   "count",
		`"count":99999999999999999999`:          "count",
		`"count":-6`:                            "count",
		`"count":"5"`:                           "count",
		`"score":1e400`:                         "score",
		`"score":-1e400`:                        "score",
		`"weight":null`:                         "weight",
		`"active":1`:                            "active",
		`"at":"9999-12-31T23:59:59-23:00"`:      "at",
		`"at":"1000-01-01T00:00:00+00:01"`:      "at",
		`"at":"0999-12-31"`:                     "at",
		`"at":"2026-02-01T08:30:00"`:            "at",
		`"day":"２026-03-05"`:                    "day",
		`"day":"2026-02-30"`:                    "day",
		`"day":"0000-00-00"`:                    "day",
		`"code":"123456789"`:                    "code",
		`"notes":["a"]`:                         "notes",
		`"score":{"a":1},"code":5`:              "code score",
		`"title":" \u0000 "`:                    "title",
		`"count":1.5,"title":null,"score":true`: "count score title",
	} {
		body := `{"data":{"title":"t",` + data + `}}`
		if strings.Contains(data, `"title"`) {
			body = `{"data":{` + data + `}}`
		}
		var refusal struct {
			Message string              `json:"message"`
			Errors  map[string][]string `json:"errors"`
		}
		response := postJSON(client, body).AssertStatus(422)
		if err := json.Unmarshal([]byte(response.Body), &refusal); err != nil {
			t.Fatal(err)
		}
		var named []string
		for name, messages := range refusal.Errors {
			if len(messages) == 0 || messages[0] == "" {
				t.Errorf("%s: no message for %s", data, name)
			}
			named = append(named, name)
		}
		slices.Sort(named)
		if refusal.Message == "" || strings.Join(named, " ") != field {
			t.Errorf("%s: got %q with errors on %v", data, refusal.Message, named)
		}
	}

	for _, body := range []string{
		"", " ", "{", `{"data":{"title":"t"}} {}`, `[]`, `null`, `5`, `{}`, `{"data":[]}`, `{"data":null}`, `{"DATA":{"title":"t"}}`,
		`{"data":{"title":"\ud800"}}`, "{\"data\":{\"title\":\"\xff\"}}", `{"data":{"title":"t"},"extra":"\ud800"}`,
		`{"data":{"title":"t","title":"u"}}`, `{"data":{"title":"t"},"data":{}}`,
		`{"data":{"title":"t"},"locale":["nl"]}`, `{"data":{"title":"t"},"locale":{}}`, `{"data":{"title":"t"},"locale":0}`,
		`{"data":{"title":"t"},"locale":"n\u0000l"}`,
		`{"data":{"title":"t","":1}}`, `{"data":{"title":"t","nope":1,"count":"x"}}`, `{"data":{"title":"t","a\u0000":1}}`,
		strings.Repeat("[", 1<<20), `{"data":{"title":` + strings.Repeat("[", 100_000) + `}}`,
	} {
		postJSON(client, body).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
	}
	for _, contentType := range []string{"", "text/json", "application/vnd.api+json", "application/x-www-form-urlencoded", "multipart/form-data; boundary=x"} {
		client.PostBody(samples, contentType, []byte(`{"data":{"title":"t"}}`)).AssertStatus(422).AssertExactJSONStructure([]string{"message"})
	}
	client.WithHeader("X-HTTP-Method-Override", "DELETE").
		PostBody(samples, "application/x-www-form-urlencoded", []byte("_method=PUT")).AssertStatus(422)

	if got := rows(t, client); got != [2]int{} {
		t.Errorf("rows %v", got)
	}
}

func TestACreateIgnoresTheParametersOfItsContentType(t *testing.T) {
	client := writer(t)

	for _, contentType := range []string{"application/json; a=1; a=2", "APPLICATION/JSON ; =;", "application/json; a=\"é\""} {
		client.PostBody(samples, contentType, []byte(`{"data":{"title":"t"}}`)).AssertStatus(201)
	}
}

func TestACreateTakesABodyOfOneMiBAndNoMore(t *testing.T) {
	client := writer(t)
	padded := func(length int) []byte {
		start := `{"data":{"title":"t"}`

		return []byte(start + strings.Repeat(" ", length-len(start)-1) + "}")
	}

	client.PostBody(samples, "application/json; charset=utf-8", padded(1<<20)).AssertStatus(201)
	for _, length := range []int{1<<20 + 1, 3 << 20} {
		client.PostBody(samples, "application/json", padded(length)).AssertStatus(413).AssertExactJSONStructure([]string{"message"})
	}
	// Sent without a Content-Length, so only reading it tells how long it is.
	chunked := httptest.NewRequest(http.MethodPost, samples, io.MultiReader(bytes.NewReader(padded(1<<20+1))))
	chunked.Header.Set("Content-Type", "application/json")
	client.Do(chunked).AssertStatus(413)
	// The framework limits a multipart body apart from any other.
	for _, length := range []int{1<<20 + 1, 5_000_000, 30 << 20} {
		client.PostBody(samples, "multipart/form-data; boundary=x", padded(length)).AssertStatus(413).AssertExactJSONStructure([]string{"message"})
	}

	if got := rows(t, client); got != [2]int{1, 1} {
		t.Errorf("rows %v", got)
	}
}

func TestACreateStoresADoubleExactly(t *testing.T) {
	client := writer(t)

	for literal, want := range map[string]float64{
		"0.30000000000000004":     0.30000000000000004,
		"1.2345678901234567":      1.2345678901234567,
		"9007199254740993":        1 << 53,
		"18446744073709551615":    1 << 64,
		"1.7976931348623157e308":  math.MaxFloat64,
		"-1.7976931348623157e308": -math.MaxFloat64,
		"2.2250738585072014e-308": 2.2250738585072014e-308,
		"5e-324":                  math.SmallestNonzeroFloat64,
		"1e-400":                  0,
		"-0.0":                    0,
	} {
		payload := created(t, client, `{"data":{"title":"t","score":`+literal+`,"weight":`+literal+`}}`)
		read := client.GetJSON(samples + "/" + strconv.Itoa(int(payload["id"].(float64)))).AssertOK()
		var stored map[string]any
		if err := json.Unmarshal([]byte(read.Body), &stored); err != nil {
			t.Fatal(err)
		}
		for _, got := range []any{payload["score"], payload["weight"], stored["score"], stored["weight"]} {
			if got != want {
				t.Errorf("%s: got %v, want %v", literal, got, want)
			}
		}
	}
}

func TestACreateStoresWholeNumbersTimesAndStringsAsWritten(t *testing.T) {
	client := writer(t)
	long := strings.Repeat("é", 100_000)
	sql := `'; drop table sample; -- \ ? :name $1 🎈`

	for data, want := range map[string]map[string]any{
		`"count":2147483647`: {"count": 2147483647.0},
		`"count":-5.000`:     {"count": -5.0},
		`"count":5` + strings.Repeat("0", 20_000) + `e-20000`: {"count": 5.0},
		`"at":"9999-12-31T23:59:59.999Z"`:                     {"at": "9999-12-31T23:59:59Z"},
		`"at":"1000-01-01","day":"9999-12-31"`:                {"at": "1000-01-01T00:00:00Z", "day": "9999-12-31"},
		`"day":" 1000-01-01 "`:                                {"day": "1000-01-01"},
		`"code":"\u00a0 12345678 \u3000"`:                     {"code": "12345678"},
		`"code":"éééééééé"`:                                   {"code": "éééééééé"},
		`"code":"\u0000"`:                                     {"code": nil},
		`"code":"\u0000 a\u0000"`:                             {"code": "a"},
		`"count":"","active":"","weight":2`:                   {"count": nil, "active": false},
		`"notes":"` + long + `"`:                              {"notes": long},
		`"notes":` + quoted(sql):                              {"notes": sql},
		`"notes":"` + strings.Repeat("x", 65_536) + `"`:       {"notes": strings.Repeat("x", 65_536)},
	} {
		payload := created(t, client, `{"data":{"title":"t",`+data+`}}`)
		read := client.GetJSON(samples + "/" + strconv.Itoa(int(payload["id"].(float64)))).AssertOK()
		for name, value := range want {
			if payload[name] != value {
				t.Errorf("%.60s: %s is %.60v", data, name, payload[name])
			}
			read.AssertJSONPath(name, value)
		}
	}
}

func TestACreateStripsNULFromTheEndsOfItsLocale(t *testing.T) {
	payload := created(t, writer(t), `{"data":{"title":"a\u0000"},"locale":"\u0000nl\u0000"}`)

	if payload["title"] != "a" || payload["locale"] != "nl" {
		t.Errorf("title %q, locale %v", payload["title"], payload["locale"])
	}
}

func quoted(text string) string {
	encoded, _ := json.Marshal(text)

	return string(encoded)
}

// A seed gives its ids, and PostgreSQL's sequence does not follow them by itself.
func TestACreateAfterASeedTakesAnIDTheSeedDidNot(t *testing.T) {
	client := writer(t)

	for range 3 {
		client.PostBody(apiRoot+"/entries/article", "application/json", []byte(`{"data":{"title":"t","views":1,"status":"live"}}`)).AssertStatus(201)
	}
	ids, err := db.Table("article").Where("id", ">", 104).Count(client.Context())
	if err != nil || ids != 3 {
		t.Errorf("%d entries past the seeded ids, %v", ids, err)
	}
}
