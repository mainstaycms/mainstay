package mcp

import (
	"bytes"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"net/url"
	"strings"

	"go.laravel.com/web"

	"mainstay/services"
)

// call is the request a tool stands for: the route's handler, and what the
// route would have been sent.
type call struct {
	method  string
	path    string
	params  map[string]string
	query   url.Values
	body    []byte
	handler func(*web.Request) *web.Response
}

// run calls the route's handler as the request that sent the tool call, with
// its caller, host and limits, and the method, path, parameters, query and body
// of the route.
func (c call) run(r *web.Request) *web.Response {
	inner := r.Request.Clone(r.Context())
	inner.Method = c.method
	inner.URL = &url.URL{Path: services.APIPrefix + c.address(), RawQuery: c.query.Encode()}
	inner.RequestURI = ""
	inner.Header = r.Header.Clone()
	inner.Header.Del("Content-Encoding")
	inner.Header.Set("Content-Type", "application/json")
	inner.Body = bodyOf(c.body)
	inner.ContentLength = int64(len(c.body))
	for name, value := range c.params {
		inner.SetPathValue(name, value)
	}

	return c.handler(r.WithHTTP(inner))
}

// address is the route's path with its parameters filled in.
func (c call) address() string {
	pairs := make([]string, 0, 2*len(c.params))
	for name, value := range c.params {
		pairs = append(pairs, "{"+name+"}", url.PathEscape(value))
	}

	return strings.NewReplacer(pairs...).Replace(c.path)
}

// member is one member of a JSON object body: the value is written as it is,
// the strings and documents in it untouched.
type member struct {
	name  string
	value jsontext.Value
}

func quoted(text string) jsontext.Value {
	encoded, _ := json.Marshal(text)

	return encoded
}

// objectOf is the body made of the members that have a value, in order.
func objectOf(members ...member) []byte {
	var body bytes.Buffer
	body.WriteByte('{')
	for _, m := range members {
		if len(m.value) == 0 {
			continue
		}
		if body.Len() > 1 {
			body.WriteByte(',')
		}
		name, _ := json.Marshal(m.name)
		body.Write(name)
		body.WriteByte(':')
		body.Write(m.value)
	}
	body.WriteByte('}')

	return body.Bytes()
}

// number is an integer argument as a JSON number, or nothing.
func (a arguments) number(name string) jsontext.Value {
	if digits := a.integer(name); digits != "" {
		return jsontext.Value(digits)
	}

	return nil
}

// raw is an argument as it was sent, or nothing.
func (a arguments) raw(name string) jsontext.Value { return a[name] }
