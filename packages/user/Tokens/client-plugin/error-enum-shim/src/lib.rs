//! The client plugin's `errors.rs` derives `psibase_plugin::ErrorEnum` when
//! built for wasm: the legacy tokens plugin's crate includes the file by
//! path and needs it. That derive ties the error to the component model's
//! error record, which a client plugin (a plain wasm module) has no use for.
//! The client plugin names this crate `psibase_plugin`, so the derive
//! resolves here and adds nothing.

use proc_macro::TokenStream;

#[proc_macro_derive(ErrorEnum)]
pub fn error_enum(_input: TokenStream) -> TokenStream {
    TokenStream::new()
}
