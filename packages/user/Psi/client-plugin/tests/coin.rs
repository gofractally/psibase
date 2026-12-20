//! psi's plugin answers the two forms a wallet asks an issuer's plugin
//! (`psibase_client_plugin::coin`, `account_kinds`), and keeps their
//! rules: each is asked of the real module three times by the forms' own
//! kit (one person signed in, another, nobody), which refuses a plugin
//! that sends anything but its answer, whose answers differ, or whose
//! drawing is not allowed.
//!
//! `PSI_WRITE_COINS=<directory>` writes every coin as a file there, to
//! look at them.

use psi_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::account_kinds::{self, AccountKind};
use psibase_client_plugin::coin::{self, BACK, FRONT, LARGE, LIST};

/// psi itself as its token is named or not, a bond, and a bond of a test
/// calendar.
const NAMES: [&str; 4] = ["psi", "", "b271213", "b2612201530"];

#[test]
fn psis_plugin_draws_every_coin_by_the_rules_of_the_form() {
    for name in NAMES {
        for (side, side_name) in [(FRONT, "front"), (BACK, "back")] {
            for (detail, detail_name) in [(LIST, "list"), (LARGE, "large")] {
                let got = coin::testing::asked(plugin, "psi", 3, name, side, detail)
                    .unwrap_or_else(|broken| panic!("{name:?} {side_name} {detail_name}: {broken}"))
                    .expect("a coin");
                assert_eq!(
                    Some(&got.svg),
                    psi_client_plugin::coin::drawn(name, side, detail).as_ref()
                );
                if let Some(directory) = std::env::var_os("PSI_WRITE_COINS") {
                    let file = format!(
                        "{}-{side_name}-{detail_name}.svg",
                        if name.is_empty() { "unnamed" } else { name }
                    );
                    std::fs::write(std::path::Path::new(&directory).join(file), &got.svg).unwrap();
                }
            }
        }
    }
    // The token's number changes nothing: a coin is made of the name.
    assert_eq!(
        coin::testing::asked(plugin, "psi", 3, "b271213", FRONT, LIST),
        coin::testing::asked(plugin, "psi", 999, "b271213", FRONT, LIST)
    );
    // A side and a detail there is not: no coin, said the same to everybody.
    assert_eq!(
        coin::testing::asked(plugin, "psi", 3, "psi", 2, LIST),
        Ok(None)
    );
    assert_eq!(
        coin::testing::asked(plugin, "psi", 3, "psi", FRONT, 2),
        Ok(None)
    );
}

#[test]
fn psis_plugin_names_the_account_a_person_holds_at_psi() {
    assert_eq!(
        account_kinds::testing::asked(plugin, "psi"),
        Ok(vec![AccountKind {
            kind: psi_core::HELD,
            name: "Auction account".to_string()
        }])
    );
}
