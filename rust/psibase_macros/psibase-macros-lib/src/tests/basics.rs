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
