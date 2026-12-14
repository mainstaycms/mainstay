package media

import (
	"bytes"
	"encoding/binary"
	"image"
)

// The one EXIF tag read, and its type.
const (
	orientationTag = 0x0112
	shortType      = 3
)

const uprightOrientation = 1

// orientation is how a JPEG's EXIF says to turn it, from 1 to 8, and 1 where it
// says nothing that can be read. Every length in the file is checked against
// what is there.
func orientation(data []byte) int {
	// Past the start of image, each segment is 0xFF, a marker and its length.
	for at := 2; at+4 <= len(data) && data[at] == 0xff; {
		marker := data[at+1]
		if marker == 0xff {
			at++
			continue
		}
		length := int(binary.BigEndian.Uint16(data[at+2:]))
		// Start of scan: the metadata is behind.
		if marker == 0xda || length < 2 || at+2+length > len(data) {
			break
		}
		if segment := data[at+4 : at+2+length]; marker == 0xe1 {
			if tiff, isExif := bytes.CutPrefix(segment, []byte("Exif\x00\x00")); isExif {
				return tiffOrientation(tiff)
			}
		}
		at += 2 + length
	}

	return uprightOrientation
}

func tiffOrientation(tiff []byte) int {
	if len(tiff) < 8 {
		return uprightOrientation
	}
	var order binary.ByteOrder
	switch string(tiff[:2]) {
	case "II":
		order = binary.LittleEndian
	case "MM":
		order = binary.BigEndian
	default:
		return uprightOrientation
	}
	directory := uint64(order.Uint32(tiff[4:]))
	if order.Uint16(tiff[2:]) != 42 || directory+2 > uint64(len(tiff)) {
		return uprightOrientation
	}
	entries := int(order.Uint16(tiff[directory:]))
	for index := range entries {
		at := directory + 2 + uint64(index)*12
		if at+12 > uint64(len(tiff)) {
			break
		}
		if order.Uint16(tiff[at:]) != orientationTag {
			continue
		}
		value := int(order.Uint16(tiff[at+8:]))
		if order.Uint16(tiff[at+2:]) != shortType || order.Uint32(tiff[at+4:]) != 1 || value < 1 || value > 8 {
			break
		}

		return value
	}

	return uprightOrientation
}

// upright turns pixels stored as the orientation says into what is seen.
func upright(stored *image.NRGBA, orientation int) *image.NRGBA {
	if orientation == uprightOrientation {
		return stored
	}
	width, height := stored.Rect.Dx(), stored.Rect.Dy()
	turned := image.Rect(0, 0, width, height)
	if orientation >= 5 {
		turned = image.Rect(0, 0, height, width)
	}
	seen := image.NewNRGBA(turned)
	for y := range turned.Dy() {
		for x := range turned.Dx() {
			fromX, fromY := x, y
			switch orientation {
			case 2:
				fromX = width - 1 - x
			case 3:
				fromX, fromY = width-1-x, height-1-y
			case 4:
				fromY = height - 1 - y
			case 5:
				fromX, fromY = y, x
			case 6:
				fromX, fromY = y, height-1-x
			case 7:
				fromX, fromY = width-1-y, height-1-x
			case 8:
				fromX, fromY = width-1-y, x
			}
			seen.SetNRGBA(x, y, stored.NRGBAAt(fromX, fromY))
		}
	}

	return seen
}
