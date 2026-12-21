// Package assets holds the admin's stylesheet, script and fonts: the files of
// the shared build, packages/cms/dist, which are served as they are.
package assets

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"os"
	"path"
	"strings"
	"sync"
)

// Dist is the folder of the build. It is read once, on first use, into memory:
// a request names a file only to look it up among those read, so nothing it
// holds reaches any other file.
type Dist struct {
	Folder string

	once  sync.Once
	files map[string]File
	err   error
}

// File is one file of the build.
type File struct {
	Bytes       []byte
	ContentType string
	// ETag is the file's digest, which changes whenever its bytes do.
	ETag string
}

var contentTypes = map[string]string{
	".css":   "text/css; charset=utf-8",
	".js":    "text/javascript; charset=utf-8",
	".woff2": "font/woff2",
	".txt":   "text/plain; charset=utf-8",
}

// Lookup is the file of that name, where the build has one.
func (d *Dist) Lookup(name string) (File, bool, error) {
	d.once.Do(d.load)
	found, ok := d.files[name]

	return found, ok, d.err
}

// load reads each regular file of the folder that is not hidden and has a type
// to be served as.
func (d *Dist) load() {
	entries, err := os.ReadDir(d.Folder)
	if err != nil {
		d.err = fmt.Errorf("reading the admin's build, MAINSTAY_DIST: %w", err)

		return
	}

	d.files = map[string]File{}
	for _, entry := range entries {
		name := entry.Name()
		contentType, served := contentTypes[path.Ext(name)]
		if !served || strings.HasPrefix(name, ".") || !entry.Type().IsRegular() {
			continue
		}
		bytes, err := os.ReadFile(path.Join(d.Folder, name))
		if err != nil {
			d.err = fmt.Errorf("reading the admin's build, MAINSTAY_DIST: %w", err)

			return
		}
		digest := sha256.Sum256(bytes)
		d.files[name] = File{Bytes: bytes, ContentType: contentType, ETag: `"` + hex.EncodeToString(digest[:16]) + `"`}
	}
}
