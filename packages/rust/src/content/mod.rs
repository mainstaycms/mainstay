use std::sync::LazyLock;

pub mod change;
pub mod column;
pub mod content_type;
mod document;
pub mod draft;
pub mod embed;
pub mod field;
pub mod filter;
pub mod global;
pub mod listing;
pub mod locale;
pub mod media;
pub mod owner;
pub mod paths;
pub mod payload;
pub mod readable;
pub mod refusal;
pub mod relation;
pub mod seed;
pub mod store;
pub mod submission;
pub mod sync;
pub mod table;
mod targets;
pub mod temporal;
pub mod terms;
mod unique_json;
pub mod value;

use content_type::ContentType;
use refusal::Refusal;

/// The declared types, in declaration order.
///
/// # Panics
///
/// Panics on the first call when a declaration is invalid; the app makes that call as it boots.
pub fn types() -> &'static [ContentType] {
    static TYPES: LazyLock<Vec<ContentType>> = LazyLock::new(|| {
        let types = crate::content_types::declare();

        if let Err(problem) = content_type::validate_all(&types) {
            panic!("invalid content types: {problem}");
        }

        types
    });

    &TYPES
}

pub fn declared_type(handle: &str) -> Result<&'static ContentType, Refusal> {
    types()
        .iter()
        .find(|content_type| content_type.handle == handle)
        .ok_or_else(|| Refusal::not_found(format!("there is no type `{}`", handle.escape_debug())))
}

/// A global is no entry type, so `/entries/{global}` is a handle nothing has.
pub fn declared_entry_type(handle: &str) -> Result<&'static ContentType, Refusal> {
    declared_type(handle)
        .ok()
        .filter(|content_type| !content_type.is_global())
        .ok_or_else(|| Refusal::not_found(format!("there is no entry type `{}`", handle.escape_debug())))
}

/// An entry type is no global, so `/globals/{entry type}` is a handle nothing has.
pub fn declared_global(handle: &str) -> Result<&'static ContentType, Refusal> {
    declared_type(handle)
        .ok()
        .filter(|content_type| content_type.is_global())
        .ok_or_else(|| Refusal::not_found(format!("there is no global `{}`", handle.escape_debug())))
}
