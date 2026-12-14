//! The media library: images and documents, each once by the hash of its bytes, what a read shows of
//! one and which files of it may be served. An image's original is kept and never served.

pub mod files;
pub mod kind;
pub mod size;
mod store;

use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, AnyRow, Builder, col};
use serde_json::{Map, Value, json};

use self::files::Store;
use self::size::{Format, Size};
use super::content_type::ContentType;
use super::field::FieldKind;
use super::store::IDS_PER_QUERY;
pub use store::{NewItem, add, write_missing_copies};

pub const MEDIA_TABLE: &str = "mainstay_media";
pub const RESTRICTED: &str = "restricted";
pub const PUBLIC: &str = "public";
/// The focal point of an image none is set on, in percentages across and down.
pub const CENTRE: (u32, u32) = (50, 50);
const HASH_CHARACTERS: usize = 64;

/// Text by content locale.
pub type Translated = BTreeMap<String, String>;

/// An item out of the trash.
#[derive(Debug)]
pub struct Item {
    pub id: i64,
    pub hash: String,
    pub media_type: String,
    pub name: String,
    pub bytes: i64,
    /// Upright, and only an image has them.
    pub dimensions: Option<(u32, u32)>,
    pub focal: (u32, u32),
    pub alt: Translated,
    pub title: Translated,
    pub description: Translated,
    pub is_restricted: bool,
}

impl Item {
    /// Whether a field of this kind takes it.
    pub fn fits(&self, field: FieldKind) -> bool {
        match field {
            FieldKind::Image(_) => self.dimensions.is_some(),
            FieldKind::File(accepted) => kind::document_of_type(&self.media_type)
                .is_some_and(|document| accepted.is_empty() || accepted.contains(&document.extension)),
            _ => false,
        }
    }

    /// What a field of this kind reads of the item in the locale. `address` is where a file of it is
    /// downloaded. `None` for an item of the other kind, which no write stores.
    pub fn payload(
        &self,
        field: FieldKind,
        locale: &str,
        address: impl Fn(&str, bool) -> laravel::Result<String>,
    ) -> laravel::Result<Option<Value>> {
        let address = |file: &str| address(file, self.is_restricted);
        let translated = |text: &Translated| json!(text.get(locale));

        match (field, self.dimensions) {
            (FieldKind::Image(declared), Some(original)) => {
                let mut sizes = Map::new();

                for (name, dimensions) in declared {
                    for (label, size) in size::with_fractions(name, dimensions) {
                        let (width, height) = size.output(&size.region(original, self.focal));
                        let avif = address(&size.copy_name(&self.hash, self.focal, Format::Avif))?;
                        let webp = address(&size.copy_name(&self.hash, self.focal, Format::Webp))?;

                        sizes.insert(
                            label,
                            json!({ "src": webp, "avif": avif, "webp": webp, "width": width, "height": height }),
                        );
                    }
                }

                Ok(Some(json!({
                    "id": self.id,
                    "alt": translated(&self.alt),
                    "focal": [self.focal.0, self.focal.1],
                    "sizes": sizes,
                })))
            }
            (FieldKind::File(_), None) => Ok(Some(json!({
                "id": self.id,
                "name": self.name,
                "type": self.media_type,
                "bytes": self.bytes,
                "title": translated(&self.title),
                "description": translated(&self.description),
                "visibility": if self.is_restricted { RESTRICTED } else { PUBLIC },
                "url": address(&self.document_name().unwrap_or_default())?,
            }))),
            _ => Ok(None),
        }
    }

    fn document_name(&self) -> Option<String> {
        let document = kind::document_of_type(&self.media_type)?;

        Some(format!("{}.{}", self.hash, document.extension))
    }

    /// The stored file a name stands for, among those this item has. The name is only ever compared:
    /// what is read is named by the library.
    fn served(&self, file: &str, sizes: &[Size]) -> Option<(Store, String, &str)> {
        if self.dimensions.is_none() {
            let name = self.document_name()?;

            return (name == file).then(|| (Store::Documents, self.hash.clone(), self.media_type.as_str()));
        }

        sizes
            .iter()
            .flat_map(|size| Format::ALL.map(|format| (size.copy_name(&self.hash, self.focal, format), format)))
            .find(|(name, _)| name == file)
            .map(|(name, format)| (Store::Copies, name, format.media_type()))
    }
}

/// A file the media route may answer with.
pub struct Served {
    pub path: std::path::PathBuf,
    pub media_type: String,
    /// The name a document downloads as; an image's is told to nobody.
    pub download_as: Option<String>,
    pub is_restricted: bool,
}

/// What is served under `file`: a copy at a size some field declares, or a document, of an item out
/// of the trash. An original is under no name.
pub async fn served(file: &str, types: &[ContentType]) -> laravel::Result<Option<Served>> {
    let is_a_hash = |hash: &&str| hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let Some(hash) = file.get(..HASH_CHARACTERS).filter(is_a_hash) else {
        return Ok(None);
    };
    let Some(item) = items(live().filter(col("hash").eq(hash))).await?.pop() else {
        return Ok(None);
    };
    let sizes = size::declared(types);

    Ok(item.served(file, &sizes).map(|(store, name, media_type)| Served {
        path: files::path(store, &name),
        media_type: media_type.to_owned(),
        download_as: item.dimensions.is_none().then(|| item.name.clone()),
        is_restricted: item.is_restricted,
    }))
}

/// Those of the ids the library holds out of the trash, by id.
pub async fn find(ids: &[i64]) -> laravel::Result<HashMap<i64, Item>> {
    let mut found = HashMap::new();

    for chunk in ids.chunks(IDS_PER_QUERY) {
        let items = items(live().filter(col("id").is_in(chunk.iter().copied()))).await?;

        found.extend(items.into_iter().map(|item| (item.id, item)));
    }

    Ok(found)
}

fn live() -> Builder {
    db::table(MEDIA_TABLE).filter(col("deleted_at").is_null())
}

async fn items(query: Builder) -> laravel::Result<Vec<Item>> {
    query
        .select(store::COLUMNS)
        .into_query()
        .select()
        .await?
        .iter()
        .map(item)
        .collect()
}

fn item(row: &AnyRow) -> laravel::Result<Item> {
    let number = |column| -> laravel::Result<u32> { Ok(u32::try_from(row.try_get::<i64>(column)?)?) };
    let translated =
        |column| -> laravel::Result<Translated> { Ok(serde_json::from_str(&row.try_get::<String>(column)?)?) };
    let dimensions = match row.try_get::<Option<i64>>("width")? {
        Some(_) => Some((number("width")?, number("height")?)),
        None => None,
    };

    Ok(Item {
        id: row.try_get("id")?,
        hash: row.try_get("hash")?,
        media_type: row.try_get("type")?,
        name: row.try_get("name")?,
        bytes: row.try_get("bytes")?,
        dimensions,
        focal: (number("focal_x")?, number("focal_y")?),
        alt: translated("alt")?,
        title: translated("title")?,
        description: translated("description")?,
        is_restricted: row.try_get::<String>("visibility")? != PUBLIC,
    })
}
