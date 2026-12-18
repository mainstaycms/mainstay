// Package mcp serves POST /mcp: the Model Context Protocol over its Streamable
// HTTP transport, stateless, answering JSON. The official SDK does the protocol;
// this package does what the contract fixes and the SDK does not (the body is
// checked before the SDK sees it), and every tool is a REST handler called with
// the request its route would have been sent, so a tool can give a caller
// nothing the route would not.
package mcp

import (
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"io"
	"mime"
	"net/http"
	"runtime"
	"slices"
	"strings"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/handlers"
	"mainstay/handlers/about"
)

// The protocol versions served: the initialize family and 2026-07-28.
var servedVersions = []string{"2026-07-28", "2025-11-25", "2025-06-18"}

const (
	versionHeader = "MCP-Protocol-Version"
	methodHeader  = "Mcp-Method"
	// sdkAccept is what the SDK insists a client accepts. The answer is JSON
	// whatever the client says it takes.
	sdkAccept         = "application/json, text/event-stream"
	initializeVersion = "2025-11-25"
	metaVersionKey    = "io.modelcontextprotocol/protocolVersion"
	instructions      = "Mainstay's content API as tools: each stands for one REST route and answers what it answers the same caller."
)

// The methods the SDK answers. Every other request is -32601 and every
// notification a 202, so what the SDK does with a method nobody asked for never
// reaches a client.
var sdkMethods = []string{"initialize", "ping", "tools/list", "tools/call", "server/discover"}

// Endpoint is the MCP endpoint. It holds no state of a client: what it keeps is
// the bound on requests being read at once.
type Endpoint struct {
	reading chan struct{}
	sdk     *mcp.StreamableHTTPHandler
}

// NewEndpoint is an endpoint reading as many bodies at once as there are
// processors to read them.
func NewEndpoint() *Endpoint {
	endpoint := &Endpoint{reading: make(chan struct{}, runtime.GOMAXPROCS(0))}
	endpoint.sdk = mcp.NewStreamableHTTPHandler(serverFor, &mcp.StreamableHTTPOptions{
		Stateless:    true,
		JSONResponse: true,
		// The app's trusted hosts decide who may call it, not whether the
		// address it listens on is a loopback one.
		DisableLocalhostProtection: true,
		MaxRequestBodyBytes:        1 << 20,
	})

	return endpoint
}

// Serve answers one POST. The caller is known already (Authenticate refused a
// token that is not stored before the body was read).
func (e *Endpoint) Serve(r *web.Request) *web.Response {
	body, err := handlers.ReadBody(r)
	if err != nil {
		return web.Fail(err)
	}
	if !sentAsJSON(r) {
		return (&rpcFailure{Status: http.StatusUnsupportedMediaType, Code: codeInvalidRequest, Message: "Send the message as application/json."}).response()
	}
	message, failure, err := e.read(r, body)
	if err != nil {
		return web.Fail(err)
	}
	if failure == nil {
		failure = refuseVersion(r, message)
	}
	if failure != nil {
		return failure.response()
	}
	if message.isNotification() {
		return web.NoContent().WithStatus(http.StatusAccepted)
	}
	if answer := answeredHere(r, message); answer != nil {
		return answer
	}
	if !slices.Contains(sdkMethods, message.Method) {
		return (&rpcFailure{Status: http.StatusNotFound, Code: codeMethodNotFound, Message: "There is no method " + message.Method + ".", ID: message.ID}).response()
	}

	return e.dispatch(r, body, message)
}

// sentAsJSON is whether the body is declared application/json, parameters
// aside.
func sentAsJSON(r *web.Request) bool {
	essence, _, _ := strings.Cut(r.Header.Get("Content-Type"), ";")
	mediaType, _, _ := mime.ParseMediaType(essence)

	return mediaType == "application/json"
}

// answeredHere is the answer to a ping, and to the initialize of a 2026-07-28
// request, which the SDK answers -32601 where the contract asks the initialize
// family's answers. Their headers are judged here, as the SDK judges the
// headers of every other method of that form.
func answeredHere(r *web.Request, request message) *web.Response {
	_, modern := metaVersion(request)
	if !modern || (request.Method != "ping" && request.Method != "initialize") {
		return nil
	}
	var result any = map[string]any{}
	if request.Method == "initialize" {
		result = &mcp.InitializeResult{
			ProtocolVersion: initializeVersion,
			Capabilities:    &mcp.ServerCapabilities{Tools: &mcp.ToolCapabilities{}},
			ServerInfo:      &mcp.Implementation{Name: about.Name, Version: about.Version},
			Instructions:    instructions,
		}
	}
	version, _ := metaVersion(request)
	if r.Header.Get(versionHeader) != version || r.Header.Get(methodHeader) != request.Method {
		return (&rpcFailure{Status: http.StatusBadRequest, Code: codeHeaderMismatch, ID: request.ID,
			Message: "MCP-Protocol-Version and Mcp-Method must match the request."}).response()
	}
	payload, err := json.Marshal(struct {
		JSONRPC string         `json:"jsonrpc"`
		ID      jsontext.Value `json:"id"`
		Result  any            `json:"result"`
	}{"2.0", request.ID, result})
	if err != nil {
		return web.Fail(err)
	}
	response := web.JSON(nil)
	response.Body = payload

	return response
}

// read is the message of the body, one body at a time per processor.
func (e *Endpoint) read(r *web.Request, body []byte) (message, *rpcFailure, error) {
	select {
	case e.reading <- struct{}{}:
		defer func() { <-e.reading }()
	case <-r.Done():
		return message{}, nil, r.Err()
	}
	message, failure := readMessage(body)

	return message, failure, nil
}

// refuseVersion is a 400 for a request naming a version not served, in the
// header or in the request's _meta, ahead of the SDK, whose answer for the
// second is another code.
func refuseVersion(r *web.Request, request message) *rpcFailure {
	if version := r.Header.Get(versionHeader); version != "" && !slices.Contains(servedVersions, version) {
		return unsupportedVersion(request, version)
	}
	if version, named := metaVersion(request); named && !slices.Contains(servedVersions, version) {
		return unsupportedVersion(request, version)
	}

	return nil
}

func metaVersion(request message) (string, bool) {
	var params struct {
		Meta struct {
			Version string `json:"io.modelcontextprotocol/protocolVersion"`
		} `json:"_meta"`
	}
	if json.Unmarshal(request.Params, &params, jsontext.AllowDuplicateNames(true)) != nil {
		return "", false
	}

	return params.Meta.Version, params.Meta.Version != ""
}

func unsupportedVersion(request message, version string) *rpcFailure {
	return &rpcFailure{
		Status: http.StatusBadRequest, Code: codeUnsupportedMeta, ID: request.ID,
		Message: "The protocol version " + version + " is not served.",
		Data:    map[string]any{"supported": servedVersions},
	}
}

type sessionKey struct{}

// dispatch hands one valid request to the SDK, with the web request its tools
// run as, and turns what it wrote into the response. A fault of a tool (never
// a refusal) is answered as the framework answers one.
func (e *Endpoint) dispatch(r *web.Request, body []byte, request message) *web.Response {
	if failure := preflight(request); failure != nil {
		return failure.response()
	}
	current := &session{request: r}
	inner := r.Request.Clone(context.WithValue(r.Context(), sessionKey{}, current))
	inner.Body = bodyOf(body)
	inner.ContentLength = int64(len(body))
	inner.Header.Set("Accept", sdkAccept)
	inner.Header.Del("Last-Event-ID")
	written := newRecorder()
	serve(e.sdk, written, inner, current)

	if current.fault != nil {
		return web.Fail(current.fault)
	}

	response := written.response(request)
	if current.unlisted {
		return unlistedAnswer(response)
	}

	return response
}

// unlistedAnswer is the answer to a tool refused for a handle nobody may read,
// the same for every handle but for the id it echoes. It is streamed, so that
// no Content-Length says how long that id is.
func unlistedAnswer(answered *web.Response) *web.Response {
	streamed := web.Stream(func(w io.Writer) error {
		_, err := w.Write(answered.Body)

		return err
	})
	for name, values := range answered.Header {
		streamed.Header[name] = values
	}
	streamed.Header.Set(web.RequestIDHeader, access.UnlistedRequestID)

	return streamed
}

// preflight is what the SDK would answer with a code of its own or an internal
// error, said first: a tools/call names a tool and holds arguments that are an
// object, and a _meta is an object.
func preflight(request message) *rpcFailure {
	var params struct {
		Meta jsontext.Value `json:"_meta"`
		Name jsontext.Value `json:"name"`
		Args jsontext.Value `json:"arguments"`
	}
	if len(request.Params) == 0 {
		params.Name = nil
	} else if err := json.Unmarshal(request.Params, &params, jsontext.AllowDuplicateNames(true)); err != nil {
		return invalidParams(request, "The params could not be read.")
	}
	if len(params.Meta) > 0 && params.Meta.Kind() != '{' {
		return invalidParams(request, `"_meta" must be an object.`)
	}
	if request.Method != "tools/call" {
		return nil
	}
	if params.Name.Kind() != '"' {
		return invalidParams(request, `"name" must be the name of a tool.`)
	}
	if len(params.Args) > 0 && params.Args.Kind() != '{' {
		return invalidParams(request, `"arguments" must be an object.`)
	}

	return nil
}

func invalidParams(request message, text string) *rpcFailure {
	return &rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidParams, Message: text, ID: request.ID}
}

// response is the failure as the JSON-RPC error it is.
func (f *rpcFailure) response() *web.Response {
	id := f.ID
	if id == nil {
		id = jsontext.Value("null")
	}
	type errorBody struct {
		Code    int    `json:"code"`
		Message string `json:"message"`
		Data    any    `json:"data,omitempty"`
	}
	payload, err := json.Marshal(struct {
		JSONRPC string         `json:"jsonrpc"`
		ID      jsontext.Value `json:"id"`
		Error   errorBody      `json:"error"`
	}{"2.0", id, errorBody{f.Code, f.Message, f.Data}})
	if err != nil {
		return web.Fail(err)
	}
	response := web.JSON(nil).WithStatus(f.Status)
	response.Body = payload

	return response
}

// serve runs the SDK, whose own panic, if it has one, is a fault answered as
// the framework answers one and not the end of the process.
func serve(handler http.Handler, w http.ResponseWriter, r *http.Request, current *session) {
	defer func() {
		if recovered := recover(); recovered != nil {
			current.fault = fmt.Errorf("mcp: %v", recovered)
		}
	}()
	handler.ServeHTTP(w, r)
}
