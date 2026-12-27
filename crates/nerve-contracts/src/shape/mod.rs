//! The schema behind each type, and reading a value as zod 4.6.7 does.
//!
//! `#[derive(Contract)]` builds a [`Shape`] from a type and its `#[contract(..)]`
//! constraints. [`decode`] checks and rewrites a JSON value against it (trim,
//! defaults, stripping, `1.0` to `1`) and reports zod's issues.

mod issue;
mod rules;
mod run;

use indexmap::IndexMap;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub use issue::{Issue, Issues, Refine};
pub(crate) use rules::matches;
pub(crate) use run::key_accepted;

/// A shape named lazily, so that types can refer to themselves.
pub type ShapeRef = fn() -> &'static Shape;

/// A type with a schema.
pub trait Contract {
    fn shape() -> &'static Shape;
}

/// One constraint, applied in the order written.
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    Trim,
    /// Code points of a string, items of an array.
    MinLen(u64),
    MaxLen(u64),
    ExactLen(u64),
    Int,
    Min(f64),
    Max(f64),
    Gt(f64),
    Lt(f64),
    Regex(&'static str),
    StartsWith(&'static str),
    Datetime,
    Url,
    /// A URL or the empty string.
    UrlOrEmpty,
    /// `z.coerce`: read as `Number(..)` or `Boolean(..)` does.
    Coerce,
    /// A regex with its own message.
    RegexMessage(&'static str, &'static str),
    /// Rules of every item of an array or value of a record.
    Each(&'static [Rule]),
    /// Constraints of the keys of a record.
    Keys(&'static [Rule]),
    /// `.refine`, `.superRefine` or `.transform` written by hand.
    Check(fn(&mut Value, &mut Refine)),
    /// `z.preprocess`.
    Preprocess(fn(&mut Value)),
}

#[derive(Clone, Copy, Debug)]
pub enum Literal {
    Bool(bool),
    Int(i64),
}

/// What happens to keys the schema does not name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    Strip,
    Refuse,
    Keep,
}

#[derive(Debug)]
pub struct Field {
    /// The wire name.
    pub name: &'static str,
    pub shape: ShapeRef,
    pub optional: bool,
    /// `.default(..)`: fills an absent key without checking the value.
    pub default: Option<fn() -> Value>,
    pub rules: &'static [Rule],
}

#[derive(Debug)]
pub struct Object {
    pub unknown: Unknown,
    /// Where the schema declares the tag of a tagged union among the fields.
    pub tag_at: usize,
    pub fields: &'static [Field],
    /// Object shapes merged into this one.
    pub flattened: &'static [ShapeRef],
    pub rules: &'static [Rule],
}

#[derive(Debug)]
pub enum Shape {
    String,
    Number,
    Bool,
    Any,
    Never,
    Null,
    Literal(Literal),
    Enum(&'static [&'static str]),
    Nullable(ShapeRef),
    Array(ShapeRef),
    Tuple(ShapeRef, ShapeRef),
    Record(ShapeRef),
    Object(Object),
    /// `z.discriminatedUnion`.
    Tagged {
        tag: &'static str,
        variants: &'static [(&'static str, ShapeRef)],
    },
    /// `z.union` of objects held as a tagged enum.
    Plain {
        tag: &'static str,
        variants: &'static [(&'static str, ShapeRef)],
    },
    /// `z.union`.
    Union(&'static [(&'static [Rule], ShapeRef)]),
    /// `z.discriminatedUnion` whose variants are types of their own: `tag`
    /// picks among those whose object allows its value.
    Discriminated {
        tag: &'static str,
        variants: &'static [ShapeRef],
    },
    /// A named value with constraints of its own.
    Ruled(&'static [Rule], ShapeRef),
}

/// Checks a value and rewrites it as zod's `parse` returns it.
pub fn normalize<T: Contract>(value: &Value) -> Result<Value, Issues> {
    run::parse(T::shape(), value)
}

/// [`normalize`], then the typed reading. Servers use it for anything they did
/// not write themselves.
pub fn decode<T: Contract + DeserializeOwned>(value: &Value) -> Result<T, Issues> {
    let normalized = normalize::<T>(value)?;
    serde_json::from_value(normalized).map_err(|error| Issues::custom(error.to_string()))
}

macro_rules! leaf {
    ($shape:ident: $($type:ty),*) => {
        $(impl Contract for $type {
            fn shape() -> &'static Shape {
                &Shape::$shape
            }
        })*
    };
}

leaf!(String: String);
leaf!(Number: f64, u64, i64, u32, i32);
leaf!(Bool: bool);
leaf!(Any: Value);
leaf!(Null: ());
leaf!(Never: crate::Never);

/// `z.json()`.
pub fn json() -> &'static Shape {
    &Shape::Union(&[
        (&[], <String as Contract>::shape),
        (&[], <f64 as Contract>::shape),
        (&[], <bool as Contract>::shape),
        (&[], <() as Contract>::shape),
        (&[], json_array),
        (&[], json_record),
    ])
}

fn json_array() -> &'static Shape {
    &Shape::Array(json)
}

fn json_record() -> &'static Shape {
    &Shape::Record(json)
}

impl Contract for crate::lit::True {
    fn shape() -> &'static Shape {
        &Shape::Literal(Literal::Bool(true))
    }
}

impl Contract for crate::lit::False {
    fn shape() -> &'static Shape {
        &Shape::Literal(Literal::Bool(false))
    }
}

impl<const N: i64> Contract for crate::lit::Int<N> {
    fn shape() -> &'static Shape {
        const { &Shape::Literal(Literal::Int(N)) }
    }
}

impl Contract for Map<String, Value> {
    fn shape() -> &'static Shape {
        &Shape::Record(<Value as Contract>::shape)
    }
}

impl<A: Contract, B: Contract> Contract for (A, B) {
    fn shape() -> &'static Shape {
        const { &Shape::Tuple(A::shape, B::shape) }
    }
}

impl<T: Contract> Contract for Option<T> {
    fn shape() -> &'static Shape {
        const { &Shape::Nullable(T::shape) }
    }
}

impl<T: Contract> Contract for Vec<T> {
    fn shape() -> &'static Shape {
        const { &Shape::Array(T::shape) }
    }
}

impl<T: Contract> Contract for IndexMap<String, T> {
    fn shape() -> &'static Shape {
        const { &Shape::Record(T::shape) }
    }
}

impl<T: Contract> Contract for Box<T> {
    fn shape() -> &'static Shape {
        T::shape()
    }
}
