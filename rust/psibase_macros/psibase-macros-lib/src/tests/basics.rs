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
}
