use super::*;
use psibase::{AccountNumber, MAX_ACCOUNT_NAME_LENGTH};

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn excessive_variants_aborts_before_writing_a_partial_package() {
    let name = "i".repeat(MAX_ACCOUNT_NAME_LENGTH as usize);
    let err = generate(&set(&[&name])).err().unwrap();
    assert!(format!("{err:#}").contains(&MAX_VARIANTS_PER_SEED.to_string()));
}

#[test]
fn variants_of_plain_name_is_identity() {
    assert_eq!(confusable_variants("abc").unwrap(), vec!["abc"]);
}

#[test]
fn variants_expand_all_confusable_positions() {
    // 'o' has 2 spellings, 'i' and 'l' have 3 each: 2 * 3 * 3 = 18
    let result: BTreeSet<String> = confusable_variants("oil").unwrap().into_iter().collect();
    assert_eq!(result.len(), 18);
    assert!(result.contains("oil"));
    assert!(result.contains("0il"));
    assert!(result.contains("o1l"));
    assert!(result.contains("0l1"));
}

#[test]
fn originals_are_reserved_too() {
    let seeds = set(&["sites"]);
    let generated = generate(&seeds).unwrap();
    assert!(generated.reserved.contains(&"sites".to_string()));
    assert!(generated.reserved.contains(&"s1tes".to_string()));
    assert!(generated.reserved.contains(&"sltes".to_string()));
}

#[test]
fn all_variants_are_reserved() {
    let seeds = set(&["root"]);
    let generated = generate(&seeds).unwrap();
    assert!(generated.reserved.contains(&"root".to_string()));
    assert!(generated.reserved.contains(&"r00t".to_string()));
    assert!(generated.reserved.contains(&"ro0t".to_string()));
    assert!(generated.reserved.contains(&"r0ot".to_string()));
    assert_eq!(generated.reserved.len(), 4);
}

#[test]
fn reserved_names_round_trip() {
    let seeds = set(&["billing", "official", "localhost"]);
    let generated = generate(&seeds).unwrap();
    for name in &generated.reserved {
        assert!(AccountNumber::from_exact(name).is_ok());
    }
}

#[test]
fn package_contains_the_spelling_for_hash_backed_names() {
    let output = std::env::temp_dir().join(format!("reserved-{}.psi", std::process::id()));
    let args = Args::parse_from([
        "reserved-names",
        "--version",
        "1.0.0",
        "--names",
        "unused",
        "--output",
        output.to_str().unwrap(),
    ]);
    let name = "0ff1ciai";
    let id = AccountNumber::from_exact(name).unwrap();
    assert!(id.is_hashed());
    write_package(&args, &[name.to_owned()]).unwrap();
    let bytes = std::fs::read(&output).unwrap();
    std::fs::remove_file(output).unwrap();
    let package = PackagedService::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(package.get_accounts(), &[id]);
    assert_eq!(package.account_name(id).primary_name(), name);
}

#[test]
fn multi_char_confusables_expand_both_ways() {
    let result: BTreeSet<String> = confusable_variants("market").unwrap().into_iter().collect();
    assert!(result.contains("market"));
    assert!(result.contains("rnarket"));

    let result: BTreeSet<String> = confusable_variants("corn").unwrap().into_iter().collect();
    assert!(result.contains("corn"));
    assert!(result.contains("com"));
    assert!(result.contains("c0m"));
    assert!(result.contains("c0rn"));

    let result: BTreeSet<String> = confusable_variants("wow").unwrap().into_iter().collect();
    assert!(result.contains("wow"));
    assert!(result.contains("vvow"));
    assert!(result.contains("wovv"));
    assert!(result.contains("vv0vv"));
}

#[test]
fn overlapping_multi_char_matches_are_found() {
    // "vvv" contains two overlapping "vv" sequences; both replacements
    // must be generated.
    let result: BTreeSet<String> = confusable_variants("vvv").unwrap().into_iter().collect();
    assert!(result.contains("vvv"));
    assert!(result.contains("wv"));
    assert!(result.contains("vw"));
    // "rnm" -> expanding m to rn and rn to m in all combinations
    let result: BTreeSet<String> = confusable_variants("rnm").unwrap().into_iter().collect();
    assert!(result.contains("rnm"));
    assert!(result.contains("mm"));
    assert!(result.contains("rnrn"));
    assert!(result.contains("mrn"));
}

#[test]
fn over_length_variants_are_dropped() {
    // The first expansion fits in 24 characters. Two expansions exceed it.
    let seeds = set(&["mmabcdefghijklabcdefgzz"]);
    let generated = generate(&seeds).unwrap();
    assert!(generated
        .reserved
        .contains(&"mmabcdefghijklabcdefgzz".to_string()));
    assert!(generated
        .reserved
        .contains(&"rnmabcdefghijklabcdefgzz".to_string()));
    for name in &generated.reserved {
        assert!(name.len() <= MAX_ACCOUNT_NAME_LENGTH as usize);
        assert!(AccountNumber::from_exact(name).is_ok());
    }
    assert!(generated.unused_seeds.is_empty());
}

#[test]
fn warns_only_when_no_variant_is_valid() {
    // Expanding both m's to rn gives an over-length spelling. The seed itself
    // is still reserved so it is not reported as unused.
    let seeds = set(&["mmabcdefghijklabcdefgzz"]);
    let generated = generate(&seeds).unwrap();
    assert!(generated
        .reserved
        .contains(&"mmabcdefghijklabcdefgzz".to_string()));
    assert!(generated.unused_seeds.is_empty());
    assert!(
        confusable_variants("mmabcdefghijklabcdefgzz")
            .unwrap()
            .len()
            > generated.reserved.len()
    );

    // A seed with no valid base or variants is the only case worth reporting.
    let seeds = set(&["!!!"]);
    let generated = generate(&seeds).unwrap();
    assert!(generated.reserved.is_empty());
    assert_eq!(generated.unused_seeds, vec!["!!!".to_string()]);
}

/// The producer's default name and the account that holds a node's key for
/// it are never in the list: a package's accounts are made root's, and a
/// boot whose producer's account is its own could not finish (the packages
/// service refuses an install with a listed account that is not the
/// installer's). The faults this catches: `prod` back among the generic
/// names; a package that declares one of them seeding the list; one of
/// them reached as a confusable spelling.
#[test]
fn the_names_a_boot_gives_the_producer_are_never_reserved() {
    // The names file of this tree, as the build gives it to the tool
    let generic: Vec<&str> = include_str!("../generic-names.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    for name in ["prod", "fndrkey"] {
        assert!(!generic.contains(&name), "{name} is in generic-names.txt");
    }
    let mut seeds: BTreeSet<String> = generic.iter().map(|name| name.to_string()).collect();
    // ... and were a package, or a later edit, to seed them anyway
    seeds.extend(set(&["prod", "fndrkey", "pr0d"]));
    let generated = generate(&seeds).unwrap();
    for name in ["prod", "fndrkey"] {
        assert!(
            !generated.reserved.iter().any(|r| r == name),
            "{name} is reserved"
        );
    }
    // The rest is reserved as before
    assert!(generated.reserved.iter().any(|r| r == "admin"));
    assert!(generated.reserved.iter().any(|r| r == "pr0d"));
}

/// A name that no package of the tree makes and that a network built on
/// this one will want for its market of names: `namemarket`. Nothing in
/// the tree answers to it: the accounts service takes `preapproveAcc`
/// from no name but its own (it took it from an account of this name
/// until gofractally/psibase#3441, and this test keeps the name it had
/// then). The tool's other seeds are the accounts that packages declare,
/// so for this name the names file is the only seed. (The names that
/// plugins and pages answer to are the accounts of the package BaseNames,
/// whose file the build gives the tool with the others: they need no
/// line here.)
/// The fault this catches: the line leaving generic-names.txt, or never
/// entering it.
#[test]
fn names_answered_to_without_a_package_are_reserved() {
    // `narnemarket`: the look-alike spellings are taken with the name
    let missing = not_reserved_by_the_names_file(&["namemarket", "narnemarket", "namernarket"]);
    assert!(missing.is_empty(), "not reserved: {missing:?}");
}

/// A name that nothing in this tree answers to, and that a network built
/// on this one will want for an app of its own: `contacts`; `www`, the
/// name a front page of a network's own had (the base's front page is the
/// dock, `home`); and `cli`, the name a terminal in a page had (no page of
/// the base gives a page at that name any standing: the supervisor's frame
/// and the dock refuse a channel marked as a terminal's). No package of
/// the tree makes the account, so the names file is its only seed, and the
/// sets that have the reserved names hold it for the network. (The package
/// BaseNames is not its place: that list is of names code answers to.)
/// The fault this catches: the line leaving generic-names.txt, or never
/// entering it.
#[test]
fn names_held_for_an_app_of_a_network_on_top_are_reserved() {
    let missing =
        not_reserved_by_the_names_file(&["contacts", "c0ntacts", "www", "vvww", "cli", "c1i"]);
    assert!(missing.is_empty(), "not reserved: {missing:?}");
}

/// The names of two services that the smallest set does not install.
/// `fuel` is the billing service of a network that bills: no package
/// of this tree makes the account, and no service of the base asks it by
/// name (each asks the account the transaction service names). `tokens`
/// is the wallet: pages of the base ask it, and the larger sets carry its
/// package, whose files seed the tool. These lines hold the two names
/// and their look-alikes, whatever package makes them or none. (On a chain without the reserved names the accounts
/// service gives a name this short to nobody: only it makes one.)
/// The fault this catches: a line leaving generic-names.txt, or never
/// entering it.
#[test]
fn names_of_services_the_smallest_set_left_out_are_reserved() {
    let missing = not_reserved_by_the_names_file(&["fuel", "fue1", "fuei", "tokens", "t0kens"]);
    assert!(missing.is_empty(), "not reserved: {missing:?}");
}

/// Keep with rust/psibase/src/services/credentials.rs: while that wrapper
/// names the account `credential`, the names file holds the name.
#[test]
fn the_name_a_kept_wrapper_names_is_reserved() {
    let missing = not_reserved_by_the_names_file(&["credential", "credentia1", "credent1al"]);
    assert!(missing.is_empty(), "not reserved: {missing:?}");
}

/// Those of `names` that the tool does not reserve when its only seeds are
/// the names file of this tree, as the build gives it to the tool.
fn not_reserved_by_the_names_file<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let seeds: BTreeSet<String> = include_str!("../generic-names.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect();
    let generated = generate(&seeds).unwrap();
    names
        .iter()
        .copied()
        .filter(|name| !generated.reserved.iter().any(|r| r == name))
        .collect()
}

#[test]
fn unique_spellings_must_also_have_unique_numbers() {
    let name = "abcdefghijklmnopqrstuvwx";
    let number = name.parse::<AccountNumber>().unwrap();
    assert!(number.is_hashed());
    check_numbers([(name, number), (name, number)]).unwrap();
    // Simulate the output of a colliding encoder without depending on a
    // particular hash algorithm or searching for a real collision.
    let second = "otherregisteredspelling";
    let error = check_numbers([(name, number), (second, number)]).unwrap_err();
    assert!(error.to_string().contains("account number collision"));
    assert!(error.to_string().contains(name));
    assert!(error.to_string().contains(second));
}
