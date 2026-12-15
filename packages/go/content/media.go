package content

import (
	"errors"
	"fmt"
	"image"
	"maps"
	"math"
	"slices"
	"strings"
)

// The kinds of item the media library holds.
const (
	ImageKind    = "image"
	DocumentKind = "document"
)

// An item's visibility.
const (
	PublicItem     = "public"
	RestrictedItem = "restricted"
)

// DocumentTypes is every kind of document the library holds, by extension: the
// type it is stored and served as. Nothing a browser would run is one.
var DocumentTypes = map[string]string{
	"pdf":  "application/pdf",
	"doc":  "application/msword",
	"docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
	"xls":  "application/vnd.ms-excel",
	"xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
	"ppt":  "application/vnd.ms-powerpoint",
	"pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
	"odt":  "application/vnd.oasis.opendocument.text",
	"ods":  "application/vnd.oasis.opendocument.spreadsheet",
	"odp":  "application/vnd.oasis.opendocument.presentation",
	"txt":  "text/plain",
	"csv":  "text/csv",
	"zip":  "application/zip",
}

// ExtensionOfType is the extension a document's stored type belongs to.
func ExtensionOfType(mediaType string) string {
	for extension, found := range DocumentTypes {
		if found == mediaType {
			return extension
		}
	}

	return ""
}

// CopyFormats are the formats every copy of an image is written in.
var CopyFormats = []string{"avif", "webp"}

// MediaItem is one item of the library.
type MediaItem struct {
	ID         int64
	Kind       string
	Hash       string
	Type       string
	Name       string
	Bytes      int64
	Width      int
	Height     int
	Focal      [2]int
	Visibility string
	// By locale.
	Alt, Title, Description map[string]string
}

// IsPublic fails closed: anything but public is restricted.
func (m MediaItem) IsPublic() bool {
	return m.Visibility == PublicItem
}

// DocumentName is the name a document is served under.
func (m MediaItem) DocumentName() string {
	return m.Hash + "." + ExtensionOfType(m.Type)
}

// Size is one size an image is copied at. A Height of 0 keeps the shape.
type Size struct {
	Width, Height int
}

func sizeOf(declared []int) Size {
	size := Size{Width: declared[0]}
	if len(declared) == 2 {
		size.Height = declared[1]
	}

	return size
}

// The narrowest half or quarter of a size that is made.
const narrowestFraction = 150

// copiesOf is a declared size and its half and quarter, by the name a payload
// gives each.
func copiesOf(name string, size Size) map[string]Size {
	copies := map[string]Size{name: size}
	for _, fraction := range []struct {
		suffix  string
		divisor int
	}{{"@0.5", 2}, {"@0.25", 4}} {
		width := size.Width / fraction.divisor
		if width < narrowestFraction {
			break
		}
		half := Size{Width: width}
		if size.Height > 0 {
			half.Height = max(1, size.Height/fraction.divisor)
		}
		copies[name+fraction.suffix] = half
	}

	return copies
}

// Copies is every size a field shows an image at, fractions included.
func (f Field) Copies() map[string]Size {
	copies := map[string]Size{}
	for name, declared := range f.Sizes {
		maps.Copy(copies, copiesOf(name, sizeOf(declared)))
	}

	return copies
}

// ImageSizes is every size any image field of any type declares, once each.
func (types Types) ImageSizes() []Size {
	sizes := map[Size]bool{}
	var fields []Field
	for _, declared := range types {
		fields = append(fields, declared.Fields...)
	}
	for _, block := range types.SiteBlocks() {
		fields = append(fields, block.Fields...)
	}
	for _, field := range fields {
		if field.Type == Image {
			for _, size := range field.Copies() {
				sizes[size] = true
			}
		}
	}

	return slices.Collect(maps.Keys(sizes))
}

// CopyName is the file name of a copy, which says everything it is made of.
func (m MediaItem) CopyName(size Size, format string) string {
	if size.Height == 0 {
		return fmt.Sprintf("%s-%d.%s", m.Hash, size.Width, format)
	}

	return fmt.Sprintf("%s-%dx%d-%d-%d.%s", m.Hash, size.Width, size.Height, m.Focal[0], m.Focal[1], format)
}

// Cut is the region of an upright original a size is made from, and what the
// copy of it measures. Nothing is enlarged.
func (m MediaItem) Cut(size Size) (region image.Rectangle, width, height int) {
	width, height = m.Width, m.Height
	if size.Height > 0 {
		if m.Width*size.Height > m.Height*size.Width {
			width = max(1, min(m.Width, rounded(m.Height*size.Width, size.Height)))
		} else {
			height = max(1, min(m.Height, rounded(m.Width*size.Height, size.Width)))
		}
	}
	around := func(length, cut, percent int) int {
		return max(0, min(length-cut, int(math.Round(float64(length*percent)/100-float64(cut)/2))))
	}
	left, top := around(m.Width, width, m.Focal[0]), around(m.Height, height, m.Focal[1])
	region = image.Rect(left, top, left+width, top+height)

	switch {
	case width <= size.Width && (size.Height == 0 || height <= size.Height):
	case size.Height == 0:
		width, height = size.Width, max(1, rounded(height*size.Width, width))
	default:
		width, height = size.Width, size.Height
	}

	return region, width, height
}

// rounded is the quotient to the nearest whole number, half up.
func rounded(dividend, divisor int) int {
	return int(math.Round(float64(dividend) / float64(divisor)))
}

// IsMedia says the field holds one item of the media library, by its id.
func (f Field) IsMedia() bool {
	return f.Type == Image || f.Type == File
}

// Takes says the field may be given the item.
func (f Field) Takes(item MediaItem) bool {
	if f.Type == Image {
		return item.Kind == ImageKind
	}

	return item.Kind == DocumentKind && (f.Accept == nil || slices.Contains(f.Accept, ExtensionOfType(item.Type)))
}

// Library is the items a reader may be shown, and where their files are.
type Library struct {
	Items map[int64]MediaItem
	// Address is where a file of an item is reached.
	Address func(item MediaItem, file string) string
}

type imageAnswer struct {
	ID    int64                 `json:"id"`
	Alt   *string               `json:"alt"`
	Focal [2]int                `json:"focal"`
	Sizes map[string]copyAnswer `json:"sizes"`
}

type copyAnswer struct {
	Src    string `json:"src"`
	AVIF   string `json:"avif"`
	WebP   string `json:"webp"`
	Width  int    `json:"width"`
	Height int    `json:"height"`
}

type fileAnswer struct {
	ID          int64   `json:"id"`
	Name        string  `json:"name"`
	Type        string  `json:"type"`
	Bytes       int64   `json:"bytes"`
	Title       *string `json:"title"`
	Description *string `json:"description"`
	Visibility  string  `json:"visibility"`
	URL         string  `json:"url"`
}

// mediaServed is an image or file field's value in a payload: the item where the
// library shows it, and otherwise its id, whatever the reason.
func (f Field) mediaServed(value any, locale string, library Library) any {
	id, held := value.(int64)
	if !held {
		return value
	}
	item, shown := library.Items[id]
	if !shown || (f.Type == Image) != (item.Kind == ImageKind) {
		return id
	}
	if f.Type == File {
		return fileAnswer{
			ID: id, Name: item.Name, Type: item.Type, Bytes: item.Bytes,
			Title: translated(item.Title, locale), Description: translated(item.Description, locale),
			Visibility: item.Visibility, URL: library.Address(item, item.DocumentName()),
		}
	}

	answer := imageAnswer{ID: id, Alt: translated(item.Alt, locale), Focal: item.Focal, Sizes: map[string]copyAnswer{}}
	for name, size := range f.Copies() {
		_, width, height := item.Cut(size)
		webp := library.Address(item, item.CopyName(size, "webp"))
		answer.Sizes[name] = copyAnswer{
			Src: webp, WebP: webp, AVIF: library.Address(item, item.CopyName(size, "avif")),
			Width: width, Height: height,
		}
	}

	return answer
}

func translated(byLocale map[string]string, locale string) *string {
	if text, found := byLocale[locale]; found {
		return &text
	}

	return nil
}

func validateMedia(field Field) error {
	if field.Type != Image && field.Sizes != nil {
		return errors.New("has sizes but is no image")
	}
	if field.Type != File && field.Accept != nil {
		return errors.New("accepts extensions but is no file")
	}
	if field.IsMedia() && field.Default != nil {
		return errors.New("holds media, which has no default")
	}
	if field.Type == Image && len(field.Sizes) == 0 {
		return errors.New("is an image shown at no size")
	}
	for name, size := range field.Sizes {
		if name == "" || strings.Contains(name, "@") {
			return fmt.Errorf("has a size named %q", name)
		}
		if len(size) < 1 || len(size) > 2 || slices.Min(size) < 1 {
			return fmt.Errorf("has a size %q that is no width, nor width and height, of at least 1", name)
		}
	}
	if field.Accept != nil && len(field.Accept) == 0 {
		return errors.New("accepts no extension")
	}
	for _, extension := range field.Accept {
		if _, known := DocumentTypes[extension]; !known {
			return fmt.Errorf("accepts %q, which the library does not hold", extension)
		}
	}

	return nil
}

// ImageID and FileID declare an image and a file field.
type (
	ImageID int64
	FileID  int64
)
