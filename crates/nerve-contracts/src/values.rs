//! Value types and serde helpers the contract types use.

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A map that keeps the order of its JSON object.
pub type Record<V> = indexmap::IndexMap<String, V>;

/// A value that cannot exist (`z.never()`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Never {}

impl Serialize for Never {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        match *self {}
    }
}

impl<'de> Deserialize<'de> for Never {
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(D::Error::custom("no value is allowed here"))
    }
}

/// Literal values. Each reads only its own value, so untagged enums pick the
/// right variant.
pub mod lit {
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    macro_rules! boolean {
        ($name:ident, $value:literal) => {
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub struct $name;
            impl Serialize for $name {
                fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                    s.serialize_bool($value)
                }
            }
            impl<'de> Deserialize<'de> for $name {
                fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    if bool::deserialize(d)? == $value {
                        Ok($name)
                    } else {
                        Err(D::Error::custom(concat!("expected ", $value)))
                    }
                }
            }
        };
    }
    boolean!(True, true);
    boolean!(False, false);

    /// The integer `N`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Int<const N: i64>;

    impl<const N: i64> Serialize for Int<N> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_i64(N)
        }
    }

    impl<'de, const N: i64> Deserialize<'de> for Int<N> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            // `1.0` is the same JavaScript number as `1`.
            if f64::deserialize(d)? == N as f64 {
                Ok(Int)
            } else {
                Err(D::Error::custom(format!("expected {N}")))
            }
        }
    }
}

/// Numbers print as JavaScript prints them: `1`, not `1.0`.
pub(crate) mod num {
    use serde::{Serialize, Serializer};

    struct Js(f64);

    impl Serialize for Js {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            f64(&self.0, s)
        }
    }

    pub fn f64<S: Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
        let value = *value;
        // Integers a double holds exactly.
        if value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 {
            s.serialize_i64(value as i64)
        } else {
            s.serialize_f64(value)
        }
    }

    pub fn opt<S: Serializer>(value: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        value.map(Js).serialize(s)
    }

    pub fn opt_opt<S: Serializer>(value: &Option<Option<f64>>, s: S) -> Result<S::Ok, S::Error> {
        value.map(|inner| inner.map(Js)).serialize(s)
    }
}

/// A present field, so that `null` is `Some(None)` and only absence is `None`.
pub(crate) fn presence<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// The value of a schema `.default(..)`, given as JSON.
pub(crate) fn default_value<T: DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).expect("a schema default matches its type")
}
