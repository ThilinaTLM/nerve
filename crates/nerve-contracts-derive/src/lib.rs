//! `#[derive(Contract)]` of `nerve-contracts`: the schema of a type, read from
//! the type, its serde attributes and its `#[contract(..)]` constraints.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::{
    Attribute, Data, DeriveInput, Expr, Fields, GenericArgument, LitStr, PathArguments, Type,
    parse_macro_input,
};

#[proc_macro_derive(Contract, attributes(contract))]
pub fn derive_contract(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[derive(Default)]
struct Constraints {
    rules: Vec<Tokens>,
    pattern: Option<LitStr>,
    strict: bool,
    passthrough: bool,
    /// `z.object({})` held as a map.
    object: bool,
    /// The strings an enum held as `String` allows.
    values: Vec<String>,
    /// `z.union([<string with these rules>, z.literal(..)])`.
    or_literal: Option<String>,
    /// The tag of a discriminated union held as an untagged enum.
    tagged: Option<String>,
    tag_at: usize,
    /// A tagged enum that the schema declares as a plain union.
    union: bool,
    /// `z.json()`.
    json: bool,
    /// A union of string literals held as `String`.
    literals: Vec<String>,
    /// A literal tried before the enum of the field's type.
    literal_first: Option<String>,
}

#[derive(Default)]
struct Serde {
    rename: Option<String>,
    tag: Option<String>,
    default: Option<Option<String>>,
    untagged: bool,
    flatten: bool,
    skips: bool,
}

fn serde_of(attrs: &[Attribute]) -> syn::Result<Serde> {
    let mut serde = Serde::default();
    for attr in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            let text = if meta.input.peek(syn::Token![=]) {
                Some(meta.value()?.parse::<LitStr>()?.value())
            } else {
                None
            };
            if meta.path.is_ident("rename") {
                serde.rename = text;
            } else if meta.path.is_ident("tag") {
                serde.tag = text;
            } else if meta.path.is_ident("default") {
                serde.default = Some(text);
            } else if meta.path.is_ident("untagged") {
                serde.untagged = true;
            } else if meta.path.is_ident("flatten") {
                serde.flatten = true;
            } else if meta.path.is_ident("skip_serializing_if") {
                serde.skips = true;
            }
            Ok(())
        })?;
    }
    Ok(serde)
}

fn number(meta: &ParseNestedMeta) -> syn::Result<Tokens> {
    let value: Expr = meta.value()?.parse()?;
    let text = quote!(#value).to_string().replace([' ', '_'], "");
    let number: f64 = text
        .parse()
        .map_err(|_| syn::Error::new_spanned(&value, "a number is expected"))?;
    Ok(quote!(#number))
}

/// One constraint, or a group of them.
fn constraint(meta: &ParseNestedMeta, out: &mut Constraints) -> syn::Result<()> {
    let rule = |name: Tokens| quote!(crate::shape::Rule::#name);
    let name = meta
        .path
        .get_ident()
        .map(ToString::to_string)
        .unwrap_or_default();
    match name.as_str() {
        "strict" => out.strict = true,
        "object" => out.object = true,
        "coerce" => out.rules.push(rule(quote!(Coerce))),
        "safe" => out.rules.push(rule(quote!(Int))),
        "json" => out.json = true,
        "union" => out.union = true,
        "literals" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let values =
                content.parse_terminated(<LitStr as syn::parse::Parse>::parse, syn::Token![,])?;
            out.literals = values.iter().map(LitStr::value).collect();
        }
        "literal_first" => out.literal_first = Some(meta.value()?.parse::<LitStr>()?.value()),
        "values" => {
            let content;
            syn::parenthesized!(content in meta.input);
            let values =
                content.parse_terminated(<LitStr as syn::parse::Parse>::parse, syn::Token![,])?;
            out.values = values.iter().map(LitStr::value).collect();
        }
        "or_literal" => out.or_literal = Some(meta.value()?.parse::<LitStr>()?.value()),
        "tagged" => out.tagged = Some(meta.value()?.parse::<LitStr>()?.value()),
        "tag_at" => out.tag_at = meta.value()?.parse::<syn::LitInt>()?.base10_parse()?,
        "message" => {
            // Gives the regex before it its own message.
            let message: LitStr = meta.value()?.parse()?;
            let Some(pattern) = out.pattern.clone() else {
                return Err(meta.error("a message follows a regex"));
            };
            out.rules.pop();
            out.rules
                .push(rule(quote!(RegexMessage(#pattern, #message))));
        }
        "passthrough" => out.passthrough = true,
        "trim" => out.rules.push(rule(quote!(Trim))),
        "int" => out.rules.push(rule(quote!(Int))),
        "datetime" => out.rules.push(rule(quote!(Datetime))),
        "url" => out.rules.push(rule(quote!(Url))),
        "url_or_empty" => out.rules.push(rule(quote!(UrlOrEmpty))),
        "check" | "preprocess" => {
            let path: LitStr = meta.value()?.parse()?;
            let path: syn::Path = syn::parse_str(&format!("crate::checks::{}", path.value()))?;
            let kind = if name == "check" {
                quote!(Check(#path))
            } else {
                quote!(Preprocess(#path))
            };
            out.rules.push(rule(kind));
        }
        "regex" => {
            let pattern: LitStr = meta.value()?.parse()?;
            out.pattern = Some(pattern.clone());
            out.rules.push(rule(quote!(Regex(#pattern))));
        }
        "starts_with" => {
            let prefix: LitStr = meta.value()?.parse()?;
            out.rules.push(rule(quote!(StartsWith(#prefix))));
        }
        "len" | "items" => {
            let (mut min, mut max) = (None, None);
            meta.parse_nested_meta(|inner| {
                let value: syn::LitInt = inner.value()?.parse()?;
                let value = value.base10_parse::<u64>()?;
                if inner.path.is_ident("min") {
                    min = Some(value);
                } else {
                    max = Some(value);
                }
                Ok(())
            })?;
            match (min, max) {
                (Some(min), Some(max)) if min == max => {
                    out.rules.push(rule(quote!(ExactLen(#min))));
                }
                _ => {
                    if let Some(min) = min {
                        out.rules.push(rule(quote!(MinLen(#min))));
                    }
                    if let Some(max) = max {
                        out.rules.push(rule(quote!(MaxLen(#max))));
                    }
                }
            }
        }
        "range" => meta.parse_nested_meta(|inner| {
            let bound = number(&inner)?;
            let kind = if inner.path.is_ident("min") {
                quote!(Min(#bound))
            } else if inner.path.is_ident("max") {
                quote!(Max(#bound))
            } else if inner.path.is_ident("gt") {
                quote!(Gt(#bound))
            } else if inner.path.is_ident("lt") {
                quote!(Lt(#bound))
            } else {
                return Err(inner.error("unknown bound"));
            };
            out.rules.push(rule(kind));
            Ok(())
        })?,
        "each" => {
            let mut inner = Constraints::default();
            meta.parse_nested_meta(|meta| constraint(&meta, &mut inner))?;
            let rules = inner.rules;
            out.rules.push(rule(quote!(Each(&[#(#rules),*]))));
        }
        "keys" => {
            let mut inner = Constraints::default();
            meta.parse_nested_meta(|meta| constraint(&meta, &mut inner))?;
            let rules = inner.rules;
            out.rules.push(rule(quote!(Keys(&[#(#rules),*]))));
        }
        _ => return Err(meta.error("unknown constraint")),
    }
    Ok(())
}

fn constraints_of(attrs: &[Attribute]) -> syn::Result<Constraints> {
    let mut out = Constraints::default();
    for attr in attrs.iter().filter(|a| a.path().is_ident("contract")) {
        attr.parse_nested_meta(|meta| constraint(&meta, &mut out))?;
    }
    Ok(out)
}

/// `T` of `Option<T>`.
fn option_of(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &last.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    }
}

fn shape_of(ty: &Type) -> Tokens {
    quote!(<#ty as crate::shape::Contract>::shape)
}

/// A function that returns a shape written in place.
fn inline(shape: Tokens) -> Tokens {
    quote! {{
        fn inline() -> &'static crate::shape::Shape {
            const { &#shape }
        }
        inline
    }}
}

fn object(fields: &Fields, constraints: &Constraints) -> syn::Result<Tokens> {
    let mut read = Vec::new();
    let mut flattened = Vec::new();
    let mut unknown = if constraints.strict {
        quote!(Refuse)
    } else if constraints.passthrough {
        quote!(Keep)
    } else {
        quote!(Strip)
    };
    for field in fields {
        let serde = serde_of(&field.attrs)?;
        let own = constraints_of(&field.attrs)?;
        let ty = &field.ty;
        if serde.flatten {
            if quote!(#ty).to_string().contains("serde_json :: Map") {
                unknown = quote!(Keep);
            } else {
                flattened.push(shape_of(ty));
            }
            continue;
        }
        let ident = field.ident.as_ref().map(ToString::to_string);
        let ident = ident.unwrap_or_default();
        let name = serde
            .rename
            .unwrap_or_else(|| ident.trim_start_matches("r#").to_owned());
        let inner = option_of(ty).filter(|_| serde.skips);
        let optional = inner.is_some() || serde.default.is_some();
        let mut shape = shape_of(inner.unwrap_or(ty));
        // A bare `default` beside a skipped `Option` only helps plain serde.
        let default = match serde
            .default
            .as_ref()
            .filter(|d| d.is_some() || inner.is_none())
        {
            None => quote!(::core::option::Option::None),
            Some(path) => {
                let value = match path {
                    Some(path) => {
                        let path: syn::Path = syn::parse_str(path)?;
                        quote!(#path())
                    }
                    None => quote!(<#ty as ::core::default::Default>::default()),
                };
                quote! {::core::option::Option::Some({
                    fn default() -> ::serde_json::Value {
                        ::serde_json::to_value(#value).expect("a default is JSON")
                    }
                    default
                })}
            }
        };
        let mut rules = own.rules;
        if !own.values.is_empty() {
            let values = own.values;
            shape = inline(quote!(crate::shape::Shape::Enum(&[#(#values),*])));
        }
        if own.json {
            shape = quote!(crate::shape::json);
        }
        if !own.literals.is_empty() {
            let variants = own.literals.iter().map(|literal| {
                let one = inline(quote!(crate::shape::Shape::Enum(&[#literal])));
                quote!((&[], #one))
            });
            shape = inline(quote!(crate::shape::Shape::Union(&[#(#variants),*])));
        }
        if let Some(literal) = own.literal_first {
            let first = inline(quote!(crate::shape::Shape::Enum(&[#literal])));
            let then = shape;
            shape = inline(quote! {
                crate::shape::Shape::Union(&[(&[], #first), (&[], #then)])
            });
        }
        if let Some(literal) = own.or_literal {
            let other = inline(quote!(crate::shape::Shape::Enum(&[#literal])));
            let string = shape;
            shape = inline(quote! {
                crate::shape::Shape::Union(&[(&[#(#rules),*], #string), (&[], #other)])
            });
            rules = Vec::new();
        }
        read.push(quote! {
            crate::shape::Field {
                name: #name,
                shape: #shape,
                optional: #optional,
                default: #default,
                rules: &[#(#rules),*],
            }
        });
    }
    let rules = &constraints.rules;
    let tag_at = constraints.tag_at;
    Ok(quote! {
        crate::shape::Shape::Object(crate::shape::Object {
            unknown: crate::shape::Unknown::#unknown,
            tag_at: #tag_at,
            fields: &[#(#read),*],
            flattened: &[#(#flattened),*],
            rules: &[#(#rules),*],
        })
    })
}

fn expand(input: &DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let serde = serde_of(&input.attrs)?;
    let own = constraints_of(&input.attrs)?;
    let shape = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(_) => object(&data.fields, &own)?,
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                let field = &fields.unnamed[0];
                let inner = shape_of(&field.ty);
                let mut rules = constraints_of(&field.attrs)?.rules;
                rules.extend(own.rules.clone());
                if own.strict || own.object {
                    // `z.object({})`, held as a map.
                    let unknown = if own.strict {
                        quote!(Refuse)
                    } else {
                        quote!(Strip)
                    };
                    quote! {
                        crate::shape::Shape::Object(crate::shape::Object {
                            unknown: crate::shape::Unknown::#unknown,
                            tag_at: 0,
                            fields: &[],
                            flattened: &[],
                            rules: &[#(#rules),*],
                        })
                    }
                } else {
                    quote!(crate::shape::Shape::Ruled(&[#(#rules),*], #inner))
                }
            }
            _ => return Err(syn::Error::new_spanned(name, "unsupported struct")),
        },
        Data::Enum(data) => {
            if data.variants.iter().all(|v| v.fields.is_empty()) && serde.tag.is_none() {
                let mut values = Vec::new();
                for variant in &data.variants {
                    let serde = serde_of(&variant.attrs)?;
                    values.push(serde.rename.unwrap_or_else(|| variant.ident.to_string()));
                }
                quote!(crate::shape::Shape::Enum(&[#(#values),*]))
            } else if serde.untagged {
                let mut variants = Vec::new();
                for variant in &data.variants {
                    let mut constraints = constraints_of(&variant.attrs)?;
                    let shape = match &variant.fields {
                        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                            let field = &fields.unnamed[0];
                            constraints
                                .rules
                                .extend(constraints_of(&field.attrs)?.rules);
                            shape_of(&field.ty)
                        }
                        Fields::Named(_) => inline(object(&variant.fields, &constraints)?),
                        Fields::Unit => inline(quote!(crate::shape::Shape::Null)),
                        Fields::Unnamed(_) => {
                            return Err(syn::Error::new_spanned(variant, "unsupported variant"));
                        }
                    };
                    // An inline object has taken its own rules.
                    let rules = if matches!(variant.fields, Fields::Named(_)) {
                        Vec::new()
                    } else {
                        constraints.rules
                    };
                    variants.push((rules, shape));
                }
                if let Some(tag) = &own.tagged {
                    let shapes = variants.iter().map(|(_, shape)| shape);
                    quote!(crate::shape::Shape::Discriminated { tag: #tag, variants: &[#(#shapes),*] })
                } else {
                    let variants = variants
                        .iter()
                        .map(|(rules, shape)| quote!((&[#(#rules),*], #shape)));
                    quote!(crate::shape::Shape::Union(&[#(#variants),*]))
                }
            } else if let Some(tag) = &serde.tag {
                let mut variants = Vec::new();
                for variant in &data.variants {
                    let serde = serde_of(&variant.attrs)?;
                    let constraints = constraints_of(&variant.attrs)?;
                    let value = serde.rename.unwrap_or_else(|| variant.ident.to_string());
                    let shape = match &variant.fields {
                        Fields::Named(_) | Fields::Unit => {
                            inline(object(&variant.fields, &constraints)?)
                        }
                        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                            shape_of(&fields.unnamed[0].ty)
                        }
                        Fields::Unnamed(_) => {
                            return Err(syn::Error::new_spanned(variant, "unsupported variant"));
                        }
                    };
                    variants.push(quote!((#value, #shape)));
                }
                if own.union {
                    // Each variant then requires its tag.
                    quote!(crate::shape::Shape::Plain { tag: #tag, variants: &[#(#variants),*] })
                } else {
                    quote!(crate::shape::Shape::Tagged { tag: #tag, variants: &[#(#variants),*] })
                }
            } else {
                return Err(syn::Error::new_spanned(name, "unsupported enum"));
            }
        }
        Data::Union(_) => return Err(syn::Error::new_spanned(name, "unsupported union")),
    };
    let shape = if matches!(input.data, Data::Enum(_)) && !own.rules.is_empty() {
        let rules = &own.rules;
        let inner = inline(shape);
        quote!(crate::shape::Shape::Ruled(&[#(#rules),*], #inner))
    } else {
        shape
    };
    Ok(quote! {
        impl crate::shape::Contract for #name {
            fn shape() -> &'static crate::shape::Shape {
                const { &#shape }
            }
        }
    })
}
