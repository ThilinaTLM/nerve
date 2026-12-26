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

/// Numbers print as JavaScript prints them: `1`, not `1.0`. Every number of a
/// contract type that is not an integer type serializes through here, held in a
/// JSON value too. Magnitudes that JavaScript writes with another exponent form
/// (below 1e-6, above 2^53) differ; `nerve_compat::json::stringify` is exact.
pub(crate) mod num {
    use indexmap::IndexMap;
    use serde::{Serialize, Serializer};
    use serde_json::{Map, Value};

    /// Serializes with JavaScript's numbers.
    pub trait JsNumbers {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error>;
    }

    struct Wrap<'a, T: ?Sized>(&'a T);

    impl<T: JsNumbers + ?Sized> Serialize for Wrap<'_, T> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            self.0.write(s)
        }
    }

    pub fn js<T: JsNumbers + ?Sized, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error> {
        value.write(s)
    }

    impl JsNumbers for Value {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self {
                Value::Number(number) if number.is_f64() => match number.as_f64() {
                    Some(value) => f64(&value, s),
                    None => number.serialize(s),
                },
                Value::Array(items) => items.write(s),
                Value::Object(map) => map.write(s),
                other => other.serialize(s),
            }
        }
    }

    impl JsNumbers for Map<String, Value> {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.collect_map(self.iter().map(|(key, value)| (key, Wrap(value))))
        }
    }

    impl<T: JsNumbers> JsNumbers for IndexMap<String, T> {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.collect_map(self.iter().map(|(key, value)| (key, Wrap(value))))
        }
    }

    impl<T: JsNumbers> JsNumbers for Vec<T> {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.collect_seq(self.iter().map(Wrap))
        }
    }

    impl<T: JsNumbers> JsNumbers for Option<T> {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self {
                Some(value) => s.serialize_some(&Wrap(value)),
                None => s.serialize_none(),
            }
        }
    }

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
