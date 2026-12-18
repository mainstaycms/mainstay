package mcp

import (
	"strings"
	"testing"
)

func TestReadMessageClassifiesABody(t *testing.T) {
	for _, test := range []struct {
		body, id string
		code     int
	}{
		{`{"jsonrpc":"2.0","id":1,"method":"ping"}`, "1", 0},
		{`{"jsonrpc":"2.0","id":"a","method":"ping","params":{}}`, `"a"`, 0},
		{`{"jsonrpc":"2.0","method":"anything"}`, "", 0},
		{`[{"jsonrpc":"2.0","id":1,"method":"ping"}]`, "", codeInvalidRequest},
		{`5`, "", codeInvalidRequest},
		{`{"jsonrpc":"1.0","id":4,"method":"ping"}`, "4", codeInvalidRequest},
		{`{"jsonrpc":"2.0","id":4,"method":5}`, "4", codeInvalidRequest},
		{`{"jsonrpc":"2.0","id":1.5,"method":"ping"}`, "", codeInvalidRequest},
		{`{"jsonrpc":"2.0","id":null,"method":"ping"}`, "", codeInvalidRequest},
		{`{"jsonrpc":"2.0","id":99999999999999999999,"method":"ping"}`, "", codeInvalidRequest},
		{`{"jsonrpc":"2.0","id":2,"method":"ping","params":[1]}`, "2", codeInvalidParams},
		{`{"jsonrpc":"2.0","method":"ping","params":[1]}`, "", 0},
		{``, "", codeParseError},
		{`{"jsonrpc":`, "", codeParseError},
		{`{} {}`, "", codeParseError},
		{`"\ud800"`, "", codeParseError},
		{`{"a":"` + "\xff" + `"}`, "", codeParseError},
		{`{"jsonrpc":"2.0","id":1,"method":"ping","params":{"a":` + strings.Repeat("[", maxNesting) + strings.Repeat("]", maxNesting) + `}}`, "", codeInvalidRequest},
	} {
		got, failure := readMessage([]byte(test.body))
		switch {
		case test.code == 0 && failure != nil:
			t.Errorf("%.50q: refused %v", test.body, failure.Message)
		case test.code != 0 && (failure == nil || failure.Code != test.code):
			t.Errorf("%.50q: got %+v, want code %d", test.body, failure, test.code)
		case test.code == 0 && string(got.ID) != test.id:
			t.Errorf("%.50q: id %q, want %q", test.body, got.ID, test.id)
		case test.code != 0 && failure != nil && string(failure.ID) != test.id:
			t.Errorf("%.50q: error id %q, want %q", test.body, failure.ID, test.id)
		}
	}
}
