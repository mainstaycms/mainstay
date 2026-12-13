package handlers

import "testing"

func TestAQueryKeepsStraysAndTheLastGiven(t *testing.T) {
	for raw, want := range map[string]string{
		"uri=%2Fa&uri=/b":          "/b",
		"uri[]=x&uri=+/a+&":        "/a",
		"uri=/a&uri[]=x":           "",
		"uri=/a&uri%5B0]=x":        "",
		"%75ri=/a&x=;&y=%zz":       "/a",
		"uri=/a;x":                 "/a;x",
		"uri=/a%zz%":               "/a%zz%",
		"where=1&uri=/a&where[0]=": "/a",
	} {
		if got := parseQuery(raw).Get("uri"); got != want {
			t.Errorf("%q: got %q, want %q", raw, got, want)
		}
	}
}
