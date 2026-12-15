//! The tables a content type is stored in, laid out as the PHP package lays them out: a main table
//! named by the handle, and a `_locales` sibling holding one row per locale an entry is written in. The
//! sibling exists even with only the title in it, so another language reshapes nothing.

use laravel::db::col;
use laravel::db::schema::Blueprint;
use laravel::prelude::*;

use super::content_type::ContentType;
use super::field::{Field, FieldKind};

/// The account that created the entry; null for a seeded one, which is nobody's own.
pub const OWNER_COLUMN: &str = "owner_id";
/// The one value of a global's `site_id`, which its unique index holds to one record.
pub const GLOBAL_SITE: i64 = 1;
pub const SITE_COLUMN: &str = "site_id";
/// When the entry was trashed. A trashed row stays, so its id is never given to another entry.
pub const TRASHED_COLUMN: &str = "deleted_at";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Id,
    ParentId,
    /// The account that made a row: no constraint, so a seeded row can have none.
    AccountId,
    String,
    Text,
    BigInteger,
    Double,
    Boolean,
    Date,
    Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnKind,
    pub is_nullable: bool,
}

impl Column {
    fn required(name: &str, kind: ColumnKind) -> Self {
        Self {
            name: name.to_owned(),
            kind,
            is_nullable: false,
        }
    }

    fn optional(name: &str, kind: ColumnKind) -> Self {
        Self {
            is_nullable: true,
            ..Self::required(name, kind)
        }
    }

    /// `None` for a field kept in rows of its own.
    fn of(field: Field) -> Option<Self> {
        let kind = match field.kind {
            FieldKind::Terms(_) => return None,
            FieldKind::Text | FieldKind::Select(_) => ColumnKind::String,
            // A document too: a database's JSON type refuses its NULs (PostgreSQL) or its depth (MySQL).
            FieldKind::Textarea | FieldKind::RichText(_) => ColumnKind::Text,
            FieldKind::Relation(relation) if relation.is_single_id() => ColumnKind::BigInteger,
            // A list, or a type and an id, as JSON.
            FieldKind::Relation(_) => ColumnKind::Text,
            FieldKind::Integer | FieldKind::Image(_) | FieldKind::File(_) => ColumnKind::BigInteger,
            FieldKind::Number => ColumnKind::Double,
            FieldKind::Boolean => ColumnKind::Boolean,
            FieldKind::Date => ColumnKind::Date,
            FieldKind::Moment => ColumnKind::Timestamp,
        };

        Some(Self {
            name: column_name(field),
            kind,
            is_nullable: !field.is_required,
        })
    }

    /// Whether the column holds a value of the entry, as opposed to what ties its rows together.
    pub fn is_content(&self) -> bool {
        !matches!(self.kind, ColumnKind::Id | ColumnKind::ParentId) && self.name != "locale"
    }

    /// Add the column to a blueprint, allowing null where `is_nullable` says so.
    pub fn define(&self, table: &mut Blueprint, is_nullable: bool, is_change: bool) {
        let name = self.name.as_str();
        let definition = match self.kind {
            ColumnKind::Id => table.id(),
            ColumnKind::ParentId | ColumnKind::AccountId => table.foreign_id(name),
            ColumnKind::String => table.string(name),
            ColumnKind::Text => table.long_text(name),
            ColumnKind::BigInteger => table.big_integer(name),
            ColumnKind::Double => table.double(name),
            ColumnKind::Boolean => table.boolean(name),
            ColumnKind::Date => table.date(name),
            ColumnKind::Timestamp => table.timestamp(name),
        };

        if is_nullable {
            definition.nullable();
        }

        if is_change {
            definition.change();
        }
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
}

impl ContentType {
    pub fn main_table(&self) -> String {
        self.handle.to_owned()
    }

    pub fn locales_table(&self) -> String {
        format!("{}_locales", self.handle)
    }

    /// The main table first, since the sibling's foreign key references it.
    pub fn tables(&self) -> [Table; 2] {
        let columns_of = |is_localized| {
            self.all_fields()
                .filter(move |field| field.is_localized == is_localized)
                .filter_map(Column::of)
        };

        let mut main = vec![Column::required("id", ColumnKind::Id)];
        main.extend(columns_of(false));
        main.push(Column::required("created_at", ColumnKind::Timestamp));
        main.push(Column::required("updated_at", ColumnKind::Timestamp));

        if self.is_global() {
            main.push(Column::required(SITE_COLUMN, ColumnKind::BigInteger));
        } else {
            main.push(Column::optional(OWNER_COLUMN, ColumnKind::AccountId));
            main.push(Column::optional(TRASHED_COLUMN, ColumnKind::Timestamp));
        }

        let mut locales = vec![
            Column::required("id", ColumnKind::Id),
            Column::required("parent_id", ColumnKind::ParentId),
            Column::required("locale", ColumnKind::String),
        ];
        locales.extend(columns_of(true));

        [
            Table {
                name: self.main_table(),
                columns: main,
            },
            Table {
                name: self.locales_table(),
                columns: locales,
            },
        ]
    }

    /// The rows that say which entries hold a taxonomy's terms, one to an entry and term, with the
    /// term's place in the entry's list. Named by a suffix no handle may end in, and with no foreign
    /// key, as a relation has none.
    pub fn term_entries_table(&self) -> Table {
        Table {
            name: term_entries_table(self.handle),
            columns: vec![
                Column::required("term_id", ColumnKind::ParentId),
                Column::required("entry_type", ColumnKind::String),
                Column::required("entry_id", ColumnKind::ParentId),
                Column::required("position", ColumnKind::BigInteger),
            ],
        }
    }

    /// A column of either table, qualified by the table that holds it.
    pub fn qualified(&self, field: Field) -> String {
        let table = if field.is_localized {
            self.locales_table()
        } else {
            self.main_table()
        };

        format!("{table}.{}", column_name(field))
    }

    /// The condition that pairs an entry with its rows in the locales table.
    pub fn locales_join(&self) -> laravel::db::Condition {
        col(format!("{}.id", self.main_table())).eq(col(format!("{}.parent_id", self.locales_table())))
    }
}

pub fn term_entries_table(taxonomy: &str) -> String {
    format!("{taxonomy}_entries")
}

pub fn column_name(field: Field) -> String {
    field.name.snake()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_fields_are_stored_beside_the_title_and_the_rest_in_the_main_table() {
        let post = ContentType::new("post", "Post", "posts").fields([
            Field::date("publishedOn").optional(),
            Field::textarea("summary").localized(),
        ]);
        let names = |table: &Table| {
            table
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect::<Vec<_>>()
        };
        let [main, locales] = post.tables();

        assert_eq!(
            names(&main),
            [
                "id",
                "published_on",
                "created_at",
                "updated_at",
                "owner_id",
                "deleted_at"
            ]
        );
        assert_eq!(
            names(&locales),
            ["id", "parent_id", "locale", "title", "content", "summary"]
        );
        assert_eq!(locales.name, "post_locales");
    }
}
