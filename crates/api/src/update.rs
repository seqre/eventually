//! A field of an update request that can be left out, cleared or set.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A field of an update (`PATCH`) request: left out to keep the current value, `null` to clear
/// it, or a new value.
///
/// Use it with `#[serde(default, skip_serializing_if = "Update::is_keep")]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Update<T> {
    /// Left out: the value stays as it is.
    #[default]
    Keep,
    /// `null`: the value is removed.
    Clear,
    /// The new value.
    Set(T),
}

impl<T> Update<T> {
    /// Whether the field was left out.
    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}

impl<T: Serialize> Serialize for Update<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            // left out through `skip_serializing_if`, so this is only reached when it isn't used
            Self::Keep | Self::Clear => serializer.serialize_none(),
            Self::Set(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Update<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // only called when the field is present; a missing one is `Keep` through `default`
        Ok(match Option::<T>::deserialize(deserializer)? {
            Some(value) => Self::Set(value),
            None => Self::Clear,
        })
    }
}
