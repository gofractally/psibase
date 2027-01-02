use super::actions::{
    add_pre_action_call_if_not_excluded, caller_inputs, check_for_pre_action, is_psio_annotation,
    process_action_args, Options, PreAction,
};
use super::dispatch::{add_unknown_action_check_to_dispatch_body, process_dispatch_body};
use super::{gen_polyfill, is_action_attr, is_event_attr, query_sdl, service_wasm_interface};
use proc_macro2::TokenStream;
use proc_macro_error::abort;
use quote::quote;
use std::str::FromStr;
use syn::{parse_quote, FnArg, Item, ItemFn, ItemMod, Pat};

fn crate_path(text: &str, what: &str, at: &ItemMod) -> syn::Path {
    let mut path: syn::Path = match syn::parse_str(text) {
        Ok(path) => path,
        Err(_) => abort!(at.ident, "`{}` names a module by its path", what),
    };
    let from_this_crate = path
        .segments
        .first()
        .is_some_and(|segment| segment.ident == "crate");
    if !from_this_crate {
        path.leading_colon = Some(Default::default());
    }
    path
}

fn refuse_what_the_interface_declares(options: &Options, at: &ItemMod) {
    let defaults = Options::default();
    let theirs = [
        ("constant", options.constant != defaults.constant),
        ("actions", options.actions != defaults.actions),
        ("wrapper", options.wrapper != defaults.wrapper),
        ("structs", options.structs != defaults.structs),
        (
            "history_events",
            options.history_events != defaults.history_events,
        ),
        (
            "merkle_events",
            options.merkle_events != defaults.merkle_events,
        ),
        (
            "event_structs",
            options.event_structs != defaults.event_structs,
        ),
        (
            "pub_constant",
            options.pub_constant != defaults.pub_constant,
        ),
        ("gql", options.gql != defaults.gql),
    ];
    for (option, given) in theirs {
        if given {
            abort!(
                at.ident,
                "`{}` is an option of the module that declares the interface, not of its implementation",
                option
            );
        }
    }
    if options.dispatch == Some(false) {
        abort!(
            at.ident,
            "an implementation is what the node calls: `interface` and `dispatch = false` do not go together"
        );
    }
}

fn parameter_names(f: &ItemFn) -> Vec<&syn::Ident> {
    f.sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Receiver(_) => None,
            FnArg::Typed(pat_type) => match &*pat_type.pat {
                Pat::Ident(param) => Some(&param.ident),
                _ => abort!(*pat_type.pat, "expected identifier"),
            },
        })
        .collect()
}

pub fn process_implementation(
    options: &Options,
    psibase_mod: &TokenStream,
    mut impl_mod: ItemMod,
    interface: &str,
) -> TokenStream {
    refuse_what_the_interface_declares(options, &impl_mod);
    let interface = crate_path(interface, "interface", &impl_mod);
    let database = match &options.tables {
        None => quote! { #psibase_mod::EmptyDatabase },
        Some(tables) if tables.starts_with("::") || tables.starts_with("crate::") => {
            let tables = crate_path(tables, "tables", &impl_mod);
            quote! { #tables::TablesWrapper }
        }
        Some(tables) => {
            let tables = TokenStream::from_str(tables).unwrap();
            quote! { super::#tables::TablesWrapper }
        }
    };
    let ui_events = match &options.ui_events {
        Some(path) => TokenStream::from_str(path).unwrap(),
        None => quote! { #psibase_mod::NoUiEvents },
    };
    let query_sdl = query_sdl(options, psibase_mod);
    let psio_unique: String = options
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let actions_trait = proc_macro2::Ident::new(
        &format!("PsioActions__{psio_unique}"),
        proc_macro2::Span::call_site(),
    );
    let psio_attr = if options.psibase_mod == "crate" {
        quote! { ::psio }
    } else {
        quote! { #psibase_mod::psio }
    };

    impl_mod.attrs.push(parse_quote! {#[allow(non_snake_case)]});
    let mod_name = impl_mod.ident.clone();

    let Some((_, items)) = &mut impl_mod.content else {
        abort!(
            impl_mod,
            "#[psibase::service] module must have inline contents"
        )
    };

    let mut pre_action_info = PreAction::default();
    if let Err(refusal) = check_for_pre_action(&mut pre_action_info, items) {
        return refusal;
    }

    let mut dispatch_body = TokenStream::new();
    let mut held_to_the_interface = Vec::new();
    let mut parameters_named_alike = Vec::new();
    let structs = quote! { #interface::action_structs };
    for item in items.iter_mut() {
        let Item::Fn(f) = item else {
            continue;
        };
        if f.attrs.iter().any(is_event_attr) {
            abort!(
                f.sig.ident,
                "an event is declared by the interface, which is where `{}` belongs",
                f.sig.ident
            );
        }
        let Some(action_attr) = f.attrs.iter().position(is_action_attr) else {
            continue;
        };
        f.attrs.remove(action_attr);
        f.attrs.push(parse_quote! {#[allow(dead_code)]});
        if let Some(annotation) = f.attrs.iter().find(|attr| is_psio_annotation(attr)) {
            abort!(
                annotation,
                "what the chain is told of `{}` is declared by the interface",
                f.sig.ident
            );
        }

        let name = &f.sig.ident;
        let inputs = caller_inputs(f);
        let output = &f.sig.output;
        let names = parameter_names(f);
        held_to_the_interface.push(quote! {
            fn #name(#inputs) #output {
                self::#name(#(#names),*)
            }
        });
        parameters_named_alike.push(quote! {
            const _: fn(#structs::#name) = |#structs::#name { #(#names: _),* }| {};
        });
        if !names.is_empty() {
            let named_here = names.len();
            let not_named = format!(
                "the interface does not name the parameters of `{name}` (`#[psio(positional)]`), so an implementation cannot be held to their order"
            );
            parameters_named_alike.push(quote! {
                const _: () = assert!(
                    <#structs::#name as #psio_attr::interface::Method>::PARAM_NAMES.len()
                        == #named_here,
                    #not_named
                );
            });
        }
        let spelled = names
            .iter()
            .map(|name| name.to_string().trim_start_matches("r#").to_string());
        let in_another_order =
            format!("the parameters of `{name}` are not in the order its interface names them in");
        parameters_named_alike.push(quote! {
            const _: () = assert!(
                __in_the_order_of(
                    <#structs::#name as #psio_attr::interface::Method>::PARAM_NAMES,
                    &[#(#spelled),*],
                ),
                #in_another_order
            );
        });

        if pre_action_info.has_pre_action() {
            add_pre_action_call_if_not_excluded(&pre_action_info, f);
        }
        let mut invoke_args = quote! {};
        let mut invoke_struct_args = quote! {};
        process_action_args(f, &mut invoke_args, &mut invoke_struct_args);
        process_dispatch_body(
            psibase_mod,
            &psio_attr,
            &structs,
            f,
            &mut dispatch_body,
            invoke_struct_args,
        );
    }
    add_unknown_action_check_to_dispatch_body(psibase_mod, &mut dispatch_body);

    let implementation_doc = format!(
        "The service \"{}\" as this crate implements it: the schema it is deployed with.",
        options.name
    );
    items.push(parse_quote! {
        #[doc = #implementation_doc]
        #[allow(dead_code)]
        pub struct Implementation;
    });
    items.push(parse_quote! {
        impl #interface::#actions_trait for Implementation {
            #(#held_to_the_interface)*
        }
    });
    items.push(parse_quote! {
        #[allow(dead_code)]
        const fn __same_name(one: &str, other: &str) -> bool {
            let (one, other) = (one.as_bytes(), other.as_bytes());
            let mut at = 0;
            while at < one.len() && at < other.len() && one[at] == other[at] {
                at += 1;
            }
            at == one.len() && at == other.len()
        }
    });
    items.push(parse_quote! {
        #[allow(dead_code)]
        const fn __in_the_order_of(declared: &[&str], here: &[&str]) -> bool {
            let mut at = 0;
            while at < here.len() {
                let mut other = 0;
                while other < declared.len() {
                    if other != at && __same_name(declared[other], here[at]) {
                        return false;
                    }
                    other += 1;
                }
                at += 1;
            }
            true
        }
    });
    for check in parameters_named_alike {
        items.push(parse_quote! { #check });
    }
    let declared = quote! { <#interface::Wrapper as #psibase_mod::ToServiceSchema> };
    let name = &options.name;
    let another_name = format!("`{name}` is not the name of the service its interface declares");
    items.push(parse_quote! {
        const _: () = assert!(__same_name(#declared::SERVICE_NAME, #name), #another_name);
    });
    if options.tables.is_some() {
        let another_account = format!(
            "the tables of `{name}` are those of another account than its interface declares"
        );
        items.push(parse_quote! {
            const _: () = assert!(
                <#database as #psibase_mod::ServiceTablesWrapper>::SERVICE.value
                    == #declared::SERVICE.value,
                #another_account
            );
        });
    }
    items.push(parse_quote! {
        impl #psibase_mod::ToServiceSchema for Implementation {
            type Actions = <#interface::Wrapper as #psibase_mod::ToServiceSchema>::Actions;
            type HistoryEvents = <#interface::Wrapper as #psibase_mod::ToServiceSchema>::HistoryEvents;
            type MerkleEvents = <#interface::Wrapper as #psibase_mod::ToServiceSchema>::MerkleEvents;
            type Database = #database;
            type UiEvents = #ui_events;
            const SERVICE: #psibase_mod::AccountNumber =
                <#interface::Wrapper as #psibase_mod::ToServiceSchema>::SERVICE;
            const SERVICE_NAME: &'static str =
                <#interface::Wrapper as #psibase_mod::ToServiceSchema>::SERVICE_NAME;
            #query_sdl
        }
    });
    items.push(service_wasm_interface(
        psibase_mod,
        &psio_attr,
        &quote! { super::Implementation },
        &dispatch_body,
        options.recursive,
    ));

    let polyfill = gen_polyfill(psibase_mod);
    quote! {
        #impl_mod

        #[cfg(not(test))]
        #[automatically_derived]
        #[cfg(target_family = "wasm")]
        pub use #mod_name::service_wasm_interface;
        #polyfill
    }
}
