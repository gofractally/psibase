//! # Capacity-limit pricing: the disk curve
//!
//! Disk is limited by **total capacity**, and priced by how much is left,
//! with a constant-product curve between the billing token and the bytes
//! left (gofractally/psibase#2445; the design book's
//! `services/virtual-server.md`, "The curve" and "Bytes nobody paid for").
//!
//! ## The curve
//!
//! - `x`: the **collateral**: billing tokens the curve holds
//! - `y`: bytes left
//! - `x_max`: the budget, the most tokens that can ever be paid in
//! - `y_max`: total capacity
//! - `D`: shape. `x0 = x_max / D` and `y0 = y_max / D` are offsets that keep
//!   the price finite at both ends
//!
//! `(x + x0) * (y + y0) = k`.
//!
//! ## The state is `x` and `y`; `k` follows from them
//!
//! The collateral is NOT derived from the bytes in use. It is what was
//! paid in for bytes taken, less what was paid out for bytes returned. A
//! paid byte moves `x` and `y` together along the curve. A byte nobody
//! paid for (the first block's rows, the system's own writes, anything
//! stored while billing is off) moves `y` alone, and the curve is then
//! taken to pass through the new point: `k` is `(x + x0) * (y + y0)` of
//! the state as it is, at every movement. So the price rises when unpaid
//! bytes are stored, and nothing is owed that is not held: what the curve
//! releases for bytes returned is measured from the collateral it holds
//! and never passes it (VS-R29).
//!
//! Rounding always favours the curve: a price is rounded up, a release
//! down.

use crate::math_utils::PPM;
use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use psibase::services::token_types::{Decimal, Precision, Quantity};
use psibase::services::virtual_server::DISK_PRICE_BYTES;
use psibase::*;

/// `a * b / d`, rounded down; where the product does not fit 128 bits it
/// is taken in two parts. Saturates at `u128::MAX`.
pub(crate) fn mul_div(a: u128, b: u128, d: u128) -> u128 {
    if d == 0 {
        return u128::MAX;
    }
    if let Some(product) = a.checked_mul(b) {
        return product / d;
    }
    // a = q*d + r: a*b/d = q*b + r*b/d
    let (q, r) = (a / d, a % d);
    let whole = q.checked_mul(b);
    let part = match r.checked_mul(b) {
        Some(product) => Some(product / d),
        // r < d and b are both large: divide b first (this is far outside
        // any figure the service meets)
        None => (b / d).checked_mul(r),
    };
    match (whole, part) {
        (Some(whole), Some(part)) => whole.saturating_add(part),
        _ => u128::MAX,
    }
}

/// A point of the curve: the state `(x, y)` with the offsets.
///
/// `X = x + x0`, `Y = y + y0`, and `k = X * Y` of this very point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Curve {
    /// Collateral held
    pub(crate) x: u64,
    /// Bytes left
    pub(crate) y: u64,
    pub(crate) x0: u64,
    pub(crate) y0: u64,
    max_reserve: u64,
}

#[allow(non_snake_case)]
impl Curve {
    pub(crate) fn new(
        collateral: u64,
        remaining: u64,
        max_reserve: u64,
        max_capacity: u64,
        curve_d: u64,
    ) -> Self {
        Curve {
            x: collateral,
            y: remaining,
            x0: max_reserve / curve_d,
            y0: max_capacity / curve_d,
            max_reserve,
        }
    }

    fn X(&self) -> u128 {
        self.x as u128 + self.x0 as u128
    }

    fn Y(&self) -> u128 {
        self.y as u128 + self.y0 as u128
    }

    /// `ceil(X * Y / to)`: where `X` stands when `Y` has moved to `to`.
    fn x_at(&self, to: u128) -> u128 {
        let (x, y) = (self.X(), self.Y());
        match x.checked_mul(y) {
            Some(k) => k.div_ceil(to),
            // (Only with parameters `validate_curve_params` refuses.)
            None => mul_div(x, y, to).saturating_add(1),
        }
    }

    /// The curve's price of taking `amount` bytes: the rise in `X` that
    /// keeps `k`, rounded up. The caller has seen that `amount <= y`.
    pub(crate) fn cost_of(&self, amount: u64) -> u64 {
        if amount == 0 {
            return 0;
        }
        let to = self.Y() - (amount as u128).min(self.y as u128);
        let dx = self.x_at(to).saturating_sub(self.X());
        // Never past the budget (the rounding could, at the very end).
        let room = self.max_reserve.saturating_sub(self.x) as u128;
        dx.min(room).min(u64::MAX as u128) as u64
    }

    /// What the curve releases for `amount` bytes returned: the fall in
    /// `X` that keeps `k`, rounded down, AND NEVER MORE THAN THE
    /// COLLATERAL HELD.
    pub(crate) fn release_of(&self, amount: u64) -> u64 {
        if amount == 0 {
            return 0;
        }
        let to = self.Y() + amount as u128;
        let dx = self.X().saturating_sub(self.x_at(to));
        dx.min(self.x as u128) as u64
    }

    /// The spot price: tokens per MB (`DISK_PRICE_BYTES`), `X / Y` scaled.
    pub(crate) fn spot_price(&self) -> u64 {
        mul_div(self.X(), DISK_PRICE_BYTES as u128, self.Y()).min(u64::MAX as u128) as u64
    }
}

/// Ensures a valid curve parameterization
pub(crate) fn validate_curve_params(
    max_reserve: u64,
    max_capacity: u64,
    curve_d: u64,
) -> Result<(), &'static str> {
    if max_reserve == 0 {
        return Err("max_reserve must be > 0");
    }
    if max_capacity == 0 {
        return Err("max_capacity must be > 0");
    }
    // `curve_d` divides into the offsets; zero would divide by zero.
    if curve_d == 0 {
        return Err("curve_d must be > 0");
    }
    // Keeps `x0 = max_reserve / curve_d >= 1`: with `x0 = 0` and no
    // collateral the price is nothing.
    if max_reserve < curve_d {
        return Err("max_reserve must be >= curve_d");
    }
    // Keeps `y0 = max_capacity / curve_d >= 1`; with `y0 = 0`, `Y` reaches 0 when
    // the last byte is taken and `k / Y` divides by zero.
    if max_capacity < curve_d {
        return Err("max_capacity must be >= curve_d");
    }
    // `k = X * Y` at its largest, `(x_max + x0) * (y_max + y0)`, must fit u128.
    let x = max_reserve as u128 + (max_reserve / curve_d) as u128;
    let y = max_capacity as u128 + (max_capacity / curve_d) as u128;
    if x.checked_mul(y).is_none() {
        return Err("curve parameters too large: pricing math would overflow");
    }

    Ok(())
}

pub(crate) fn check_curve_params(max_reserve: u64, max_capacity: u64, curve_d: u64) {
    if let Err(msg) = validate_curve_params(max_reserve, max_capacity, curve_d) {
        abort_message(msg);
    }
}

impl CapacityPricing {
    pub(crate) fn resource(&self) -> ResourceType {
        ResourceType::from_id(self.resource_id)
    }

    /// Writes the row back. The row was read by the caller (`get`,
    /// `get_assert`) and is changed in place, so that a change costs one
    /// read and one write, and the caller is left holding the row as written.
    ///
    /// THE FIGURES OF A BLOCK ARE STORED AT THE BLOCK THIS RUN IS IN
    /// FIRST (`figures::bring_up`, which does nothing where they are):
    /// the caller's row has its surge figures so, `get`, and names that
    /// block as the one all the figures are of; the rows of bandwidth
    /// and CPU, the index's points and the open bars have to be there
    /// with it. Every call `transact` makes of this service has done it
    /// already, and this then finds so by its two reads; it is for a
    /// write in any other run.
    ///
    /// WARNING: between the caller's read and this write, nothing may change
    /// the row in the database, because this writes the whole row as the
    /// caller holds it. So in that span: no call to another service that
    /// could come back into this one and update the row.
    ///
    /// [DB WRITE] No allocation: the row exists and its fields are fixed-size.
    pub(crate) fn put(&self) {
        crate::figures::bring_up();
        self.store();
    }

    /// The row written as it lies here, and nothing before it: for
    /// `figures::bring_up`, which writes the figures it brought up, and
    /// for `put`. Every other write of the row goes through `put`.
    pub(crate) fn store(&self) {
        crate::db::write::<CapacityPricingTable, _>()
            .put(self)
            .unwrap();
    }

    pub(crate) fn curve(&self) -> Curve {
        Curve::new(
            self.collateral,
            self.remaining_capacity,
            self.max_reserve,
            self.max_capacity,
            self.curve_d,
        )
    }

    pub fn initialize(
        resource: ResourceType,
        max_capacity: u64,
        curve_d: u64,
        give_back_fee_ppm: u32,
    ) {
        // Since reducing the budget (burning) is supported, we can initialize
        //   it now at u64::MAX and then reduce it later (if needed) when
        //   the billing token's supply is known.
        let max_reserve = u64::MAX;

        check_curve_params(max_reserve, max_capacity, curve_d);
        assert!(
            ResourceType::CAPACITY_LIMITED.contains(&resource),
            "{} is not listed as a capacity-limited resource",
            resource.name(),
        );

        let id = resource.as_id();
        let table = crate::db::write::<CapacityPricingTable, _>();
        assert!(
            table.get_index_pk().get(&id).is_none(),
            "Capacity pricing already initialized for resource {}",
            resource.name(),
        );

        table
            .put(&CapacityPricing {
                resource_id: id,
                remaining_capacity: max_capacity,
                max_reserve,
                max_capacity,
                curve_d,
                collateral: 0,
                reserved: 0,
                unpaid: 0,
                give_back_fee_ppm,
                pool: Default::default(),
                surge: Default::default(),
            })
            .unwrap();
    }

    /// The row AS IT IS STORED: its surge figures are of the block they
    /// name (`DiskSurge::block`), which may be an earlier one than this
    /// run is in. For the roll.
    pub(crate) fn stored(resource: ResourceType) -> Option<Self> {
        let id = resource.as_id();
        crate::db::read::<CapacityPricingTable, _>()
            .get_index_pk()
            .get(&id)
    }

    /// The row, ITS SURGE FIGURES AT THE BLOCK THIS RUN IS IN: as it is
    /// stored where they are of that block, and else brought up to it in
    /// memory (`figures::disk_now`). Stores nothing. (The curve, the
    /// reservations and the pool are of no block: they are as stored.)
    pub fn get(resource: ResourceType) -> Option<Self> {
        Self::stored(resource).map(crate::figures::disk_now)
    }

    pub fn get_assert(resource: ResourceType) -> Self {
        Self::get(resource).expect("Capacity pricing not initialized")
    }

    /// Bytes stored: all there is, less what is left and what is reserved.
    pub fn used(&self) -> u64 {
        (self.max_capacity - self.remaining_capacity).saturating_sub(self.reserved)
    }

    /// The curve's price of `amount` bytes now. Aborts when that many are
    /// not left.
    pub(crate) fn cost_of(&self, amount: u64) -> u64 {
        if amount > self.remaining_capacity {
            abort_message(&format!("Insufficient {} capacity", self.resource().name()));
        }
        self.curve().cost_of(amount)
    }

    /// What the curve would release for `amount` bytes returned now.
    pub(crate) fn release_of(&self, amount: u64) -> u64 {
        let amount = amount.min(self.max_capacity - self.remaining_capacity);
        self.curve().release_of(amount)
    }

    /// The curve's price alone, with no surge fee.
    pub fn curve_cost(&self, amount: u64) -> Quantity {
        Quantity::new(self.cost_of(amount))
    }

    pub fn spot(&self) -> u64 {
        self.curve().spot_price()
    }

    /// A PAID TAKE: `amount` bytes leave the curve and their price joins
    /// its collateral. Returns the price. The row is NOT written (`put`).
    /// Aborts when the capacity does not hold them: the transaction does
    /// not fit.
    pub(crate) fn take(&mut self, amount: u64) -> u64 {
        let cost = self.cost_of(amount);
        // (Neither line can pass its type. `cost_of` aborted unless
        // `amount` is at most the bytes left. And the curve's price is at
        // most the room under the budget, `max_reserve - collateral`,
        // nothing where the collateral is at the budget or over it
        // (`Curve::cost_of`): the sum is at most the larger of the two.)
        self.remaining_capacity -= amount;
        self.collateral += cost;
        cost
    }

    /// A PAID RETURN: `amount` bytes come back to the curve and what it
    /// releases for them leaves its collateral. Returns `(bytes returned,
    /// released)`. No more bytes come back than are out. The row is NOT
    /// written (`put`).
    pub(crate) fn give_back(&mut self, amount: u64) -> (u64, u64) {
        let amount = amount.min(self.max_capacity - self.remaining_capacity);
        let released = self.curve().release_of(amount);
        // (Neither line can pass its type. `amount` is at most the bytes
        // that are out, so the bytes left come to at most the capacity:
        // they are never more than it, here, in `account` and in
        // `set_capacity`. And the curve releases at most the collateral
        // it holds, `Curve::release_of`.)
        self.remaining_capacity += amount;
        self.collateral -= released;
        (amount, released)
    }

    /// BYTES NOBODY PAYS FOR (the system's own writes, a transaction
    /// without a payer): the bytes left move by `net`, within what there
    /// is, and the collateral does not. The count of unpaid bytes follows.
    /// The row is NOT written (`put`). It never aborts: it runs in the
    /// settlement of every transaction, for the system's bytes. (So the
    /// count of unpaid bytes is held at its bounds, A CAP AND NOT A
    /// FAILURE: it is a figure to show, and no price is worked out from
    /// it.)
    pub(crate) fn account(&mut self, net: i128) {
        if net > 0 {
            let amount = u64::try_from(net)
                .unwrap_or(u64::MAX)
                .min(self.remaining_capacity);
            self.remaining_capacity -= amount;
            self.unpaid = self.unpaid.saturating_add(amount);
        } else if net < 0 {
            let amount = u64::try_from(-net).unwrap_or(u64::MAX).min(self.used());
            self.remaining_capacity += amount;
            self.unpaid = self.unpaid.saturating_sub(amount);
        }
    }

    pub fn set_capacity(&mut self, new_max_capacity: u64) {
        assert!(
            new_max_capacity >= self.max_capacity,
            "Capacity can only increase",
        );
        check_curve_params(self.max_reserve, new_max_capacity, self.curve_d);
        let delta = new_max_capacity - self.max_capacity;
        if delta > 0 {
            // New capacity is bytes left. What is held does not change.
            // (The first sum is `new_max_capacity` itself; the second is
            // at most that, the bytes left being at most the capacity.)
            self.max_capacity += delta;
            self.remaining_capacity += delta;
            self.put();
        }
    }

    /// Lowers the budget. The offset `x0` falls with it, and so does the
    /// price; what is held does not change.
    pub fn reduce_reserve_budget(&mut self, delta_supply: u64) {
        assert!(delta_supply > 0, "invalid reserve budget decrease");
        let new_max_reserve = self
            .max_reserve
            .checked_sub(delta_supply)
            .expect("reserve budget decrease exceeds max_reserve");
        check_curve_params(new_max_reserve, self.max_capacity, self.curve_d);
        assert!(
            new_max_reserve >= self.collateral,
            "the budget cannot be lowered under the collateral held",
        );
        self.max_reserve = new_max_reserve;
        self.put();
    }

    pub fn utilization_ppm(&self) -> u32 {
        if self.max_capacity == 0 {
            return 0;
        }
        let consumed = self.max_capacity - self.remaining_capacity;
        ((consumed as u128 * PPM) / self.max_capacity as u128) as u32
    }
}

/// Returns the system-token precision, or precision 0 if billing has not yet
/// been initialized (in which case decimals fall back to displaying raw values).
pub(crate) fn sys_token_precision() -> Precision {
    BillingConfig::get()
        .map(|_| BillingConfig::precision())
        .unwrap_or_else(|| Precision::new(0).unwrap())
}

pub(crate) fn sys_decimal(value: u64) -> Decimal {
    Decimal::new(Quantity::new(value), sys_token_precision())
}

#[psio::graphql_object(complex)]
impl CapacityPricing {
    /// The budget: the most tokens that can ever be paid in, denominated in the billing token.
    pub fn max_reserve(&self) -> Decimal {
        sys_decimal(self.max_reserve)
    }

    /// The billing tokens the curve holds for bytes taken from it.
    pub fn collateral(&self) -> Decimal {
        sys_decimal(self.collateral)
    }

    /// Spot price per MB (1,000,000 bytes), denominated in the billing token.
    pub fn spot_price(&self) -> Decimal {
        sys_decimal(self.curve().spot_price())
    }

    pub fn utilization_pct(&self) -> String {
        let ppm = self.utilization_ppm() as u64;
        Decimal::new(ppm.into(), Precision::new(4).unwrap()).to_string()
    }
}
