package media

import (
	"bytes"
	"encoding/binary"
	"image"
	"image/color"
	"image/jpeg"
	"image/png"
	"testing"

	"github.com/gen2brain/gav1d/avif"
	xwebp "golang.org/x/image/webp"
)

// exifJPEG is a JPEG 30 by 20, red on its stored left, with an orientation and a
// marker to look for in its copies.
func exifJPEG(t testing.TB, order binary.ByteOrder, value int) []byte {
	stored := image.NewRGBA(image.Rect(0, 0, 30, 20))
	for y := range 20 {
		for x := range 30 {
			shade := color.RGBA{B: 255, A: 255}
			if x < 15 {
				shade = color.RGBA{R: 255, A: 255}
			}
			stored.Set(x, y, shade)
		}
	}
	var encoded bytes.Buffer
	if err := jpeg.Encode(&encoded, stored, nil); err != nil {
		t.Fatal(err)
	}

	tiff := []byte("II")
	if order == binary.BigEndian {
		tiff = []byte("MM")
	}
	for _, part := range []any{uint16(42), uint32(8), uint16(1), uint16(orientationTag), uint16(shortType), uint32(1), uint16(value), uint16(0)} {
		var err error
		if tiff, err = binary.Append(tiff, order, part); err != nil {
			t.Fatal(err)
		}
	}
	segment := append([]byte("Exif\x00\x00"), tiff...)
	segment = append(segment, "mainstay-exif-marker"...)
	head := binary.BigEndian.AppendUint16([]byte{0xff, 0xd8, 0xff, 0xe1}, uint16(len(segment)+2))

	return append(append(head, segment...), encoded.Bytes()[2:]...)
}

func TestAJPEGIsTurnedByItsOrientationAndCopiedWithoutItsMetadata(t *testing.T) {
	for _, order := range []binary.ByteOrder{binary.LittleEndian, binary.BigEndian} {
		data := exifJPEG(t, order, 6)
		picture, err := Decode(data)
		if err != nil {
			t.Fatal(err)
		}
		width, height := picture.Size()
		// Turned a quarter clockwise, the stored left is the top.
		if width != 20 || height != 30 || picture.pixels.NRGBAAt(10, 3).R < 200 || picture.pixels.NRGBAAt(10, 26).B < 200 {
			t.Fatalf("%v: %dx%d, top %v", order, width, height, picture.pixels.NRGBAAt(10, 3))
		}
		for _, format := range []string{"avif", "webp"} {
			copied, err := picture.Copy(image.Rect(0, 0, width, height), 10, 15, format)
			if err != nil {
				t.Fatal(err)
			}
			if bytes.Contains(bytes.ToLower(copied), []byte("exif")) || bytes.Contains(copied, []byte("mainstay-exif-marker")) {
				t.Errorf("%s holds the original's metadata", format)
			}
		}
	}
}

func TestEveryOrientationKeepsTheCornerWhereItIsSeen(t *testing.T) {
	stored := image.NewNRGBA(image.Rect(0, 0, 3, 2))
	stored.SetNRGBA(0, 0, color.NRGBA{R: 1, A: 255})
	// Where the stored top left corner is seen, by orientation.
	for orientation, want := range map[int]image.Point{
		1: {0, 0}, 2: {2, 0}, 3: {2, 1}, 4: {0, 1}, 5: {0, 0}, 6: {1, 0}, 7: {1, 2}, 8: {0, 2},
	} {
		if seen := upright(stored, orientation); seen.NRGBAAt(want.X, want.Y).R != 1 {
			t.Errorf("orientation %d: the corner is not at %v", orientation, want)
		}
	}
}

func TestCopiesKeepTransparency(t *testing.T) {
	clear := image.NewNRGBA(image.Rect(0, 0, 16, 16))
	for y := range 16 {
		for x := range 8 {
			clear.SetNRGBA(x, y, color.NRGBA{G: 255, A: 255})
		}
	}
	var encoded bytes.Buffer
	if err := png.Encode(&encoded, clear); err != nil {
		t.Fatal(err)
	}
	picture, err := Decode(encoded.Bytes())
	if err != nil {
		t.Fatal(err)
	}
	for format, decode := range map[string]func([]byte) (image.Image, error){
		"webp": func(data []byte) (image.Image, error) { return xwebp.Decode(bytes.NewReader(data)) },
		"avif": func(data []byte) (image.Image, error) { return avif.Decode(bytes.NewReader(data)) },
	} {
		copied, err := picture.Copy(clear.Rect, 16, 16, format)
		if err != nil {
			t.Fatal(err)
		}
		decoded, err := decode(copied)
		if err != nil {
			t.Fatal(err)
		}
		_, _, _, opaque := decoded.At(2, 8).RGBA()
		_, _, _, transparent := decoded.At(13, 8).RGBA()
		if opaque < 0xf000 || transparent > 0x1000 {
			t.Errorf("%s: alpha %x and %x", format, opaque, transparent)
		}
	}
}

func FuzzOrientation(f *testing.F) {
	f.Add(exifJPEG(f, binary.LittleEndian, 8))
	f.Add([]byte("\xff\xd8\xff\xe1\x00\x10Exif\x00\x00II*\x00\xff\xff\xff\xff"))
	f.Add([]byte("\xff\xd8\xff\xe1\xff\xff"))
	f.Fuzz(func(t *testing.T, data []byte) {
		if found := orientation(data); found < 1 || found > 8 {
			t.Errorf("orientation %d", found)
		}
	})
}

func TestAFileIsWhatItsBytesSay(t *testing.T) {
	for name, data := range map[string]string{
		"page.html": "<script>", "page.pdf": "<script>", "shot.png.svg": "<svg/>", "sheet.docx": "PK\x03\x04", "binary.txt": "a\x00b",
	} {
		if kind, _, _, err := Identify([]byte(data), name); err == nil {
			t.Errorf("%s was taken as a %s", name, kind)
		}
	}
	if kind, mediaType, _, err := Identify([]byte("%PDF-1.7"), "a.PDF"); err != nil || kind != "document" || mediaType != "application/pdf" {
		t.Errorf("a PDF is %s %s %v", kind, mediaType, err)
	}
	for given, want := range map[string]string{"a/b\\c\n.pdf": "abc.pdf", "  ": "file"} {
		if clean := CleanName(given); clean != want {
			t.Errorf("%q cleaned to %q", given, clean)
		}
	}
}

// The table the Rust app holds the same rule to.
func TestADocumentIsItsExtensionAndItsBytesTogether(t *testing.T) {
	const (
		ole      = "\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"
		office   = "PK\x03\x04....[Content_Types].xml....word/document.xml"
		open     = "PK\x03\x04..........................mimetypeapplication/vnd.oasis.opendocument.textPK"
		template = "PK\x03\x04..........................mimetypeapplication/vnd.oasis.opendocument.text-templatePK"
	)
	for _, one := range []struct {
		name, data string
		taken      bool
	}{
		{"a.PDF", "%PDF-1.7", true}, {"a.doc", ole, true}, {"a.docx", office, true}, {"a.odt", open, true},
		{"a.zip", "PK\x03\x04junk", true}, {"a.zip", "PK\x05\x06", true}, {"a.csv", "a,b\n", true},
		{"a.txt", "caf\xe9\n", true}, {"a.txt", "\x93quoted\x94\r\n", true}, {"a.txt", "\x1b[1ma\t\x0c\x07", true},
		{"a.txt", `{"a":1}`, true},
		{"a.pdf", "text", false}, {"a.html", "<html>", false}, {"a.docx", "PK\x03\x04junk", false},
		{"a.xlsx", office, false}, {"a.ods", open, false}, {"a.odt", template, false}, {"a.txt", "", false},
		{"a.txt", "a", false}, {"a.txt", " <script>", false}, {"a.txt", "\xef\xbb\xbf\n<svg/>", false},
		{"a.txt", "a\x00", false}, {"a.txt", "a\x01", false}, {"a.csv", "a\x1a", false},
		{"a.txt", "\xff\xfea\x00", false}, {"pdf", "%PDF-", false},
	} {
		if _, _, _, err := Identify([]byte(one.data), one.name); (err == nil) != one.taken {
			t.Errorf("%s %q: %v", one.name, one.data, err)
		}
	}
}
