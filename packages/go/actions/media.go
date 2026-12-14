package actions

import (
	"bytes"
	"context"
	"encoding/json/v2"
	"fmt"
	"io/fs"
	"maps"
	"slices"
	"strings"

	"go.laravel.com/db"
	"go.laravel.com/schema"
	"go.laravel.com/storage"

	"mainstay/content"
	"mainstay/media"
)

// MediaDisk is the storage disk of the media library. It has no mount, so no
// URL reaches a file of it but through the media routes.
const MediaDisk = "media"

// Its prefix is one no content type may claim.
const mediaTable = "mainstay_media"

// Where the disk keeps each kind of file.
const (
	originalsDirectory = "originals/"
	copiesDirectory    = "copies/"
	documentsDirectory = "documents/"
)

func createMediaTable(ctx context.Context) ([]string, error) {
	exists, err := schema.HasTable(ctx, mediaTable)
	if err != nil || exists {
		return nil, err
	}
	err = schema.Create(ctx, mediaTable, func(table *schema.Blueprint) {
		table.ID()
		table.String("kind")
		table.String("hash")
		table.String("type")
		table.String("name")
		table.BigInteger("bytes")
		table.BigInteger("width").Nullable()
		table.BigInteger("height").Nullable()
		table.BigInteger("focal_x").Nullable()
		table.BigInteger("focal_y").Nullable()
		table.String("visibility")
		table.LongText("alt")
		table.LongText("title")
		table.LongText("description")
		table.DateTime("trashed_at").Precision(6).Nullable()
		table.Unique("hash").Name(mediaTable + "_hash_unique")
	})
	if err != nil {
		return nil, fmt.Errorf("creating %s: %w", mediaTable, err)
	}

	return []string{"Created table " + mediaTable}, nil
}

// liveMedia is the items out of the trash that meet the query.
func liveMedia(ctx context.Context, query *db.Query) ([]content.MediaItem, error) {
	var rows []struct {
		ID          int64  `db:"id"`
		Kind        string `db:"kind"`
		Hash        string `db:"hash"`
		Type        string `db:"type"`
		Name        string `db:"name"`
		Bytes       int64  `db:"bytes"`
		Width       *int64 `db:"width"`
		Height      *int64 `db:"height"`
		FocalX      *int64 `db:"focal_x"`
		FocalY      *int64 `db:"focal_y"`
		Visibility  string `db:"visibility"`
		Alt         string `db:"alt"`
		Title       string `db:"title"`
		Description string `db:"description"`
	}
	err := query.WhereNull("trashed_at").
		Select("id", "kind", "hash", "type", "name", "bytes", "width", "height", "focal_x", "focal_y", "visibility", "alt", "title", "description").
		GetInto(ctx, &rows)
	if err != nil {
		return nil, fmt.Errorf("reading media: %w", err)
	}

	number := func(column *int64) int {
		if column == nil {
			return 0
		}

		return int(*column)
	}
	items := make([]content.MediaItem, len(rows))
	for index, row := range rows {
		item := content.MediaItem{
			ID: row.ID, Kind: row.Kind, Hash: row.Hash, Type: row.Type, Name: row.Name, Bytes: row.Bytes,
			Width: number(row.Width), Height: number(row.Height),
			Focal: [2]int{number(row.FocalX), number(row.FocalY)}, Visibility: row.Visibility,
		}
		for column, into := range map[string]*map[string]string{row.Alt: &item.Alt, row.Title: &item.Title, row.Description: &item.Description} {
			if err := json.Unmarshal([]byte(column), into); err != nil {
				return nil, fmt.Errorf("reading media %d: %w", row.ID, err)
			}
		}
		items[index] = item
	}

	return items, nil
}

func mediaByID(ctx context.Context, ids []int64, publicOnly bool) (map[int64]content.MediaItem, error) {
	if len(ids) == 0 {
		return nil, nil
	}
	query := whereIDIn(ctx, db.Table(mediaTable), mediaTable+".id", ids)
	if publicOnly {
		query = query.Where("visibility", "=", content.PublicItem)
	}
	items, err := liveMedia(ctx, query)
	byID := map[int64]content.MediaItem{}
	for _, item := range items {
		byID[item.ID] = item
	}

	return byID, err
}

// libraryOf is the items the images and files of the entries name that the
// reader may be shown. What a field outside their view names is never looked at.
func libraryOf(ctx context.Context, reader Reader, level []readOfType) (content.Library, error) {
	named := map[int64]bool{}
	for _, read := range level {
		for _, field := range read.declared.AllFields() {
			if !field.IsMedia() {
				continue
			}
			for _, entry := range read.entries {
				if id, held := entry.Values[field.Name].(int64); held {
					named[id] = true
				}
			}
		}
	}
	items, err := mediaByID(ctx, slices.Collect(maps.Keys(named)), !reader.SeesRestricted)

	return content.Library{Items: items, Address: reader.Address}, err
}

// mediaFaults is, by field, each item a write newly names that is not in the
// library, is trashed, or is of a kind the field does not take.
func mediaFaults(ctx context.Context, declared content.Type, written map[string]any, held heldBy) (content.FieldErrors, error) {
	added := map[string]int64{}
	fields := map[string]content.Field{}
	for _, field := range declared.AllFields() {
		id, given := written[field.Name].(int64)
		if !field.IsMedia() || !given {
			continue
		}
		kept, err := held(field)
		if err != nil {
			return nil, fmt.Errorf("reading what %s holds: %w", field.Name, err)
		}
		if kept != id {
			added[field.Name], fields[field.Name] = id, field
		}
	}

	faults := content.FieldErrors{}
	items, err := mediaByID(ctx, slices.Collect(maps.Values(added)), false)
	if err != nil {
		return nil, err
	}
	for name, id := range added {
		if item, there := items[id]; !there || !fields[name].Takes(item) {
			faults[name] = []string{fmt.Sprintf("%s names media %d, which is not there or not of a kind it takes", name, id)}
		}
	}

	return faults, nil
}

// MediaFile is one file of an item, and what it is served as.
type MediaFile struct {
	Item        content.MediaItem
	Path        string
	ContentType string
	Disposition string
}

const hashLength = 64

// FindMediaFile is the file served under a name: a copy of an image at a size a
// field declares, or a document. The name is only compared with the names there
// are, so no path is made of it, and an original has none.
func FindMediaFile(ctx context.Context, types content.Types, name string) (MediaFile, bool, error) {
	if len(name) <= hashLength || !isHash(name[:hashLength]) {
		return MediaFile{}, false, nil
	}
	items, err := liveMedia(ctx, db.Table(mediaTable).Where("hash", "=", name[:hashLength]))
	if err != nil || len(items) == 0 {
		return MediaFile{}, false, err
	}
	item := items[0]

	switch item.Kind {
	case content.DocumentKind:
		if name != item.DocumentName() {
			break
		}

		return MediaFile{Item: item, Path: documentsDirectory + item.DocumentName(), ContentType: item.Type, Disposition: attachment(item.Name)}, true, nil
	case content.ImageKind:
		for _, copied := range copiesOf(item, types.ImageSizes()) {
			if name == copied.name {
				return MediaFile{Item: item, Path: copiesDirectory + copied.name, ContentType: "image/" + copied.format, Disposition: "inline"}, true, nil
			}
		}
	}

	return MediaFile{}, false, nil
}

func isHash(text string) bool {
	return strings.Trim(text, "0123456789abcdef") == ""
}

// attachment names a download, in ASCII and, where the name has more, exactly.
func attachment(name string) string {
	var fallback, exact strings.Builder
	for _, character := range name {
		switch {
		case character < ' ' || character >= 0x7f || strings.ContainsRune(`"\/%`, character):
			fallback.WriteByte('_')
		default:
			fallback.WriteRune(character)
		}
	}
	value := `attachment; filename="` + fallback.String() + `"`
	if fallback.String() == name {
		return value
	}
	for _, b := range []byte(name) {
		if b < 0x80 && (b >= 'a' && b <= 'z' || b >= 'A' && b <= 'Z' || b >= '0' && b <= '9' || strings.IndexByte("-._~", b) >= 0) {
			exact.WriteByte(b)
		} else {
			fmt.Fprintf(&exact, "%%%02X", b)
		}
	}

	return value + "; filename*=UTF-8''" + exact.String()
}

type imageCopy struct {
	name, format string
	size         content.Size
}

func copiesOf(item content.MediaItem, sizes []content.Size) []imageCopy {
	var copies []imageCopy
	for _, size := range sizes {
		for _, format := range content.CopyFormats {
			copies = append(copies, imageCopy{item.CopyName(size, format), format, size})
		}
	}

	return copies
}

// writeCopies writes the copies of an image that are not there. upright decodes
// the original, and is only asked where one is missing.
func writeCopies(ctx context.Context, item content.MediaItem, sizes []content.Size, upright func() (*media.Picture, error)) (int, error) {
	disk := storage.From(ctx).Disk(MediaDisk)
	var picture *media.Picture
	written := 0
	for _, copied := range copiesOf(item, sizes) {
		exists, err := disk.Exists(ctx, copiesDirectory+copied.name)
		if err != nil {
			return written, err
		}
		if exists {
			continue
		}
		if picture == nil {
			if picture, err = upright(); err != nil {
				return written, err
			}
		}
		region, width, height := item.Cut(copied.size)
		encoded, err := picture.Copy(region, width, height, copied.format)
		if err != nil {
			return written, fmt.Errorf("copying %s: %w", copied.name, err)
		}
		// A disk writes beside the file and renames into place.
		if err := disk.WriteStream(ctx, copiesDirectory+copied.name, bytes.NewReader(encoded)); err != nil {
			return written, err
		}
		written++
	}

	return written, nil
}

// WriteMissingCopies writes the copies that the declared sizes ask of the images
// stored, out of the trash, and that are not there, such as after a size is
// declared.
func WriteMissingCopies(ctx context.Context, types content.Types) (int, error) {
	items, err := liveMedia(ctx, db.Table(mediaTable).Where("kind", "=", content.ImageKind))
	if err != nil {
		return 0, err
	}
	sizes := types.ImageSizes()
	total := 0
	for _, item := range items {
		written, err := writeCopies(ctx, item, sizes, func() (*media.Picture, error) {
			data, err := storage.From(ctx).Disk(MediaDisk).Get(ctx, originalsDirectory+item.Hash)
			if err != nil {
				return nil, fmt.Errorf("reading the original: %w", err)
			}

			return media.Decode(data)
		})
		if err != nil {
			return total, fmt.Errorf("media %d: %w", item.ID, err)
		}
		total += written
	}

	return total, nil
}

// storeSeedMedia writes the files of the seed's items and returns their rows.
// It runs before the seed's transaction, as encoding takes long; a file whose
// row is never written is reached by no route.
func storeSeedMedia(ctx context.Context, types content.Types, seeded []content.SeedMedia, files fs.FS) ([]db.Values, error) {
	rows := make([]db.Values, len(seeded))
	for index, item := range seeded {
		row, err := storeSeedItem(ctx, types.ImageSizes(), item, files)
		if err != nil {
			return nil, fmt.Errorf("media %d: %w", item.ID, err)
		}
		rows[index] = row
	}

	return rows, nil
}

func storeSeedItem(ctx context.Context, sizes []content.Size, seeded content.SeedMedia, files fs.FS) (db.Values, error) {
	data, err := fs.ReadFile(files, seeded.File)
	if err != nil {
		return nil, err
	}
	kind, mediaType, picture, err := media.Identify(data, seeded.Name)
	if err != nil {
		return nil, err
	}
	item := content.MediaItem{
		ID: seeded.ID, Kind: kind, Hash: media.Hash(data), Type: mediaType, Name: media.CleanName(seeded.Name),
		Bytes: int64(len(data)), Focal: seeded.Focal,
	}
	row := db.Values{
		"id": item.ID, "kind": item.Kind, "hash": item.Hash, "type": item.Type, "name": item.Name, "bytes": item.Bytes,
		"visibility": seeded.Visibility, "trashed_at": nil,
		"width": nil, "height": nil, "focal_x": nil, "focal_y": nil,
	}
	if seeded.Trashed {
		row["trashed_at"] = writeTime(ctx)
	}
	for column, byLocale := range map[string]map[string]string{"alt": seeded.Alt, "title": seeded.Title, "description": seeded.Description} {
		encoded, err := json.Marshal(byLocale, json.Deterministic(true))
		if err != nil {
			return nil, err
		}
		row[column] = string(encoded)
	}

	disk := storage.From(ctx).Disk(MediaDisk)
	path := originalsDirectory + item.Hash
	if picture == nil {
		path = documentsDirectory + item.DocumentName()
	}
	if err := disk.Put(ctx, path, data); err != nil {
		return nil, err
	}
	if picture == nil {
		return row, nil
	}
	item.Width, item.Height = picture.Size()
	row["width"], row["height"] = item.Width, item.Height
	row["focal_x"], row["focal_y"] = item.Focal[0], item.Focal[1]
	_, err = writeCopies(ctx, item, sizes, func() (*media.Picture, error) { return picture, nil })

	return row, err
}

func replaceMedia(ctx context.Context, rows []db.Values) error {
	if _, err := db.Table(mediaTable).Delete(ctx); err != nil {
		return err
	}
	for _, row := range rows {
		if err := db.Table(mediaTable).Insert(ctx, row); err != nil {
			return err
		}
	}
	if len(rows) == 0 {
		return nil
	}

	return advanceIDs(ctx, mediaTable)
}
