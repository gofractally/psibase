//! How a band's price moves: once a period by what the band sold against
//! its target, and at once when it sells far ahead of it.

use crate::fixed::root;
use crate::settings::Band;
use crate::{Error, Settings, PRICE_MOST};

/// WHERE ONE BAND STANDS: the row a service keeps for it, in the widths it
/// is stored in.
///
/// The service writes the settings and a row for every band in the one
/// action that sets the fee schedule (the last step of boot, which
/// switches prices on). A band opens there: `began` is that moment,
/// `sold` is 0 and `price` is the band's opening price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// When the band's period began, in seconds.
    pub began: u32,
    /// Names of the band sold in the period so far.
    pub sold: u32,
    /// The band's standing price, in the smallest unit of the token:
    /// what a name of the band costs before what its letters add. A row
    /// that holds less than the band's lowest price stands at the lowest
    /// price (a base that was raised later leaves such rows).
    pub price: u64,
}

/// A PRICE CORRECTED by what sold against what was aimed at, `num / den`:
/// the price times the square root of that ratio, and at most multiplied
/// or divided by the settings' step. `den` is not 0, and both are under
/// 2^64.
///
/// (mine) The square root is the author's working-out of the owner's
/// "the greater the difference between target rate and observed rate the
/// larger the correction": one formula for a period's end and for the
/// early correction. It is this function's alone.
///
/// A ratio of the step squared or more multiplies the price by the step,
/// and one of 1 over the step squared or less divides it by the step.
/// Between them the root of the ratio is taken in Q32 and the price
/// multiplied by it. Every division and the root round down. Last, the
/// price is no less than the band's lowest. Over [`PRICE_MOST`] it is
/// [`Error::Overflow`].
const fn corrected(
    settings: &Settings,
    band: &Band,
    price: u64,
    num: u128,
    den: u128,
) -> Result<u64, Error> {
    let (up, down) = (settings.step.0 as u128, settings.step.1 as u128);
    // (A price is under 2^63 and a step under 2^8; a root is under 2^40, of a ratio under 2^16.)
    let out = if num * up * up <= den * down * down {
        price as u128 * down / up
    } else if num * down * down >= den * up * up {
        price as u128 * up / down
    } else {
        (price as u128 * root((num << 64) / den)) >> 32
    };
    let out = if out < band.lowest as u128 {
        band.lowest as u128
    } else {
        out
    };
    if out > PRICE_MOST as u128 {
        return Err(Error::Overflow);
    }
    Ok(out as u64)
}

/// A BAND'S ROW BROUGHT UP TO `now`. A row under the band's lowest price
/// stands at the lowest price. Then for each of the band's periods that
/// has ended, the price is corrected by what the period sold against the
/// target, and the next period begins where that one ended with nothing
/// sold. Within a period nothing changes.
///
/// [`Error::Row`]: a price over [`PRICE_MOST`]. [`Error::Time`]: `now` is
/// before the period began, or past what a row's `began` holds.
///
/// It is bounded whatever `now` is: a band that sells nothing is divided
/// by the step each period until a period changes nothing (it stands at
/// its lowest price, or the step is 1), and all the periods after that
/// are one step here. At the default step that is at most 64 periods.
pub(crate) const fn brought_up(
    settings: &Settings,
    band: &Band,
    row: Row,
    now: u64,
) -> Result<Row, Error> {
    if row.price > PRICE_MOST {
        return Err(Error::Row);
    }
    if now < row.began as u64 || now > u32::MAX as u64 {
        return Err(Error::Time);
    }
    let now = now as u32;
    let mut row = Row {
        price: if row.price < band.lowest {
            band.lowest
        } else {
            row.price
        },
        ..row
    };
    while now - row.began >= band.period {
        let price = tri!(corrected(
            settings,
            band,
            row.price,
            row.sold as u128,
            band.target as u128
        ));
        if row.sold == 0 && price == row.price {
            row.began += (now - row.began) / band.period * band.period;
            break;
        }
        row = Row {
            began: row.began + band.period,
            sold: 0,
            price,
        };
    }
    Ok(row)
}

/// ONE NAME OF THE BAND IS SOLD at `now`, of a row brought up to then.
/// It counts in the period; and when the count reaches the trigger THE
/// EARLY CORRECTION comes: the rate so far is projected to the period's
/// end (what sold, times the period, against the target, times the
/// seconds it took; at least one second), the price is corrected by that,
/// and a new period begins at `now` with nothing sold. The name that
/// reaches the trigger is itself sold at the price before.
pub(crate) const fn sold_one(
    settings: &Settings,
    band: &Band,
    row: Row,
    now: u32,
) -> Result<Row, Error> {
    // (In 64 bits: a row may hold any count, where a target was lowered after it was written.)
    let sold = row.sold as u64 + 1;
    if sold < band.trips_at as u64 {
        return Ok(Row {
            sold: sold as u32,
            ..row
        });
    }
    let elapsed = if now == row.began { 1 } else { now - row.began };
    Ok(Row {
        began: now,
        sold: 0,
        price: tri!(corrected(
            settings,
            band,
            row.price,
            sold as u128 * band.period as u128,
            band.target as u128 * elapsed as u128
        )),
    })
}
