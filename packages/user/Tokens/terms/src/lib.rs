//! THE TERMS PAGE OF A TOKEN, the one piece every issuer uses
//! (gofractally/psibase#2404, decision 33): "Every issuer serves its
//! token's terms at one address: `https://<issuer>.<network>/token/<symbol
//! or number>/terms`, a page with the contract in words and Accept and
//! Reject buttons."
//!
//! An issuer adds the page by answering its host's requests with
//! [`serve`] (see `../TERMS-PAGE.md`):
//!
//! ```ignore
//! #[action]
//! fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
//!     tokens_terms::serve(&request)
//! }
//! ```
//!
//! WHAT THE PAGE IS MADE OF
//!
//! * The token's settings, read from the token service when the page is
//!   asked for (`tokens.getToken`, the record the query service's `token`
//!   answers from), said in words here: [`rights`]. The page is a whole
//!   document without its script.
//! * The issuer's own text: a file of the issuer's site,
//!   `/token/<number>/terms.txt` for one token or `/token/terms.txt` for
//!   all of the issuer's tokens. Plain text; shown as paragraphs.
//! * Two buttons, which the page's script (`/token/terms.js`) connects to
//!   the tokens plugin through the supervisor, as any app's page calls
//!   another app's plugin: the user is asked before this app may act for
//!   them, and signing is the supervisor's.
//! * A return address, where an app sent the visitor with one
//!   (`?return=`): shown as a link, never followed by the page.
//!
//! WHAT THE PAGE IS TRUSTED WITH: nothing. It runs on the issuer's
//! origin. It is told nothing of who is asking (this crate never reads
//! `user`), holds no token and sets no session. Its content policy is set
//! here, and is the policy every app's page has (Sites' default) with
//! what the page does not use taken out.

use psibase::services::tokens::{
    TokenRow, PROXY_ACCEPT, PROXY_READ, PROXY_SET_UP, PROXY_TRANSFER, TOKEN_ISSUER_SEES_ALL,
    TOKEN_UNCANCELLABLE, TOKEN_UNFREEZABLE, TOKEN_UNRECALLABLE,
};
use psibase::{AccountNumber, HttpHeader, HttpReply, HttpRequest, ServiceWrapper};

/// The page's script, its rules and its style sheet, served by every
/// issuer under these addresses.
pub const SCRIPT_PATH: &str = "/token/terms.js";
pub const LOGIC_PATH: &str = "/token/terms-logic.js";
pub const STYLE_PATH: &str = "/token/terms.css";

/// The issuer's own text for all of its tokens: a file of its site.
pub const TEXT_PATH: &str = "/token/terms.txt";

/// The issuer's own text for one token, which is shown in place of
/// [`TEXT_PATH`] where the site has it.
pub fn text_path(token: u32) -> String {
    format!("/token/{token}/terms.txt")
}

/// The most of an issuer's text the page shows, in bytes.
pub const MAX_TEXT: usize = 16 * 1024;

const SCRIPT: &str = include_str!("../assets/terms.js");
const LOGIC: &str = include_str!("../assets/terms-logic.js");
const STYLE: &str = include_str!("../assets/terms.css");

/// What every page of this convention says of a token whose issuer may
/// route any of its actions to its own contract (the wallet's words).
pub const RUN_BY_ISSUER: &str =
    "this token is run by its issuer's contract; the network guarantees only its interface";

// ---------------------------------------------------------------------
// The address

/// How a request names a token: by its number or by its symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenName {
    Number(u32),
    Symbol(AccountNumber),
}

/// The name in a terms address: `Some` for a path of the form
/// `/token/<name>/terms`, and inside it the token's name, or `None` where
/// what stands there is neither a number nor a symbol.
pub fn name_in_path(path: &str) -> Option<Option<TokenName>> {
    let name = path.strip_prefix("/token/")?.strip_suffix("/terms")?;
    if name.is_empty() || name.contains('/') {
        return None;
    }
    Some(token_name(name))
}

/// A token as a person names it: digits are its number, anything else its
/// symbol, in either case of letters.
pub fn token_name(name: &str) -> Option<TokenName> {
    if name.bytes().all(|b| b.is_ascii_digit()) {
        // (`parse` alone would take a sign; ten digits hold any u32.)
        return match name.parse::<u32>() {
            Ok(id) if id != 0 && name.len() <= 10 => Some(TokenName::Number(id)),
            _ => None,
        };
    }
    let name = name.to_ascii_lowercase();
    // A symbol is an account's name that begins with a letter.
    if !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    let symbol = AccountNumber::from_exact(&name).ok()?;
    (symbol.value != 0).then_some(TokenName::Symbol(symbol))
}

/// The name a terms address is written with: the symbol where the token
/// has one, else its number.
pub fn address_name(token: u32, symbol: AccountNumber) -> String {
    if symbol.value != 0 {
        symbol.to_string()
    } else {
        token.to_string()
    }
}

/// The terms address of a token, without its scheme (`//host/path`: a
/// link written so keeps the scheme of the page it is on). `root` is the
/// network's host with its port where it has one; `name` is the token's
/// symbol or number. THE ONE SPELLING of the convention in Rust; the
/// wallet's is `termsUrl` (`ui/src/lib/issuer.ts`).
pub fn terms_address(root: &str, issuer: AccountNumber, name: &str) -> String {
    format!("//{issuer}.{root}/token/{name}/terms")
}

// ---------------------------------------------------------------------
// The words

/// One right of a token's issuer, as a sentence said to somebody who
/// holds or may hold the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Right {
    /// Which right this is: stable, for tests and for the page's markup.
    pub key: &'static str,
    /// The issuer holds the right now.
    pub held: bool,
    pub text: String,
}

/// A set of proxy groups in words: "transfers, balances"; "nothing".
pub fn proxy_words(bits: u8) -> String {
    let names: Vec<&str> = [
        (PROXY_TRANSFER, "transfers"),
        (PROXY_ACCEPT, "who may hold it"),
        (PROXY_SET_UP, "setting up escrows and offers"),
        (PROXY_READ, "balances"),
    ]
    .iter()
    .filter(|(bit, _)| bits & bit != 0)
    .map(|(_, name)| *name)
    .collect();
    if names.is_empty() {
        "nothing".to_string()
    } else {
        names.join(", ")
    }
}

/// Each right of the token's issuer: always these six, in this order,
/// in the words the wallet uses (`ui/src/lib/issuer.ts`, `issuerRights`).
pub fn rights(token: &TokenRow) -> Vec<Right> {
    let has = |flag: u8| token.flags & flag != 0;
    let unrecallable = has(TOKEN_UNRECALLABLE);
    let unfreezable = has(TOKEN_UNFREEZABLE);
    let uncancellable = has(TOKEN_UNCANCELLABLE);
    let sees_all = has(TOKEN_ISSUER_SEES_ALL);
    let open_to_all = token.may_proxy & PROXY_ACCEPT == 0;
    let approves_holders = token.proxies & PROXY_ACCEPT != 0;
    let right = |key, held, text: &str| Right {
        key,
        held,
        text: text.to_string(),
    };
    vec![
        Right {
            key: "proxies",
            held: token.may_proxy != 0,
            text: if token.may_proxy == 0 {
                "The network's own rules run this token, for good: its issuer's contract is never asked.".to_string()
            } else {
                format!(
                    "The issuer's contract runs part of this token: {RUN_BY_ISSUER}. Asked now about: {}. May come to be asked about: {}.",
                    proxy_words(token.proxies),
                    proxy_words(token.may_proxy)
                )
            },
        },
        right(
            "take",
            !unrecallable,
            if unrecallable {
                "The issuer gave up taking funds: it can never take this token from any address."
            } else {
                "The issuer can take funds from any address of this token, yours included."
            },
        ),
        right(
            "freeze",
            !unfreezable,
            if unfreezable {
                "The issuer gave up freezing: it can never freeze an address of this token."
            } else {
                "The issuer can freeze any address of this token: frozen, nothing goes in or out."
            },
        ),
        right(
            "cancel",
            !uncancellable,
            if token.cancelled != 0 {
                "The issuer has cancelled this token: nothing of it moves again, and what is left of it is being removed."
            } else if uncancellable {
                "The issuer gave up cancelling: it can never cancel this token."
            } else {
                "The issuer can cancel this token; balances are then gone."
            },
        ),
        right(
            "holders",
            !open_to_all,
            if open_to_all {
                "The issuer has no say over who may hold it, for good: anyone may accept this token."
            } else if approves_holders {
                "The issuer chooses who may hold it: you can accept this token only if the issuer approves your account, in advance or when its contract is asked."
            } else {
                "Anyone may hold it, unless the issuer rejects their account first. The issuer can start choosing who may hold it."
            },
        ),
        right(
            "sees",
            sees_all,
            if sees_all {
                "The issuer can see your balance and transfers of this token."
            } else {
                "The issuer cannot see your balance and transfers of this token, except those it is a party of. This can never change."
            },
        ),
    ]
}

/// An amount in the token's smallest unit as a decimal with the token's
/// places, its whole part grouped in threes: 10000000000000 at 4 places
/// is "1,000,000,000.0000".
pub fn amount(units: u64, precision: u8) -> String {
    let digits = units.to_string();
    let places = precision as usize;
    let digits = if digits.len() <= places {
        format!("{}{digits}", "0".repeat(places + 1 - digits.len()))
    } else {
        digits
    };
    let (whole, part) = digits.split_at(digits.len() - places);
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if places == 0 {
        grouped
    } else {
        format!("{grouped}.{part}")
    }
}

/// What a token is called on the page, by the one rule
/// (`tokens_core::name::label`): the symbol this network registered for
/// it, in capitals, or else its issuer's name of it ("bridge.open.PSI",
/// "alice.GOLD"; "alice.#7" while its issuer has not named it). `named`:
/// the group and the name its issuer gave it (`tokens.getName`).
pub fn display_name(token: &TokenRow, named: Option<&(String, String)>) -> String {
    let symbol = if token.symbol.value != 0 {
        token.symbol.to_string()
    } else {
        String::new()
    };
    let name = named.and_then(|(group, name)| tokens_core::name::TokenName::parse(group, name));
    tokens_core::name::label(&symbol, &token.issuer.to_string(), name.as_ref(), token.id)
}

/// The supply, as label and value, in the order the page lists it.
pub fn supply(token: &TokenRow) -> Vec<(&'static str, String)> {
    let p = token.precision;
    vec![
        (
            "In circulation",
            amount(token.issued.saturating_sub(token.retired), p),
        ),
        ("Ever minted", amount(token.issued, p)),
        (
            "Destroyed (burned, or taken by the issuer)",
            amount(token.retired, p),
        ),
        ("Most that can ever be minted", amount(token.max_issued, p)),
        ("Decimal places", p.to_string()),
    ]
}

// ---------------------------------------------------------------------
// The document

/// Text as the content of an element or the value of an attribute.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// The issuer's text as paragraphs: a blank line ends one. Nothing in it
/// is markup. At most [`MAX_TEXT`] bytes of it are shown.
pub fn paragraphs(text: &str) -> String {
    let mut end = text.len().min(MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let shown = text[..end].replace("\r\n", "\n");
    let mut out = String::new();
    for paragraph in shown.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        out.push_str("<p>");
        out.push_str(&escape(paragraph).replace('\n', "<br>"));
        out.push_str("</p>");
    }
    if end < text.len() {
        out.push_str("<p class=\"muted\">(The issuer's text is longer than this page shows.)</p>");
    }
    out
}

fn document(title: &str, body_attributes: &str, main: &str, script: bool) -> String {
    let script = if script {
        format!("<script type=\"module\" src=\"{SCRIPT_PATH}\"></script>")
    } else {
        String::new()
    };
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <title>{}</title><link rel=\"stylesheet\" href=\"{STYLE_PATH}\"></head>\
         <body{body_attributes}><main>{main}</main>{script}</body></html>",
        escape(title)
    )
}

/// The terms page of `token`, which is `issuer`'s. `text`: the issuer's
/// own, if its site has one. `root`: the network's host, with its port.
pub fn terms_page(
    token: &TokenRow,
    named: Option<&(String, String)>,
    text: Option<&str>,
    root: &str,
) -> String {
    let name = display_name(token, named);
    let issuer = token.issuer.to_string();
    let mut main = String::new();
    main.push_str("<p class=\"eyebrow\">Token terms</p>");
    main.push_str(&format!(
        "<h1 data-testid=\"terms-title\">{}</h1>",
        escape(&name)
    ));
    main.push_str(&format!(
        "<p data-testid=\"terms-issuer\">Token #{}, issued by <b>{}</b>, the account that created it. \
         A token's issuer never changes. Accepting a token is agreeing to its issuer's terms: \
         what the network lets the issuer do, below, and what the issuer says itself.</p>",
        token.id,
        escape(&issuer)
    ));

    main.push_str("<h2>What the issuer can do</h2><ul data-testid=\"terms-rights\">");
    for right in rights(token) {
        main.push_str(&format!(
            "<li data-right=\"{}\" data-held=\"{}\">{}</li>",
            right.key,
            right.held,
            escape(&right.text)
        ));
    }
    main.push_str("</ul><p class=\"muted\">These are the token's settings on the chain, as they are now. The network enforces them; no text changes them.</p>");

    main.push_str("<h2>Supply</h2><dl data-testid=\"terms-supply\">");
    for (label, value) in supply(token) {
        main.push_str(&format!(
            "<div><dt>{}</dt><dd>{}</dd></div>",
            escape(label),
            escape(&value)
        ));
    }
    main.push_str("</dl>");
    if token.issued >= token.max_issued {
        main.push_str(
            "<p data-testid=\"terms-all-minted\">All that can ever be minted has been minted.</p>",
        );
    }

    main.push_str("<h2>From the issuer</h2>");
    match text.map(paragraphs).filter(|shown| !shown.is_empty()) {
        Some(shown) => main.push_str(&format!("<div data-testid=\"terms-text\">{shown}</div>")),
        None => main.push_str(&format!(
            "<p class=\"muted\" data-testid=\"terms-no-text\">{} has published no text of its own for this token.</p>",
            escape(&issuer)
        )),
    }

    // The part the script fills in. Without it the page is the terms and
    // a link to the wallet.
    main.push_str(&format!(
        "<h2>Your choice</h2><section data-testid=\"terms-choice\">\
         <p id=\"standing\" role=\"status\" data-testid=\"terms-standing\"></p>\
         <div class=\"buttons\">\
         <button id=\"accept\" type=\"button\" data-testid=\"terms-accept\" hidden>Accept</button>\
         <button id=\"reject\" type=\"button\" data-testid=\"terms-reject\" hidden>Reject</button>\
         <button id=\"sign-in\" type=\"button\" data-testid=\"terms-sign-in\" hidden>Sign in</button>\
         <button id=\"check\" type=\"button\" class=\"quiet\" data-testid=\"terms-check\" hidden>Show where I stand</button>\
         </div>\
         <p id=\"says\" class=\"muted\" data-testid=\"terms-says\"></p>\
         <p id=\"note\" data-testid=\"terms-note\" hidden></p>\
         <p id=\"error\" role=\"alert\" data-testid=\"terms-error\" hidden></p>\
         <p id=\"back\" data-testid=\"terms-back\" hidden>You were sent here from <b id=\"back-host\"></b>. \
         When you are done: <a id=\"back-link\" rel=\"noreferrer\" data-testid=\"terms-back-link\"></a></p>\
         <noscript><p>The buttons need this page's script. You can accept a token, or refuse it, in your \
         <a href=\"//tokens.{root}/token/{id}\">wallet</a>.</p></noscript>\
         <p class=\"muted\">Your <a data-testid=\"terms-wallet\" href=\"//tokens.{root}/token/{id}\">wallet</a> shows what you hold of this token and what waits for you.</p>\
         </section>",
        root = escape(root),
        id = token.id,
    ));

    let attributes = format!(
        " data-token=\"{}\" data-name=\"{}\" data-issuer=\"{}\" data-cancelled=\"{}\" data-approves=\"{}\"",
        token.id,
        escape(&name),
        escape(&issuer),
        token.cancelled != 0,
        token.proxies & PROXY_ACCEPT != 0,
    );
    document(
        &format!("{name} terms · {issuer}"),
        &attributes,
        &main,
        true,
    )
}

/// The answer to a terms address that names a token of another issuer:
/// which issuer, and the token's terms address there.
pub fn other_issuer_page(
    token: &TokenRow,
    named: Option<&(String, String)>,
    asked: AccountNumber,
    name: &str,
    root: &str,
) -> String {
    let address = terms_address(root, token.issuer, name);
    let main = format!(
        "<p class=\"eyebrow\">Token terms</p><h1 data-testid=\"terms-title\">Not this issuer's token</h1>\
         <p data-testid=\"terms-not-ours\">{} (token #{}) is issued by <b>{}</b>, not by <b>{}</b>. \
         A token's terms are its issuer's: <a data-testid=\"terms-right-issuer\" href=\"{}\">{}</a></p>",
        escape(&display_name(token, named)),
        token.id,
        escape(&token.issuer.to_string()),
        escape(&asked.to_string()),
        escape(&address),
        escape(address.trim_start_matches('/')),
    );
    document("Not this issuer's token", "", &main, false)
}

/// The answer to a terms address that names no token.
pub fn no_token_page(issuer: AccountNumber, why: &str) -> String {
    let main = format!(
        "<p class=\"eyebrow\">Token terms</p><h1 data-testid=\"terms-title\">No such token</h1>\
         <p data-testid=\"terms-none\">{} Token terms are at <code>/token/&lt;symbol or number&gt;/terms</code> on the host of the token's issuer; this is <b>{}</b>'s.</p>",
        escape(why),
        escape(&issuer.to_string()),
    );
    document("No such token", "", &main, false)
}

// ---------------------------------------------------------------------
// The answer

/// What answering needs of the chain. [`OnChain`] is the chain itself; a
/// test hands in its own.
pub trait Chain {
    /// The network's host for a request's host.
    fn root_host(&self, host: &str) -> String;
    /// A token's record.
    fn token(&self, id: u32) -> Option<TokenRow>;
    /// The group and the name the token's issuer gave it, if it has.
    fn token_name(&self, _id: u32) -> Option<(String, String)> {
        None
    }
    /// The token a symbol is on.
    fn token_of(&self, symbol: AccountNumber) -> Option<u32>;
    /// A text file of `site`, decoded; nothing where there is none.
    fn site_text(&self, site: AccountNumber, path: &str) -> Option<String>;
}

/// The chain, asked by the service that is answering a request.
pub struct OnChain;

impl Chain for OnChain {
    fn root_host(&self, host: &str) -> String {
        psibase::services::http_server::Wrapper::call()
            .rootHost(host.to_string())
            .to_string_lossy()
            .into_owned()
    }
    fn token(&self, id: u32) -> Option<TokenRow> {
        psibase::services::tokens::Wrapper::call().getToken(id)
    }
    fn token_name(&self, id: u32) -> Option<(String, String)> {
        psibase::services::tokens::Wrapper::call()
            .getName(id)
            .map(|n| (n.group, n.name))
    }
    fn token_of(&self, symbol: AccountNumber) -> Option<u32> {
        use psibase::services::{accounts, symbol as symbols};
        // A network without the symbol service has no symbols.
        if !accounts::Wrapper::call().exists(symbols::Wrapper::SERVICE) {
            return None;
        }
        symbols::Wrapper::call().getTokenOf(symbol)
    }
    fn site_text(&self, site: AccountNumber, path: &str) -> Option<String> {
        use psibase::services::sites;
        let file = sites::Wrapper::call().getProps(site, path.to_string().into())?;
        if !file.contentType.starts_with("text/plain") {
            return None;
        }
        let data = sites::Wrapper::call().getData(
            site,
            path.to_string().into(),
            file.contentEncoding.is_some(),
        );
        Some(String::from_utf8_lossy(&data).into_owned())
    }
}

/// The page's content policy: Sites' default (what every app's page
/// has), less what this page does not use. Scripts and styles are this
/// host's own files; requests go to this host only; the only frames are
/// the supervisor's and the key vault's, which the shared library makes;
/// the page is framed by nobody and posts no form.
pub fn content_policy(root: &str) -> String {
    format!(
        "default-src 'none';script-src 'self';style-src 'self' 'unsafe-inline';img-src 'self' data:;\
         connect-src 'self';frame-src supervisor.{root} vault.{root};frame-ancestors 'none';\
         base-uri 'none';form-action 'none';object-src 'none';"
    )
}

/// The port of the host a request named (":8080"), or nothing: the
/// request's `host` carries none.
fn port_of(request: &HttpRequest) -> String {
    request
        .get_header("host")
        .and_then(|host| host.rsplit_once(':'))
        .map(|(_, port)| port)
        .filter(|port| {
            !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit())
        })
        .map(|port| format!(":{port}"))
        .unwrap_or_default()
}

fn file(content_type: &str, body: &str) -> HttpReply {
    HttpReply {
        status: 200,
        contentType: content_type.into(),
        body: body.as_bytes().to_vec().into(),
        // Checked with the node each time: after an upgrade a page never
        // meets an older script.
        headers: vec![
            HttpHeader::new("Cache-Control", "no-cache"),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ],
    }
}

fn html(status: u16, page: String, root: &str) -> HttpReply {
    HttpReply {
        status,
        contentType: "text/html".into(),
        body: page.into_bytes().into(),
        headers: vec![
            // A token's settings and supply are read as the page is made.
            HttpHeader::new("Cache-Control", "no-store"),
            HttpHeader::new("Content-Security-Policy", &content_policy(root)),
            HttpHeader::new("X-Content-Type-Options", "nosniff"),
        ],
    }
}

/// The answer to `request` where it asks for a terms page or one of its
/// files, on `chain`; `None` for every other request. The issuer is the
/// account of the request's host.
pub fn answer(chain: &impl Chain, request: &HttpRequest) -> Option<HttpReply> {
    if request.method != "GET" && request.method != "HEAD" {
        return None;
    }
    let path = request.path();
    match path.as_ref() {
        SCRIPT_PATH => return Some(file("text/javascript", SCRIPT)),
        LOGIC_PATH => return Some(file("text/javascript", LOGIC)),
        STYLE_PATH => return Some(file("text/css", STYLE)),
        _ => {}
    }
    let name = name_in_path(&path)?;

    // Whose host this is: `<issuer>.<the network's host>`.
    let host = request.host.to_ascii_lowercase();
    let root = chain.root_host(&host);
    let issuer = host
        .strip_suffix(&root)
        .and_then(|rest| rest.strip_suffix('.'))
        .and_then(|label| AccountNumber::from_exact(label).ok())?;
    let root = format!("{root}{}", port_of(request));

    let none = |why: &str| Some(html(404, no_token_page(issuer, why), &root));
    let Some(name) = name else {
        return none("That is neither a token's number nor a symbol.");
    };
    let id = match name {
        TokenName::Number(id) => Some(id),
        TokenName::Symbol(symbol) => chain.token_of(symbol),
    };
    let Some(token) = id.and_then(|id| chain.token(id)) else {
        return none(match name {
            TokenName::Number(_) => "There is no token with that number. (The record of a cancelled token goes when nothing of it is left.)",
            TokenName::Symbol(_) => "That symbol is on no token.",
        });
    };
    // (What its issuer named it: for what the page calls the token.)
    let named = chain.token_name(token.id);
    if token.issuer != issuer {
        // By the name it was asked for with: a symbol stays a symbol.
        let asked = match name {
            TokenName::Number(id) => id.to_string(),
            TokenName::Symbol(symbol) => symbol.to_string(),
        };
        return Some(html(
            404,
            other_issuer_page(&token, named.as_ref(), issuer, &asked, &root),
            &root,
        ));
    }
    let text = chain
        .site_text(issuer, &text_path(token.id))
        .or_else(|| chain.site_text(issuer, TEXT_PATH));
    Some(html(
        200,
        terms_page(&token, named.as_ref(), text.as_deref(), &root),
        &root,
    ))
}

/// What an issuer's `serveSys` answers with: the terms pages of the
/// tokens of the host's account, and `None` for any other request (which
/// then goes to the account's site).
pub fn serve(request: &HttpRequest) -> Option<HttpReply> {
    answer(&OnChain, request)
}

#[cfg(test)]
mod tests;
