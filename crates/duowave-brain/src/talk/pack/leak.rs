//! A talk pack's JSON read into the pack's shape: the structs the code reads, their texts kept for the process's life
//! (a taken pack is never freed, `packs::leak`), so the talk reads `&'static str` as it did when the packs were Rust.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// A value of a pack, read from what its JSON holds.
pub trait Leak: Sized {
    /// What the JSON holds for it.
    type Owned: DeserializeOwned;
    fn leak(owned: Self::Owned) -> Result<Self, String>;
}

impl Leak for &'static str {
    type Owned = String;
    fn leak(owned: String) -> Result<Self, String> {
        Ok(Box::leak(owned.into_boxed_str()))
    }
}

macro_rules! plain {
    ($($ty:ty),*) => {$(
        impl Leak for $ty {
            type Owned = $ty;
            fn leak(owned: $ty) -> Result<Self, String> {
                Ok(owned)
            }
        }
    )*};
}

plain!(bool, char, usize);

impl<T: Leak> Leak for Option<T> {
    type Owned = Option<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        owned.map(T::leak).transpose()
    }
}

impl<T: Leak> Leak for &'static [T] {
    type Owned = Vec<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        Ok(Box::leak(all::<T>(owned)?.into_boxed_slice()))
    }
}

impl<T: Leak, const N: usize> Leak for [T; N] {
    type Owned = Vec<T::Owned>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        let got = owned.len();
        all::<T>(owned)?.try_into().map_err(|_| format!("{N} items, not {got}"))
    }
}

impl<A: Leak, B: Leak> Leak for (A, B) {
    type Owned = (A::Owned, B::Owned);
    fn leak((a, b): Self::Owned) -> Result<Self, String> {
        Ok((A::leak(a)?, B::leak(b)?))
    }
}

impl<A: Leak, B: Leak, C: Leak> Leak for (A, B, C) {
    type Owned = (A::Owned, B::Owned, C::Owned);
    fn leak((a, b, c): Self::Owned) -> Result<Self, String> {
        Ok((A::leak(a)?, B::leak(b)?, C::leak(c)?))
    }
}

/// The items of a list, each read; an error names the item's place.
fn all<T: Leak>(owned: Vec<T::Owned>) -> Result<Vec<T>, String> {
    owned.into_iter().enumerate().map(|(at, item)| T::leak(item).map_err(|error| format!("{at}: {error}"))).collect()
}

/// A field of an object, read and taken out of it; an error names the field.
pub fn field<T: Leak>(object: &mut Map<String, Value>, key: &str) -> Result<T, String> {
    let value = object.remove(key);
    let missing = value.is_none();
    let owned = serde_json::from_value::<T::Owned>(value.unwrap_or(Value::Null)).map_err(|error| {
        if missing {
            format!("{key}: missing")
        } else {
            format!("{key}: {error}")
        }
    })?;
    T::leak(owned).map_err(|error| format!("{key}: {error}"))
}

/// An object read whole: a key the shape has no field for is refused, as a misspelled one would lose its words.
pub fn done(object: Map<String, Value>) -> Result<(), String> {
    match object.keys().next() {
        Some(key) => Err(format!("{key}: no such field")),
        None => Ok(()),
    }
}

/// The structs of a pack, declared as the code reads them (`&'static str`, lists, nested structs) and read from JSON
/// objects whose keys are their fields: every field is there, no other key is.
macro_rules! words {
    ($(
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$field_meta:meta])* pub $field:ident: $ty:ty, )*
        }
    )*) => {$(
        $(#[$meta])*
        pub struct $name {
            $( $(#[$field_meta])* pub $field: $ty, )*
        }

        impl $crate::talk::pack::leak::Leak for $name {
            type Owned = serde_json::Map<String, serde_json::Value>;
            fn leak(mut owned: Self::Owned) -> Result<Self, String> {
                let read = $name { $( $field: $crate::talk::pack::leak::field(&mut owned, stringify!($field))?, )* };
                $crate::talk::pack::leak::done(owned)?;
                Ok(read)
            }
        }

        impl $crate::talk::pack::leak::Leak for &'static $name {
            type Owned = serde_json::Map<String, serde_json::Value>;
            fn leak(owned: Self::Owned) -> Result<Self, String> {
                let read = <$name as $crate::talk::pack::leak::Leak>::leak(owned)?;
                Ok(Box::leak(Box::new(read)))
            }
        }
    )*};
}

pub(crate) use words;
