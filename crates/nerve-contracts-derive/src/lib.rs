//! `#[derive(Contract)]` of `nerve-contracts`.

use proc_macro::TokenStream;

/// Accepts the `#[contract(..)]` constraints of a type. It generates nothing yet:
/// the check and normalize runtime will read them.
#[proc_macro_derive(Contract, attributes(contract))]
pub fn derive_contract(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
