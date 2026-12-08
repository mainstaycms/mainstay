package middleware

import "go.laravel.com/web"

// LeaveBodyUnread keeps the router from parsing the body before the handler
// runs: it would answer malformed JSON with a 400 of its own, ahead of the
// handler's 404, 401 and 403. The handler reads r.Body itself, still under the
// route's body limit.
type LeaveBodyUnread struct{}

func (LeaveBodyUnread) Handle(r *web.Request, next web.Next) *web.Response {
	route := r.Route()
	route.Standard = true
	r.SetRoute(route)

	return next(r)
}
