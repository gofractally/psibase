//! THE ISSUER'S OWN TEXT on the terms page of each token psi issues
//! (`/token/<name>/terms`, drawn by `tokens_terms`): psi's own, and a
//! bond's.
//!
//! The page takes that text from a file of the issuer's site in `sites`
//! (`/token/terms.txt`, `/token/<number>/terms.txt`). psi's site is kept in
//! Files, and what psi says of its tokens belongs to this package and
//! changes with it: so the text is given from here, and no file is read.
//! (The account `psi` of a chain that Genesis booted has such a file from
//! before this package, saying that psi has no contract: see the
//! package's README, "Installing where Genesis made psi".)

use psibase::services::tokens::TokenRow;
use psibase::AccountNumber;
use tokens_terms::{Chain, Name, TEXT_PATH};

/// What psi says of psi. Its first two paragraphs are what the service
/// does; the rest is the issuer's own summary, About PSI.
pub const PSI_TEXT: &str = include_str!("../../terms/psi.txt");
/// What psi says of a bond, with `{name}` and `{date}` to fill in.
pub const BOND_TEXT: &str = include_str!("../../terms/bond.txt");

/// What psi says of the bond named `name`; None: not a bond's name.
pub fn bond_text(name: &str) -> Option<String> {
    let date = psi_core::bond_date(name)?;
    Some(BOND_TEXT.replace("{name}", name).replace("{date}", &date))
}

/// The chain as `tokens_terms` asks it, with psi's own text for psi's
/// tokens in place of a file of its site.
pub struct Issuer<C>(pub C);

impl<C: Chain> Chain for Issuer<C> {
    fn root_host(&self, host: &str) -> String {
        self.0.root_host(host)
    }
    fn token(&self, id: u32) -> Option<TokenRow> {
        self.0.token(id)
    }
    fn token_name(&self, id: u32) -> Option<Name> {
        self.0.token_name(id)
    }
    fn token_named(&self, issuer: AccountNumber, name: Name) -> Option<u32> {
        self.0.token_named(issuer, name)
    }
    fn site_text(&self, site: AccountNumber, path: &str) -> Option<String> {
        if site != psi::SERVICE {
            return self.0.site_text(site, path);
        }
        if path == TEXT_PATH {
            return Some(PSI_TEXT.to_string());
        }
        // One token's own text (`tokens_terms::text_path`): a bond has
        // one, by its name. Every other token of psi's has psi's text.
        let id: u32 = path
            .strip_prefix("/token/")?
            .strip_suffix("/terms.txt")?
            .parse()
            .ok()?;
        bond_text(&self.0.token_name(id)?.text()?)
    }
}
