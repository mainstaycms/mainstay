package content

// The capability names of the contract. A type's are a verb and its noun, an
// entry type's plural or a global's handle, and the same verb of every entry
// type is the verb and "entries", of every global the verb and "globals". A
// taxonomy has one verb, manage, and "manage_terms" for every taxonomy.
const (
	Every         = "*"
	Edit          = "edit"
	EditPublished = "edit_published"
	EditOthers    = "edit_others"
	Publish       = "publish"
	Delete        = "delete"
	DeleteOthers  = "delete_others"
	Manage        = "manage"

	everyEntries = "entries"
	everyGlobals = "globals"
	everyTerms   = "terms"
)

// Verbs are those of an entry type, GlobalVerbs those of a global, which has no
// owner and is never trashed, TaxonomyVerbs those of a taxonomy.
var (
	Verbs         = []string{Edit, EditPublished, EditOthers, Publish, Delete, DeleteOthers}
	GlobalVerbs   = []string{Edit, Publish}
	TaxonomyVerbs = []string{Manage}
)

// OtherCapabilities belong to no content type. The two of every global are here
// so that they exist on a site with no global too, as in PHP.
var OtherCapabilities = []string{
	"edit_globals", "publish_globals", "manage_terms", "upload_media", "edit_others_media",
	"manage_users", "manage_settings",
}

// Verbs are the verbs the type has.
func (t Type) Verbs() []string {
	switch t.Shape {
	case Global:
		return GlobalVerbs
	case Taxonomy:
		return TaxonomyVerbs
	}

	return Verbs
}

// Capability is the name of a verb on this type, such as edit_blog_posts or, of a
// global, edit_banner.
func (t Type) Capability(verb string) string {
	if t.IsGlobal() {
		return verb + "_" + t.Handle
	}

	return verb + "_" + t.Plural
}

// AllCapability is the name of the verb on every type of this one's shape.
func (t Type) AllCapability(verb string) string {
	switch t.Shape {
	case Global:
		return verb + "_" + everyGlobals
	case Taxonomy:
		return verb + "_" + everyTerms
	}

	return EntriesCapability(verb)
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
	}
	for _, declared := range types {
		for _, verb := range declared.Verbs() {
			names = append(names, declared.Capability(verb))
		}
	}

	return names
}
