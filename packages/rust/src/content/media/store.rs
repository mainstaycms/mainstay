//! Storing items and their files. Only the seeder stores one; nothing uploads yet.

use laravel::db::{self, Values};
use laravel::task;
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use super::files::{self, Store, Wanted};
use super::size::{Format, Size};
use super::{MEDIA_TABLE, PUBLIC, RESTRICTED, Translated, kind};

pub(super) const COLUMNS: [&str; 13] = [
    "id",
    "hash",
    "type",
    "name",
    "bytes",
    "width",
    "height",
    "focal_x",
    "focal_y",
    "alt",
    "title",
    "description",
    "visibility",
];
const LONGEST_NAME: usize = 255;
const UNNAMED: &str = "file";

/// An item to put in the library, under an id of its giver's choosing.
pub struct NewItem {
    pub id: i64,
    pub contents: Vec<u8>,
    /// What it was uploaded as.
    pub name: String,
    pub focal: (u32, u32),
    pub alt: Translated,
    pub title: Translated,
    pub description: Translated,
    pub is_restricted: bool,
    pub trashed_at: Option<Timestamp>,
}

/// Keeps the file and stores the item. An image is decoded, and copied at every size given.
pub async fn add(item: NewItem, sizes: Vec<Size>) -> laravel::Result<()> {
    let hash = hex(&Sha256::digest(&item.contents));
    let name = cleaned_name(&item.name);
    let bytes = i64::try_from(item.contents.len())?;
    let file_hash = hash.clone();
    let file_name = name.clone();
    let focal = item.focal;
    // Decoding and encoding take long enough to stall every task of the thread.
    let (media_type, dimensions) = task::spawn_blocking(move || -> laravel::Result<_> {
        let contents = item.contents;

        if let Some(media_type) = kind::image_media_type(&contents) {
            files::write(Store::Originals, &file_hash, &contents)?;
            let image = files::decode(&contents)?;
            files::write_copies(&image, focal, &missing_copies(&file_hash, focal, &sizes))?;

            return Ok((media_type, Some((image.width(), image.height()))));
        }

        let document = kind::document_kind(&file_name, &contents).ok_or_else(|| {
            laravel::Error::msg(format!(
                "`{file_name}` is neither an image nor a document the library takes"
            ))
        })?;
        files::write(Store::Documents, &file_hash, &contents)?;

        Ok((document.media_type, None))
    })
    .await??;

    let row = Values::new()
        .set("id", item.id)
        .set("hash", hash)
        .set("type", media_type)
        .set("name", name)
        .set("bytes", bytes)
        .set("width", dimensions.map(|(width, _)| i64::from(width)))
        .set("height", dimensions.map(|(_, height)| i64::from(height)))
        .set("focal_x", i64::from(focal.0))
        .set("focal_y", i64::from(focal.1))
        .set("alt", serde_json::to_string(&item.alt)?)
        .set("title", serde_json::to_string(&item.title)?)
        .set("description", serde_json::to_string(&item.description)?)
        .set("visibility", if item.is_restricted { RESTRICTED } else { PUBLIC })
        .set("deleted_at", item.trashed_at);

    db::table(MEDIA_TABLE).insert(row).await?;

    Ok(())
}

/// Writes the copies an image of the library lacks, as after a field declares another size, and
/// answers how many it wrote.
pub async fn write_missing_copies(sizes: Vec<Size>) -> laravel::Result<usize> {
    if sizes.is_empty() {
        return Ok(0);
    }

    let images = super::items(db::table(MEDIA_TABLE).filter(laravel::db::col("width").is_not_null())).await?;

    task::spawn_blocking(move || -> laravel::Result<usize> {
        let mut written = 0;

        for item in images {
            let missing = missing_copies(&item.hash, item.focal, &sizes);

            if missing.is_empty() {
                continue;
            }

            let original = std::fs::read(files::path(Store::Originals, &item.hash))?;
            files::write_copies(&files::decode(&original)?, item.focal, &missing)?;
            written += missing.len();
        }

        Ok(written)
    })
    .await?
}

/// A name never changes what it serves, so a copy that is there is left.
fn missing_copies(hash: &str, focal: (u32, u32), sizes: &[Size]) -> Vec<Wanted> {
    sizes
        .iter()
        .flat_map(|&size| {
            Format::ALL.map(|format| Wanted {
                size,
                format,
                name: size.copy_name(hash, focal, format),
            })
        })
        .filter(|copy| !files::path(Store::Copies, &copy.name).exists())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The name with no path, no control character and at most 255 characters.
fn cleaned_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let printable: String = base.chars().filter(|character| !character.is_control()).collect();
    let cleaned: String = printable.trim().chars().take(LONGEST_NAME).collect();

    if cleaned.is_empty() {
        UNNAMED.to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_no_path_and_no_control_character() {
        assert_eq!(cleaned_name("../a/b\\ Brochüre\r\n.pdf "), "Brochüre.pdf");
        assert_eq!(cleaned_name("a/"), "file");
        assert_eq!(cleaned_name(&"é".repeat(300)).chars().count(), 255);
    }
}
