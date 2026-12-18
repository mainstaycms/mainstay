package mcp

import (
	"context"
	"encoding/json/jsontext"
	"errors"
	"fmt"
	"net/http"
	"slices"

	"github.com/modelcontextprotocol/go-sdk/jsonrpc"
	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/content"
	"mainstay/handlers/about"
	"mainstay/services"
)

// session is one request's: the web request its tools run as, and the fault a
// tool met, which is answered by the framework, not as a refusal.
type session struct {
	request *web.Request
	fault   error
	// unlisted says a tool was refused for a handle nobody may read, which
	// every handle is answered alike down to the headers.
	unlisted bool
}

// serverFor is the server of one request, with the tools as its caller lists
// them: a server holds nothing between requests.
func serverFor(request *http.Request) *mcp.Server {
	current, found := request.Context().Value(sessionKey{}).(*session)
	if !found {
		return nil
	}
	server := mcp.NewServer(&mcp.Implementation{Name: about.Name, Version: about.Version}, &mcp.ServerOptions{
		Instructions:              instructions,
		Capabilities:              &mcp.ServerCapabilities{Tools: &mcp.ToolCapabilities{}},
		SupportedProtocolVersions: servedVersions,
	})
	readable := access.CallerOf(current.request).Views(services.From(current.request).Types)
	for _, served := range tools {
		server.AddTool(served.listed(readable), current.handle(served))
	}

	return server
}

// listed is the tool as tools/list gives it to a caller who may read the types.
func (t tool) listed(readable content.Types) *mcp.Tool {
	properties := map[string]any{}
	names := []string{}
	for _, argument := range t.arguments {
		property := map[string]any{"type": string(argument.kind)}
		if argument.kind == kindArray {
			property["items"] = map[string]any{"type": string(kindString)}
		}
		if handles := handlesOf(argument.handles, readable); len(handles) > 0 {
			property["enum"] = handles
		}
		properties[argument.name] = property
		if argument.required {
			names = append(names, argument.name)
		}
	}
	schema := map[string]any{"type": "object", "properties": properties}
	if len(names) > 0 {
		schema["required"] = names
	}
	destructive := t.destructive

	return &mcp.Tool{
		Name:        t.name,
		Description: t.description,
		InputSchema: schema,
		Annotations: &mcp.ToolAnnotations{ReadOnlyHint: t.readOnly, DestructiveHint: &destructive, IdempotentHint: t.idempotent},
	}
}

// handlesOf is the handles of the readable types of a shape, in the order
// GET /types lists them.
func handlesOf(wanted shape, readable content.Types) []string {
	handles := []string{}
	if wanted == noShape {
		return handles
	}
	for _, view := range readable {
		if wanted == anyType || (wanted == globalTypes) == view.IsGlobal() {
			handles = append(handles, view.Handle)
		}
	}

	return handles
}

// isUnlisted says the route refused with the 401 for a handle nobody may read.
func isUnlisted(answered *web.Response) bool {
	refusal, ok := errors.AsType[*web.Error](answered.Cause())

	return ok && refusal.Header.Get(web.RequestIDHeader) == access.UnlistedRequestID
}

// handle is what runs the tool: its arguments are checked, then its route is
// called, and what the route answered is the answer.
func (s *session) handle(served tool) mcp.ToolHandler {
	return func(_ context.Context, request *mcp.CallToolRequest) (result *mcp.CallToolResult, err error) {
		defer func() {
			if recovered := recover(); recovered != nil {
				s.fault, result, err = fmt.Errorf("mcp tool %s: %v", served.name, recovered), nil, errors.New("fault")
			}
		}()
		given, err := readArguments(jsontext.Value(request.Params.Arguments))
		if err != nil {
			return nil, &jsonrpc.Error{Code: codeInvalidParams, Message: `"arguments" must be an object.`}
		}
		if lines := given.refusals(served.arguments); len(lines) > 0 {
			return refused(slices.Clone(lines)), nil
		}
		answered := served.route(given).run(s.request)
		s.unlisted = s.unlisted || isUnlisted(answered)
		outcome, fault := resultOf(served, answered)
		if fault != nil {
			s.fault = fault

			return nil, errors.New("fault")
		}

		return outcome, nil
	}
}
