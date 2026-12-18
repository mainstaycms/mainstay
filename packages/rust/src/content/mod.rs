use std::sync::LazyLock;

pub mod blocks;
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
pub mod schema;
pub mod seed;
pub mod store;
pub mod submission;
pub mod sync;
pub mod table;
mod targets;
pub mod temporal;
pub mod terms;
pub(crate) mod unique_json;
pub mod value;

use blocks::Block;
use content_type::ContentType;
use field::Field;
use refusal::Refusal;

/// The declared types, in declaration order.
///
/// # Panics
///
/// Panics on the first call when a declaration is invalid; the app makes that call as it boots.
pub fn types() -> &'static [ContentType] {
    static TYPES: LazyLock<Vec<ContentType>> = LazyLock::new(|| {
        let types = crate::content_types::declare();

        let checked = content_type::validate_all(&types).and_then(|()| blocks::validate_all(blocks(), &types));

        if let Err(problem) = checked {
            panic!("invalid content types: {problem}");
        }

        types
    });

    &TYPES
}

/// The declared blocks, checked with the types by [`types`].
pub fn blocks() -> &'static [Block] {
    static BLOCKS: LazyLock<Vec<Block>> = LazyLock::new(crate::content_types::declare_blocks);

    &BLOCKS
}

/// Every field a type or a block declares.
pub fn every_field() -> impl Iterator<Item = Field> {
    let in_types = types().iter().flat_map(ContentType::all_fields);
    let in_blocks = blocks().iter().flat_map(|block| block.declared_fields.iter().copied());

    in_types.chain(in_blocks)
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
