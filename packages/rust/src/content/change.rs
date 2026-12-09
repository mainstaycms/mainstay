use serde_json::{Map, Value};

/// What an update or a write to a global adds beyond the fields it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adding {
    Nothing,
    /// A locale the entry or global is not written in yet.
    Translation,
    /// A global that was never written, in any locale.
    Record,
}

/// What an update writes, its values read and checked as a create's are, by field name.
#[derive(Debug)]
pub struct Change {
    /// The fields the update gave, and no others: a field left out keeps what is stored.
    pub given: Map<String, Value>,
    /// Every localized field, for a translation the update adds: the given ones, and for each left out
    /// what a create would store. `None` where the translation is already written.
    pub new_translation: Option<Map<String, Value>>,
    /// Every shared field, for a global written for the first time, filled in the same way.
    pub new_record: Option<Map<String, Value>>,
}
