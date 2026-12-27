//! The numbers names are sold by.

use crate::{Error, Rule, DEFAULT_RULE};

/// THE LARGEST PRICE A BAND STANDS AT. A name's letters add at most as
/// much again, so every total fits 64 bits. A correction that would pass
/// it is [`Error::Overflow`], never this number in its place.
pub const PRICE_MOST: u64 = u64::MAX / 2;

/// How one band is sold. Every number is given; none is worked out from
/// another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandSettings {
    /// THE BAND'S PERIOD, in seconds. Not 0.
    pub period: u32,
    /// THE TARGET: the names the band aims to sell in a period. Not 0.
    pub target: u32,
    /// The price the band opens at, in the smallest unit of the token.
    /// At least the band's lowest price.
    pub start: u64,
}

/// THE SETTINGS: every number names are sold by. They are given when the
/// chain's fee schedule is set; this crate carries defaults only
/// ([`DEFAULT_SETTINGS`]). A function given settings that cannot be used
/// answers with the error that says which rule they break
/// ([`Settings::check`]), never with a price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings<'a> {
    /// The letters' part, and the shared length.
    pub rule: Rule,
    /// THE BASE PRICE: the lowest price of the shared band, and the unit
    /// every shorter band's lowest price is a multiple of (the owner's):
    /// for a band of L letters under the shared length S, `(S - L)^2`
    /// times the base. With S = 8 and a base of 1: 7 letters 1, 6: 4,
    /// 5: 9, 4: 16, 3: 25, 2: 36, 1: 49. Not 0.
    pub base: u64,
    /// THE BANDS: `bands[letters - 1]` for each length under the shared
    /// one, then the shared band last. As many as `rule.shared_from`.
    pub bands: &'a [BandSettings],
    /// THE EARLY CORRECTION comes when a band has sold `trigger.0 /
    /// trigger.1` of its target before its period is over (the owner's:
    /// 1.25, "probably fine"). Over 1.
    pub trigger: (u8, u8),
    /// THE MOST ONE CORRECTION MULTIPLIES OR DIVIDES A PRICE BY:
    /// `step.0 / step.1`, not under 1. (mine: 2, so a price is at most
    /// halved or doubled at once.)
    pub step: (u8, u8),
    /// THE LEAST GIFT OF AN INVITE is this many times the price of an
    /// average name of the shared band ([`crate::gift_least`]; the
    /// owner's: 4). Not 0.
    pub gift_times: u8,
}

/// What follows from the settings for one band.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Band {
    pub period: u32,
    pub target: u32,
    /// The sale in a period that brings the early correction: the first
    /// count that is `trigger` times the target or more.
    pub trips_at: u32,
    /// The band's lowest price.
    pub lowest: u64,
}

impl Settings<'_> {
    /// WHETHER THE SETTINGS CAN BE USED: the first rule they break, in
    /// this order.
    ///
    /// - [`Error::SharedFrom`]: no name has the shared length.
    /// - [`Error::Bands`]: not one [`BandSettings`] for each band.
    /// - [`Error::Base`]: a base of 0 (a price of 0 never moves again).
    /// - [`Error::Trigger`]: a trigger that is not over 1.
    /// - [`Error::Step`]: a step under 1.
    /// - [`Error::GiftTimes`]: no gift at all.
    ///
    /// Then for each band, the shortest first:
    ///
    /// - [`Error::Period`]: a period of 0.
    /// - [`Error::Target`]: a target of 0.
    /// - [`Error::Start`]: an opening price under the band's lowest price,
    ///   or over [`PRICE_MOST`]. The shared band's is AT LEAST the base;
    ///   it does not have to be the base.
    /// - [`Error::Target`]: a target so large that the count that brings
    ///   the early correction does not fit a row's `sold`.
    pub const fn check(&self) -> Result<(), Error> {
        tri!(self.rule.check());
        if self.bands.len() != self.rule.shared_from as usize {
            return Err(Error::Bands);
        }
        if self.base == 0 {
            return Err(Error::Base);
        }
        if self.trigger.1 == 0 || self.trigger.0 <= self.trigger.1 {
            return Err(Error::Trigger);
        }
        if self.step.1 == 0 || self.step.0 < self.step.1 {
            return Err(Error::Step);
        }
        if self.gift_times == 0 {
            return Err(Error::GiftTimes);
        }
        let mut band = 1;
        while band <= self.bands.len() {
            tri!(self.band(band));
            band += 1;
        }
        Ok(())
    }

    /// One band's numbers. The settings' own numbers have been checked;
    /// the band's are checked here. `band` is 1 to the shared length.
    pub(crate) const fn band(&self, band: usize) -> Result<Band, Error> {
        let BandSettings {
            period,
            target,
            start,
        } = self.bands[band - 1];
        if period == 0 {
            return Err(Error::Period);
        }
        if target == 0 {
            return Err(Error::Target);
        }
        // (At most 23 * 23 * 2^64: well within 128 bits.)
        let short = (self.rule.shared_from as usize - band) as u128;
        let lowest = if short == 0 {
            self.base as u128
        } else {
            short * short * self.base as u128
        };
        if (start as u128) < lowest || start > PRICE_MOST {
            return Err(Error::Start);
        }
        let trips_at = (target as u64 * self.trigger.0 as u64).div_ceil(self.trigger.1 as u64);
        if trips_at > u32::MAX as u64 {
            return Err(Error::Target);
        }
        Ok(Band {
            period,
            target,
            trips_at: trips_at as u32,
            lowest: lowest as u64,
        })
    }
}

/// The base price by default: one whole token of 4 decimal places (the
/// owner's: names of 8 letters and more at 1 PSI).
pub const DEFAULT_BASE: u64 = 10_000;

/// THE EIGHT BANDS BY DEFAULT, for a token of 4 decimal places:
/// `DEFAULT_BANDS[letters - 1]`, the last for 8 letters and more.
///
/// A period is a week (the owner's). (mine) The two slowest bands have
/// longer ones, 120 days for one letter and four weeks for two, so that
/// no target is under 4 names.
///
/// The targets of one to four letters are the owner's paces: one a month
/// (of 30 days), one a week, one a day, two a day. (mine) The rest: 24,
/// 290 and 3,600 a day, and for the shared band what is left of one
/// account a second.
///
/// The opening prices are an even ladder from a million tokens for one
/// letter down to one (the owner's: the shared band at 1 PSI and "initial
/// price scaling with rarity"; the steps of the ladder are mine). They
/// are what a chain's launch sets, not a proposal of this crate.
pub const DEFAULT_BANDS: [BandSettings; 8] = [
    BandSettings {
        period: 120 * 86_400,
        target: 4,
        start: 10_000_000_000,
    },
    BandSettings {
        period: 28 * 86_400,
        target: 4,
        start: 1_389_500_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 7,
        start: 193_070_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 14,
        start: 26_830_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 168,
        start: 3_730_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 2_030,
        start: 518_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 25_200,
        start: 72_000,
    },
    BandSettings {
        period: 7 * 86_400,
        target: 577_374,
        start: DEFAULT_BASE,
    },
];

/// The trigger of the early correction by default: 1.25 times the target
/// (the owner's: "1.25 trigger is probably fine").
pub const DEFAULT_TRIGGER: (u8, u8) = (5, 4);

/// (mine) The step by default: one correction at most halves or doubles a
/// price.
pub const DEFAULT_STEP: (u8, u8) = (2, 1);

/// The least gift of an invite by default: 4 times an average name of the
/// shared band (the owner's).
pub const DEFAULT_GIFT_TIMES: u8 = 4;

/// THE SETTINGS BY DEFAULT.
pub const DEFAULT_SETTINGS: Settings<'static> = Settings {
    rule: DEFAULT_RULE,
    base: DEFAULT_BASE,
    bands: &DEFAULT_BANDS,
    trigger: DEFAULT_TRIGGER,
    step: DEFAULT_STEP,
    gift_times: DEFAULT_GIFT_TIMES,
};
