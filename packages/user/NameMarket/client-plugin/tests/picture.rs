//! The picture by itself: compiled queries answered from what is held, the
//! answers read as the records the plugin reads them as, a miss where
//! whether a name is taken is not held, and the service's events folded.
//! (That these answers are the query service's, byte for byte, is the
//! chain test's to prove: `service/src/picture_tests.rs`.)

use name_market::ui::NameMarketUi;
use namemarket_client_plugin::picture::{self, Held, OnSale};
use namemarket_client_plugin::queries::{self, Length, Market, Quote, Quoted};

/// Token 3 with two decimal places; five characters at 25.00, eleven at 9.50.
fn market() -> Held {
    let mut held = Held::default();
    held.apply(NameMarketUi::SaleToken {
        token_id: 3,
        precision: 2,
    });
    held.apply(NameMarketUi::Listed {
        length: 5,
        price: 2500,
        nft_id: 41,
    });
    held.apply(NameMarketUi::Listed {
        length: 11,
        price: 950,
        nft_id: 42,
    });
    held
}

fn ask<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    held: &Held,
    text: &str,
) -> Option<T> {
    let body = queries::compile(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    picture::answer(held, &body, 7).map(|answer| queries::read(&answer).unwrap())
}

fn quote(held: &Held, name: &str) -> Option<Quote> {
    ask::<Quoted>(held, &queries::quote(name)).map(|said| said.quote)
}

#[test]
fn the_markets_state_is_answered_whole_and_read_back_as_it_is_held() {
    let held = market();
    assert_eq!(
        ask::<Market>(&held, queries::MARKET),
        Some(Market {
            sale_token: 3,
            sale_precision: 2,
            lengths: vec![
                Length {
                    length: 5,
                    price: "25.00".to_string(),
                    price_units: 2500,
                    price_nft_id: 41
                },
                Length {
                    length: 11,
                    price: "9.50".to_string(),
                    price_units: 950,
                    price_nft_id: 42
                },
            ],
        })
    );
    // A selection of it, from the same held rows: one member, another.
    #[derive(Debug, PartialEq, psio::PsszPack, psio::PsszUnpack)]
    struct Units {
        price_units: u64,
    }
    #[derive(Debug, PartialEq, psio::PsszPack, psio::PsszUnpack)]
    struct Prices {
        lengths: Vec<Units>,
    }
    assert_eq!(
        ask::<Prices>(&held, "query { lengths { priceUnits } }"),
        Some(Prices {
            lengths: vec![Units { price_units: 2500 }, Units { price_units: 950 }]
        })
    );
    #[derive(Debug, PartialEq, psio::PsszPack, psio::PsszUnpack)]
    struct Token {
        sale_token: u32,
    }
    assert_eq!(
        ask::<Token>(&held, "query { saleToken }"),
        Some(Token { sale_token: 3 })
    );
}

#[test]
fn whether_a_name_is_taken_is_a_miss_unless_it_is_known() {
    let mut held = market();
    // For sale, free, of a length not sold: each needs to know that no
    // account has the name, which nothing here holds.
    for name in ["carol", "dave1", "abcdef", "x-abc"] {
        assert_eq!(quote(&held, name), None, "{name}");
    }
    // What does not depend on it is answered for any name.
    #[derive(Debug, PartialEq, psio::PsszPack, psio::PsszUnpack)]
    struct Plain {
        name: String,
        valid: bool,
        token_id: u32,
    }
    #[derive(Debug, PartialEq, psio::PsszPack, psio::PsszUnpack)]
    struct Plainly {
        quote: Plain,
    }
    assert_eq!(
        ask::<Plainly>(
            &held,
            "query { quote(name: \"carol\") { name valid tokenId } }"
        ),
        Some(Plainly {
            quote: Plain {
                name: "carol".to_string(),
                valid: true,
                token_id: 3
            }
        })
    );
    // Text that cannot be a name is nobody's account: all of it is held.
    assert_eq!(
        ask::<Quoted>(
            &held,
            "query { quote(name: \"Carol\") { free taken forSale problem price priceUnits tokenId } }"
        )
        .map(|said| said.quote),
        Some(Quote {
            problem: "That is not a valid account name.".to_string(),
            token_id: 3,
            ..Quote::default()
        })
    );
    // A name the buyer registered here is known to be taken, and stays so.
    held.apply(NameMarketUi::Registered {
        spelling: psibase::pack_account_name("carol"),
    });
    assert_eq!(
        quote(&held, "carol"),
        Some(Quote {
            taken: true,
            problem: "That name is taken.".to_string(),
            token_id: 3,
            ..Quote::default()
        })
    );
    // So is one an answer of the service's said was taken.
    held.taken("dave1");
    assert!(quote(&held, "dave1").unwrap().taken);
    assert_eq!(quote(&held, "erin1"), None);
}

#[test]
fn events_are_small_operations_on_what_is_held() {
    let mut held = market();
    // A sale of a five-character name: that length costs more now.
    held.apply(NameMarketUi::Price {
        length: 5,
        price: 2625,
    });
    assert_eq!(
        held.lengths.get(&5),
        Some(&OnSale {
            price: 2625,
            nft_id: 41
        })
    );
    // About a length that is not held: nothing changes.
    let before = held.clone();
    held.apply(NameMarketUi::Price {
        length: 7,
        price: 1,
    });
    assert_eq!(held, before);
    held.apply(NameMarketUi::Delisted { length: 11 });
    assert_eq!(held.lengths.keys().copied().collect::<Vec<_>>(), [5]);
    held.apply(NameMarketUi::Delisted { length: 5 });
    held.apply(NameMarketUi::SaleToken {
        token_id: 9,
        precision: 4,
    });
    assert_eq!(
        ask::<Market>(&held, queries::MARKET),
        Some(Market {
            sale_token: 9,
            sale_precision: 4,
            lengths: vec![]
        })
    );
}

#[test]
fn the_names_known_to_be_taken_are_bounded() {
    let mut held = market();
    for n in 0..picture::MAX_TAKEN + 50 {
        held.taken(&format!("name{n}"));
    }
    // The first are kept; one past the bound is not, and is a miss: asked
    // of the service, never answered wrongly.
    assert!(quote(&held, "name0").unwrap().taken);
    assert_eq!(
        quote(&held, &format!("name{}", picture::MAX_TAKEN + 10)),
        None
    );
}

#[test]
fn an_answer_that_is_a_refusal_fails_in_its_words() {
    let mut refused = vec![1u8];
    refused.extend_from_slice(b"no such field");
    assert_eq!(
        queries::read::<Market>(&refused).unwrap_err().text(),
        "no such field"
    );
    assert!(queries::read::<Market>(&[2])
        .unwrap_err()
        .text()
        .contains("load it again"));
    assert!(queries::read::<Market>(&[]).is_err());
}
