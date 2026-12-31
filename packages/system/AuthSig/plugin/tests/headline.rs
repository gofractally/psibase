//! What auth-sig's plugin says for one of its own actions
//! (`src/headline.rs`), asked directly on the host. Each test names the
//! fault it is there to catch.

#[path = "../src/headline.rs"]
mod headline;

use headline::{own_headline, OWN};
use psibase::MethodNumber;
use std::collections::BTreeSet;

/// THE FAULT: the sentence chosen by the letters of the method's name. A
/// host that carries a method as its number hands its name on as the
/// number spells it, in small letters. Told by the letters, none of the
/// ten methods with a capital is found then, and the approval of a key
/// change says "auth-sig · setactive" where it said "Replace the sign-in
/// key".
#[test]
fn a_method_says_the_same_in_the_services_spelling_and_as_its_number_spells_it() {
    let mut with_a_capital = 0;
    for (name, says) in OWN {
        let spelled = MethodNumber::from(name).to_string();
        // The number spells the name: a hashed number would give none
        // back, and no host could hand such a method on by name.
        assert_eq!(spelled, name.to_lowercase(), "{name}");
        assert_eq!(own_headline(name), says, "{name}");
        assert_eq!(
            own_headline(&spelled),
            says,
            "{name}, as its number spells it"
        );
        with_a_capital += usize::from(spelled != name);
    }
    // The case this test is for exists in the list.
    assert_eq!(with_a_capital, 10);
}

/// THE FAULT: two listed names that are one number (the second would
/// never be found), or a sentence longer than the 60 characters the line
/// has.
#[test]
fn the_listed_methods_are_different_numbers_and_each_sentence_fits_its_line() {
    let numbers: BTreeSet<u64> = OWN
        .iter()
        .map(|(name, _)| MethodNumber::from(*name).value)
        .collect();
    assert_eq!(numbers.len(), OWN.len());
    assert!(!numbers.contains(&0));
    for (name, says) in OWN {
        assert!(says.chars().count() <= 60, "{name}: {says}");
    }
}

/// THE FAULT: a method that has no sentence given a listed one's (a name
/// one letter off, no name at all), or its own text shown longer than 40
/// characters.
#[test]
fn a_method_with_no_sentence_is_shown_as_it_came_and_cut_at_40_characters() {
    assert_eq!(own_headline("newNamed"), "auth-sig · newNamed");
    assert_eq!(own_headline("setActiv"), "auth-sig · setActiv");
    assert_eq!(own_headline("setactivee"), "auth-sig · setactivee");
    assert_eq!(own_headline(""), "auth-sig · ");
    assert_eq!(own_headline("set active"), "auth-sig · set active");
    let long = "a".repeat(41);
    assert_eq!(
        own_headline(&long),
        format!("auth-sig · {}", "a".repeat(40))
    );
}
