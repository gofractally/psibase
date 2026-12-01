//! # Capacity-limit pricing
//!
//! Resources in this category are limited by **total consumed capacity** relative to a maximum
//! (e.g. objective storage bytes). This module implements that pricing with a constant-product curve
//! between:
//! - a **reserve token** (the unit used to pay for access to the resource), and
//! - a **remaining resource capacity**
//!
//! The relay is configured so that the entire resource capacity can be consumed (i.e. the pool can
//! reach 0 remaining capacity) when a fixed budget of reserve tokens is sold into the pool.
//!
//! Offsets to the normal hyperbola are used in this design to avoid the price->infinity
//! behavior of the vanilla $x y = k$ curve.
//!
//! ## System goals
//!
//! 1. **Full resource consumption**
//! * Full consumption of the resource supply corresponds to the pool reaching $y = 0$.
//! * Selling the configured reserve-token budget into the pool is required.
//! * According to this system's perspective, full utilization of the resource is theoretically possible.
//!   But any necessary external uses for the reserve token imply that full utilization is impossible.
//!
//! 2. **Support resource-capacity increases**
//! * $y_{\max}$ must be increasable dynamically to allow capacity upgrades.
//! * Capacity decrease need not be supported.
//!
//! 3. **Support reserve-token supply decreases**
//! * When the reserve-token supply drops (e.g. burns), $x_{\max}$ must be reducible without changing
//!   $y_{\max}$.
//!
//! ## Solution
//!
//! **Real pool reserves** are distinguished from **virtual reserves**.
//!
//! Let:
//!
//! - $x$: pool reserve of **real** reserve tokens
//! - $y$: pool reserve of **real** remaining capacity
//! - $x_{\max}$: total reserve-token budget that may be sold into the relay
//! - $y_{\max}$: total resource capacity
//! - $x_0$: an offset of **virtual** reserve tokens that cannot be withdrawn
//! - $y_0$: an offset of **virtual** resource capacity that cannot be withdrawn
//!
//! Interpretation:
//!
//! - At initialization, all resource capacity is held by the pool: $(x, y) = (0, y_{\max})$.
//! - As the resource is consumed, $x$ increases and $y$ decreases.
//! - Full consumption corresponds to $(x, y) = (x_{\max}, 0)$.
//!
//! ## Collateralization
//!
//! The curve math in this module calculates a quantity of reserve tokens that would be necessary
//! collateral for the current utilization of the resource. Whether the curve is in fact actually
//! collateralized is outside of this module's scope.

use crate::math_utils::PPM;
use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use async_graphql::ComplexObject;
use crate::fuel;
use psibase::services::tokens::{Decimal, Precision, Quantity};
use psibase::*;

/// This is a constant product curve, where the fundamental equation is XY = k. In this case,
/// we derive X = (x+x0) and Y = (y+y0) where x0 and y0 are virtual offsets.
///
/// Evaluating k = XY at each endpoint and equating yields:
/// x0(y_max+y0) = y0(x_max + x0)
///
/// Algebraically simplifying yields:
/// x_max / x0 = y_max / y0
///
/// We refer to this single constant as the "shape parameter", or `D`. D controls how "aggressive"
/// pricing is near the endpoints. Smaller D means larger offsets (flatter), larger D means
/// smaller offsets (steeper).
pub(crate) struct Curve {
    pub(crate) x0: u64,
    pub(crate) y0: u64,
    pub(crate) k: u128,
    max_reserve: u64,
}

#[allow(non_snake_case)]
pub(crate) struct CurvePosition {
    pub(crate) reserves: u64,

    X: u128,
    Y: u128,
    k: u128,
    max_reserve: u64,
}

impl Curve {
    /// All parameters can be expressed in terms of x_max, y_max, and D.
    /// x0 = x_max / D
    /// y0 = y_max / D
    /// k = (x_max + x0) * y0
    ///
    /// Substituting yields:
    /// k = (x_max * y_max)(D+1) / D^2
    pub(crate) fn new(max_reserve: u64, max_capacity: u64, curve_d: u64) -> Self {
        let xm = max_reserve as u128;
        let ym = max_capacity as u128;
        let d = curve_d as u128;

        // For `xm * ym * (d + 1)` to stay within u128: callers must construct `Curve`
        // only from params that were passed through `check_curve_params`, which bounds
        // `max_reserve * max_capacity * (curve_d + 1)`.
        //
        // Flooring x0/y0 and ceiling k all bias `pos_from_remaining_capacity`'s
        // `ceil(k / (remaining_capacity + y0)) - x0` upward, keeping the pool capitalized.
        Curve {
            x0: (max_reserve / curve_d),
            y0: (max_capacity / curve_d),
            k: (xm * ym * (d + 1)).div_ceil(d * d),
            max_reserve,
        }
    }

    /// Positions the curve by solving for reserves from remaining capacity.
    /// reserves = ceil(k / (remaining_capacity + y0)) - x0
    ///
    /// Rounds the required reserves up, keeping the pool fully capitalized.
    pub(crate) fn pos_from_remaining_capacity(&self, remaining_capacity: u64) -> CurvePosition {
        let Y = remaining_capacity as u128 + self.y0 as u128;
        // True reserves never exceed `max_reserve`; clamp so the upward rounding
        // bias can't push past it and wrap the `as u64` cast.
        let reserves = (self.k.div_ceil(Y) - self.x0 as u128).min(self.max_reserve as u128) as u64;
        CurvePosition {
            reserves,
            X: reserves as u128 + self.x0 as u128,
            Y,
            k: self.k,
            max_reserve: self.max_reserve,
        }
    }
}

impl CurvePosition {
    // Cost of consuming `amount` units of capacity.
    // delta_x = ceil(k / (Y - delta_y)) - X
    pub(crate) fn cost_of(&self, amount_consumed: u64) -> u64 {
        if amount_consumed == 0 {
            return 0;
        }
        let dy = amount_consumed as u128;

        assert!(self.Y > dy, "Insufficient capacity");

        let new_Y = self.Y - dy;
        let required_X = self.k.div_ceil(new_Y);
        let dx = required_X
            .checked_sub(self.X)
            .expect("Excess reserve detected");

        // Cap the charge at the remaining reserve budget. Without this, cost
        // overflows u64 when `max_reserve == u64::MAX` and remaining capacity
        // is near zero (due to ceil(k) bias).
        let dx = dx.min((self.max_reserve - self.reserves) as u128);

        // `dx <= max_reserve <= u64::MAX` after the cap so this cannot fail
        u64::try_from(dx).expect("cost exceeds u64")
    }

    // Gross refund for freeing `amount` units of capacity.
    // delta_x = X - ceil(k / (Y + delta_y))
    pub(crate) fn refund_of(&self, amount_freed: u64) -> u64 {
        if amount_freed == 0 {
            return 0;
        }
        let dy = amount_freed as u128;

        let new_Y = self.Y + dy;

        // Required reserve at the higher (freed) capacity level
        let new_X = self.k.div_ceil(new_Y);
        let dx = self.X.saturating_sub(new_X);

        dx as u64
    }

    // Spot price: X / Y
    pub(crate) fn spot_price(&self) -> u64 {
        (self.X / self.Y).min(u64::MAX as u128) as u64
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
    // `curve_d` divides into the offsets; zero would divide by zero in `Curve::new`.
    if curve_d == 0 {
        return Err("curve_d must be > 0");
    }
    // Keeps `x0 = max_reserve / curve_d >= 1`; with `x0 = 0` the curve never reaches
    // `reserves = 0` at full capacity
    if max_reserve < curve_d {
        return Err("max_reserve must be >= curve_d");
    }
    // Keeps `y0 = max_capacity / curve_d >= 1`; with `y0 = 0`, `Y` reaches 0 at the
    // full-consumption endpoint and `k / Y` divides by zero.
    if max_capacity < curve_d {
        return Err("max_capacity must be >= curve_d");
    }
    // `Curve::new`'s `k` numerator `max_reserve * max_capacity * (curve_d + 1)` must fit
    // u128, otherwise the constant-product computation silently overflows.
    let fits_u128 = (max_reserve as u128)
        .checked_mul(max_capacity as u128)
        .and_then(|v| v.checked_mul(curve_d as u128 + 1))
        .is_some();
    if !fits_u128 {
        return Err("curve parameters too large: pricing math would overflow");
    }

    Ok(())
}

pub(crate) fn check_curve_params(max_reserve: u64, max_capacity: u64, curve_d: u64) {
    if let Err(msg) = validate_curve_params(max_reserve, max_capacity, curve_d) {
        abort_message(msg);
    }
}

use psibase::services::transact::Wrapper as Transact;

/// What the first deposit into a relay's escrow allocates in `tokens2` when the
/// escrow is listed in this service's own balance record, which is where it
/// goes while that record has room: the record grows by one entry.
pub(crate) const RELAY_OPEN_INLINE_BYTES: u64 = 23;

/// Upper bound on the bytes of objective state allocated by a movement between
/// this service's balance and a relay's escrow.
///
/// Only the first deposit allocates; the escrow is kept when empty, and this
/// service's record keeps its size after it. A balance record lists at most 16
/// escrows, and anybody can open one in another account's name, so the record
/// can be full when the relay is first paid into: the relay's escrow is then a
/// row of its own (key and value, with no memo and no data), which is the
/// larger case and the bound.
///
/// Measured, not estimated: tests/chain.rs asserts both numbers against what
/// `Transact` attributed to the system account
/// (`settlement_pays_an_accepting_fee_receiver`,
/// `settlement_opens_the_relay_in_a_full_record`). Requalify them when the
/// rows of `tokens2` (its `RecordTable` and `EscrowTable`) or the serialization
/// format change.
pub(crate) const RELAY_OPEN_MAX_BYTES: u64 = 106;

impl CapacityPricing {
    pub(crate) fn resource(&self) -> ResourceType {
        ResourceType::from_id(self.resource_id)
    }

    fn update<F: FnOnce(&mut CapacityPricing)>(resource: ResourceType, f: F) {
        let id = resource.as_id();
        let table = CapacityPricingTable::read_write();
        let mut pricing = table
            .get_index_pk()
            .get(&id)
            .expect("Capacity pricing not initialized");
        f(&mut pricing);
        table.put(&pricing).unwrap();
    }

    fn curve(&self) -> Curve {
        Curve::new(self.max_reserve, self.max_capacity, self.curve_d)
    }

    /// Reserve token backing required in the relay for the current curve position.
    pub(crate) fn required_reserve(&self) -> u64 {
        self.curve()
            .pos_from_remaining_capacity(self.remaining_capacity)
            .reserves
    }

    fn cost_of(&self, amount_consumed: u64) -> u64 {
        if amount_consumed > self.remaining_capacity {
            abort_message(&format!("Insufficient {} capacity", self.resource().name()));
        }

        self.curve()
            .pos_from_remaining_capacity(self.remaining_capacity)
            .cost_of(amount_consumed)
    }

    fn refund_of(&self, amount_freed: u64) -> u64 {
        let gross = self
            .curve()
            .pos_from_remaining_capacity(self.remaining_capacity)
            .refund_of(amount_freed);
        let fee = (gross as u128 * self.fee_ppm as u128 / PPM) as u64;
        gross - fee
    }

    pub fn initialize(resource: ResourceType, max_capacity: u64, curve_d: u64, fee_ppm: u32) {
        // Since reducing the reserve (burning) is supported, we can initialize
        //   the reserve now at u64::MAX and then reduce it later (if needed) when
        //   the billing token's supply is known.
        let max_reserve = u64::MAX;

        assert!(fee_ppm <= PPM as u32, "fee_ppm must be <= 1,000,000");
        check_curve_params(max_reserve, max_capacity, curve_d);

        let id = resource.as_id();
        let table = CapacityPricingTable::read_write();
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
                fee_ppm,
            })
            .unwrap();
    }

    pub fn get(resource: ResourceType) -> Option<Self> {
        let id = resource.as_id();
        CapacityPricingTable::read().get_index_pk().get(&id)
    }

    pub fn get_assert(resource: ResourceType) -> Self {
        Self::get(resource).expect("Capacity pricing not initialized")
    }

    /// Live reserve-token balance held in the relay's escrow
    fn actual_relay_balance(&self) -> u64 {
        match BillingConfig::get() {
            Some(config) => fuel::balance(config.token, fuel::relay(self.resource())),
            None => 0,
        }
    }

    /// Signed relay discrepancy: the required reserve minus the actual relay
    /// balance.
    ///
    /// Returns a positive value if there is a shortfall (tokens owed to the relay),
    /// or returns a negative value if there is an excess (tokens beyond what the
    /// curve expects).
    pub(crate) fn relay_net(&self) -> i128 {
        self.required_reserve() as i128 - self.actual_relay_balance() as i128
    }

    pub fn get_cost(&self, amount_consumed: u64) -> Quantity {
        Quantity::new(self.cost_of(amount_consumed))
    }

    pub fn refund_quote(&self, amount_freed: u64) -> Quantity {
        Quantity::new(self.refund_of(amount_freed))
    }

    pub fn consume(&self, amount_consumed: u64) -> u64 {
        let resource = self.resource();
        let mut cost = 0u64;
        Self::update(resource, |p| {
            assert!(
                amount_consumed <= p.remaining_capacity,
                "Insufficient {} capacity",
                resource.name(),
            );
            cost = p
                .curve()
                .pos_from_remaining_capacity(p.remaining_capacity)
                .cost_of(amount_consumed);
            p.remaining_capacity -= amount_consumed;
        });
        cost
    }

    pub fn free(&self, amount_freed: u64) -> (u64, u64) {
        let resource = self.resource();
        let mut gross_refund = 0u64;
        let mut fee_ppm_val = 0u32;
        Self::update(resource, |p| {
            let consumed = p.max_capacity - p.remaining_capacity;

            // This should not be possible since preallocated bytes are "consumed"
            // in `init`, every byte should be accounted for on the curve.
            assert!(
                amount_freed <= consumed,
                "freed more disk than was consumed",
            );

            gross_refund = p
                .curve()
                .pos_from_remaining_capacity(p.remaining_capacity)
                .refund_of(amount_freed);
            p.remaining_capacity += amount_freed;
            fee_ppm_val = p.fee_ppm;
        });

        let fee = (gross_refund as u128 * fee_ppm_val as u128 / PPM) as u64;
        let refund = gross_refund - fee;
        (refund, fee)
    }

    pub fn set_capacity(&self, new_max_capacity: u64) {
        assert!(
            new_max_capacity >= self.max_capacity,
            "Capacity can only increase",
        );
        check_curve_params(self.max_reserve, new_max_capacity, self.curve_d);
        let delta = new_max_capacity - self.max_capacity;
        if delta > 0 {
            self.increase_capacity(delta);
        }
    }

    fn increase_capacity(&self, delta_bytes: u64) {
        assert!(delta_bytes > 0, "invalid capacity increase");

        Self::update(self.resource(), |p| {
            let old_reserve = p.required_reserve();

            p.max_capacity += delta_bytes;
            p.remaining_capacity += delta_bytes;

            assert!(
                p.required_reserve() <= old_reserve,
                "required reserve rose after capacity increase",
            );
        });
    }

    pub fn reduce_reserve_budget(&self, delta_supply: u64) {
        assert!(delta_supply > 0, "invalid reserve budget decrease");
        let new_max_reserve = self
            .max_reserve
            .checked_sub(delta_supply)
            .expect("reserve budget decrease exceeds max_reserve");
        check_curve_params(new_max_reserve, self.max_capacity, self.curve_d);

        let mut to_remove = 0u64;
        Self::update(self.resource(), |p| {
            let old_reserve = p.required_reserve();

            p.max_reserve -= delta_supply;

            // ceil so pool requires >= ideal reserve, meaning we remove less
            to_remove = old_reserve.saturating_sub(p.required_reserve());
        });

        let consumed = self.max_capacity - self.remaining_capacity;
        assert!(
            consumed == 0 || to_remove > 0,
            "reserve budget decrease freed no reserves",
        );
    }

    /// Moves `delta` billing tokens between vserver's own balance and the relay's
    /// escrow (positive = into the relay, negative = out).
    pub(crate) fn settle_relay(resource: ResourceType, delta: i128) {
        let token = BillingConfig::get_assert().token;
        if delta == 0 {
            return;
        }

        // [DB WRITE] The first deposit opens the relay's escrow, which allocates;
        // nothing after it does (the escrow is kept when empty). It is attributed
        // to the system account because user billing is over by now.
        Transact::call().systemWrite(RELAY_OPEN_MAX_BYTES);
        if delta > 0 {
            fuel::transfer(token, fuel::own(), fuel::relay(resource), delta as u64);
        } else {
            fuel::transfer(token, fuel::relay(resource), fuel::own(), (-delta) as u64);
        }
        Transact::call().systemWrite(0);
    }

    /// Settles the relay drift using up to `available` tokens, returning the leftover.
    pub(crate) fn settle_drift(resource: ResourceType, available: u64) -> u64 {
        let drift = Self::get_assert(resource).relay_net();
        let available = available as i128;

        let (relay_move, remaining): (i128, i128) = if drift > 0 {
            let covered = drift.min(available);
            (covered, available - covered)
        } else {
            (drift, available - drift)
        };

        Self::settle_relay(resource, relay_move);
        remaining as u64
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
fn sys_token_precision() -> Precision {
    BillingConfig::get()
        .map(|_| BillingConfig::precision())
        .unwrap_or_else(|| Precision::new(0).unwrap())
}

fn sys_decimal(value: u64) -> Decimal {
    Decimal::new(Quantity::new(value), sys_token_precision())
}

#[ComplexObject]
impl CapacityPricing {
    /// Reserve tokens required by the current curve position, denominated in the billing token.
    pub async fn reserve(&self) -> Decimal {
        sys_decimal(self.required_reserve())
    }

    /// Max reserve tokens that may be sold into the relay, denominated in the billing token.
    pub async fn max_reserve(&self) -> Decimal {
        sys_decimal(self.max_reserve)
    }

    /// Spot price, denominated in the billing token.
    pub async fn spot_price(&self) -> Decimal {
        let price = self
            .curve()
            .pos_from_remaining_capacity(self.remaining_capacity)
            .spot_price();
        sys_decimal(price)
    }

    pub async fn utilization_pct(&self) -> String {
        let ppm = self.utilization_ppm() as u64;
        Decimal::new(ppm.into(), Precision::new(4).unwrap()).to_string()
    }

    pub async fn fee_pct(&self) -> String {
        let ppm = self.fee_ppm as u64;
        Decimal::new(ppm.into(), Precision::new(4).unwrap()).to_string()
    }

    /// Reserve tokens owed to the relay but not yet deposited,
    /// denominated in the billing token.
    pub async fn relay_shortfall(&self) -> Decimal {
        sys_decimal(self.relay_net().max(0) as u64)
    }

    /// Reserve tokens in the relay beyond what the curve expects,
    /// denominated in the billing token.
    pub async fn relay_excess(&self) -> Decimal {
        sys_decimal((-self.relay_net()).max(0) as u64)
    }
}
