// Package media serves the files of the media library.
package media

import (
	"net/http"

	"go.laravel.com/storage"
	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

// Show is a file of a public item.
func Show(r *web.Request) *web.Response {
	return serve(r, content.MediaItem.IsPublic)
}

// ShowSigned is a file of any item, to who holds its signed address. The
// signature is judged before anything is looked at, so a refusal tells nothing
// of what is there.
func ShowSigned(r *web.Request) *web.Response {
	if !handlers.IsSigned(r) {
		return refusal(http.StatusForbidden, "Forbidden")
	}

	return serve(r, func(content.MediaItem) bool { return true })
}

// Every file not served is this one answer, whatever the reason.
func refusal(status int, message string) *web.Response {
	response := web.Text(message).WithStatus(status)
	response.Header.Set("Cache-Control", "no-store")
	response.Header.Set("X-Content-Type-Options", "nosniff")

	return response
}

func serve(r *web.Request, isServed func(content.MediaItem) bool) *web.Response {
	file, found, err := actions.FindMediaFile(r, services.From(r).Types, r.PathValue("file"))
	if err != nil {
		return web.Fail(err)
	}
	if !found || !isServed(file.Item) {
		return refusal(http.StatusNotFound, "Not found")
	}
	disk := storage.From(r).Disk(actions.MediaDisk)
	written, err := disk.Exists(r, file.Path)
	if err != nil {
		return web.Fail(err)
	}
	if !written {
		return refusal(http.StatusNotFound, "Not found")
	}

	// What may be cached nowhere is never answered 304 or 412, which the file
	// server would for If-None-Match: * or a date.
	if !file.Item.IsPublic() {
		for _, condition := range []string{"If-Match", "If-None-Match", "If-Modified-Since", "If-Unmodified-Since"} {
			r.Header.Del(condition)
		}
	}
	response := web.DiskFile(disk, file.Path)
	response.Header.Set("Content-Type", file.ContentType)
	// The framework sets the same policy, spelled the other way round, as it
	// writes a disk file.
	response.Then(func(_ *web.Request, sent *web.Response) error {
		sent.Header.Set("Content-Security-Policy", "default-src 'none'; sandbox")

		return nil
	})
	response.Header.Set("Content-Disposition", file.Disposition)
	if file.Item.IsPublic() {
		// A name says everything a file is made of, so it never changes.
		response.Header.Set("Cache-Control", "public, max-age=31536000, immutable")
		response.Header.Set("ETag", `"`+r.PathValue("file")+`"`)
	} else {
		response.Header.Set("Cache-Control", "private, no-store")
	}

	return response
}
