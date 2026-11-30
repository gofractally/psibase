use darling::{util::Flag, FromMeta};
use proc_macro_error::emit_error;
use quote::quote;
use std::fmt::Display;
use syn::{AttrStyle, Attribute, ItemFn};

#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub enum EventType {
    History,
    Merkle,
}

pub enum EventAccess {
    Private,
    Public,
}

impl Display for EventAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Self::Private => "private",
                Self::Public => "public",
            }
        )
    }
}

pub struct EventOptions {
    pub db: EventType,
    pub access: EventAccess,
}

#[derive(Debug, FromMeta)]
struct RawEventOptions {
    history: Flag,
    merkle: Flag,
    public: Flag,
    private: Flag,
}

impl RawEventOptions {
    fn to_options(&self, location: &impl quote::ToTokens) -> EventOptions {
        let mut db = None;
        if self.history.is_present() {
            db = Some(EventType::History);
        }
        if self.merkle.is_present() {
            if db.is_some() {
                emit_error!(self.merkle.span(), "duplicate event specifier");
            } else {
                db = Some(EventType::Merkle);
            }
        }
        if db.is_none() {
            emit_error!(location, "expected history or merkle");
        }
        if self.public.is_present() && self.private.is_present() {
            emit_error!(self.public.span(), "duplicate access specifier");
        }
        let access = if self.public.is_present() {
            EventAccess::Public
        } else {
            EventAccess::Private
        };
        EventOptions {
            db: db.unwrap_or(EventType::History),
            access,
        }
    }
}

pub fn process_event_callers(
    psibase_mod: &proc_macro2::TokenStream,
    psio_mod: &proc_macro2::TokenStream,
    args_mod: &proc_macro2::TokenStream,
    f: &ItemFn,
    event_callers: &mut proc_macro2::TokenStream,
    invoke_args: &proc_macro2::TokenStream,
    index: usize,
) {
    let name = &f.sig.ident;
    let name_str = name.to_string();
    let method_number =
        quote! {#psibase_mod::MethodNumber::new(#psibase_mod::method_raw!(#name_str))};
    let inputs = &f.sig.inputs;

    let inner_doc = f
        .attrs
        .iter()
        .filter(|attr| {
            matches!(attr.style, AttrStyle::Inner(_)) && attr.meta.path().is_ident("doc")
        })
        .fold(quote! {}, |a, b| quote! {#a #b});
    let outer_doc = f
        .attrs
        .iter()
        .filter(|attr| matches!(attr.style, AttrStyle::Outer) && attr.meta.path().is_ident("doc"))
        .fold(quote! {}, |a, b| quote! {#a #b});

    // An event whose first argument is an `Audience` says who it is
    // streamed to.
    let audience = match inputs.first() {
        Some(syn::FnArg::Typed(first)) => {
            let is_audience = match &*first.ty {
                syn::Type::Path(path) => path
                    .path
                    .segments
                    .last()
                    .map_or(false, |segment| segment.ident == "Audience"),
                _ => false,
            };
            match (&*first.pat, is_audience) {
                (syn::Pat::Ident(name), true) => {
                    let name = &name.ident;
                    quote! { let audience: ::core::option::Option<#psibase_mod::Audience> = ::core::option::Option::Some(::core::clone::Clone::clone(&#name)); }
                }
                _ => quote! { let audience: ::core::option::Option<#psibase_mod::Audience> = ::core::option::Option::None; },
            }
        }
        _ => quote! { let audience: ::core::option::Option<#psibase_mod::Audience> = ::core::option::Option::None; },
    };

    // The data of an event is the PSSZ of its argument record.
    *event_callers = quote! {
        #event_callers

        #outer_doc
        pub fn #name(&self, #inputs) {
            #inner_doc
            // A history event goes to the node with the emitEvent host
            // function and is stored and indexed by a thread of the node's
            // own; it is streamed to the Audience that is its first
            // argument, if it has one. A merkle event is consensus and goes
            // to the events service.
            #audience
            let args = #psio_mod::to_pssz(&#args_mod::#name { #invoke_args });
            if self.event_log.is_history() {
                #psibase_mod::emit_history_event(#index, #method_number, audience.as_ref(), &args);
            } else {
                <#psibase_mod::services::events::Wrapper as #psibase_mod::ServiceWrapper>::call().event(self.event_log, #method_number, args.into());
            }
        }
    };
}

/// What an event's argument record is to psibase: its name and its
/// database.
pub fn process_event_name(
    psibase_mod: &proc_macro2::TokenStream,
    db: &proc_macro2::TokenStream,
    f: &ItemFn,
    structs: &mut proc_macro2::TokenStream,
) {
    let name = &f.sig.ident;
    let name_str = name.to_string();
    let method_number =
        quote! {#psibase_mod::MethodNumber::new(#psibase_mod::method_raw!(#name_str))};

    *structs = quote! {
        #structs

        impl #psibase_mod::NamedEvent for #name {
            fn name() -> #psibase_mod::MethodNumber { #method_number }
        }

        impl #psibase_mod::GetEventDb for #name {
            fn db() -> #psibase_mod::EventDb {
                #psibase_mod::EventDb::#db
            }
        }
    }
}

pub fn process_event_schema(
    psibase_mod: &proc_macro2::TokenStream,
    args_mod: &proc_macro2::TokenStream,
    f: &ItemFn,
    options: &EventOptions,
    insertions: &mut proc_macro2::TokenStream,
) {
    let name = &f.sig.ident;
    let name_str = name.to_string();
    let access = options.access.to_string();

    *insertions = quote! {
        #insertions
        events.insert(#name_str.to_string(), #psibase_mod::event_type::<#args_mod::#name>(builder, #access));
    }
}

pub fn parse_event_attr(attr: &Attribute) -> Option<EventOptions> {
    if let AttrStyle::Outer = attr.style {
        if attr.meta.path().is_ident("event") {
            match RawEventOptions::from_meta(&attr.meta) {
                Ok(opt) => return Some(opt.to_options(&attr.meta)),
                Err(err) => {
                    emit_error!(attr, "{}", err);
                    return None;
                }
            }
        }
    }
    None
}
