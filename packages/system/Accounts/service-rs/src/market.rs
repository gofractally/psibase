//! NameMarket runs at the point of issuance. Only Accounts can record a
//! purchase. The sender funds its own refundable deposit (kind 16).
use crate::tables::NameMarket;
use psibase::services::{
    accounts::NameQuote,
    token_types::Quantity,
    tokens::{self, Address, Terms, TransferFlags},
    transact,
};
use psibase::*;
use psibase_name_price as rule;

#[derive(
    Debug,
    Clone,
    Copy,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Band {
    start: u64,
    target: u32,
    period: u32,
    began: u32,
    sold: u32,
    price: u64,
}

impl Band {
    fn row(self) -> rule::Row {
        rule::Row {
            began: self.began,
            sold: self.sold,
            price: self.price,
        }
    }
}

fn now() -> u64 {
    seconds_of(transact::Wrapper::call().currentBlock().time)
        .ticks()
        .try_into()
        .expect("invalid name market time")
}
fn checked<T>(x: Result<T, rule::Error>) -> T {
    x.unwrap_or_else(|e| abort_message(e.text()))
}
fn market() -> Option<NameMarket> {
    kv_get(&handle(KvMode::Read), &()).expect("corrupt name schedule")
}
pub fn enabled() -> bool {
    market().is_some()
}

fn terms(m: &NameMarket) -> [rule::BandSettings; 8] {
    m.bands.map(|b| rule::BandSettings {
        start: b.start,
        target: b.target,
        period: b.period,
    })
}
fn settings(base: u64, bands: &[rule::BandSettings; 8]) -> rule::Settings<'_> {
    rule::Settings {
        base,
        bands,
        ..rule::DEFAULT_SETTINGS
    }
}

pub fn open(token: u32, base: u64, starts: Vec<u64>, targets: Vec<u32>, periods: Vec<u32>) {
    assert!(!enabled(), "name market already active");
    assert!(
        token != 0 && starts.len() == 8 && targets.len() == 8 && periods.len() == 8,
        "expected one schedule per name length"
    );
    let began = u32::try_from(now()).expect("invalid start time");
    let m = NameMarket {
        token,
        base,
        bands: std::array::from_fn(|i| Band {
            start: starts[i],
            price: starts[i],
            target: targets[i],
            period: periods[i],
            sold: 0,
            began,
        }),
    };
    checked(settings(base, &terms(&m)).check());
    let ledger = tokens::Wrapper::call();
    ledger.accept(token);
    ledger.setOffer(
        token,
        16u8.into(),
        Some(Terms::TRUSTEE_WITHDRAWS | Terms::BENEFICIARY_WITHDRAWS),
    );
    kv_put(&handle(KvMode::ReadWrite), &(), &m);
}

pub fn least() -> u64 {
    let Some(m) = market() else { return 0 };
    checked(rule::gift_least(
        &settings(m.base, &terms(&m)),
        m.bands[7].row(),
        now(),
    ))
}

fn index(name: &str) -> usize {
    assert!(
        is_account_name(name) && !name.is_empty() && !name.starts_with("x-"),
        "invalid primary name"
    );
    rule::DEFAULT_RULE.length_of(name.len()) - 1
}

pub fn quote(name: &str) -> NameQuote {
    let Some(m) = market() else {
        return NameQuote::default();
    };
    let bands = terms(&m);
    let s = settings(m.base, &bands);
    let when = now();
    let (q, _) = checked(rule::quote(&s, m.bands[index(name)].row(), name, when));
    NameQuote {
        token: m.token,
        price: q.total,
        base: q.base,
        until: q.until,
        leastGift: checked(rule::gift_least(&s, m.bands[7].row(), when)),
    }
}

pub fn buy(name: &str, most: u64) -> u64 {
    let mut m = market().expect("name market is closed");
    let i = index(name);
    let (q, after) = checked(rule::buy(
        &settings(m.base, &terms(&m)),
        m.bands[i].row(),
        name,
        now(),
        most,
    ));
    let row = &mut m.bands[i];
    row.began = after.began;
    row.sold = after.sold;
    row.price = after.price;
    kv_put(&handle(KvMode::ReadWrite), &(), &m);
    let account = get_service();
    tokens::Wrapper::call().transfer(
        m.token,
        Address::held(account, get_sender(), 16u8),
        Address::own(account),
        Quantity { value: q.total },
        Memo::empty(),
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    );
    q.total
}

fn handle(mode: KvMode) -> KvHandle {
    KvHandle::new(
        DbId::Service,
        &psio::to_key(&(get_service(), 5u16, 0u8)),
        mode,
    )
}
