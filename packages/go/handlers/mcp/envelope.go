package mcp

import (
	"bytes"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"io"
	"net/http"
	"regexp"
	"strconv"
)

// maxNesting is how many arrays and objects one inside another a body may hold:
// as many as the SDK reads, so a document of 996 levels is taken (REST takes
// 2048, the contract asks 100). Past it nothing is read, so a body of a megabyte
// of brackets costs neither stack nor time.
const maxNesting = 1000

// The codes JSON-RPC and the 2026-07-28 transport name.
const (
	codeParseError      = -32700
	codeInvalidRequest  = -32600
	codeInternalError   = -32603
	codeMethodNotFound  = -32601
	codeInvalidParams   = -32602
	codeHeaderMismatch  = -32020
	codeUnsupportedMeta = -32022
)

var integerID = regexp.MustCompile(`^-?(0|[1-9][0-9]*)$`)

// message is the one JSON-RPC message a body holds, read as far as routing it
// needs. A notification has no id.
type message struct {
	ID     jsontext.Value
	Method string
	Params jsontext.Value
}

func (m message) isNotification() bool { return len(m.ID) == 0 }

// rpcFailure is a JSON-RPC error and the status it is answered with.
type rpcFailure struct {
	Status  int
	Code    int
	Message string
	// ID is the request's id where it is a string or an integer, else null.
	ID   jsontext.Value
	Data any
}

// readMessage is the message of a body, or why the body is none. It runs no
// method and looks at no header.
func readMessage(body []byte) (message, *rpcFailure) {
	if err := checkSyntax(body); err != nil {
		return message{}, err
	}
	switch first := bytes.TrimLeft(body, " \t\r\n")[0]; {
	case first == '[':
		return message{}, invalidRequest("A batch is not served: send one message a request.")
	case first != '{':
		return message{}, invalidRequest("A message is a JSON object.")
	}

	var envelope struct {
		JSONRPC jsontext.Value `json:"jsonrpc"`
		ID      jsontext.Value `json:"id"`
		Method  jsontext.Value `json:"method"`
		Params  jsontext.Value `json:"params"`
	}
	if err := json.Unmarshal(body, &envelope, jsontext.AllowDuplicateNames(true)); err != nil {
		return message{}, parseError(err)
	}

	id := readableID(envelope.ID)
	if string(envelope.JSONRPC) != `"2.0"` {
		return message{}, &rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidRequest, Message: `"jsonrpc" must be "2.0".`, ID: id}
	}
	if envelope.Method.Kind() != '"' {
		return message{}, &rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidRequest, Message: `"method" must be a string.`, ID: id}
	}
	if len(envelope.ID) > 0 && id == nil {
		return message{}, invalidRequest(`"id" must be a string or an integer.`)
	}
	var method string
	if err := json.Unmarshal(envelope.Method, &method); err != nil {
		return message{}, parseError(err)
	}
	m := message{ID: id, Method: method, Params: envelope.Params}
	if len(m.Params) > 0 && m.Params.Kind() != '{' && !m.isNotification() {
		return message{}, &rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidParams, Message: `"params" must be an object.`, ID: id}
	}

	return m, nil
}

// readableID is the id as sent where it is a string or an integer, else nil.
func readableID(raw jsontext.Value) jsontext.Value {
	switch raw.Kind() {
	case '"':
		return raw.Clone()
	case '0':
		if _, err := strconv.ParseInt(string(raw), 10, 64); err == nil && integerID.Match(raw) {
			return raw.Clone()
		}
	}

	return nil
}

// checkSyntax is a failure for a body that is not exactly one JSON value, or
// nests past maxNesting. It reads token by token, so nothing deep is built.
func checkSyntax(body []byte) *rpcFailure {
	decoder := jsontext.NewDecoder(bytes.NewReader(body), jsontext.AllowDuplicateNames(true))
	values := 0
	for {
		_, err := decoder.ReadToken()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return parseError(err)
		}
		if decoder.StackDepth() > maxNesting {
			return invalidRequest("The message nests too deep.")
		}
		if decoder.StackDepth() == 0 {
			values++
		}
	}
	if values != 1 {
		return &rpcFailure{Status: http.StatusBadRequest, Code: codeParseError, Message: "The body is not one JSON value."}
	}

	return nil
}

func parseError(error) *rpcFailure {
	return &rpcFailure{Status: http.StatusBadRequest, Code: codeParseError, Message: "The body is not valid JSON."}
}

func invalidRequest(text string) *rpcFailure {
	return &rpcFailure{Status: http.StatusBadRequest, Code: codeInvalidRequest, Message: text}
}
