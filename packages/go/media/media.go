// Package media reads the files of the library and makes the copies of an image.
// It touches no database and no disk.
package media

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"image"
	"image/draw"
	"image/gif"
	"image/jpeg"
	"image/png"
	"path"
	"slices"
	"strings"
	"unicode"

	"github.com/deepteams/webp"
	"github.com/deepteams/webp/animation"
	"github.com/gen2brain/gav1d/avif"
	xdraw "golang.org/x/image/draw"
	xwebp "golang.org/x/image/webp"

	"mainstay/content"
)

const (
	webpQuality = 80
	avifQuality = 60
	avifSpeed   = 6
)

const longestName = 255

// Hash names every file of an item.
func Hash(data []byte) string {
	sum := sha256.Sum256(data)

	return hex.EncodeToString(sum[:])
}

// CleanName is a file's name with no path and no control characters.
func CleanName(name string) string {
	name = strings.Map(func(character rune) rune {
		if unicode.IsControl(character) || character == '/' || character == '\\' {
			return -1
		}

		return character
	}, strings.ToValidUTF8(name, ""))
	name = strings.TrimSpace(name)
	if characters := []rune(name); len(characters) > longestName {
		name = strings.TrimSpace(string(characters[:longestName]))
	}
	if name == "" {
		return "file"
	}

	return name
}

// Identify is what the library holds a file as: an image by its bytes alone, and
// otherwise a document by its extension and bytes together. The picture is nil
// for a document.
func Identify(data []byte, name string) (kind, mediaType string, picture *Picture, err error) {
	if imageType(data) != "" {
		picture, err = Decode(data)

		return content.ImageKind, imageType(data), picture, err
	}
	extension := strings.ToLower(strings.TrimPrefix(path.Ext(name), "."))
	mediaType, known := content.DocumentTypes[extension]
	if !known || !isDocument(data, extension, mediaType) {
		return "", "", nil, fmt.Errorf("%q is no image and no document the library holds", name)
	}

	return content.DocumentKind, mediaType, nil, nil
}

func imageType(data []byte) string {
	switch {
	case bytes.HasPrefix(data, []byte("\xff\xd8\xff")):
		return "image/jpeg"
	case bytes.HasPrefix(data, []byte("\x89PNG\r\n\x1a\n")):
		return "image/png"
	case bytes.HasPrefix(data, []byte("GIF87a")), bytes.HasPrefix(data, []byte("GIF89a")):
		return "image/gif"
	case len(data) > 12 && string(data[:4]) == "RIFF" && string(data[8:12]) == "WEBP":
		return "image/webp"
	}

	return ""
}

// The folder an Office file holds, which tells it from any other zip, and how
// far from the end its central directory, which names every entry, is looked for.
var officeFolders = map[string]string{"docx": "word/", "xlsx": "xl/", "pptx": "ppt/"}

const directoryBytes = 512 * 1024

const (
	zipSignature = "PK\x03\x04"
	// A zip holding nothing is its end record alone.
	emptyZipSignature = "PK\x05\x06"
	// The compound file Office wrote before its XML formats.
	oleSignature = "\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"
)

func isDocument(data []byte, extension, mediaType string) bool {
	isZip := bytes.HasPrefix(data, []byte(zipSignature))
	switch extension {
	case "pdf":
		return bytes.HasPrefix(data, []byte("%PDF-"))
	case "doc", "xls", "ppt":
		return bytes.HasPrefix(data, []byte(oleSignature))
	case "txt", "csv":
		return isText(data)
	case "zip":
		return isZip || bytes.HasPrefix(data, []byte(emptyZipSignature))
	}
	if folder, office := officeFolders[extension]; office {
		directory := data[max(0, len(data)-directoryBytes):]

		return isZip && bytes.Contains(directory, []byte("[Content_Types].xml")) && bytes.Contains(directory, []byte(folder))
	}

	// An OpenDocument file's first entry, stored, says its own type: the name
	// begins at byte 30, then the type, then the next entry. A longer type, such
	// as a template's, is another kind.
	return isZip && len(data) > 30 && bytes.HasPrefix(data[30:], []byte("mimetype"+mediaType+"PK"))
}

// isText is two bytes or more, none a control byte no text holds, and no markup
// at the start.
func isText(data []byte) bool {
	control := func(b byte) bool { return b <= 0x06 || b >= 0x0e && b <= 0x1f && b != 0x1b }
	body := bytes.TrimLeft(bytes.TrimPrefix(data, []byte("\xef\xbb\xbf")), " \t\n\f\r")

	return len(data) > 1 && !slices.ContainsFunc(data, control) && !bytes.HasPrefix(body, []byte("<"))
}

// Picture is a decoded image, upright, and nothing of its file but its pixels.
type Picture struct {
	pixels *image.NRGBA
}

// Size is the upright width and height.
func (p *Picture) Size() (int, int) {
	return p.pixels.Rect.Dx(), p.pixels.Rect.Dy()
}

// Decode reads an image, an animated one by its first frame, and turns a JPEG by
// its EXIF orientation.
func Decode(data []byte) (*Picture, error) {
	decoded, err := decodeFrame(data)
	if err != nil {
		return nil, fmt.Errorf("decoding the image: %w", err)
	}
	pixels := image.NewNRGBA(image.Rect(0, 0, decoded.Bounds().Dx(), decoded.Bounds().Dy()))
	draw.Draw(pixels, pixels.Rect, decoded, decoded.Bounds().Min, draw.Src)
	if imageType(data) == "image/jpeg" {
		pixels = upright(pixels, orientation(data))
	}

	return &Picture{pixels}, nil
}

func decodeFrame(data []byte) (image.Image, error) {
	reader := bytes.NewReader(data)
	switch imageType(data) {
	case "image/jpeg":
		return jpeg.Decode(reader)
	case "image/png":
		return png.Decode(reader)
	case "image/gif":
		return firstGIFFrame(data)
	case "image/webp":
		if isAnimatedWebP(data) {
			return firstWebPFrame(data)
		}

		return xwebp.Decode(reader)
	}

	return nil, errors.New("is no JPEG, PNG, GIF or WebP")
}

// A GIF's first frame may cover only part of the picture.
func firstGIFFrame(data []byte) (image.Image, error) {
	config, err := gif.DecodeConfig(bytes.NewReader(data))
	if err != nil {
		return nil, err
	}
	frame, err := gif.Decode(bytes.NewReader(data))
	if err != nil {
		return nil, err
	}
	canvas := image.NewNRGBA(image.Rect(0, 0, config.Width, config.Height))
	draw.Draw(canvas, frame.Bounds(), frame, frame.Bounds().Min, draw.Src)

	return canvas, nil
}

// The animation bit of the VP8X chunk, which comes first where there is one.
func isAnimatedWebP(data []byte) bool {
	return len(data) > 20 && string(data[12:16]) == "VP8X" && data[20]&0x02 != 0
}

func firstWebPFrame(data []byte) (image.Image, error) {
	animated, err := animation.DecodeBytes(data)
	if err != nil {
		return nil, err
	}
	frames, err := animation.NewAnimDecoder(animated)
	if err != nil {
		return nil, err
	}
	frame, _, err := frames.NextFrame()

	return frame, err
}

// Copy is a region of the picture at a width and height, encoded as AVIF or
// WebP. It holds pixels alone, so no metadata of the original.
func (p *Picture) Copy(region image.Rectangle, width, height int, format string) ([]byte, error) {
	scaled := image.NewNRGBA(image.Rect(0, 0, width, height))
	xdraw.CatmullRom.Scale(scaled, scaled.Rect, p.pixels, region, xdraw.Src, nil)

	var encoded bytes.Buffer
	var err error
	switch format {
	case "webp":
		options := webp.DefaultOptions()
		options.Quality = webpQuality
		err = webp.Encode(&encoded, scaled, options)
	case "avif":
		err = avif.Encode(&encoded, scaled, avif.EncodeOptions{Quality: avifQuality, Speed: avifSpeed})
	default:
		err = fmt.Errorf("there is no format %q", format)
	}

	return encoded.Bytes(), err
}
