//! SDK adapters for tickets.cpp. All pointers refer to live borrowed data
//! in the same Wasm instance. Neither side retains pointers after return.
//! Keep these repr(C) records and extern declarations paired with tickets.hpp.
use super::tables::*;
use psibase::services::tokens::{Address, Kind, Terms, TransferFlags};
use psibase::services::{accounts, nft, tokens, transact};
use psibase::*;
use tickets_core::{self as model, TicketsUi, TICKETS};

extern "C" {
    pub(super) fn cpp_init();
    pub(super) fn cpp_create(event: &mut Event, text: &Brochure) -> u64;
    pub(super) fn cpp_assign(event: u64, usher: u64, active: bool);
    pub(super) fn cpp_open(token: u32);
    pub(super) fn cpp_buy(
        event: u64,
        id: u32,
        revision: u64,
        resale: bool,
        token: u32,
        amount: u64,
    );
    pub(super) fn cpp_list(id: u32, prices: &Prices);
    pub(super) fn cpp_nft_moved(id: u32, what: u32, from: u64, to: u64);
    pub(super) fn cpp_bind(id: u32, revision: u64, key: *const u8, size: u32);
    pub(super) fn cpp_consume(event: u64, id: u32, issued: u32, scan: u64);
    fn cpp_transaction(
        actions: *const ActionView,
        count: u32,
        buyer: u64,
        id: u32,
        token: u32,
        amount: u64,
        checkout: bool,
    ) -> bool;
}

#[repr(C)]
pub(super) struct Text {
    data: *const u8,
    size: u32,
}

impl Text {
    pub(super) fn from_str(value: &str) -> Self {
        Self {
            data: value.as_ptr(),
            size: value.len() as u32,
        }
    }

    fn read(&self) -> &str {
        // These spans are the strings kept alive by create() or C++ literals.
        let bytes = unsafe { std::slice::from_raw_parts(self.data, self.size as usize) };
        std::str::from_utf8(bytes).unwrap()
    }
}

#[repr(C)]
#[derive(Default)]
struct PriceView {
    amount: u64,
    token: u32,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Prices {
    entries: [PriceView; 8],
    count: u32,
}

impl Prices {
    pub(super) fn from_slice(input: &[model::Price]) -> Self {
        // Preserve the actual length so the ledger can reject oversized input.
        let mut result = Self {
            count: input.len() as u32,
            ..Default::default()
        };
        for (out, price) in result.entries.iter_mut().zip(input) {
            out.amount = price.amount;
            out.token = price.token;
        }
        result
    }

    fn decode(&self) -> Vec<model::Price> {
        self.entries[..self.count as usize]
            .iter()
            .map(|p| model::Price {
                amount: p.amount,
                token: p.token,
            })
            .collect()
    }
}

#[repr(C)]
#[derive(Default)]
pub(super) struct Event {
    pub id: u64,
    pub organizer: u64,
    pub revision: u64,
    pub starts: u32,
    pub ends: u32,
    pub sale: u32,
    pub capacity: u32,
    pub issued: u32,
    pub admitted: u32,
    pub prices: Prices,
}

#[repr(C)]
pub(super) struct Brochure {
    pub title: Text,
    pub venue: Text,
    pub zone: Text,
    pub markdown: Text,
}

#[repr(C)]
struct Ticket {
    event: u64,
    owner: u64,
    recipient: u64,
    revision: u64,
    id: u32,
    serial: u32,
    used: u32,
    offered: u32,
    key_size: u32,
    key: [u8; 32],
}

impl Ticket {
    fn context(&self) -> [u8; 32] {
        model::context(
            status().chainId,
            self.event,
            self.id,
            AccountNumber::new(self.owner),
            self.revision,
            self.key,
        )
    }
}

#[repr(C)]
struct Listing {
    event: u64,
    seller: u64,
    revision: u64,
    id: u32,
    prices: Prices,
}

#[repr(C)]
struct Nft {
    issuer: u64,
    owner: u64,
}

#[repr(C)]
struct Offer {
    creditor: u64,
    debitor: u64,
}

#[repr(C)]
#[derive(Default)]
struct ActionView {
    sender: u64,
    amount: u64,
    from_beneficiary: u64,
    to_trustee: u64,
    to_beneficiary: u64,
    tag: u64,
    kind: u32,
    id: u32,
    action_type: u32,
    current: u32,
}

const _: () = {
    use std::mem::size_of;
    assert!(size_of::<Prices>() == 136);
    assert!(size_of::<Event>() == 184);
    assert!(size_of::<Ticket>() == 88);
    assert!(size_of::<Listing>() == 168);
    assert!(size_of::<ActionView>() == 64);
};

fn status() -> StatusRow {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    kv_get::<StatusRow, _>(&native, &status_key())
        .unwrap()
        .unwrap()
}

#[no_mangle]
extern "C" fn tk_abort(data: *const u8, size: u32) -> ! {
    abort_message(Text { data, size }.read())
}

#[no_mangle]
extern "C" fn tk_nonblank(text: &Text) -> bool {
    !text.read().trim().is_empty()
}

#[no_mangle]
extern "C" fn tk_sender() -> u64 {
    get_sender().value
}
#[no_mangle]
extern "C" fn tk_issuer() -> u64 {
    TICKETS.value
}
#[no_mangle]
extern "C" fn tk_nft() -> u64 {
    nft::SERVICE.value
}
#[no_mangle]
extern "C" fn tk_now() -> u32 {
    status().current.time.ticks()
}

#[no_mangle]
extern "C" fn tk_latest() -> u64 {
    SequenceTable::read()
        .get_index_pk()
        .get(&())
        .map_or(0, |r| r.latest)
}

#[no_mangle]
extern "C" fn tk_set_latest(latest: u64) {
    SequenceTable::read_write()
        .put(&SequenceRow { latest })
        .unwrap();
}

#[no_mangle]
extern "C" fn tk_event(id: u64, out: &mut Event) -> bool {
    let Some(row) = EventTable::read().get_index_pk().get(&id) else {
        return false;
    };
    let e = row.data;
    *out = Event {
        id,
        organizer: e.organizer.value,
        revision: e.revision,
        starts: e.starts,
        ends: e.ends,
        sale: e.sale,
        capacity: e.capacity,
        issued: e.issued,
        admitted: row.admitted,
        prices: Prices::from_slice(&e.prices),
    };
    true
}

#[no_mangle]
extern "C" fn tk_insert_event(e: &Event, b: &Brochure) {
    let organizer = AccountNumber::new(e.organizer);
    let data = model::Event {
        id: e.id,
        organizer,
        revision: e.revision,
        title: b.title.read().to_owned(),
        venue: b.venue.read().to_owned(),
        zone: b.zone.read().to_owned(),
        starts: e.starts,
        ends: e.ends,
        sale: e.sale,
        capacity: e.capacity,
        issued: e.issued,
        prices: e.prices.decode(),
    };
    BrochureTable::read_write()
        .put(&BrochureRow {
            event: e.id,
            revision: e.revision,
            markdown: b.markdown.read().to_owned(),
        })
        .unwrap();
    EventTable::read_write()
        .put(&EventRow {
            id: e.id,
            organizer,
            data,
            admitted: e.admitted,
        })
        .unwrap();
}

#[no_mangle]
extern "C" fn tk_update_counts(e: &Event) {
    let table = EventTable::read_write();
    let mut row = table.get_index_pk().get(&e.id).unwrap();
    row.data.issued = e.issued;
    row.admitted = e.admitted;
    table.put(&row).unwrap();
}

#[no_mangle]
extern "C" fn tk_assigned(event: u64, account: u64) -> bool {
    UsherTable::read()
        .get_index_pk()
        .get(&(event, AccountNumber::new(account)))
        .is_some()
}

#[no_mangle]
extern "C" fn tk_account_exists(account: u64) -> bool {
    accounts::Wrapper::call()
        .getAccount(AccountNumber::new(account))
        .is_some()
}

#[no_mangle]
extern "C" fn tk_assign(event: u64, organizer: u64, usher: u64, active: bool) {
    let table = UsherTable::read_write();
    let account = AccountNumber::new(usher);
    if active {
        table
            .put(&UsherRow {
                event,
                account,
                organizer: AccountNumber::new(organizer),
            })
            .unwrap();
    } else {
        table.erase(&(event, account));
    }
}

#[no_mangle]
extern "C" fn tk_ticket(id: u32, out: &mut Ticket) -> bool {
    let Some(row) = TicketTable::read().get_index_pk().get(&id) else {
        return false;
    };
    let t = row.data;
    *out = Ticket {
        event: t.event,
        owner: t.owner.value,
        recipient: t.offered.unwrap_or_default().value,
        revision: t.revision,
        id,
        serial: t.serial,
        used: t.used,
        offered: t.offered.is_some() as u32,
        key_size: t.key.len() as u32,
        key: t.key.try_into().unwrap_or_default(),
    };
    true
}

#[no_mangle]
extern "C" fn tk_write(t: &Ticket) {
    let owner = AccountNumber::new(t.owner);
    let offered = (t.offered != 0).then(|| AccountNumber::new(t.recipient));
    let data = model::Ticket {
        id: t.id,
        event: t.event,
        owner,
        offered,
        serial: t.serial,
        revision: t.revision,
        used: t.used,
        key: t.key[..t.key_size as usize].to_vec(),
        context: if t.key_size == 32 {
            t.context().to_vec()
        } else {
            vec![]
        },
    };
    TicketTable::read_write()
        .put(&TicketRow {
            id: t.id,
            owner,
            recipient: offered.unwrap_or_default(),
            data,
        })
        .unwrap();
}

#[no_mangle]
extern "C" fn tk_erase(id: u32) {
    TicketTable::read_write().erase(&id);
}

#[no_mangle]
extern "C" fn tk_listing(id: u32, out: &mut Listing) -> bool {
    let Some(row) = ListingTable::read().get_index_pk().get(&id) else {
        return false;
    };
    let l = row.data;
    *out = Listing {
        id,
        event: l.event,
        seller: l.seller.value,
        revision: l.revision,
        prices: Prices::from_slice(&l.prices),
    };
    true
}

#[no_mangle]
extern "C" fn tk_write_listing(l: &Listing) {
    let data = model::Listing {
        id: l.id,
        event: l.event,
        seller: AccountNumber::new(l.seller),
        revision: l.revision,
        prices: l.prices.decode(),
    };
    ListingTable::read_write()
        .put(&ListingRow { id: l.id, data })
        .unwrap();
}

#[no_mangle]
extern "C" fn tk_erase_listing(id: u32) {
    ListingTable::read_write().erase(&id);
}

#[no_mangle]
extern "C" fn tk_receipt(event: u64, id: u32, usher: u64, scan: u64, used: u32) {
    let data = model::Receipt {
        event,
        id,
        usher: AccountNumber::new(usher),
        scan,
        used,
        block: status().current.blockNum,
    };
    ReceiptTable::read_write()
        .put(&ReceiptRow { id, data })
        .unwrap();
}

#[no_mangle]
extern "C" fn tk_emit_issued(e: &Event) {
    TicketsUi::Issued {
        event: e.id,
        revision: e.revision,
        issued: e.issued,
    }
    .emit_public();
}

#[no_mangle]
extern "C" fn tk_emit_event(id: u64) {
    let event = EventTable::read().get_index_pk().get(&id).unwrap().data;
    TicketsUi::Event { event }.emit_public();
}

#[no_mangle]
extern "C" fn tk_emit_stats(e: &Event) {
    let stats = model::Stats {
        event: e.id,
        admitted: e.admitted,
    };
    TicketsUi::Stats { stats }.emit(&[AccountNumber::new(e.organizer)]);
}

#[no_mangle]
extern "C" fn tk_emit_assigned(event: u64, organizer: u64, usher: u64, active: bool) {
    let account = AccountNumber::new(usher);
    let readers = [AccountNumber::new(organizer), account];
    TicketsUi::Assigned {
        usher: model::Usher { event, account },
        active,
    }
    .emit(&readers[..if organizer == usher { 1 } else { 2 }]);
}

#[no_mangle]
extern "C" fn tk_emit_ticket(t: &Ticket, reader: u64, incoming: bool) {
    let row = TicketTable::read().get_index_pk().get(&t.id).unwrap();
    let ticket = if incoming { row.incoming() } else { row.data };
    TicketsUi::Ticket { ticket }.emit(&[AccountNumber::new(reader)]);
}

#[no_mangle]
extern "C" fn tk_emit_changed(id: u32) {
    TicketsUi::Changed { id }.emit_public();
}

#[no_mangle]
extern "C" fn tk_emit_lost(id: u32, reader: u64) {
    TicketsUi::Lost { id }.emit(&[AccountNumber::new(reader)]);
}

#[no_mangle]
extern "C" fn tk_emit_listing(l: &Listing) {
    let listing = ListingTable::read().get_index_pk().get(&l.id).unwrap().data;
    TicketsUi::Listing { listing }.emit_public();
}

#[no_mangle]
extern "C" fn tk_emit_unlisted(id: u32) {
    TicketsUi::Unlisted { id }.emit_public();
}

#[no_mangle]
extern "C" fn tk_emit_admitted(id: u32) {
    let receipt = ReceiptTable::read().get_index_pk().get(&id).unwrap().data;
    let usher = receipt.usher;
    TicketsUi::Admitted { receipt }.emit(&[usher]);
}

#[no_mangle]
extern "C" fn tk_set_notify(mask: u32) {
    nft::Wrapper::call().setNotify(mask as u8);
}

#[no_mangle]
extern "C" fn tk_notify() -> u32 {
    u32::from(nft::Wrapper::call().getNotify(TICKETS))
}

#[no_mangle]
extern "C" fn tk_get_nft(id: u32, out: &mut Nft) -> bool {
    let Some(nft) = nft::Wrapper::call().getNft(id) else {
        return false;
    };
    *out = Nft {
        issuer: nft.issuer.value,
        owner: nft.owner.value,
    };
    true
}

#[no_mangle]
extern "C" fn tk_get_offer(id: u32, out: &mut Offer) -> bool {
    let Some(offer) = nft::Wrapper::call().getCredRecord(id) else {
        return false;
    };
    *out = Offer {
        creditor: offer.creditor.value,
        debitor: offer.debitor.value,
    };
    true
}

#[no_mangle]
extern "C" fn tk_mint(id: u32) {
    nft::Wrapper::call().mint(Some(id));
}
#[no_mangle]
extern "C" fn tk_debit(id: u32) {
    nft::Wrapper::call().debit(id, Memo::default());
}
#[no_mangle]
extern "C" fn tk_credit(id: u32, buyer: u64) {
    nft::Wrapper::call().credit(id, AccountNumber::new(buyer), Memo::default());
}

#[no_mangle]
extern "C" fn tk_token(token: u32, cancelled: &mut bool, proxies: &mut u32) -> bool {
    let Some(row) = tokens::Wrapper::call().getToken(token) else {
        return false;
    };
    *cancelled = row.cancelled != 0;
    *proxies = u32::from(row.proxies.0);
    true
}

#[no_mangle]
extern "C" fn tk_accept(token: u32) {
    tokens::Wrapper::call().accept(token);
}

#[no_mangle]
extern "C" fn tk_set_terms(token: u32) {
    tokens::Wrapper::call().setOffer(
        token,
        Kind::FIRST_FREE,
        Some(Terms(
            Terms::TRUSTEE_WITHDRAWS.0 | Terms::BENEFICIARY_WITHDRAWS.0,
        )),
    );
}

fn own(account: u64) -> Address {
    Address::own(AccountNumber::new(account))
}
fn held(account: u64) -> Address {
    Address::held(TICKETS, AccountNumber::new(account), Kind::FIRST_FREE)
}

#[no_mangle]
extern "C" fn tk_lands(token: u32, seller: u64) -> bool {
    tokens::Wrapper::call().canReceive(token, Address::own(TICKETS), own(seller))
        == tokens::RECEIVE_LANDS
}

#[no_mangle]
extern "C" fn tk_payment_lands(token: u32, buyer: u64, seller: u64) -> bool {
    tokens::Wrapper::call().canReceive(token, held(buyer), own(seller)) == tokens::RECEIVE_LANDS
}

#[no_mangle]
extern "C" fn tk_transfer(token: u32, amount: u64, buyer: u64, seller: u64) -> u64 {
    tokens::Wrapper::call()
        .transfer(
            token,
            held(buyer),
            own(seller),
            amount.into(),
            Memo::new("Tickets".into()).unwrap(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        )
        .value()
}

#[no_mangle]
extern "C" fn tk_escrow(token: u32, seller: u64, sequence: u64) -> bool {
    let waiting = Address::tagged(
        TICKETS,
        AccountNumber::new(seller),
        Kind::WAITING,
        tokens::Seq(sequence).tag(),
    );
    tokens::Wrapper::call().getEscrow(token, waiting).exists
}

// Decode typed service calls once and borrow the array for cpp_transaction.
// Keep unmatched actions in place so C++ can reason about adjacency.
#[no_mangle]
extern "C" fn tk_scan_actions(
    buyer: u64,
    id: u32,
    token: u32,
    amount: u64,
    checkout: bool,
) -> bool {
    let order = get_current_action();
    let tx = transact::Wrapper::call().getTransaction();
    let views: Vec<_> = tx
        .actions
        .iter()
        .map(|a| {
            let mut v = ActionView {
                sender: a.sender.value,
                current: (a == &order) as u32,
                ..Default::default()
            };
            if a.service == nft::SERVICE && a.method == MethodNumber::from("debit") {
                if let Ok(args) = psio::from_pssz::<nft::action_structs::debit>(&a.rawData) {
                    v.action_type = 2;
                    v.id = args.nftId;
                }
            } else if a.service == tokens::SERVICE && a.method == MethodNumber::from("transfer") {
                if let Ok(args) = psio::from_pssz::<tokens::action_structs::transfer>(&a.rawData) {
                    v.action_type = 1;
                    v.id = args.token_id;
                    v.amount = args.amount.value;
                    v.from_beneficiary = args.from.beneficiary.value;
                    v.to_trustee = args.to.trustee.value;
                    v.to_beneficiary = args.to.beneficiary.value;
                    v.tag = args.to.tag.0;
                    v.kind = u32::from(args.to.kind.0);
                }
            }
            v
        })
        .collect();
    unsafe {
        cpp_transaction(
            views.as_ptr(),
            views.len() as u32,
            buyer,
            id,
            token,
            amount,
            checkout,
        )
    }
}

#[no_mangle]
extern "C" fn tk_has_claim(t: &Ticket, issued: u32) -> bool {
    let message = model::statement(t.context(), issued);
    let claim = [t.key, message].concat();
    transact::Wrapper::call()
        .getTransaction()
        .claims
        .iter()
        .any(|c| c.service == model::VERIFY_TKT && c.rawData == claim)
}
