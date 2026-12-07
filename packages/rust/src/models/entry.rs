use laravel::model::model;
use laravel::time::Timestamp;

/// One row for any declared type: scalar field values live in the `fields` document, keyed by
/// field name, so a new type needs no new table.
#[model]
pub struct Entry {
    #[default]
    pub id: i64,
    pub entry_type: String,
    pub entry_id: i64,
    pub fields: serde_json::Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
