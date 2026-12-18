package mcp

import (
	"bytes"
	"encoding/json/v2"
	"io"
	"net/http"
	"strings"

	"go.laravel.com/web"
)

func bodyOf(body []byte) io.ReadCloser { return io.NopCloser(bytes.NewReader(body)) }

// recorder keeps what the SDK writes, to be answered as a web.Response.
type recorder struct {
	header http.Header
	status int
	body   bytes.Buffer
}

func newRecorder() *recorder { return &recorder{header: http.Header{}} }

func (w *recorder) Header() http.Header { return w.header }

func (w *recorder) WriteHeader(status int) {
	if w.status == 0 {
		w.status = status
	}
}

func (w *recorder) Write(data []byte) (int, error) {
	w.WriteHeader(http.StatusOK)

	return w.body.Write(data)
}

func (w *recorder) Flush() {}

// response is what was written, as JSON. A plain-text refusal of the SDK's
// (a Content-Type or an Accept it does not take) becomes a JSON-RPC error with
// its status; a 5xx is never passed on.
func (w *recorder) response(request message) *web.Response {
	status := w.status
	if status == 0 {
		status = http.StatusOK
	}
	if status >= http.StatusInternalServerError {
		return (&rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidRequest, Message: "The request could not be served.", ID: request.ID}).response()
	}
	if !strings.HasPrefix(w.header.Get("Content-Type"), "application/json") && w.body.Len() > 0 {
		return (&rpcFailure{Status: status, Code: codeInvalidRequest, Message: strings.TrimSpace(w.body.String()), ID: request.ID}).response()
	}
	if w.isInternalError() {
		return (&rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidParams, Message: "The params could not be read.", ID: request.ID}).response()
	}
	response := &web.Response{Status: status, Header: http.Header{}, Body: w.body.Bytes()}
	if w.body.Len() > 0 {
		response.Header.Set("Content-Type", "application/json")
	}
	response.Header.Set("Cache-Control", "no-store")

	return response
}

// isInternalError is an error of the SDK's without a code of the protocol's, or
// the internal one: what a client sent that it could not read, never to be
// answered as a fault of the app.
func (w *recorder) isInternalError() bool {
	var answer struct {
		Error *struct {
			Code int `json:"code"`
		} `json:"error"`
	}
	if json.Unmarshal(w.body.Bytes(), &answer) != nil || answer.Error == nil {
		return false
	}

	return answer.Error.Code == 0 || answer.Error.Code == codeInternalError
}
