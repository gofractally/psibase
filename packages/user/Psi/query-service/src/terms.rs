//! THE ISSUER'S OWN TEXT on the terms page of each token psi issues
//! (`/token/<name>/terms`, drawn by `tokens_terms`): psi's own, and a
//! bond's.
//!
//! THE TEXTS ARE THE PACKAGE'S `terms/psi.md` AND `terms/bond.md`. They
//! are written in four forms of Markdown and no other: a heading (`#`,
//! `##`, `###`), a paragraph on one line, a point (`- `) and `**bold**`.
//! The terms page shows an issuer's text as plain paragraphs ("nothing in
//! it is markup"), so it is given [`plain`] here; psi's own page draws the
//! same two files with their forms (`ui/src/markdown.ts`, its Terms
//! section).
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

/// What psi says of psi, as Markdown. Its section 1 is the issuer's own
/// summary, About PSI; the rest is what the service does.
pub const PSI_MD: &str = include_str!("../../terms/psi.md");
/// What psi says of a bond, as Markdown, with `{name}` and `{date}` to fill in.
pub const BOND_MD: &str = include_str!("../../terms/bond.md");

/// A terms file as the plain text the terms page shows
/// (`tokens_terms::paragraphs`: a blank line ends a paragraph, a line
/// break stays one). A heading is a paragraph of its own, a point a line
/// that starts with a bullet, bold its words alone.
pub fn plain(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    for line in markdown.lines() {
        let line = line.trim_end();
        if let Some(heading) = line.strip_prefix('#') {
            out.push_str(heading.trim_start_matches('#').trim_start());
        } else if let Some(point) = line.strip_prefix("- ") {
            out.push_str("• ");
            out.push_str(point);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out.replace("**", "")
}

/// What psi says of psi.
pub fn psi_text() -> String {
    plain(PSI_MD)
}

/// What psi says of the bond named `name`; None: not a bond's name.
pub fn bond_text(name: &str) -> Option<String> {
    let date = psi_core::bond_date(name)?;
    Some(
        plain(BOND_MD)
            .replace("{name}", name)
            .replace("{date}", &date),
    )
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
            return Some(psi_text());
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
