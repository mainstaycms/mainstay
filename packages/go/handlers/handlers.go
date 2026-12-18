// Package handlers holds what the resource handlers share.
package handlers

import (
	"cmp"
	"crypto/rand"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io"
	"mime"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
)

// RouteType is the entry type the path names as the caller reads it: a 404 for a
// handle no entry type has, a global's included, and a 401 for one the caller
// may not read.
func RouteType(r *web.Request) (content.Type, error) {
	declared, err := namedType(r)
	if err != nil {
		return content.Type{}, err
	}
	if declared.IsGlobal() {
		return content.Type{}, noType(declared.Handle)
	}

	return readable(r, declared)
}

// RouteAnyType is RouteType for a type of either shape.
func RouteAnyType(r *web.Request) (content.Type, error) {
	declared, err := namedType(r)
	if err != nil {
		return content.Type{}, err
	}

	return readable(r, declared)
}

// RouteGlobal is the global the path names as the caller reads it: a 404 for a
// handle no global has, an entry type's included, and a 401 for one the caller
// may not read.
func RouteGlobal(r *web.Request) (content.Type, error) {
	declared, err := RouteGlobalToWrite(r)
	if err != nil {
		return content.Type{}, err
	}

	return readable(r, declared)
}

// RouteGlobalToWrite is the global the path names whole, for a route that
// decides who may write it: only a 404 for a handle no global has.
func RouteGlobalToWrite(r *web.Request) (content.Type, error) {
	declared, err := namedType(r)
	if err != nil {
		return content.Type{}, err
	}
	if !declared.IsGlobal() {
		return content.Type{}, noType(declared.Handle)
	}

	return declared, nil
}

func namedType(r *web.Request) (content.Type, error) {
	return FindType(r, r.PathValue("type"))
}

// FindType is the type a handle names, whole, and where no type is named a 404
// to a token. Nobody is told the same 401 for every handle that names no public
// type, a private one's and one no type has alike, so that guessing handles
// finds none. Every route that names a type looks it up here, before anything
// that depends on it.
func FindType(r *web.Request, handle string) (content.Type, error) {
	declared, found := services.From(r).Types.Find(handle)
	if !access.CallerOf(r).HasToken() && !(found && declared.Public) {
		return content.Type{}, access.Unlisted()
	}
	if !found {
		return content.Type{}, noType(handle)
	}

	return declared, nil
}

func noType(handle string) error {
	return web.Errorf(http.StatusNotFound, "There is no type %q.", handle)
}

func readable(r *web.Request, declared content.Type) (content.Type, error) {
	view, mayRead := access.CallerOf(r).View(declared)
	if !mayRead {
		return content.Type{}, access.Unauthenticated()
	}

	return view, nil
}

// Query is the query string as the contract's other apps read it, where net/url
// would drop a pair holding a ';' or a bad escape: those are the characters they
// are, and of a parameter given twice, or as a list after, the last stands, stripped
// as a body's strings are. Every where is kept, to be refused. Handlers read it after RouteType, so a 401 says
// nothing about the query.
func Query(r *web.Request) url.Values {
	return parseQuery(r.URL.RawQuery)
}

func parseQuery(raw string) url.Values {
	query := url.Values{}
	for pair := range strings.SplitSeq(raw, "&") {
		name, value, _ := strings.Cut(pair, "=")
		name, value = formDecoded(name), formDecoded(value)
		base, _, isList := strings.Cut(name, "[")
		switch {
		case base == "where":
			query.Add(name, value)
		case isList:
			query.Del(base)
		default:
			query.Set(name, content.Trimmed(value))
		}
	}

	return query
}

// A '%', with the two hex digits of an escape where it has them.
var percent = regexp.MustCompile(`%(?:[0-9A-Fa-f]{2})?`)

// formDecoded is a name or value of a query: a '+' is a space, and a '%' that
// starts no escape is itself.
func formDecoded(text string) string {
	// No escape is left that could fail.
	decoded, _ := url.QueryUnescape(percent.ReplaceAllStringFunc(text, func(found string) string {
		if found == "%" {
			return "%25"
		}

		return found
	}))

	return decoded
}

// JSONBody is the bytes of a body sent as application/json: a 413 past the
// route's body limit, and a 422 for another content type or a body that cannot
// be read.
func JSONBody(r *web.Request) ([]byte, error) {
	body, err := ReadBody(r)
	if err != nil {
		return nil, err
	}
	if err := RequireJSON(r); err != nil {
		return nil, err
	}

	return body, nil
}

// ReadBody is the bytes of the body, whatever it is sent as: a 413 past the
// route's body limit, and a 422 for a body that cannot be read.
func ReadBody(r *web.Request) ([]byte, error) {
	body, err := io.ReadAll(r.Body)
	if refusal, refused := errors.AsType[*web.Error](err); refused {
		return nil, refusal
	}
	if err != nil {
		return nil, web.Errorf(http.StatusUnprocessableEntity, "the body could not be read")
	}

	return body, nil
}

// RequireJSON is a 422 for a request not sent as application/json.
func RequireJSON(r *web.Request) error {
	// The parameters are cut off first: ParseMediaType gives no media type for
	// one named twice.
	essence, _, _ := strings.Cut(r.Header.Get("Content-Type"), ";")
	if mediaType, _, _ := mime.ParseMediaType(essence); mediaType != "application/json" {
		return web.Errorf(http.StatusUnprocessableEntity, "the body must be sent as application/json")
	}

	return nil
}

// QueryWhere is the one where of the query. Any other shape of it is a 422:
// passed over, it would list everything unfiltered.
func QueryWhere(query url.Values) (string, error) {
	shaped := len(query["where"]) > 1
	for name := range query {
		shaped = shaped || strings.HasPrefix(name, "where[")
	}
	if shaped {
		return "", web.Errorf(http.StatusUnprocessableEntity, "where must be given once, as one JSON object")
	}

	return query.Get("where"), nil
}

// QueryDepth is how many levels of relations the query asks a read to follow,
// and a 422 for one that is no depth or deeper than the caller may read.
func QueryDepth(r *web.Request, query url.Values) (int, error) {
	depth, err := content.ParseDepth(query.Get("depth"), access.CallerOf(r).MaxDepth())
	if err != nil {
		return 0, web.Errorf(http.StatusUnprocessableEntity, "%s", err)
	}

	return depth, nil
}

// Payloads serves entries of a type as the caller reads it, declared being their
// view of it, with their relations followed depth levels.
func Payloads(r *web.Request, declared content.Type, locale string, depth int, entries ...content.Entry) ([]content.Payload, error) {
	caller := access.CallerOf(r)
	var unsigned error
	reader := actions.Reader{
		View:           caller.View,
		SeesRestricted: caller.HasToken(),
		Address: func(item content.MediaItem, file string) string {
			address, err := MediaAddress(r, item, file)
			unsigned = cmp.Or(unsigned, err)

			return address
		},
	}
	payloads, err := actions.Payloads(r, services.From(r).Types, reader, declared, locale, depth, entries)

	return payloads, cmp.Or(err, unsigned)
}

// Payload is Payloads of one entry, answered as it is.
func Payload(r *web.Request, declared content.Type, locale string, depth int, entry content.Entry) *web.Response {
	payloads, err := Payloads(r, declared, locale, depth, entry)
	if err != nil {
		return web.Fail(err)
	}

	return JSON(payloads[0])
}

// JSON is web.JSON with each document spliced in as it is. A document nests
// almost as deep as the encoder goes, so encoded inside an answer, which wraps
// it in the entries that embed it, it would be refused and answered as a 500.
func JSON(value any) *web.Response {
	// Random, so nothing stored can read as one of them.
	nonce := rand.Text()
	var documents []string
	placeholders := json.MarshalToFunc(func(encoder *jsontext.Encoder, document jsontext.Value) error {
		if len(document) == 0 {
			return encoder.WriteToken(jsontext.Null)
		}
		compact := document.Clone()
		if err := compact.Compact(); err != nil {
			return err
		}
		placeholder := nonce + strconv.Itoa(len(documents)/2)
		documents = append(documents, `"`+placeholder+`"`, string(compact))

		return encoder.WriteToken(jsontext.String(placeholder))
	})
	body, err := json.Marshal(value, json.WithMarshalers(placeholders))
	if err != nil {
		return web.Fail(fmt.Errorf("encoding an answer: %w", err))
	}
	response := web.JSON(nil)
	response.Body = []byte(strings.NewReplacer(documents...).Replace(string(body)))

	return response
}

// WriteRefusal answers what a write was refused with: its values at fault by
// field, or the error as it is.
func WriteRefusal(err error) *web.Response {
	if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
		return web.JSON(map[string]any{"message": invalid.Error(), "errors": invalid}).
			WithStatus(http.StatusUnprocessableEntity)
	}

	return web.Fail(err)
}

// ParseRefusal is WriteRefusal for a body that was not taken, whose other
// faults are a 422 too.
func ParseRefusal(err error) *web.Response {
	if _, ok := errors.AsType[content.FieldErrors](err); ok {
		return WriteRefusal(err)
	}

	return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
}

// QueryLocale is the content locale the query asks for, and a 422 for one the
// site does not have.
func QueryLocale(r *web.Request, query url.Values) (string, error) {
	locale, err := services.From(r).Locales.Resolve(query.Get("locale"))
	if err != nil {
		return "", web.Errorf(http.StatusUnprocessableEntity, "%s", err)
	}

	return locale, nil
}
