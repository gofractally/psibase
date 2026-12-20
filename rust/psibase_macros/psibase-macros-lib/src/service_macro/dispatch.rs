use quote::quote;
use syn::{ItemFn, ReturnType};

pub fn process_dispatch_body(
    psibase_mod: &proc_macro2::TokenStream,
    psio_mod: &proc_macro2::TokenStream,
    args_mod: &proc_macro2::TokenStream,
    f: &ItemFn,
    dispatch_body: &mut proc_macro2::TokenStream,
    invoke_struct_args: proc_macro2::TokenStream,
) {
    let name = &f.sig.ident;
    let name_str = super::method_name(name);

    // The arguments of an action come from outside the service: validated.
    let args_unpacking = if !invoke_struct_args.is_empty() {
        quote! { let args = #psio_mod::from_pssz::<super::#args_mod::#name>(raw_data)?; }
    } else {
        // An action that takes none is given the packed empty list, as
        // every caller sends it, and nothing else: no bytes and other
        // bytes are refused, as the C++ dispatch refuses them.
        quote! { #psio_mod::from_pssz::<()>(raw_data)?; }
    };

    let action_invoking = if f.sig.output == ReturnType::Default {
        quote! {
            super::#name(#invoke_struct_args);
        }
    } else {
        quote! {
            let val = super::#name(#invoke_struct_args);
            #psibase_mod::set_method_retval::<super::#args_mod::#name>(&val);
        }
    };

    let method_comparison =
        quote! { method == #psibase_mod::MethodNumber::new(#psibase_mod::method_raw!(#name_str)) };

    let if_block = if dispatch_body.is_empty() {
        quote! { if }
    } else {
        quote! { else if }
    };

    // Each action is decoded and run in a function of its own, never
    // inlined: otherwise the frame of `dispatch` holds the arguments and
    // the return value of EVERY action at once (5 KiB an entry in a
    // service of thirty actions), and a service that is entered again
    // while in a call runs out of its stack after two or three entries.
    *dispatch_body = quote! {
        #dispatch_body
        #if_block #method_comparison {
            #[inline(never)]
            fn run(raw_data: &[u8]) -> #psio_mod::pssz::PsszResult<()> {
                #args_unpacking
                #action_invoking
                Ok(())
            }
            run(raw_data)?;
        }
    };
}

pub fn add_unknown_action_check_to_dispatch_body(
    psibase_mod: &proc_macro2::TokenStream,
    dispatch_body: &mut proc_macro2::TokenStream,
) {
    if !dispatch_body.is_empty() {
        *dispatch_body = quote! {
            #dispatch_body
            else {
                #psibase_mod::abort_message(&format!(
                    "unknown service action: {}",
                    method.to_string()
                ));
            }
        };
    }
}
