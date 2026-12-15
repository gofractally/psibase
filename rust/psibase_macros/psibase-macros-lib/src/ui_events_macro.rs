//! `#[psibase::ui_events]`: the UI events of a service, declared as one
//! enum (`psibase::UiEvents`, where the form is described).

use darling::{ast::NestedMeta, FromMeta};
use proc_macro2::TokenStream;
use proc_macro_error::{abort, emit_error};
use quote::{format_ident, quote};
use std::str::FromStr;
use syn::{Fields, ItemEnum};

#[derive(Debug, FromMeta)]
#[darling(default)]
struct Options {
    psibase_mod: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            psibase_mod: "psibase".into(),
        }
    }
}

/// The number in a variant's `#[bit(n)]`, which is taken off the variant.
fn take_bit(variant: &mut syn::Variant) -> Option<u8> {
    let mut found = None;
    let mut kept = Vec::new();
    for attr in variant.attrs.drain(..) {
        if !attr.path().is_ident("bit") {
            kept.push(attr);
            continue;
        }
        if found.is_some() {
            emit_error!(attr, "an event has one #[bit(n)]");
            continue;
        }
        match attr
            .parse_args::<syn::LitInt>()
            .and_then(|n| n.base10_parse::<u8>())
        {
            Ok(bit) if bit <= 55 => found = Some(bit),
            _ => emit_error!(
                attr,
                "#[bit(n)]: n is the event's number, 0 to 55 (the low 56 bits of an event's type)"
            ),
        }
    }
    variant.attrs = kept;
    found
}

pub fn ui_events_macro_impl(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr_args = match NestedMeta::parse_meta_list(attr) {
        Ok(args) => args,
        Err(err) => return err.into_compile_error(),
    };
    let options = match Options::from_list(&attr_args) {
        Ok(options) => options,
        Err(err) => return err.write_errors(),
    };
    let psibase_mod = TokenStream::from_str(&options.psibase_mod).unwrap();
    // (the PSIO derives take the crate's path as text)
    let psio_crate = format!("{}::psio", options.psibase_mod);
    let mut item: ItemEnum = match syn::parse2(item) {
        Ok(item) => item,
        Err(_) => abort!(
            proc_macro2::Span::call_site(),
            "#[ui_events] is written on an enum: one variant for each UI event of the service"
        ),
    };
    if !item.generics.params.is_empty() {
        abort!(
            item.generics,
            "the enum of a service's UI events has no parameters"
        );
    }
    let name = item.ident.clone();
    let records = format_ident!("__{}_ui_event_records", name);
    let mut seen: Vec<(u8, syn::Ident)> = Vec::new();
    let mut record_decls = Vec::new();
    let mut bit_arms = Vec::new();
    let mut data_arms = Vec::new();
    let mut decode_arms = Vec::new();
    let mut schema: Vec<(u8, TokenStream)> = Vec::new();
    let mut mask: u64 = 0;
    for variant in item.variants.iter_mut() {
        let Some(bit) = take_bit(variant) else {
            emit_error!(
                variant,
                "every event has its number written on it: #[bit(n)], 0 to 55. It is what deployed plugins know the event by, so it is never changed or used again"
            );
            continue;
        };
        let v = &variant.ident;
        if let Some((_, other)) = seen.iter().find(|(b, _)| *b == bit) {
            emit_error!(
                v,
                "bit {} is {}'s: two events cannot share a number",
                bit,
                other
            );
            continue;
        }
        seen.push((bit, v.clone()));
        mask |= 1u64 << bit;
        let fields: Vec<(syn::Ident, syn::Type)> = match &variant.fields {
            Fields::Named(named) => named
                .named
                .iter()
                .map(|f| (f.ident.clone().expect("named"), f.ty.clone()))
                .collect(),
            Fields::Unit => Vec::new(),
            Fields::Unnamed(unnamed) => {
                emit_error!(
                    unnamed,
                    "an event's fields are named: its data is the record of them (`{} {{ account: AccountNumber, .. }}`)", v
                );
                continue;
            }
        };
        let names: Vec<_> = fields.iter().map(|(n, _)| n).collect();
        let types: Vec<_> = fields.iter().map(|(_, t)| t).collect();
        let schema_name = format!("{name}.{v}");
        let doc = format!("The data of the UI event `{name}::{v}`.");
        record_decls.push(quote! {
            #[doc = #doc]
            #[derive(#psibase_mod::psio::PsszPack, #psibase_mod::psio::PsszUnpack, #psibase_mod::psio::ToPsszSchema)]
            #[psio(crate = #psio_crate, name = #schema_name)]
            pub struct #v { #(pub #names: #types),* }
        });
        let (pattern, rest) = match &variant.fields {
            Fields::Unit => (quote! { #name::#v }, quote! { #name::#v }),
            _ => (
                quote! { #name::#v { #(#names),* } },
                quote! { #name::#v { .. } },
            ),
        };
        bit_arms.push(quote! { #rest => #bit });
        data_arms.push(quote! {
            #pattern => #psibase_mod::psio::to_pssz(&#records::#v { #(#names),* })
        });
        let built = match &variant.fields {
            Fields::Unit => quote! { #name::#v },
            _ => quote! { #name::#v { #(#names: record.#names),* } },
        };
        let type_bit = 1u64 << bit;
        decode_arms.push(quote! {
            #type_bit => {
                #[allow(unused_variables)]
                let record = #psibase_mod::psio::from_pssz::<#records::#v>(data).ok()?;
                ::core::option::Option::Some(#built)
            }
        });
        let v_name = v.to_string();
        schema.push((
            bit,
            quote! {
                #psibase_mod::UiEventInfo {
                    bit: #bit,
                    name: ::std::string::String::from(#v_name),
                    r#type: builder
                        .insert::<#records::#v>()
                        .expect("the record of a UI event has a schema"),
                }
            },
        ));
    }
    schema.sort_by_key(|(bit, _)| *bit);
    let schema: Vec<_> = schema.into_iter().map(|(_, entry)| entry).collect();
    quote! {
        #item

        #[doc(hidden)]
        #[allow(non_snake_case, non_camel_case_types)]
        pub mod #records {
            #[allow(unused_imports)]
            use super::*;
            #(#record_decls)*
        }

        #[automatically_derived]
        impl #psibase_mod::UiEvents for #name {
            const MASK: u64 = #mask;

            fn ui_event_bit(&self) -> u8 {
                match self { #(#bit_arms),* }
            }

            fn into_data(self) -> ::std::vec::Vec<u8> {
                match self { #(#data_arms),* }
            }

            fn decode(type_bits: u64, data: &[u8]) -> ::core::option::Option<Self> {
                match type_bits & #psibase_mod::UI_EVENT_TYPE_BITS {
                    #(#decode_arms)*
                    _ => ::core::option::Option::None,
                }
            }

            fn ui_schema(
                builder: &mut #psibase_mod::psio::pssz::schema_ir::SchemaBuilder,
            ) -> ::std::vec::Vec<#psibase_mod::UiEventInfo> {
                ::std::vec![#(#schema),*]
            }
        }
    }
}
