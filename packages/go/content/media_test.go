package content

import (
	"image"
	"testing"
)

func TestCopiesAreCutAndMeasuredAsTheContractSays(t *testing.T) {
	item := MediaItem{Hash: "h", Width: 320, Height: 160, Focal: [2]int{0, 50}}
	for name, want := range map[string]struct {
		size          Size
		region        image.Rectangle
		width, height int
		file          string
	}{
		"cropped":           {Size{120, 120}, image.Rect(0, 0, 160, 160), 120, 120, "h-120x120-0-50.webp"},
		"scaled":            {Size{Width: 300}, image.Rect(0, 0, 320, 160), 300, 150, "h-300.webp"},
		"never enlarged":    {Size{1200, 400}, image.Rect(0, 27, 320, 134), 320, 107, "h-1200x400-0-50.webp"},
		"cropped then less": {Size{300, 100}, image.Rect(0, 27, 320, 134), 300, 100, "h-300x100-0-50.webp"},
	} {
		region, width, height := item.Cut(want.size)
		if region != want.region || width != want.width || height != want.height {
			t.Errorf("%s: %v at %dx%d", name, region, width, height)
		}
		if file := item.CopyName(want.size, "webp"); file != want.file {
			t.Errorf("%s: named %s", name, file)
		}
	}

	copies := Field{Sizes: map[string][]int{"wide": {300}, "huge": {1200, 400}}}.Copies()
	if len(copies) != 5 || copies["wide@0.5"] != (Size{Width: 150}) || copies["huge@0.25"] != (Size{300, 100}) {
		t.Errorf("copies %v", copies)
	}
}

func TestAFieldTakesItsOwnKindOfItem(t *testing.T) {
	picture := MediaItem{Kind: ImageKind, Type: "image/png"}
	text := MediaItem{Kind: DocumentKind, Type: "text/plain"}
	pdfOnly := Field{Type: File, Accept: []string{"pdf"}}
	if !(Field{Type: Image}).Takes(picture) || (Field{Type: Image}).Takes(text) || (Field{Type: File}).Takes(picture) ||
		!(Field{Type: File}).Takes(text) || pdfOnly.Takes(text) {
		t.Error("a field took an item it should not, or refused its own")
	}
}
