mod actions;
mod dispatch;
mod events;
mod graphql;
mod implementation;

use actions::{
    add_pre_action_call_if_not_excluded, check_for_pre_action, check_method_number,
    process_action_args, process_action_callers, process_action_schema, psio_interface_fn, Options,
    PreAction,
};
use darling::ast::NestedMeta;
use darling::{Error, FromMeta};
use dispatch::{add_unknown_action_check_to_dispatch_body, process_dispatch_body};
use events::{
    event_record, parse_event_attr, process_event_callers, process_event_name,
    process_event_schema, EventType,
};
use graphql::{process_gql_union, process_gql_union_member};
use indexmap::IndexMap;
use proc_macro2::TokenStream;
use proc_macro_error::abort;
use quote::quote;
use std::str::FromStr;
use syn::{parse_quote, AttrStyle, Attribute, Item, ItemMod, ReturnType};

/// A raw Rust identifier like `r#type` names the RPC method `type`, as in PSIO.
fn method_name(ident: &syn::Ident) -> String {
    use syn::ext::IdentExt;
    ident.unraw().to_string()
}

/// `method_number` is the coder that gives an action its method number.
pub fn service_macro_impl(
    attr: TokenStream,
    item: TokenStream,
    method_number: &dyn Fn(&str) -> u64,
) -> TokenStream {
    let attr_args = match NestedMeta::parse_meta_list(attr) {
        Ok(v) => v,
        Err(e) => {
            return TokenStream::from(Error::from(e).write_errors());
        }
    };

    let mut options: Options = match Options::from_list(&attr_args) {
        Ok(val) => val,
        Err(err) => {
            return err.write_errors().into();
        }
    };

    if options.name.is_empty() {
        options.name = std::env::var("CARGO_PKG_NAME").unwrap().replace('_', "-");
    }
    if options.dispatch.is_none() {
        options.dispatch = Some(true);
    }

    let psibase_mod = proc_macro2::TokenStream::from_str(&options.psibase_mod).unwrap();
    let item = syn::parse2::<syn::Item>(item).unwrap();
    match item {
        Item::Mod(impl_mod) => process_mod(&options, &psibase_mod, impl_mod, method_number),
        _ => {
            abort!(item, "service attribute may only be used on a module")
        }
    }
}

fn is_event_attr(attr: &Attribute) -> bool {
    matches!(attr.style, AttrStyle::Outer) && attr.meta.path().is_ident("event")
}

fn is_action_attr(attr: &Attribute) -> bool {
    if let AttrStyle::Outer = attr.style {
        if attr.meta.path().is_ident("action") {
            return true;
        }
    }
    false
}

fn process_mod(
    options: &Options,
    psibase_mod: &proc_macro2::TokenStream,
    mut impl_mod: ItemMod,
    method_number: &dyn Fn(&str) -> u64,
) -> TokenStream {
    if let Some(interface) = &options.interface {
        return implementation::process_implementation(options, psibase_mod, impl_mod, interface);
    }
    if let Some(tables) = &options.tables {
        if tables.starts_with("::") || tables.starts_with("crate::") {
            abort!(
                impl_mod.ident,
                "`tables` is a path from the root of a crate only beside `interface`: here it names a module beside this one"
            );
        }
    }
    let service_account = &options.name;
    let constant = proc_macro2::TokenStream::from_str(&options.constant).unwrap();
    let actions = proc_macro2::TokenStream::from_str(&options.actions).unwrap();
    let history_events = proc_macro2::TokenStream::from_str(&options.history_events).unwrap();
    let merkle_events = proc_macro2::TokenStream::from_str(&options.merkle_events).unwrap();
    let event_structs_mod = proc_macro2::TokenStream::from_str(&options.event_structs).unwrap();
    let ui_events = match &options.ui_events {
        Some(path) => proc_macro2::TokenStream::from_str(path).unwrap(),
        None => quote! { #psibase_mod::NoUiEvents },
    };
    let query_sdl = query_sdl(options, psibase_mod);
    let wrapper = proc_macro2::TokenStream::from_str(&options.wrapper).unwrap();
    let structs = proc_macro2::TokenStream::from_str(&options.structs).unwrap();
    let mut tables = options
        .tables
        .as_ref()
        .map(|tables| proc_macro2::TokenStream::from_str(tables.as_str()).unwrap());
    if tables.is_none() {
        crate::service_tables_macro::process_mod(psibase_mod, &mut impl_mod);
        let name = &impl_mod.ident;
        tables = Some(quote! { #name })
    }

    // What the module declares mirrors names on chain: actions, events and
    // their arguments are spelled as the chain has them, in camelCase where
    // it has them so. The argument records and the proxy made from them
    // (`#[psio::interface]`) are items of this module too, beside the trait
    // they come from, so the allow is the module's.
    impl_mod.attrs.push(parse_quote! {#[allow(non_snake_case)]});

    let mod_name = &impl_mod.ident;

    let mut pre_action_info: PreAction = PreAction::default();

    let mut psio_event_reexports = Vec::new();
    let psio_action_idents;
    if let Some((_, items)) = &mut impl_mod.content {
        let mut action_fns: Vec<usize> = Vec::new();
        let mut non_action_fns: Vec<usize> = Vec::new();
        let mut event_fns = IndexMap::new();
        let pa_ret = check_for_pre_action(&mut pre_action_info, items);
        if pa_ret.is_err() {
            return pa_ret.err().unwrap();
        }
        for (item_index, item) in items.iter_mut().enumerate() {
            if let Item::Fn(f) = item {
                if f.attrs.iter().any(is_action_attr) {
                    f.attrs.push(parse_quote! {#[allow(dead_code)]});
                    action_fns.push(item_index);
                } else {
                    non_action_fns.push(item_index);
                }
                for attr in &f.attrs {
                    if let Some(event_opts) = parse_event_attr(attr) {
                        event_fns
                            .entry(event_opts.db)
                            .or_insert(Vec::new())
                            .push((item_index, event_opts));
                    }
                }
            }
        }

        let (psio_attr, psio_crate) = if options.psibase_mod == "crate" {
            (quote! { ::psio }, "::psio".to_string())
        } else {
            (
                quote! { #psibase_mod::psio },
                format!("{}::psio", options.psibase_mod),
            )
        };
        let mut action_schema_init = quote! {};
        let mut action_callers = proc_macro2::TokenStream::new();
        let mut dispatch_body = proc_macro2::TokenStream::new();
        let mut with_action_struct = proc_macro2::TokenStream::new();
        let mut method_numbers = IndexMap::new();
        let mut psio_fns = Vec::new();
        for fn_index in action_fns.iter() {
            if let Item::Fn(f) = &mut items[*fn_index] {
                check_method_number(method_number, "action", f, &mut method_numbers);
                psio_fns.push(psio_interface_fn(f));
                let mut invoke_args = quote! {};
                let mut invoke_struct_args = quote! {};
                if pre_action_info.has_pre_action() {
                    add_pre_action_call_if_not_excluded(&pre_action_info, f);
                }
                process_action_args(f, &mut invoke_args, &mut invoke_struct_args);
                process_action_schema(psibase_mod, &structs, f, &mut action_schema_init);
                process_action_callers(psibase_mod, &structs, f, &mut action_callers, &invoke_args);
                process_dispatch_body(
                    psibase_mod,
                    &psio_attr,
                    &quote! { super::#structs },
                    f,
                    &mut dispatch_body,
                    invoke_struct_args,
                );
                let name = &f.sig.ident;
                let name_str = method_name(name);
                let output = match &f.sig.output {
                    ReturnType::Default => quote! {()},
                    ReturnType::Type(_, t) => quote! {#t},
                };
                with_action_struct = quote! {
                    #with_action_struct
                    if action == #name_str {
                        return Some(process.process::<#output, #structs::#name>());
                    }
                };
                if let Some(i) = f.attrs.iter().position(is_action_attr) {
                    // If this is an action, remove the action attribute
                    f.attrs.remove(i);
                }
            }
        }
        add_unknown_action_check_to_dispatch_body(psibase_mod, &mut dispatch_body);
        // The actions as PSIO declares an interface: `#[psio::interface]`
        // gives the argument records, the method metadata and the Schema
        // IR's Interface.
        // A second interface declared in one module (`structs = "hooks_structs"`)
        // names its PSIO interface after the same prefix.
        let psio_prefix = options
            .structs
            .strip_suffix("_structs")
            .filter(|prefix| *prefix != "action")
            .map(str::to_string);
        let (psio_module_name, psio_trait_name) = match &psio_prefix {
            None => ("psio_actions".to_string(), "PsioActions".to_string()),
            Some(prefix) => (
                format!("psio_{prefix}"),
                format!(
                    "Psio{}",
                    prefix
                        .split('_')
                        .map(|part| {
                            let mut chars = part.chars();
                            chars
                                .next()
                                .map(|first| {
                                    first.to_uppercase().collect::<String>() + chars.as_str()
                                })
                                .unwrap_or_default()
                        })
                        .collect::<String>()
                ),
            ),
        };
        // What `#[psio::interface]` expands to is named after the service, and
        // the module holds it under the plain names (`psio_actions`,
        // `PsioActions`): a service module that glob-imports another
        // service's module then has no two macro-expanded items of one name.
        let psio_unique: String = options
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let unique_ident = |name: &str| {
            proc_macro2::Ident::new(
                &format!("{name}__{psio_unique}"),
                proc_macro2::Span::call_site(),
            )
        };
        psio_action_idents = Some((
            proc_macro2::Ident::new(&psio_module_name, proc_macro2::Span::call_site()),
            proc_macro2::Ident::new(&psio_trait_name, proc_macro2::Span::call_site()),
        ));
        {
            let (psio_module_ident, psio_trait_ident) = psio_action_idents.as_ref().unwrap();
            let unique_module = unique_ident(&psio_module_name);
            let unique_trait = unique_ident(&psio_trait_name);
            let psio_module_name = unique_module.to_string();
            let _ = psio_trait_ident;
            items.push(parse_quote! {
                /// The service's actions as a PSIO interface: `Tag`, the
                /// argument records (`args`), dispatch and the proxy.
                pub mod #psio_module_ident {
                    pub use super::#unique_module::*;
                }
            });
            let psio_trait_ident = &unique_trait;
            let psio_doc = format!(
                "The actions of \"{}\" as a PSIO interface: `psio_actions::Tag` is the \
                 interface, `psio_actions::args::<action>` the argument record of an action.",
                options.name
            );
            items.push(parse_quote! {
                #[doc = #psio_doc]
                #[allow(non_snake_case, non_camel_case_types)]
                #[#psio_attr::interface(name = #service_account, module = #psio_module_name, crate = #psio_crate, derive(Debug, Clone, #psio_attr::Serde))]
                pub trait #psio_trait_ident {
                    #(#psio_fns)*
                }
            });
        }
        // The events of each kind as a PSIO interface: the argument record
        // of an event is `psio_history_events::args::<event>` (or
        // `psio_merkle_events`).
        for (kind, fns) in &event_fns {
            // An event is stored under the number of its name: two of
            // one kind may not share one, and none is 0.
            let what = match kind {
                EventType::History => "history event",
                EventType::Merkle => "merkle event",
            };
            let mut event_numbers = IndexMap::new();
            for (fn_index, _) in fns.iter() {
                if let Item::Fn(f) = &items[*fn_index] {
                    check_method_number(method_number, what, f, &mut event_numbers);
                }
            }
            let (trait_name, module_name, suffix) = match kind {
                EventType::History => ("PsioHistoryEvents", "psio_history_events", "history"),
                EventType::Merkle => ("PsioMerkleEvents", "psio_merkle_events", "merkle"),
            };
            let trait_ident = proc_macro2::Ident::new(trait_name, proc_macro2::Span::call_site());
            let module_ident = proc_macro2::Ident::new(module_name, proc_macro2::Span::call_site());
            let unique_module = unique_ident(module_name);
            let unique_trait = unique_ident(trait_name);
            let unique_module_name = unique_module.to_string();
            let interface_name = format!("{}.{}", options.name, suffix);
            // The argument record of each event. It is declared here and
            // not through `#[psio::interface]`: an interface ties each
            // argument list to the tuple of its parameter types, and PSIO
            // packs tuples of at most 12, which an event need not fit in.
            // The record is the same one the interface would declare (same
            // derives, same schema name, named arguments), so the schema of
            // an event does not depend on which of the two wrote it.
            let mut event_records = Vec::new();
            let mut all_have_params = true;
            for (fn_index, _) in fns {
                if let Item::Fn(f) = &items[*fn_index] {
                    all_have_params &= !f.sig.inputs.is_empty();
                }
            }
            let gql_derive = if options.gql && all_have_params {
                quote! { , async_graphql::SimpleObject }
            } else {
                quote! {}
            };
            for (fn_index, _) in fns {
                if let Item::Fn(f) = &mut items[*fn_index] {
                    event_records.push(event_record(
                        f,
                        &psio_attr,
                        &psio_crate,
                        &interface_name,
                        &gql_derive,
                        options.gql && all_have_params,
                        psibase_mod,
                    ));
                }
            }
            let psio_doc = format!(
                "The {} events of \"{}\": `{}::args::<event>` is the argument record of an event.",
                suffix, options.name, module_name
            );
            items.push(parse_quote! {
                #[doc = #psio_doc]
                #[allow(non_snake_case, non_camel_case_types)]
                pub mod #unique_module {
                    #[allow(unused_imports)]
                    use super::*;
                    /// The argument record of each event.
                    pub mod args {
                        #[allow(unused_imports)]
                        use super::super::*;
                        #(#event_records)*
                    }
                }
            });
            let _ = (&unique_trait, &unique_module_name);
            let _ = trait_ident;
            items.push(parse_quote! {
                /// The events of this kind as a PSIO interface.
                pub mod #module_ident {
                    pub use super::#unique_module::*;
                }
            });
            psio_event_reexports.push(quote! { #module_ident });
        }
        let const_pub = if options.pub_constant {
            quote! {pub}
        } else {
            quote! {}
        };
        let constant_doc = format!(
            "The account this service normally runs on, \"{}\"",
            options.name
        );
        items.push(parse_quote! {
            #[doc = #constant_doc]
            #const_pub const #constant: #psibase_mod::AccountNumber =
                #psibase_mod::AccountNumber::new(#psibase_mod::account_raw!(#service_account));
        });
        {
            let psio_module_ident = &psio_action_idents.as_ref().unwrap().0;
            let structs_doc = format!(
                "The argument record of each action of \"{}\": its PSSZ is the action's \
                 `rawData` and its JSON the object of the arguments by name.",
                options.name
            );
            items.push(parse_quote! {
                #[doc = #structs_doc]
                pub mod #structs {
                    pub use super::#psio_module_ident::args::*;
                }
            });
        }
        let doc = impl_mod
            .attrs
            .iter()
            .filter(|attr| {
                matches!(attr.style, AttrStyle::Outer) && attr.meta.path().is_ident("doc")
            })
            .fold(quote! {}, |a, b| quote! {#a #b});
        items.push(parse_quote! {
            #[derive(Debug, Clone)]
            #[automatically_derived]
            #doc
            pub struct #actions <T: #psibase_mod::Caller> {
                pub caller: T,
            }
        });
        items.push(parse_quote! {
            #[automatically_derived]
            #[allow(non_snake_case)]
            #[allow(non_camel_case_types)]
            #[allow(non_upper_case_globals)]
            impl<T: #psibase_mod::Caller> #actions<T> {
                #action_callers
            }
        });
        items.push(parse_quote! {
            #[automatically_derived]
            impl<T: #psibase_mod::Caller> From<T> for #actions<T> {
                fn from(caller: T) -> Self {
                    Self{caller}
                }
            }
        });
        items.push(parse_quote! {
            #[automatically_derived]
            impl<T: #psibase_mod::Caller> #psibase_mod::ToActionsSchema for #actions<T> {
                #[allow(unused_variables, unused_mut)]
                fn to_schema(builder: &mut #psio_attr::pssz::schema_ir::SchemaBuilder) -> #psibase_mod::ActionMap {
                    let mut actions = #psibase_mod::ActionMap::new();
                    #action_schema_init
                    actions
                }
            }
        });
        items.push(parse_quote! {
            #[automatically_derived]
            #[derive(Copy, Clone)]
            /// Simplifies calling into the service
            pub struct #wrapper;
        });

        let emit_from_doc = format!(
            "
            Emit events from a service.

            "
        );
        let emit_doc = format!(
            "{} This method defaults `service` to \"{}\".",
            emit_from_doc, options.name
        );

        items.push(parse_quote! {
            #[automatically_derived]
            impl #wrapper {
                #[doc = #constant_doc]
                pub const SERVICE: #psibase_mod::AccountNumber =
                    #psibase_mod::AccountNumber::new(#psibase_mod::account_raw!(#service_account));

                #[doc = #emit_doc]
                pub fn emit() -> EmitEvent {
                    EmitEvent { sender: Self::#constant }
                }

                #[doc = #emit_from_doc]
                pub fn emit_from(sender: #psibase_mod::AccountNumber) -> EmitEvent {
                    EmitEvent { sender }
                }
            }
        });

        let database_wrapper = tables.as_ref().map_or(
            quote! { #psibase_mod::EmptyDatabase },
            |tables| quote! { super::#tables::TablesWrapper },
        );

        items.push(parse_quote! {
            impl #psibase_mod::ToServiceSchema for #wrapper {
                type Actions = #actions<#psibase_mod::JustSchema>;
                type HistoryEvents = #history_events;
                type MerkleEvents = #merkle_events;
                type Database = #database_wrapper;
                type UiEvents = #ui_events;
                const SERVICE: #psibase_mod::AccountNumber = Self::#constant;
                const SERVICE_NAME: &'static str = #service_account;
                #query_sdl
            }
        });

        items.push(parse_quote! {
            #[automatically_derived]
            impl #psibase_mod::ServiceWrapper for #wrapper {
                const SERVICE: #psibase_mod::AccountNumber = Self::SERVICE;
                type Actions<T: #psibase_mod::Caller> = #actions<T>;
                fn with_caller<T: #psibase_mod::Caller>(caller: T) -> #actions<T> {
                    caller.into()
                }
            }
        });

        items.push(parse_quote! {
            #[automatically_derived]
            pub struct #history_events {
                event_log: #psibase_mod::EventDb,
                sender: #psibase_mod::AccountNumber,
            }
        });

        items.push(parse_quote! {
            #[automatically_derived]
            pub struct #merkle_events {
                event_log: #psibase_mod::EventDb,
                sender: #psibase_mod::AccountNumber,
            }
        });

        items.push(parse_quote! {
            pub struct EmitEvent {
                sender: #psibase_mod::AccountNumber,
            }
        });

        for (id, event_name) in [
            (EventType::History, &history_events),
            (EventType::Merkle, &merkle_events),
        ] {
            if !event_fns.contains_key(&id) {
                items.push( parse_quote! {
                    impl #psibase_mod::ToEventsSchema for #event_name {
                        fn to_schema(_builder: &mut #psio_attr::pssz::schema_ir::SchemaBuilder) -> #psibase_mod::EventMap {
                            Default::default()
                        }
                    }
                });
            }
        }

        items.push(parse_quote! {
            impl EmitEvent {
                pub fn history(&self) -> #history_events {
                    #history_events { event_log: #psibase_mod::EventDb::HistoryEvent, sender: self.sender }
                }
                pub fn merkle(&self) -> #merkle_events {
                    #merkle_events { event_log: #psibase_mod::EventDb::MerkleEvent, sender: self.sender }
                }
            }
        });

        let mut event_structs_decls = Vec::new();

        for (kind, fns) in event_fns {
            let event_name = match kind {
                EventType::History => &history_events,
                EventType::Merkle => &merkle_events,
            };
            let db = match kind {
                EventType::History => quote! {HistoryEvent},
                EventType::Merkle => quote! {MerkleEvent},
            };
            let event_module_name = match kind {
                EventType::History => quote!(history),
                EventType::Merkle => quote!(merkle),
            };
            let psio_event_module = match kind {
                EventType::History => quote!(psio_history_events),
                EventType::Merkle => quote!(psio_merkle_events),
            };
            let event_args = quote! { #psio_event_module::args };
            let mut event_callers = proc_macro2::TokenStream::new();
            let mut event_structs = quote! {};
            let mut event_schema_init = quote! {};
            let mut gql_members = proc_macro2::TokenStream::new();
            let mut gql_dispatch = proc_macro2::TokenStream::new();
            for (event_index, (fn_index, event_opts)) in fns.into_iter().enumerate() {
                if let Item::Fn(f) = &items[fn_index] {
                    let mut invoke_args = quote! {};
                    let mut invoke_struct_args = quote! {};
                    process_action_args(f, &mut invoke_args, &mut invoke_struct_args);
                    process_event_callers(
                        psibase_mod,
                        &psio_attr,
                        &event_args,
                        f,
                        &mut event_callers,
                        &invoke_args,
                        event_index,
                    );
                    process_event_name(psibase_mod, &db, f, &mut event_structs);
                    process_event_schema(
                        psibase_mod,
                        &event_args,
                        f,
                        &event_opts,
                        &mut event_schema_init,
                    );
                    if options.gql {
                        process_gql_union_member(
                            psibase_mod,
                            event_name,
                            f,
                            &mut gql_members,
                            &mut gql_dispatch,
                        );
                    }
                }
            }
            items.push(parse_quote! {
                #[automatically_derived]
                #[allow(non_snake_case)]
                #[allow(non_camel_case_types)]
                #[allow(non_upper_case_globals)]
                impl #event_name {
                    #event_callers
                }
            });
            items.push(parse_quote! {
                #[automatically_derived]
                impl #psibase_mod::ToEventsSchema for #event_name {
                    fn to_schema(builder: &mut #psio_attr::pssz::schema_ir::SchemaBuilder) -> #psibase_mod::EventMap {
                        let mut events = #psibase_mod::EventMap::new();
                        #event_schema_init
                        events
                    }
                }
            });
            if options.gql {
                process_gql_union(
                    psibase_mod,
                    event_name,
                    &gql_members,
                    &gql_dispatch,
                    &db,
                    &mut event_structs,
                )
            }
            let union = if options.gql {
                quote! { pub use #event_module_name::#event_name; }
            } else {
                quote! {}
            };
            event_structs_decls.push(quote! {
                pub mod #event_module_name {
                    use super::super::*;
                    pub use super::super::#psio_event_module::args::*;
                    #event_structs
                }
                #union
            });
        }

        if !event_structs_decls.is_empty() {
            items.push(parse_quote! {
                #[automatically_derived]
                #[allow(non_snake_case)]
                #[allow(non_camel_case_types)]
                #[allow(non_upper_case_globals)]
                pub mod #event_structs_mod {
                    #(#event_structs_decls)*
                }
            });
        }

        items.push(parse_quote! {
            #[automatically_derived]
            impl #psibase_mod::WithActionStruct for #wrapper {
                // TODO: macro doc for this
                fn with_action_struct<P: #psibase_mod::ProcessActionStruct>(action: &str, process: P) -> Option<P::Output> {
                    #with_action_struct
                    None
                }
            }
        });
        if options.dispatch.unwrap() {
            items.push(service_wasm_interface(
                psibase_mod,
                &psio_attr,
                &quote! { super::#wrapper },
                &dispatch_body,
                options.recursive,
            ));
        }
        if let Some(tables) = tables {
            items.push(parse_quote! {
                impl #psibase_mod::ServiceTablesWrapper for super::#tables::TablesWrapper {
                    const SERVICE: #psibase_mod::AccountNumber = #constant;
                }
            });
        }
        // Remove all event functions
        items.retain(|item| {
            if let Item::Fn(f) = item {
                return !f.attrs.iter().any(|attr| is_event_attr(attr));
            }
            return true;
        });
    } else {
        abort!(
            impl_mod,
            "#[psibase::service] module must have inline contents"
        )
    }
    let reexport_constant = if options.pub_constant {
        quote! {
            #[automatically_derived]
            pub use #mod_name::#constant;
        }
    } else {
        quote! {}
    };
    let (psio_module_ident, _) = psio_action_idents.unwrap();
    let reexport_psio = quote! {
        #[automatically_derived]
        pub use #mod_name::{#psio_module_ident #(, #psio_event_reexports)*};
    };
    let silence = if options.dispatch.unwrap() {
        quote! {}
    } else {
        quote! {#[allow(dead_code)]}
    };
    // The tester's host functions are exported by their names, so a test
    // module can hold them once. A module declared with `dispatch = false`
    // is another service as this crate calls it: like the entry points, the
    // host functions come with the crate's own service and not with it.
    let polyfill = if options.dispatch.unwrap() {
        gen_polyfill(psibase_mod)
    } else {
        quote! {}
    };
    let export_wasm_interface = if options.dispatch.unwrap() {
        quote! {
            #[cfg(not(test))]
            #[automatically_derived]
            #[cfg(target_family = "wasm")]
            pub use #mod_name::service_wasm_interface;
        }
    } else {
        quote! {}
    };

    quote! {
        #silence
        #impl_mod
        #reexport_constant

        #[automatically_derived]
        pub use #mod_name::#actions;

        #[automatically_derived]
        pub use #mod_name::#wrapper;

        #[automatically_derived]
        pub use #mod_name::#structs;

        #reexport_psio

        #export_wasm_interface
        #polyfill
    }
    .into()
} // process_mod

// (the declared root's schema, as text and packed, for the package:
// never called by the service itself)
fn query_sdl(
    options: &Options,
    psibase_mod: &proc_macro2::TokenStream,
) -> Option<proc_macro2::TokenStream> {
    options.query.as_ref().map(|path| {
        let root = proc_macro2::TokenStream::from_str(path).unwrap();
        quote! {
            fn query_sdl() -> Option<String> {
                #[allow(unused_imports)]
                use #psibase_mod::{GraphqlRootSdl as _, PqlRootSdl as _};
                Some((&#psibase_mod::DeclaredRoot::<#root>::new()).sdl())
            }
            fn query_pql() -> Option<Vec<u8>> {
                #[allow(unused_imports)]
                use #psibase_mod::{GraphqlRootSdl as _, PqlRootSdl as _};
                (&#psibase_mod::DeclaredRoot::<#root>::new()).pql()
            }
        }
    })
}

fn service_wasm_interface(
    psibase_mod: &proc_macro2::TokenStream,
    psio_attr: &proc_macro2::TokenStream,
    schema_root: &proc_macro2::TokenStream,
    dispatch_body: &proc_macro2::TokenStream,
    recursive: bool,
) -> Item {
    let begin_protection = if recursive {
        quote! {}
    } else {
        // (the flag is the SDK's, so that an action can lift it:
        // `psibase::recurse()`)
        quote! {
            #psibase_mod::dispatch_enter();
        }
    };
    let end_protection = if recursive {
        quote! {}
    } else {
        quote! {
            #psibase_mod::dispatch_leave();
        }
    };
    parse_quote! {
        #[cfg(not(test))]
        #[automatically_derived]
        #[cfg(target_family = "wasm")]
        pub mod service_wasm_interface {
            use super::super::*;
            pub use #psibase_mod as psibase;
            pub use psibase_service;
            pub use #schema_root as Wrapper;
            #[allow(unused_variables)]
            fn dispatch(method: #psibase_mod::MethodNumber, raw_data: &[u8]) -> #psio_attr::pssz::PsszResult<()> {
                #dispatch_body
                Ok(())
            }

            /// The node's entry: the action's three words, and its
            /// arguments where the node placed them through
            /// `psibase_alloc`.
            pub unsafe fn called(sender: u64, service: u64, method: u64, args: *mut u8, args_len: u32) {
                #begin_protection
                // Handles the db service grants are kept until the
                // outermost dispatch of this instance returns (the
                // handles of the service's own range of the service
                // database for as long as the instance lives)
                psibase_service::kv_open_dispatch_enter();
                let prev = #psibase_mod::get_sender();
                #psibase_mod::set_sender(#psibase_mod::AccountNumber::new(sender));
                {
                    let _running = #psibase_mod::enter_action(sender, service, method, args, args_len);
                    #psibase_mod::with_current_action(|_, _, method, raw_data| {
                        // (the text of the C++ dispatch; the detail is the codec's)
                        dispatch(method, raw_data).unwrap_or_else(|e| {
                            #psibase_mod::abort_message(&format!(
                                "invalid argument encoding for {}: {}",
                                method, e
                            ))
                        });
                    });
                }
                #psibase_mod::set_sender(prev);
                psibase_service::kv_open_dispatch_leave();
                #end_protection
            }

            pub unsafe fn start(this_service: u64) {
                #psibase_mod::set_service(#psibase_mod::AccountNumber::new(this_service));
                #psibase_mod::service_start();
            }
        }
    }
}

fn gen_polyfill(psibase_mod: &proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    quote! {
        #[cfg(all(test, target_family="wasm"))]
        mod psibase_tester_polyfill {
            #![allow(non_snake_case)]
            use #psibase_mod::tester_raw;
            use #psibase_mod::tester;
            use #psibase_mod::{DbId, KvMode};
            use #psibase_mod::native_raw::KvHandle;
            use tester_raw::get_selected_chain;

            #[no_mangle]
            pub unsafe extern "C" fn getResult(_dest: *mut u8, _dest_size: i32, _offset: u32) -> i64 {
                panic!("getResult not supported in tester");
            }

            #[no_mangle]
            pub unsafe extern "C" fn writeConsole(message: *const u8, len: u32) {
                print!("{}", std::str::from_utf8(std::slice::from_raw_parts(message, len as usize)).unwrap());
            }

            #[no_mangle]
            pub unsafe extern "C" fn abortMessage(message: *const u8, len: u32) -> ! {
                tester_raw::abortMessage(message, len)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvOpen(db: DbId, key: *const u8, key_len: u32, mode: KvMode) -> KvHandle {
                tester::polyfill::kvOpen(db, key, key_len, mode)
            }

            #[no_mangle]
            pub unsafe extern "C" fn psibase_proxy_kv_open(db: DbId, key: *const u8, key_len: u32, mode: KvMode) -> KvHandle {
                tester::polyfill::kvOpen(db, key, key_len, mode)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvOpenAt(db: KvHandle, key: *const u8, key_len: u32, mode: KvMode) -> KvHandle {
                tester::polyfill::kvOpenAt(db, key, key_len, mode)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvClose(handle: KvHandle) {
                tester::polyfill::kvClose(handle)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvGet(db: KvHandle, key: *const u8, key_len: u32, dest: *mut u8, dest_size: i32, offset: u32) -> i64 {
                tester::polyfill::kvGet(db, key, key_len, dest, dest_size, offset)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvScan(
                db: KvHandle,
                lower: *const u8,
                lower_len: u32,
                upper: *const u8,
                upper_len: u32,
                flags: u32,
                dest: *mut u8,
                dest_size: i32,
                max_rows: u32,
                max_value: u32,
            ) -> i64 {
                tester::polyfill::kvScan(db, lower, lower_len, upper, upper_len, flags, dest, dest_size, max_rows, max_value)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvRemoveRange(
                db: KvHandle,
                lower: *const u8,
                lower_len: u32,
                upper: *const u8,
                upper_len: u32,
                flags: u32,
                max_rows: u32,
            ) -> i64 {
                tester::polyfill::kvRemoveRange(db, lower, lower_len, upper, upper_len, flags, max_rows)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvPut(db: KvHandle, key: *const u8, key_len: u32, value: *const u8, value_len: u32, flags: u32) -> i64 {
                tester::polyfill::kvPut(db, key, key_len, value, value_len, flags)
            }

            #[no_mangle]
            pub unsafe extern "C" fn kvRemove(db: KvHandle, key: *const u8, key_len: u32) {
                tester::polyfill::kvRemove(db, key, key_len)
            }

            #[no_mangle]
            pub unsafe extern "C" fn setRetval(_retval: *const u8, _len: u32) {
                panic!("setRetval not supported in tester");
            }
            #[no_mangle]
            pub unsafe extern "C" fn call(
                _sender: u64,
                _service: u64,
                _method: u64,
                _args: *const u8,
                _args_len: u32,
                _flags: u64,
                _dest: *mut u8,
                _dest_size: i32,
            ) -> i64 {
                panic!("call not supported in tester");
            }
        }
    }
}
