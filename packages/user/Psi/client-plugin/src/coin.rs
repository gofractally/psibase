//! PSI'S COINS, as the wallet shows psi's tokens: the form
//! `psibase_client_plugin::coin`.
//!
//! Every token psi issues is a coin with two sides. The front is the
//! token's own picture: psi is the full moon with Psi cut into it; a bond
//! is that moon with the date it matures on the rim, the month lit among
//! twelve beads, and a sky of a colour of its own for each closing. The
//! back is psi's mark as the issuer: Psi under seven stars, in the colours
//! of the coin it is the back of.
//!
//! A coin is MADE OF ITS ARGUMENTS ALONE: a bond's of its name
//! (`b271213`, [`psi_core::bond_name`]), psi's of nothing. Nothing is read
//! and nothing is asked: the same token is the same picture on every
//! device and for everybody. A token whose name is not a bond's is drawn
//! as psi: psi issues nothing else, and nothing is decided from a coin.
//!
//! Large ([`coin::LARGE`]) the same coin has more in it: a milled edge,
//! stars, craters, a sheen.

use psibase_client_plugin::coin;
use std::f64::consts::PI;
use std::fmt::Write;

const MOON: &str = "#f0e9d3";
const CRATER: &str = "#ddd4b8";
const GOLD: &str = "#f6c94e";
const FONT: &str =
    r#"font-family="ui-sans-serif,system-ui,Helvetica,Arial,sans-serif" font-weight="700""#;
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

/// The colours of one coin: its body, its rim, what is written on it, and
/// a bead that is not lit.
struct Sky {
    sky: String,
    ring: String,
    ink: String,
    bead: String,
}

fn sky_of(hue: u32) -> Sky {
    Sky {
        sky: format!("hsl({hue} 48% 21%)"),
        ring: format!("hsl({hue} 52% 46%)"),
        ink: format!("hsl({hue} 70% 88%)"),
        bead: format!("hsl({hue} 40% 48%)"),
    }
}

/// Psi's own night.
fn night() -> Sky {
    Sky {
        sky: "hsl(228 55% 24%)".to_string(),
        ring: "hsl(228 58% 52%)".to_string(),
        ink: "hsl(228 70% 88%)".to_string(),
        bead: "hsl(228 40% 52%)".to_string(),
    }
}

/// The same numbers each time, from 0 up to 1: stars and small craters
/// are placed by it.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 as f64 / 4_294_967_296.0
    }
}

/// The point at `radius` from the middle, at `angle`: "x y".
fn at(radius: f64, angle: f64) -> (f64, f64) {
    (32.0 + radius * angle.cos(), 32.0 + radius * angle.sin())
}

/// Psi: its bowl a crescent with the horns up, and its staff.
fn psi_glyph(out: &mut String, fill: &str) {
    let _ = write!(
        out,
        r#"<path d="M22.5 23A11 11 0 1 0 41.5 23A9.82 9.82 0 1 1 22.5 23Z" fill="{fill}"/><path d="M32 18.6V45.4M28.6 45.6h6.8" stroke="{fill}" stroke-width="3.1" stroke-linecap="round" fill="none"/>"#
    );
}

/// The round body and rim every coin shares, around `art`. Large: a
/// milled edge and a sheen.
fn body(sky: &Sky, large: bool, art: &str) -> String {
    let mut out = String::with_capacity(art.len() + 4_500);
    let _ = write!(
        out,
        r#"<svg xmlns="{}" viewBox="{}"><circle cx="32" cy="32" r="31.2" fill="{}" stroke="{}" stroke-width="1.6"/>"#,
        coin::NAMESPACE,
        coin::VIEW_BOX,
        sky.sky,
        sky.ring
    );
    if large {
        out.push_str(r#"<path d=""#);
        for reed in 0..120 {
            let angle = reed as f64 * PI / 60.0;
            let (from, to) = (at(30.5, angle), at(31.95, angle));
            let _ = write!(out, "M{:.2} {:.2}L{:.2} {:.2}", from.0, from.1, to.0, to.1);
        }
        let _ = write!(
            out,
            r#"" stroke="{}" stroke-width=".3" opacity=".6"/><circle cx="32" cy="32" r="29.95" fill="none" stroke="{}" stroke-width=".22" opacity=".75"/>"#,
            sky.sky, sky.ring
        );
    }
    out.push_str(art);
    if large {
        out.push_str(
            r##"<defs><radialGradient id="g" cx="32%" cy="24%" r="85%"><stop offset="0" stop-color="#fff" stop-opacity=".2"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".3"/></radialGradient></defs><circle cx="32" cy="32" r="32" fill="url(#g)"/>"##,
        );
    }
    out.push_str("</svg>");
    out
}

/// Words on the rim: one line over the top, one under the foot.
fn rim(out: &mut String, top: &str, bottom: &str, ink: &str) {
    let _ = write!(
        out,
        r##"<path id="t" d="M12.4 32A19.6 19.6 0 0 1 51.6 32" fill="none"/><path id="b" d="M7.4 32A24.6 24.6 0 0 0 56.6 32" fill="none"/><text font-size="6.1" {FONT} letter-spacing=".5" fill="{ink}"><textPath href="#t" startOffset="50%" text-anchor="middle">{top}</textPath></text><text font-size="5.6" {FONT} letter-spacing=".7" fill="{ink}"><textPath href="#b" startOffset="50%" text-anchor="middle">{bottom}</textPath></text>"##
    );
}

/// `count` stars between two radii.
fn stars(out: &mut String, seed: u32, count: u32, inner: f64, outer: f64) {
    let mut dice = Dice(seed);
    for _ in 0..count {
        let radius = inner + dice.next() * (outer - inner);
        let (x, y) = at(radius, dice.next() * 6.2832);
        let size = 0.09 + dice.next() * 0.2;
        let opacity = 0.4 + dice.next() * 0.5;
        let _ = write!(
            out,
            r##"<circle cx="{x:.2}" cy="{y:.2}" r="{size:.2}" fill="#fff" opacity="{opacity:.2}"/>"##
        );
    }
}

/// The moon, of `radius`, with its three craters. Large: nine small ones
/// more, a lit edge under each, and a shade toward its rim.
fn moon(out: &mut String, radius: f64, craters: [(f64, f64, f64); 3], large: bool, seed: u32) {
    let _ = write!(
        out,
        r#"<circle cx="32" cy="32" r="{radius}" fill="{MOON}"/>"#
    );
    let mut all = craters.to_vec();
    if large {
        let mut dice = Dice(seed);
        for _ in 0..9 {
            let angle = dice.next() * 6.2832;
            let distance = dice.next() * (radius - 2.2);
            let size = 0.45 + dice.next() * 0.9;
            all.push((
                32.0 + distance * angle.cos(),
                32.0 + distance * angle.sin(),
                size,
            ));
        }
    }
    for (x, y, size) in &all {
        let _ = write!(
            out,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="{size:.2}" fill="{CRATER}"/>"#
        );
    }
    if large {
        for (x, y, size) in &all {
            let _ = write!(
                out,
                r##"<path d="M{:.2} {:.2}A{size:.2} {size:.2} 0 0 0 {:.2} {:.2}" fill="none" stroke="#fffaf0" stroke-width=".28" opacity=".85"/>"##,
                x - size * 0.82,
                y + size * 0.5,
                x + size * 0.82,
                y + size * 0.5
            );
        }
        let _ = write!(
            out,
            r##"<defs><radialGradient id="m" cx="36%" cy="30%" r="75%"><stop offset=".5" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#3a2f10" stop-opacity=".3"/></radialGradient></defs><circle cx="32" cy="32" r="{radius}" fill="url(#m)"/>"##
        );
    }
}

/// PSI, FRONT: the full moon with Psi cut into it, and nothing else.
fn psi_front(large: bool) -> String {
    let sky = night();
    let mut art = String::new();
    if large {
        stars(&mut art, 7, 60, 24.6, 29.6);
    }
    moon(
        &mut art,
        23.6,
        [(18.6, 40.5, 3.1), (46.2, 37.0, 3.9), (23.5, 19.5, 2.0)],
        large,
        77,
    );
    art.push_str(r#"<g transform="translate(32 32) scale(1.3) translate(-32 -32.6)">"#);
    psi_glyph(&mut art, &sky.sky);
    art.push_str("</g>");
    body(&sky, large, &art)
}

/// When a bond matures, as its name says it. `time`: the hour and the
/// minute, where the name has them (a calendar of closings less than a
/// day apart: a test chain).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bond {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub time: Option<(u32, u32)>,
}

/// The bond a token's name is of ([`psi_core::bond_name`]); None: not the
/// name of a bond.
pub fn bond_of(name: &str) -> Option<Bond> {
    psi_core::bond_date(name)?;
    let digits = &name[1..];
    let two = |at: usize| digits[at..at + 2].parse::<u32>().ok();
    Some(Bond {
        year: 2000 + two(0)?,
        month: two(2)?,
        day: two(4)?,
        time: if digits.len() == 10 {
            Some((two(6)?, two(8)?))
        } else {
            None
        },
    })
}

impl Bond {
    /// A number of the closing: bonds of neighbouring closings have
    /// neighbouring numbers.
    fn closing(&self) -> f64 {
        match self.time {
            Some((hour, minute)) => self.day as f64 * 144.0 + (hour * 60 + minute) as f64 / 10.0,
            None => (self.year * 12 + self.month) as f64,
        }
    }

    /// The sky of this closing. (The golden angle keeps neighbouring
    /// closings far apart on the colour wheel.)
    fn sky(&self) -> Sky {
        sky_of(((self.closing() * 137.508) % 360.0).round() as u32)
    }

    fn seed(&self) -> u32 {
        (self.closing() * 10.0).round() as u32
    }
}

/// A BOND, FRONT, from its maturity alone: the date on the rim, the month
/// lit among twelve beads, a sky of its closing's own colour.
fn bond_front(bond: &Bond, large: bool) -> String {
    let sky = bond.sky();
    let seed = bond.seed();
    let mut art = String::new();
    if large {
        stars(&mut art, seed, 46, 25.4, 28.1);
        stars(&mut art, seed.wrapping_add(1), 22, 16.4, 19.0);
    }
    for bead in 0..12u32 {
        let lit = bead + 1 == bond.month;
        let (x, y) = at(29.4, (-90.0 + bead as f64 * 30.0) * PI / 180.0);
        let _ = write!(
            art,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="{}" fill="{}"/>"#,
            if lit { "2" } else { "0.95" },
            if lit { GOLD } else { sky.bead.as_str() }
        );
    }
    moon(
        &mut art,
        15.6,
        [(24.4, 38.6, 2.3), (40.6, 35.0, 2.9), (27.0, 22.5, 1.5)],
        large,
        seed.wrapping_add(2),
    );
    psi_glyph(&mut art, &sky.sky);
    let top = format!(
        "{} {} {}",
        bond.day,
        MONTHS[(bond.month - 1) as usize],
        bond.year
    );
    let bottom = match bond.time {
        Some((hour, minute)) => format!("{hour:02}:{minute:02} UTC"),
        None => "PSI BOND".to_string(),
    };
    rim(&mut art, &top, &bottom, &sky.ink);
    body(&sky, large, &art)
}

/// PSI AS ISSUER, BACK: the night side. Psi alone under seven stars, in
/// the colours of the coin it is the back of.
fn psi_back(sky: &Sky, large: bool) -> String {
    let mut art = String::new();
    if large {
        stars(&mut art, 31, 50, 25.4, 29.6);
    }
    for star in 0..7u32 {
        let (x, y) = at(16.6, (-150.0 + star as f64 * 20.0) * PI / 180.0);
        let _ = write!(
            art,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="{}" fill="{GOLD}"/>"#,
            if star == 3 { "1.05" } else { "0.8" }
        );
    }
    art.push_str(r#"<g transform="translate(32 34.2) scale(.8) translate(-32 -32.6)">"#);
    psi_glyph(&mut art, MOON);
    art.push_str("</g>");
    rim(&mut art, "ISSUED BY", "@psi", &sky.ink);
    body(sky, large, &art)
}

/// One side of the coin of psi's token called `name`: the document. A
/// plain function of its three arguments.
pub fn drawn(name: &str, side: u8, detail: u8) -> Option<String> {
    let large = detail == coin::LARGE;
    let bond = bond_of(name);
    Some(match (side, &bond) {
        (coin::FRONT, Some(bond)) => bond_front(bond, large),
        (coin::FRONT, None) => psi_front(large),
        (coin::BACK, Some(bond)) => psi_back(&bond.sky(), large),
        (coin::BACK, None) => psi_back(&night(), large),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 5] = ["", "psi", "b271213", "b2612201530", "b260105"];

    #[test]
    fn every_coin_psi_draws_is_allowed_at_its_size() {
        for name in NAMES {
            for side in [coin::FRONT, coin::BACK] {
                for detail in [coin::LIST, coin::LARGE] {
                    let svg = drawn(name, side, detail).unwrap();
                    assert_eq!(
                        coin::allowed(&svg, detail),
                        Ok(()),
                        "{name:?} side {side} detail {detail}: {} bytes",
                        svg.len()
                    );
                }
            }
        }
    }

    #[test]
    fn a_bond_carries_its_date_on_the_rim_and_psi_carries_none() {
        let bond = drawn("b271213", coin::FRONT, coin::LIST).unwrap();
        assert!(
            bond.contains(">13 DEC 2027<") && bond.contains(">PSI BOND<"),
            "{bond}"
        );
        // A test calendar's bond: the hour and the minute under the foot.
        let test = drawn("b2612201530", coin::FRONT, coin::LIST).unwrap();
        assert!(
            test.contains(">20 DEC 2026<") && test.contains(">15:30 UTC<"),
            "{test}"
        );
        // The month is the one lit bead: December is the twelfth.
        assert_eq!(bond.matches(GOLD).count(), 1);
        let january = drawn("b260105", coin::FRONT, coin::LIST).unwrap();
        assert!(
            january.contains(r##"<circle cx="32.00" cy="2.60" r="2" fill="#f6c94e"/>"##),
            "{january}"
        );
        // psi itself, and a name that is no bond's: the moon and no date.
        for name in ["", "psi", "b27121", "b271313", "bond", "b2612202530"] {
            let psi = drawn(name, coin::FRONT, coin::LIST).unwrap();
            assert!(!psi.contains("textPath"), "{name:?}");
            assert_eq!(psi, drawn("", coin::FRONT, coin::LIST).unwrap(), "{name:?}");
        }
    }

    #[test]
    fn the_back_says_who_issued_it_in_the_colours_of_its_front() {
        let psi = drawn("psi", coin::BACK, coin::LIST).unwrap();
        assert!(psi.contains(">ISSUED BY<") && psi.contains(">@psi<"));
        assert!(psi.contains("hsl(228 55% 24%)"));
        let bond = Bond {
            year: 2027,
            month: 12,
            day: 13,
            time: None,
        };
        let back = drawn("b271213", coin::BACK, coin::LIST).unwrap();
        let front = drawn("b271213", coin::FRONT, coin::LIST).unwrap();
        assert!(back.contains(&bond.sky().sky) && front.contains(&bond.sky().sky));
        assert_ne!(bond.sky().sky, night().sky);
        // Two closings beside each other are far apart in colour.
        let next = bond_of("b280112").unwrap();
        assert_ne!(next.sky().sky, bond.sky().sky);
    }

    #[test]
    fn a_coin_is_the_same_each_time_and_large_has_more_in_it() {
        for name in NAMES {
            for side in [coin::FRONT, coin::BACK] {
                let small = drawn(name, side, coin::LIST).unwrap();
                let large = drawn(name, side, coin::LARGE).unwrap();
                assert_eq!(Some(&small), drawn(name, side, coin::LIST).as_ref());
                assert_eq!(Some(&large), drawn(name, side, coin::LARGE).as_ref());
                assert!(large.len() > small.len() + 3_000, "{name:?} {side}");
            }
        }
        assert_eq!(drawn("psi", 2, coin::LIST), None);
    }

    #[test]
    fn a_bonds_name_is_read_as_its_issuer_writes_it() {
        assert_eq!(
            bond_of("b271213"),
            Some(Bond {
                year: 2027,
                month: 12,
                day: 13,
                time: None
            })
        );
        assert_eq!(
            bond_of("b2612201530"),
            Some(Bond {
                year: 2026,
                month: 12,
                day: 20,
                time: Some((15, 30))
            })
        );
        for name in ["", "psi", "b", "b2712130", "b271300", "c271213", "b27121a"] {
            assert_eq!(bond_of(name), None, "{name:?}");
        }
        // The name psi's service gives a bond is read back.
        let lunar = psi_core::Calendar::LUNAR;
        let name = psi_core::bond_name(lunar.time_of(12), lunar.period);
        assert_eq!(name, "b271213");
        assert!(bond_of(&name).is_some());
    }
}
