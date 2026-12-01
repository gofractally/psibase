//! The legacy tokens2 plugin's `errors.rs` derives `psibase_plugin::ErrorEnum`
//! when built for wasm. That derive ties the error to the component model's
//! error record, which a client plugin (a plain wasm module) has no use for.
//! The client plugin includes `errors.rs` by path, unedited, and names this
//! crate `psibase_plugin`, so the derive resolves here and adds nothing.

use proc_macro::TokenStream;

#[proc_macro_derive(ErrorEnum)]
pub fn error_enum(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
