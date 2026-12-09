use serde_json::{Map, Value};

/// What an update writes, its values read and checked as a create's are, by field name.
#[derive(Debug)]
pub struct Change {
    /// The fields the update gave, and no others: a field left out keeps what is stored.
    pub given: Map<String, Value>,
    /// Every localized field, for a translation the update adds: the given ones, and for each left out
    /// what a create would store. `None` where the translation is already written.
    pub new_translation: Option<Map<String, Value>>,
}
