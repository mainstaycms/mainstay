//! What a listing may sort and filter by: the stamps, and the fields the caller may see.

use laravel::db::Value;

use super::content_type::ContentType;
use super::field::{Field, FieldKind};
use super::readable::Readable;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListingColumn {
    Id,
    CreatedAt,
    UpdatedAt,
    Field(Field),
}

impl ListingColumn {
    /// The one way from a client's key to a column, so no other name reaches a query.
    pub fn named(name: &str, readable: Readable) -> Option<Self> {
        match name {
            "id" => Some(Self::Id),
            "createdAt" => Some(Self::CreatedAt),
            "updatedAt" => Some(Self::UpdatedAt),
            _ => readable
                .fields()
                // A document, a relation's list and a reference to several types are kept as JSON,
                // which is no column to compare. Terms are rows, which `where` asks about.
                .find(|field| {
                    field.name == name
                        && !matches!(field.kind, FieldKind::RichText(_))
                        && !matches!(field.kind, FieldKind::Relation(relation) if !relation.is_single_id())
                })
                .map(Self::Field),
        }
    }

    pub fn qualified(self, content_type: &ContentType) -> String {
        let main = content_type.main_table();

        match self {
            Self::Id => format!("{main}.id"),
            Self::CreatedAt => format!("{main}.created_at"),
            Self::UpdatedAt => format!("{main}.updated_at"),
            Self::Field(field) => content_type.qualified(field),
        }
    }

    pub fn kind(self) -> FieldKind {
        match self {
            Self::Id => FieldKind::Integer,
            Self::CreatedAt | Self::UpdatedAt => FieldKind::Moment,
            Self::Field(field) => field.kind,
        }
    }

    pub fn is_nullable(self) -> bool {
        matches!(self, Self::Field(field) if !field.is_required)
    }

    /// What a write that left a required field unset stores, where its type has such a value.
    pub fn empty_value(self) -> Option<Value<'static>> {
        let Self::Field(field) = self else {
            return None;
        };

        if !field.is_required {
            return None;
        }

        match field.kind {
            FieldKind::Text | FieldKind::Textarea => Some(String::new().into()),
            FieldKind::Integer => Some(0_i64.into()),
            FieldKind::Number => Some(0_f64.into()),
            FieldKind::Boolean => Some(false.into()),
            FieldKind::Date
            | FieldKind::Moment
            | FieldKind::Select(_)
            | FieldKind::Relation(_)
            | FieldKind::Terms(_)
            | FieldKind::RichText(_)
            | FieldKind::Image(_)
            | FieldKind::File(_) => None,
        }
    }
}
