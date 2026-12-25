/// A string enum with the conversions clients use.
macro_rules! string_enum {
    ($name:ident { $($variant:ident = $text:literal,)+ }) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash,
            ::serde::Serialize, ::serde::Deserialize, ::nerve_contracts_derive::Contract,
        )]
        pub enum $name {
            $(#[serde(rename = $text)] $variant,)+
        }
        impl $name {
            /// Every value, in schema order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// The wire value.
            pub const fn as_str(&self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
        impl ::std::str::FromStr for $name {
            type Err = crate::UnknownValue;
            fn from_str(value: &str) -> ::std::result::Result<Self, crate::UnknownValue> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(crate::UnknownValue(value.to_string())),
                }
            }
        }
        impl ::std::convert::TryFrom<&str> for $name {
            type Error = crate::UnknownValue;
            fn try_from(value: &str) -> ::std::result::Result<Self, crate::UnknownValue> {
                value.parse()
            }
        }
    };
}

/// Conversions of a transparent wrapper around one value.
macro_rules! newtype {
    ($name:ident, $inner:ty) => {
        impl ::std::ops::Deref for $name {
            type Target = $inner;
            fn deref(&self) -> &$inner {
                &self.0
            }
        }
        impl ::std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut $inner {
                &mut self.0
            }
        }
        impl ::std::convert::From<$inner> for $name {
            fn from(value: $inner) -> Self {
                Self(value)
            }
        }
        impl ::std::convert::From<$name> for $inner {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

macro_rules! operations {
    ($($marker:ident = $method:literal, $kind:ident, $scope:ident, $trusted:literal, $optional:literal, $params:ident, $result:ident;)*) => {
        /// One marker type per operation.
        pub mod operations {
            $(
                #[doc = concat!("The `", $method, "` operation.")]
                pub struct $marker;
                impl crate::Operation for $marker {
                    const METHOD: &'static str = $method;
                    const KIND: crate::OperationKind = crate::OperationKind::$kind;
                    const SCOPE: crate::InvocationScope = crate::InvocationScope::$scope;
                    const TRUSTED_RESULT: bool = $trusted;
                    type Params = crate::$params;
                    type Result = crate::$result;
                }
            )*
        }
        pub use operations::*;

        /// Every method of the catalog.
        pub const OPERATION_METHODS: &[&str] = &[$($method),*];

        /// Each method with the schema of its params, and whether it takes a value.
        pub const OPERATION_PARAMS: &[crate::OperationParams] = &[$((
            $method,
            <crate::$params as crate::Contract>::shape,
            |value| crate::normalize::<crate::$params>(value).is_ok(),
        )),*];

        /// The catalog, sorted by method.
        pub const OPERATIONS: &[crate::OperationSpec] = &[
            $(crate::OperationSpec {
                method: $method,
                kind: crate::OperationKind::$kind,
                scope: crate::InvocationScope::$scope,
                trusted_result: $trusted,
                params_optional: $optional,
            }),*
        ];
    };
}
