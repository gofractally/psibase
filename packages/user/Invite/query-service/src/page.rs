//! The document an invite's link opens (`/i/<id>`), and what it is called.
//!
//! It is one small document for everybody. A preview robot reads its head:
//! the title, the description and the picture's address, all made from the
//! invite's record. A person's browser runs the page's script
//! (`/accept.js`, a file of the invite service's site), which reads the
//! record from the document itself and the link's secret from the
//! address's fragment. The fragment never reaches this service: nothing
//! here knows the secret, and nothing here needs it.

use crate::card;

/// What the page and the picture say of one invite. `None` for the
/// record: no gift invite has this id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shown {
    /// As the address has it.
    pub id: String,
    pub network: String,
    pub inviter: String,
    /// A host's sign-up made it, not a person: `inviter` is then the
    /// account that host signs people up as, and is named to nobody.
    pub from_host: bool,
    /// The amounts with the token's label (`100 psi`).
    pub fuel: String,
    pub gift: String,
    /// The favor: THE BARE NUMBER OF STEPS the invite's record holds, in
    /// digits (`2000000`), and EMPTY where it holds none (a host's invite,
    /// and every invite of a network with no `favor` service: the page
    /// says nothing of favor then). Not what a person reads: the unit, its
    /// places and its letters are the `favor` service's, and wording the
    /// number is owed to Favor's own plugin (`crate::favor_steps`).
    pub favor: String,
    /// `open`, `used`, `expired`, `cancelled`; `unknown` for no record.
    pub state: String,
    /// The account it made, in the document its inviter is given; empty
    /// for everybody else.
    pub account: String,
    /// Seconds since 1970.
    pub expires: u32,
    /// The invite's key, encrypted under the link's secret; empty once the
    /// invite is gone.
    pub secret: String,
}

impl Shown {
    pub fn card(&self) -> card::Card {
        card::Card {
            network: self.network.clone(),
            inviter: self.inviter.clone(),
            from_host: self.from_host,
            fuel: self.fuel.clone(),
            gift: self.gift.clone(),
            state: self.state.clone(),
        }
    }

    /// What the picture is made from, hashed: the picture's `ETag`, and
    /// the version its address carries. It changes exactly when the
    /// picture does.
    pub fn version(&self) -> String {
        // (A host's picture has nothing of the account in it: `card.rs`.)
        let said = format!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            card::VERSION,
            self.network,
            if self.from_host { "" } else { &self.inviter },
            self.fuel,
            self.gift,
            self.state
        );
        psibase::sha256(said.as_bytes()).to_vec()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    pub fn title(&self) -> String {
        match self.state.as_str() {
            "unknown" => format!("An invitation to {}", self.network),
            _ if self.from_host => format!("An invitation to {}", self.network),
            _ => format!("@{} invited you to {}", self.inviter, self.network),
        }
    }

    pub fn description(&self) -> String {
        let with = [
            (&self.fuel, "fuel to get started"),
            (&self.gift, "as a welcome gift"),
        ]
        .iter()
        .filter(|(amount, _)| !amount.is_empty())
        .map(|(amount, what)| format!("{amount} {what}"))
        .collect::<Vec<_>>()
        .join(" and ");
        match self.state.as_str() {
            "open" if with.is_empty() => format!(
                "Choose a name and make a passkey: your account on {} is ready.",
                self.network
            ),
            "open" => format!(
                "Your account on {} comes with {with}. Choose a name and make a passkey.",
                self.network
            ),
            "used" => "This invitation has already been used.".to_string(),
            "expired" => "This invitation has expired.".to_string(),
            "cancelled" => "This invitation was cancelled.".to_string(),
            _ => "This invitation does not exist.".to_string(),
        }
    }
}

/// THE CARD OF AN INVITE'S LINK: what a preview of the link shows wherever
/// the link is pasted. It is written ONCE, here: the document's head
/// ([`html`]) and the query that tells the inviter how their link will look
/// (`linkCard`) both say exactly this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCard {
    pub title: String,
    pub description: String,
    /// The picture's address under the invite service's own host
    /// (`/i/<id>.png?v=<version>`); empty: no picture (no such invite).
    pub picture: String,
    /// What the picture measures.
    pub width: u32,
    pub height: u32,
}

impl Shown {
    pub fn link_card(&self) -> LinkCard {
        LinkCard {
            title: self.title(),
            description: self.description(),
            // No picture for an id that is no invite's.
            picture: if self.state == "unknown" {
                String::new()
            } else {
                format!("/i/{}.png?v={}", self.id, self.version())
            },
            width: card::WIDTH,
            height: card::HEIGHT,
        }
    }
}

/// Text inside an element or a quoted attribute.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// A JSON string, safe inside a `<script>` element: no `<`, `>` or `&`
/// is written as itself, so nothing in it can end the element.
pub fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", ch as u32))
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The document. `origin`: the invite service's own origin as the request
/// reached it (scheme, host and port): the addresses the document gives of
/// itself begin with it.
pub fn html(shown: &Shown, origin: &str) -> String {
    let address = format!("{origin}/i/{}", shown.id);
    let said = shown.link_card();
    let (title, description) = (escape(&said.title), escape(&said.description));
    let picture = if said.picture.is_empty() {
        String::new()
    } else {
        let image = escape(&format!("{origin}{}", said.picture));
        let alt = escape(&format!("{}. {}", said.title, said.description));
        format!(
            r#"<meta property="og:image" content="{image}">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="{w}">
<meta property="og:image:height" content="{h}">
<meta property="og:image:alt" content="{alt}">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:image" content="{image}">
<meta name="twitter:image:alt" content="{alt}">
"#,
            w = said.width,
            h = said.height
        )
    };
    let data = format!(
        r#"{{"id":{},"network":{},"inviter":{},"fuel":{},"gift":{},"favor":{},"state":{},"account":{},"expires":{},"secret":{}}}"#,
        json_string(&shown.id),
        json_string(&shown.network),
        json_string(&shown.inviter),
        json_string(&shown.fuel),
        json_string(&shown.gift),
        json_string(&shown.favor),
        json_string(&shown.state),
        json_string(&shown.account),
        shown.expires,
        json_string(&shown.secret),
    );
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="referrer" content="no-referrer">
<meta name="robots" content="noindex">
<meta name="color-scheme" content="dark light">
<meta name="theme-color" content="#0f1117" media="(prefers-color-scheme: dark)">
<meta name="theme-color" content="#f4f5f8" media="(prefers-color-scheme: light)">
<title>{title}</title>
<meta name="description" content="{description}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="{network}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:url" content="{address}">
<meta name="twitter:title" content="{title}">
<meta name="twitter:description" content="{description}">
{picture}<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='9' fill='%23c2417a'/%3E%3Cpath d='M7 11h18v12H7z' fill='none' stroke='%23fff' stroke-width='2.4'/%3E%3Cpath d='m7 12 9 7 9-7' fill='none' stroke='%23fff' stroke-width='2.4'/%3E%3C/svg%3E">
<script src="/common/preferences.js"></script>
<link rel="stylesheet" href="/accept.css">
</head>
<body>
<main id="invite"><h1>{title}</h1><p>{description}</p><noscript><p>This page needs JavaScript to make your passkey.</p></noscript></main>
<script type="application/json" id="invite-record">{data}</script>
<script type="module" src="/accept.js"></script>
</body>
</html>
"##,
        address = escape(&address),
        network = escape(&shown.network),
    )
}

/// The policy of the document reached at `host`: its own script and style
/// and nothing else; no frame holds it. It asks its own host, and ONE
/// other: the node's sign-up service, `x-signup.<network>`, which is asked
/// what the arrival of an account made by one of ITS invites carries
/// (gofractally/psibase#2532; accept.ts). A host that is not written as a
/// host is named nowhere: the page then asks its own host only.
pub fn policy(host: &str) -> String {
    let signup = host
        .split_once('.')
        .map(|(_, root)| root)
        .filter(|root| {
            !root.is_empty()
                && root
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b':')
        })
        .map_or(String::new(), |root| format!(" x-signup.{root}"));
    format!("default-src 'none';script-src 'self';style-src 'self';img-src 'self' data:;connect-src 'self'{signup};base-uri 'none';form-action 'none';object-src 'none';frame-ancestors 'none';")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(state: &str) -> Shown {
        Shown {
            id: "8f3k2a".into(),
            network: "psibase".into(),
            inviter: "dantheman".into(),
            from_host: false,
            fuel: "100 psi".into(),
            gift: "100 psi".into(),
            favor: "2000000".into(),
            state: state.into(),
            account: String::new(),
            expires: 1_797_465_600,
            secret: "c2VjcmV0".into(),
        }
    }

    #[test]
    fn a_hosts_invite_names_no_account_in_the_head() {
        let host = Shown {
            inviter: "signupsvc".into(),
            from_host: true,
            ..shown("open")
        };
        let html = html(&host, "https://invite.psibase.io");
        assert!(
            html.contains("<title>An invitation to psibase</title>"),
            "{html}"
        );
        assert!(
            html.contains(r#"<meta property="og:title" content="An invitation to psibase">"#),
            "{html}"
        );
        let head = html.split("</head>").next().unwrap();
        assert!(!head.contains("@signupsvc"), "{head}");
        // The picture has nothing of the account in it, and neither has its version.
        let other = Shown {
            inviter: "another".into(),
            ..host.clone()
        };
        assert_eq!(other.version(), host.version());
        assert_ne!(host.version(), shown("open").version());
    }

    #[test]
    fn the_head_says_who_invites_and_what_comes_with_it() {
        let html = html(&shown("open"), "https://invite.psibase.io");
        assert!(
            html.contains(
                r#"<meta property="og:title" content="@dantheman invited you to psibase">"#
            ),
            "{html}"
        );
        assert!(html.contains("<title>@dantheman invited you to psibase</title>"));
        assert!(html.contains(r#"<meta property="og:description" content="Your account on psibase comes with 100 psi fuel to get started and 100 psi as a welcome gift. Choose a name and make a passkey.">"#));
        let version = shown("open").version();
        assert!(html.contains(&format!(r#"<meta property="og:image" content="https://invite.psibase.io/i/8f3k2a.png?v={version}">"#)), "{html}");
        assert!(
            html.contains(r#"<meta property="og:image:width" content="1200">"#)
                && html.contains(r#"<meta property="og:image:height" content="630">"#)
        );
        assert!(html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
        assert!(html
            .contains(r#"<meta property="og:url" content="https://invite.psibase.io/i/8f3k2a">"#));
        assert!(html.contains(r#"<script type="module" src="/accept.js">"#));
        // The origin is the one it was reached at, whatever the host is called: a network on this
        // computer served over TLS gives https addresses.
        // (The fault: the scheme chosen by the host's name.)
        let local = super::html(&shown("open"), "https://invite.psibase.localhost:8180");
        assert!(local.contains(r#"content="https://invite.psibase.localhost:8180/i/8f3k2a.png"#));
        assert!(!local.contains("http://invite."));
    }

    /// What the inviter is shown of their link (`linkCard`) is what the
    /// link's document says of itself to whoever previews it.
    #[test]
    fn the_links_card_is_what_the_head_says() {
        for state in ["open", "used", "expired", "cancelled", "unknown"] {
            for from_host in [false, true] {
                let shown = Shown {
                    from_host,
                    inviter: "a<b&\"c".into(),
                    ..shown(state)
                };
                let origin = "https://invite.psibase.io:8443";
                let html = html(&shown, origin);
                let of = |property: &str| {
                    let mark = format!(r#"<meta property="{property}" content=""#);
                    html.split_once(&mark)
                        .map(|(_, rest)| rest.split_once('"').unwrap().0.to_string())
                };
                let card = shown.link_card();
                assert_eq!(of("og:title"), Some(escape(&card.title)), "{state}");
                assert_eq!(
                    of("og:description"),
                    Some(escape(&card.description)),
                    "{state}"
                );
                if state == "unknown" {
                    assert_eq!(card.picture, "");
                    assert_eq!(of("og:image"), None);
                } else {
                    assert!(card.picture.starts_with("/i/8f3k2a.png?v="), "{card:?}");
                    assert_eq!(of("og:image"), Some(format!("{origin}{}", card.picture)));
                    assert_eq!(of("og:image:width"), Some(card.width.to_string()));
                    assert_eq!(of("og:image:height"), Some(card.height.to_string()));
                }
            }
        }
    }

    #[test]
    fn each_state_has_its_words_and_its_picture() {
        let words = [
            ("used", "already been used"),
            ("expired", "has expired"),
            ("cancelled", "was cancelled"),
            ("unknown", "does not exist"),
        ];
        for (state, said) in words {
            let html = html(&shown(state), "https://invite.psibase.io");
            assert!(html.contains(said), "{state}: {html}");
        }
        // The picture's address changes with the state, and with nothing that is not on the picture.
        let open = shown("open");
        assert_ne!(open.version(), shown("used").version());
        assert_ne!(shown("used").version(), shown("expired").version());
        let mut other = shown("open");
        other.secret = "another".into();
        other.expires += 1;
        other.id = "zzz".into();
        assert_eq!(open.version(), other.version());
        let mut other = shown("open");
        other.gift = "5 psi".into();
        assert_ne!(open.version(), other.version());
        // No picture is named for an id that is no invite's.
        assert!(!html(&shown("unknown"), "https://invite.psibase.io").contains("og:image"));
    }

    #[test]
    fn the_page_asks_its_own_host_and_the_sign_up_service() {
        assert!(policy("invite.psibase.io").contains(";connect-src 'self' x-signup.psibase.io;"));
        assert!(policy("invite.dev.localhost:8180")
            .contains(";connect-src 'self' x-signup.dev.localhost:8180;"));
        // A host that is no host adds nothing to the policy.
        for odd in [
            "invite",
            "invite.",
            "invite.a;script-src *",
            "invite.a b",
            "invite.a'b",
        ] {
            let policy = policy(odd);
            assert!(policy.contains(";connect-src 'self';"), "{odd}: {policy}");
            assert!(policy.contains("script-src 'self';") && !policy.contains('*'));
        }
    }

    #[test]
    fn nothing_of_the_record_is_markup() {
        let mut odd = shown("open");
        odd.network = r#"</script><script>alert(1)</script>"&'"#.into();
        odd.secret = "</script><img src=x>".into();
        let html = html(&odd, "https://invite.psibase.io");
        assert_eq!(html.matches("<script").count(), 3, "{html}");
        assert_eq!(html.matches("</script>").count(), 3);
        assert!(!html.contains("<img"));
        assert!(html.contains("&lt;/script&gt;&lt;script&gt;alert(1)"));
        assert_eq!(
            json_string("a\"b\\c<d>&\n"),
            r#""a\"b\\c\u003cd\u003e\u0026\u000a""#
        );
        assert_eq!(
            escape(r#"<a href="x">&'"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
