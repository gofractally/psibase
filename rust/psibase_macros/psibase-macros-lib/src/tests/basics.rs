#[cfg(test)]
mod tests {
    use crate::service_macro::service_macro_impl;

    #[test]
    #[should_panic]
    // Events can only have one of 2 values: history or merkle
    // How to test the error text?
    fn test_event_attribute_parsing_event_type() {
        use quote::quote;

        let attr = quote! {};
        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(historyui)]
                fn something() {

                }
            }
        };

        let _after = service_macro_impl(attr, before, &method_number);
    }

    /// A stand-in for the method-name coder: names of one length collide.
    fn method_number(name: &str) -> u64 {
        name.len() as u64
    }

    #[test]
    #[should_panic]
    // Two actions with one method number: only one could be dispatched
    fn test_two_actions_with_one_method_number_are_refused() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[action]
                fn sub(a: i32, b: i32) -> i32 {
                    a - b
                }
            }
        };

        let _after = service_macro_impl(quote! {}, before, &method_number);
    }

    #[test]
    #[should_panic]
    // Two history events with one method number: they would be stored
    // under one number, and a reader finds one name for it
    fn test_two_history_events_with_one_method_number_are_refused() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(history)]
                fn moved(a: i32) {}
                #[event(history)]
                fn saved(a: i32) {}
            }
        };

        let _after = service_macro_impl(quote! {}, before, &method_number);
    }

    #[test]
    #[should_panic]
    fn test_two_merkle_events_with_one_method_number_are_refused() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(merkle)]
                fn sealed(a: i32) {}
                #[event(merkle)]
                fn signed(a: i32) {}
            }
        };

        let _after = service_macro_impl(quote! {}, before, &method_number);
    }

    #[test]
    // A history event, a merkle event and an action may share a number:
    // each kind is kept apart from the others.
    fn test_one_method_number_in_each_kind_expands() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn mover(a: i32) -> i32 {
                    a
                }
                #[event(history)]
                fn moved(a: i32) {}
                #[event(merkle)]
                fn saved(a: i32) {}
            }
        };

        let _after = service_macro_impl(quote! {}, before, &method_number);
    }

    #[test]
    #[should_panic]
    // A raw identifier is numbered by its name without the escape: the
    // events `r#type` and `kind` are both four letters to the stand-in
    // coder, which `r#type` with its escape would not be.
    fn test_a_raw_identifier_is_numbered_without_its_escape() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(history)]
                fn r#type(a: i32) {}
                #[event(history)]
                fn kind(a: i32) {}
            }
        };

        let _after = service_macro_impl(quote! {}, before, &method_number);
    }

    /// A stand-in coder for which `nothing` is no name.
    fn no_number_for_nothing(name: &str) -> u64 {
        if name == "nothing" {
            0
        } else {
            name.len() as u64
        }
    }

    #[test]
    #[should_panic]
    // A name the coder gives 0 is no action: 0 is no method
    fn test_an_action_whose_method_number_is_zero_is_refused() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn nothing(a: i32) -> i32 {
                    a
                }
            }
        };

        let _after = service_macro_impl(quote! {}, before, &no_number_for_nothing);
    }

    #[test]
    #[should_panic]
    fn test_an_event_whose_method_number_is_zero_is_refused() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(history)]
                fn nothing(a: i32) {}
            }
        };

        let _after = service_macro_impl(quote! {}, before, &no_number_for_nothing);
    }

    #[test]
    #[should_panic]
    fn events_in_the_same_log_cannot_share_a_method_number() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[event(history)]
                fn paid() {}
                #[event(history)]
                fn sent() {}
            }
        };
        service_macro_impl(quote! {}, before, &method_number);
    }

    #[test]
    fn separate_logs_and_actions_have_separate_method_numbers() {
        use quote::quote;

        // The stand-in coder gives all three declarations the same number.
        let before = quote! {
            mod service {
                #[action]
                fn r#type() {}
                #[event(history)]
                fn paid() {}
                #[event(merkle)]
                fn r#move() {}
            }
        };
        let expanded = service_macro_impl(quote! {}, before, &|name| {
            assert_eq!(
                name.len(),
                4,
                "Rust identifier escape leaked into method ID"
            );
            method_number(name)
        })
        .to_string();
        for name in ["type", "move"] {
            assert!(expanded.contains(&format!(r#""{name}""#)));
            assert!(!expanded.contains(&format!(r#""r#{name}""#)));
        }
    }

    #[test]
    // Without the collision the same module expands; with `psio` it also
    // declares the PSIO interface of its actions.
    fn test_actions_with_distinct_method_numbers_expand() {
        use quote::quote;

        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[action]
                fn negate(a: i32) -> i32 {
                    -a
                }
            }
        };

        let psio = service_macro_impl(quote! {}, before, &method_number).to_string();
        assert!(psio.contains("psibase :: psio :: interface"), "{psio}");
        assert!(psio.contains("pub trait PsioActions__"), "{psio}");
        assert!(
            psio.contains("fn add (a : i32 , b : i32) -> i32 ;"),
            "{psio}"
        );
        assert!(psio.contains("module = \"psio_actions__"), "{psio}");
    }

    #[test]
    #[should_panic]
    // Events can only have one event type
    fn test_event_attribute_parsing_single_event_type() {
        use quote::quote;

        let attr = quote! {};
        let before = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(history, merkle)]
                fn something() {

                }
            }
        };

        let _after = service_macro_impl(attr, before, &method_number);
    }

    #[test]
    // `service` macro should expand and compile without requiring a `use` to provide the anyhow dep
    fn test_macro_hygiene() {
        use quote::quote;

        let attr = quote! {};
        let before = quote! {
            mod service {

                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
                #[event(history)]
                fn something() {}
            }
        };

        service_macro_impl(attr, before, &method_number);
    }

    #[test]
    // A crate's test module holds the tester's host functions once: they
    // are exported by their names, so a second copy is a symbol defined
    // twice ("symbol `abortMessage` is already defined"). The crate's own
    // service brings them; a service the crate only calls
    // (`dispatch = false`) brings none.
    fn the_tester_host_functions_come_with_the_service_that_dispatches() {
        use quote::quote;

        let copies = |attr: proc_macro2::TokenStream| {
            let before = quote! {
                mod service {
                    #[action]
                    fn add(a: i32, b: i32) -> i32 {
                        a + b
                    }
                }
            };
            service_macro_impl(attr, before, &method_number)
                .to_string()
                .matches("fn abortMessage")
                .count()
        };
        assert_eq!(copies(quote! {}), 1);
        assert_eq!(copies(quote! { name = "mine", dispatch = true }), 1);
        assert_eq!(copies(quote! { name = "another", dispatch = false }), 0);
    }

    #[test]
    fn schema_tables_follow_source_order() {
        use crate::service_tables_macro::service_tables_macro_impl;
        use quote::quote;

        let attr = quote! {};
        let before = quote! {
            mod tables {
                #[table(name = "SecondTable", index = 1)]
                struct SecondRow {
                    id: u32,
                }
                impl SecondRow {
                    #[primary_key]
                    fn pk(&self) {}
                }

                #[table(name = "FirstTable", index = 0)]
                struct FirstRow {
                    id: u32,
                }
                impl FirstRow {
                    #[primary_key]
                    fn pk(&self) {}
                }
            }
        };

        let expanded = service_tables_macro_impl(attr, before).to_string();
        let first = expanded
            .find("\"FirstTable\"")
            .expect("schema names FirstTable");
        let second = expanded
            .find("\"SecondTable\"")
            .expect("schema names SecondTable");
        assert!(
            second < first,
            "schema emission should follow source declaration order"
        );
    }

    fn declared_in_the_service_module(written: proc_macro2::TokenStream) -> Vec<String> {
        let file: syn::File = syn::parse2(written).unwrap();
        let module = file
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Mod(module) if module.ident == "service" => module.content.as_ref(),
                _ => None,
            })
            .expect("the service module");
        module
            .1
            .iter()
            .filter_map(|item| match item {
                syn::Item::Struct(item) => Some(format!("struct {}", item.ident)),
                syn::Item::Mod(item) => Some(format!("mod {}", item.ident)),
                syn::Item::Trait(item) => Some(format!("trait {}", item.ident)),
                syn::Item::Const(item) => Some(format!("const {}", item.ident)),
                syn::Item::Impl(item) => {
                    let of = item.trait_.as_ref()?.1.segments.last()?.ident.to_string();
                    let ty = &item.self_ty;
                    Some(format!("impl {} for {}", of, quote::quote!(#ty)))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_implementation_declares_its_actions_and_nothing_a_caller_uses() {
        use quote::quote;

        let module = quote! {
            mod service {
                #[action]
                fn add(a: i32, b: i32) -> i32 {
                    a + b
                }
            }
        };
        let of_a_caller = [
            "struct Wrapper",
            "struct Actions",
            "mod action_structs",
            "mod psio_actions",
            "trait PsioActions__sums",
            "const SERVICE",
        ];

        let declares_it_all = declared_in_the_service_module(service_macro_impl(
            quote! { name = "sums" },
            module.clone(),
            &method_number,
        ));
        for item in of_a_caller {
            assert!(declares_it_all.iter().any(|declared| declared == item));
        }

        let implementation = declared_in_the_service_module(service_macro_impl(
            quote! { name = "sums", interface = "sums_interface::service" },
            module,
            &method_number,
        ));
        for item in of_a_caller {
            assert!(!implementation.iter().any(|declared| declared == item));
        }
        for held in [
            "struct Implementation",
            "impl PsioActions__sums for Implementation",
            "impl ToServiceSchema for Implementation",
            "mod service_wasm_interface",
        ] {
            assert!(implementation.iter().any(|declared| declared == held));
        }
    }

    fn without_spaces(tokens: impl quote::ToTokens) -> String {
        tokens
            .to_token_stream()
            .to_string()
            .split_whitespace()
            .collect()
    }

    fn unnamed_constants_of_the_service_module(written: proc_macro2::TokenStream) -> Vec<String> {
        let file: syn::File = syn::parse2(written).unwrap();
        let module = file
            .items
            .iter()
            .find_map(|item| match item {
                syn::Item::Mod(module) if module.ident == "service" => module.content.as_ref(),
                _ => None,
            })
            .expect("the service module");
        module
            .1
            .iter()
            .filter(|item| matches!(item, syn::Item::Const(item) if item.ident == "_"))
            .map(without_spaces)
            .collect()
    }

    fn the_pattern_that_names_each_parameter(action: &str, parameters: &[&str]) -> String {
        let record: syn::Path = syn::parse_str(&format!(
            "::sums_interface::service::action_structs::{action}"
        ))
        .unwrap();
        let names = parameters
            .iter()
            .map(|name| syn::Ident::new(name, proc_macro2::Span::call_site()));
        without_spaces(quote::quote! {
            const _: fn(#record) = |#record { #(#names: _),* }| {};
        })
    }

    fn the_assertion_of_the_parameters_order(action: &str, parameters: &[&str]) -> String {
        let record: syn::Path = syn::parse_str(&format!(
            "::sums_interface::service::action_structs::{action}"
        ))
        .unwrap();
        let refusal = format!(
            "the parameters of `{action}` are not in the order its interface names them in"
        );
        without_spaces(quote::quote! {
            const _: () = assert!(
                __in_the_order_of(
                    <#record as psibase::psio::interface::Method>::PARAM_NAMES,
                    &[#(#parameters),*],
                ),
                #refusal
            );
        })
    }

    #[test]
    fn an_implementation_holds_the_parameters_of_each_action_to_the_interface() {
        use quote::quote;

        let constants = unnamed_constants_of_the_service_module(service_macro_impl(
            quote! { name = "sums", interface = "sums_interface::service" },
            quote! {
                mod service {
                    #[action]
                    fn add(a: i32, b: i32) -> i32 {
                        a + b
                    }

                    #[action]
                    fn scale(value: i64, by: i64) -> i64 {
                        value * by
                    }
                }
            },
            &method_number,
        ));
        for (action, parameters) in [("add", ["a", "b"]), ("scale", ["value", "by"])] {
            let pattern = the_pattern_that_names_each_parameter(action, &parameters);
            assert_eq!(
                constants.iter().filter(|held| **held == pattern).count(),
                1,
                "{action}: {pattern}"
            );
            let order = the_assertion_of_the_parameters_order(action, &parameters);
            assert_eq!(
                constants.iter().filter(|held| **held == order).count(),
                1,
                "{action}: {order}"
            );
        }
    }

    fn the_assertion_that_the_interface_names_the_parameters(action: &str, taken: usize) -> String {
        let record: syn::Path = syn::parse_str(&format!(
            "::sums_interface::service::action_structs::{action}"
        ))
        .unwrap();
        let refusal = format!(
            "the interface does not name the parameters of `{action}` (`#[psio(positional)]`), so an implementation cannot be held to their order"
        );
        without_spaces(quote::quote! {
            const _: () = assert!(
                <#record as psibase::psio::interface::Method>::PARAM_NAMES.len() == #taken,
                #refusal
            );
        })
    }

    #[test]
    fn an_implementation_takes_parameters_only_where_the_interface_names_them() {
        use quote::quote;

        let constants = unnamed_constants_of_the_service_module(service_macro_impl(
            quote! { name = "sums", interface = "sums_interface::service" },
            quote! {
                mod service {
                    #[action]
                    fn init() {}

                    #[action]
                    fn add(a: i32, b: i32) -> i32 {
                        a + b
                    }
                }
            },
            &method_number,
        ));
        let of = |action: &str| {
            let record = format!("::sums_interface::service::action_structs::{action}");
            constants
                .iter()
                .filter(|held| held.contains(&record))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of("add"),
            [
                the_pattern_that_names_each_parameter("add", &["a", "b"]),
                the_assertion_that_the_interface_names_the_parameters("add", 2),
                the_assertion_of_the_parameters_order("add", &["a", "b"]),
            ]
        );
        assert_eq!(
            of("init"),
            [
                the_pattern_that_names_each_parameter("init", &[]),
                the_assertion_of_the_parameters_order("init", &[]),
            ]
        );
    }

    #[test]
    fn an_implementation_is_held_to_the_name_and_the_account_of_its_interface() {
        use quote::quote;

        let constants = |attr: proc_macro2::TokenStream| {
            unnamed_constants_of_the_service_module(service_macro_impl(
                attr,
                quote! {
                    mod service {
                        #[action]
                        fn init() {}
                    }
                },
                &method_number,
            ))
        };
        let the_name = without_spaces(quote! {
            const _: () = assert!(
                __same_name(
                    <::sums_interface::service::Wrapper as psibase::ToServiceSchema>::SERVICE_NAME,
                    "sums"
                ),
                "`sums` is not the name of the service its interface declares"
            );
        });
        let the_account = |tables: proc_macro2::TokenStream| {
            without_spaces(quote! {
                const _: () = assert!(
                    <#tables::TablesWrapper as psibase::ServiceTablesWrapper>::SERVICE.value
                        == <::sums_interface::service::Wrapper as psibase::ToServiceSchema>::SERVICE.value,
                    "the tables of `sums` are those of another account than its interface declares"
                );
            })
        };

        let without_tables = constants(quote! {
            name = "sums", interface = "sums_interface::service"
        });
        assert!(without_tables.contains(&the_name));
        assert!(!without_tables
            .iter()
            .any(|held| held.contains("ServiceTablesWrapper")));

        let tables_of_a_crate = constants(quote! {
            name = "sums", interface = "sums_interface::service", tables = "::sums_tables::tables"
        });
        assert!(tables_of_a_crate.contains(&the_name));
        assert!(tables_of_a_crate.contains(&the_account(quote! { ::sums_tables::tables })));

        let tables_beside = constants(quote! {
            name = "sums", interface = "sums_interface::service", tables = "tables"
        });
        assert!(tables_beside.contains(&the_account(quote! { super::tables })));
    }
}
