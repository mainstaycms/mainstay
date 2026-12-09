package content

// The capability names of the contract. A type's are a verb and its plural, and
// the same verb of every entry type is the verb and "entries".
const (
	Every         = "*"
	Edit          = "edit"
	EditPublished = "edit_published"
	EditOthers    = "edit_others"
	Publish       = "publish"
	Delete        = "delete"
	DeleteOthers  = "delete_others"

	everyEntries = "entries"
)

var Verbs = []string{Edit, EditPublished, EditOthers, Publish, Delete, DeleteOthers}

// OtherCapabilities belong to no content type.
var OtherCapabilities = []string{
	"edit_globals", "publish_globals", "manage_terms", "upload_media", "edit_others_media",
	"manage_users", "manage_settings",
}

// Capability is the name of a verb on this type, such as edit_blog_posts.
func (t Type) Capability(verb string) string {
	return verb + "_" + t.Plural
}

// EntriesCapability is the name of a verb on every entry type.
func EntriesCapability(verb string) string {
	return verb + "_" + everyEntries
}

// Capabilities is every name there is on a site with these types.
func (types Types) Capabilities() []string {
	names := append([]string{Every}, OtherCapabilities...)
	for _, verb := range Verbs {
		names = append(names, EntriesCapability(verb))
		for _, declared := range types {
			names = append(names, declared.Capability(verb))
		}
	}

	return names
}
