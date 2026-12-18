package mcp

import (
	stdjson "encoding/json"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"net/http"
	"slices"
	"strings"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.laravel.com/web"
)

// resultOf is a tool's result from what its route answered: the body as
// structured content and as text, nothing where the route answered 204, a
// refusal where it refused. A route's fault is returned as one.
func resultOf(served tool, answered *web.Response) (*mcp.CallToolResult, error) {
	switch status := answered.Status; {
	case status == http.StatusOK || status == http.StatusCreated:
		return payload(served, answered.Body)
	case status == http.StatusNoContent:
		return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: "Done."}}}, nil
	case status >= 400 && status < 500:
		return refused(refusalOf(answered)), nil
	}

	return nil, errors.Join(answered.Cause(), errors.New("a route answered with an unexpected status"))
}

func payload(served tool, body []byte) (*mcp.CallToolResult, error) {
	if served.name == "list-types" {
		var listed struct {
			Data jsontext.Value `json:"data"`
		}
		if err := json.Unmarshal(body, &listed); err != nil {
			return nil, err
		}
		body = append(append([]byte(`{"types":`), listed.Data...), '}')
	}

	return &mcp.CallToolResult{
		Content:           []mcp.Content{&mcp.TextContent{Text: string(body)}},
		StructuredContent: stdjson.RawMessage(body),
	}, nil
}

func refused(lines []string) *mcp.CallToolResult {
	return &mcp.CallToolResult{IsError: true, Content: []mcp.Content{&mcp.TextContent{Text: strings.Join(lines, "\n")}}}
}

// refusalOf says why a route refused: a line for each field its 422 names, else
// its message.
func refusalOf(answered *web.Response) []string {
	var body struct {
		Message string              `json:"message"`
		Errors  map[string][]string `json:"errors"`
	}
	_ = json.Unmarshal(answered.Body, &body)

	var lines []string
	for field, messages := range body.Errors {
		lines = append(lines, field+": "+strings.Join(messages, " "))
	}
	slices.Sort(lines)
	if len(lines) > 0 {
		return lines
	}
	if message := strings.TrimSpace(body.Message); message != "" {
		return []string{message}
	}
	if refusal, ok := errors.AsType[*web.Error](answered.Cause()); ok && strings.TrimSpace(refusal.Message) != "" {
		return []string{refusal.Message}
	}

	return []string{http.StatusText(answered.Status)}
}
