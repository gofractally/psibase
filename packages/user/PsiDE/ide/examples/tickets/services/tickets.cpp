// The C++20 Tickets ledger. These actions are reached via the exact same
// Psibase dispatch, table layouts and UI event types as tickets.rs.
#include "tickets.hpp"

namespace tickets {

template <unsigned N>
static void require(bool ok, const char (&why)[N]) {
    if (!ok) tk_abort(why, N - 1);
}

enum Movement : u32 { Offered = 1, TakenBack = 2, Taken = 4, Burned = 8 };
constexpr u32 All = Offered | TakenBack | Taken | Burned;
constexpr u32 TransferProxy = 1, ReadProxy = 8, FirstFree = 16;

// Use out parameters for the large quote records. The SDK's Wasm clang
// has a limited stack when copying nested aggregates by value.
static void event_row(u64 id, Event& e) {
    __builtin_memset(&e, 0, sizeof e);
    require(tk_event(id, e), "unknown event");
}

static Ticket ticket(u32 id) {
    Ticket t{};
    require(tk_ticket(id, t), "unknown ticket");
    return t;
}

static void check_owner(const Ticket& t, Account owner, bool listed) {
    require(!t.used, "already used");
    Nft nft{};
    require(tk_get_nft(t.id, nft), "missing NFT");
    require(nft.issuer == tk_issuer() && nft.owner == owner && t.owner == owner,
            "not the ticket owner");
    Offer pending{};
    bool offered = tk_get_offer(t.id, pending);
    require(bool(t.offered) == listed && offered == listed &&
                (!listed || (t.recipient == tk_issuer() && pending.creditor == owner &&
                             pending.debitor == tk_issuer())),
            "ticket offer changed");
}

static u64 bump(u64 value) {
    require(value != ~u64(0), "revision exhausted");
    return value + 1;
}

static void change(Ticket& t, bool clear) {
    t.revision = bump(t.revision);
    if (clear) t.keySize = 0;
    // The SDK derives the signed context from the new revision and key
    // when encoding this row and each private notice.
}

static void save(const Ticket& t) {
    tk_write(t);
    if (t.owner != tk_issuer()) tk_emit_ticket(t, t.owner, false);
    if (t.offered && t.recipient != tk_issuer()) tk_emit_ticket(t, t.recipient, true);
    tk_emit_changed(t.id);
}

static void check_token(u32 token) {
    bool cancelled = false;
    u32 proxies = 0;
    require(tk_token(token, cancelled, proxies), "token not found");
    require(!cancelled, "cancelled token");
    require((proxies & (TransferProxy | ReadProxy)) == 0,
            "this token uses external settlement");
}

static void check_prices(const Prices& prices) {
    require(prices.count && prices.count <= 8, "choose one to eight tokens");
    for (u32 i = 0; i < prices.count; ++i) {
        const auto& p = prices.entries[i];
        bool valid = p.amount > 0;
        for (u32 j = 0; j < i; ++j)
            if (p.token == prices.entries[j].token) valid = false;
        require(valid, "invalid or duplicate price");
        check_token(p.token);
        require(tk_lands(p.token, tk_sender()),
                "In Wallet, enable automatic payments for every sale token before publishing");
    }
}

/// @action init
/// @brief Register for all NFT movement notifications without resetting the ticket ledger.
/// @auth Only the tickets service account may initialize or renew this policy.
extern "C" void cpp_init() {
    require(tk_sender() == tk_issuer(), "only Tickets may initialize");
    tk_set_notify(All);
}

/// @action create
/// @brief Publish a fixed-capacity event with an immutable Markdown brochure.
/// @param title Event name, up to 120 UTF-8 bytes.
/// @param venue Location or address, up to 240 UTF-8 bytes.
/// @param zone Display time zone, up to 64 UTF-8 bytes.
/// @param starts First second when ushers may admit guests.
/// @label starts UnixSeconds
/// @param ends First second when sales and admission are closed. Must be after starts.
/// @label ends UnixSeconds
/// @param sale First second when sales are open. Must be at or before starts.
/// @label sale UnixSeconds
/// @param capacity Maximum number of tickets to issue. Must be positive.
/// @param prices One to eight positive prices in distinct tokens, each in the token's smallest units.
/// @param brochure Event details in Markdown, up to 7,168 UTF-8 bytes.
/// @auth Any account that accepts immediate payment in each listed token may organize the event.
/// @return The new event ID.
/// @emits Event publicly and initial Stats privately to the organizer.
extern "C" u64 cpp_create(Event& e, const Brochure& b) {
    require(b.title.size <= 120 && tk_nonblank(b.title), "invalid event name");
    require(b.venue.size <= 240 && tk_nonblank(b.venue), "invalid venue");
    require(b.zone.size <= 64 && tk_nonblank(b.zone), "invalid time zone");
    require(b.markdown.size <= 7168, "brochure too long");
    require(e.capacity && e.sale <= e.starts && e.starts < e.ends && e.ends > tk_now(),
            "invalid event dates or capacity");
    check_prices(e.prices);
    require(tk_notify() == All, "ticket policy not installed");
    e.organizer = tk_sender();
    e.id = bump(tk_latest());
    e.revision = 1;
    e.issued = e.admitted = 0;
    tk_set_latest(e.id);
    tk_insert_event(e, b);
    tk_emit_event(e.id);
    tk_emit_stats(e);
    return e.id;
}

/// @action assign
/// @brief Appoint an usher or revoke their authority to admit guests.
/// @param event Event whose usher roster will change.
/// @label event EventId
/// @param account Account to appoint or remove.
/// @param active True to appoint the usher, false to remove them.
/// @auth Only the event organizer may change the roster.
/// @emits Assigned to the organizer and affected account when the assignment changes.
extern "C" void cpp_assign(u64 event, Account usher, bool active) {
    Event e;
    event_row(event, e);
    const Account organizer = e.organizer;
    require(organizer == tk_sender(), "only the organizer may assign ushers");
    if (tk_assigned(event, usher) == active) return;
    if (active) require(tk_account_exists(usher), "unknown usher account");
    tk_assign(event, organizer, usher, active);
    tk_emit_assigned(event, organizer, usher, active);
}

/// @action open
/// @brief Prepare a Wallet deposit for checkout. The buyer can withdraw an unused deposit.
/// @param token Payment token for the deposit.
/// @label token TokenId
/// @auth Anyone may prepare a supported token for checkout.
extern "C" void cpp_open(u32 token) {
    check_token(token);
    tk_accept(token);
    tk_set_terms(token);
}

static void pay(u32 token, u64 amount, Account buyer, Account seller) {
    check_token(token);
    require(tk_payment_lands(token, buyer, seller),
            "seller must allow immediate payment in this token");
    const auto seq = tk_transfer(token, amount, buyer, seller);
    require(seq != 0, "unconfirmed payment");
    require(!tk_escrow(token, seller, seq), "payment waiting");
}

// For a purchase, the Wallet transfer, current action and NFT debit must be
// adjacent in that order. Binding a new key only needs the matching debit.
extern "C" bool cpp_transaction(const Action* actions, u32 size, Account buyer,
                                u32 id, u32 token, u64 amount, bool checkout) {
    for (u32 i = 0; i < size; ++i) {
        const auto& take = actions[i];
        if (take.type != Action::Debit || take.sender != buyer || take.id != id) continue;
        if (!checkout) return true;
        if (i < 2 || !actions[i - 1].current) continue;
        const auto& pay = actions[i - 2];
        if (pay.type == Action::Transfer && pay.sender == buyer && pay.id == token &&
            pay.amount == amount && pay.fromBeneficiary == buyer &&
            pay.toTrustee == tk_issuer() && pay.toBeneficiary == buyer &&
            pay.kind == FirstFree && pay.tag == 0) return true;
    }
    return false;
}

static void unlist(u32 id) {
    Listing listing;
    __builtin_memset(&listing, 0, sizeof listing);
    if (tk_listing(id, listing)) {
        tk_erase_listing(id);
        tk_emit_unlisted(id);
    }
}

/// @action buy
/// @brief Buy one newly issued ticket or settle a resale at the quoted price.
/// @param event Event for which the ticket is valid.
/// @label event EventId
/// @param id Available NFT ID to mint for a primary sale, or the listed NFT ID for a resale.
/// @label id NftId
/// @param revision Expected event revision for a primary sale or listing revision for a resale.
/// @param resale True to buy a listed ticket, false to buy from the organizer.
/// @param token One of the quoted payment tokens.
/// @label token TokenId
/// @param amount Exact quoted amount in the payment token's smallest units.
/// @auth The buyer must transfer funds immediately before this action and debit the NFT immediately after it in the same transaction.
/// @emits Event on issuance or Unlisted and Lost on resale, followed by ticket updates.
extern "C" void cpp_buy(u64 event, u32 id, u64 revision, bool resale, u32 token, u64 amount) {
    const Account buyer = tk_sender();
    Event e;
    event_row(event, e);
    const u32 now = tk_now();
    require(now >= e.sale && now < e.ends, "sales are closed");
    require(tk_scan_actions(buyer, id, token, amount, true),
            "checkout needs Wallet payment and NFT acceptance");

    Ticket t{};
    if (resale) {
        Listing l;
        __builtin_memset(&l, 0, sizeof l);
        require(tk_listing(id, l), "listing no longer available");
        t = ticket(id);
        require(l.event == event && t.event == event && l.revision == revision &&
                    t.revision == revision && l.prices.contains(token, amount),
                "resale terms changed");
        require(buyer != l.seller, "you already own this ticket");
        check_owner(t, l.seller, true);
        pay(token, amount, buyer, l.seller);
        tk_debit(id);
        unlist(id);
        tk_emit_lost(id, l.seller);
        t.owner = tk_issuer();
        change(t, true);
    } else {
        require(e.revision == revision && e.prices.contains(token, amount), "sale terms changed");
        require(e.issued < e.capacity, "sold out");
        pay(token, amount, buyer, e.organizer);
        tk_mint(id);
        ++e.issued;
        tk_update_counts(e);
        tk_emit_event(event);
        t.id = id;
        t.event = event;
        t.serial = e.issued;
        t.owner = tk_issuer();
        t.revision = 1;
    }
    tk_credit(id, buyer);
    t.offered = true;
    t.recipient = buyer;
    change(t, true);
    save(t);
}

/// @action list
/// @brief Publish a resale quote. The seller keeps ownership until settlement and can withdraw the NFT to cancel.
/// @param id Unused ticket NFT already offered to the tickets account.
/// @label id NftId
/// @param prices One to eight positive prices in distinct tokens, each in the token's smallest units.
/// @auth Only the NFT owner may list the ticket and must accept immediate payment in each listed token.
/// @emits Listing and Changed publicly and Ticket privately to the seller.
extern "C" void cpp_list(u32 id, const Prices& prices) {
    Ticket t = ticket(id);
    const Account seller = tk_sender();
    check_owner(t, seller, true);
    Event e;
    event_row(t.event, e);
    require(tk_now() < e.ends, "event ended");
    check_prices(prices);
    change(t, false);
    Listing listing;
    listing.event = t.event;
    listing.seller = seller;
    listing.revision = t.revision;
    listing.id = id;
    listing.prices = prices;
    tk_write_listing(listing);
    save(t);
    tk_emit_listing(listing);
}

// Called synchronously by NFT. Any refusal aborts the movement too.
/// @action nftMoved
/// @brief Apply an NFT movement to the ticket ledger. A rejected callback rolls back the movement.
/// @param nft_id Ticket NFT that moved.
/// @label nft_id NftId
/// @param what Movement flag. Use 1 for offered, 2 for withdrawn, 4 for accepted or 8 for burned.
/// @label what NftMovement
/// @param from Owner immediately before the movement.
/// @param to Recipient of the offer or transfer, or the empty account for a burn.
/// @auth Only the nft service may report a movement. Used tickets cannot move.
/// @emits Changed publicly and private Ticket or Lost notices to affected accounts.
extern "C" void cpp_nft_moved(u32 id, u32 what, Account from, Account to) {
    require(tk_sender() == tk_nft(), "only nft may report movement");
    Ticket t = ticket(id);
    require(!t.used, "used tickets cannot move");
    require(t.owner == from, "ticket owner changed");
    switch (what) {
        case Offered:
            require(!t.offered, "ticket already offered");
            t.offered = true;
            t.recipient = to;
            break;
        case TakenBack:
            require(t.offered && t.recipient == to, "different offer");
            t.offered = false;
            unlist(id);
            if (to != tk_issuer()) tk_emit_lost(id, to);
            break;
        case Taken:
            require(t.offered && t.recipient == to, "different recipient");
            if (from != tk_issuer()) tk_emit_lost(id, from);
            unlist(id);
            t.offered = false;
            t.owner = to;
            break;
        case Burned:
            tk_erase(id);
            tk_emit_lost(id, from);
            tk_emit_changed(id);
            return;
        default:
            require(false, "invalid NFT movement");
    }
    change(t, what == Taken);
    save(t);
}

/// @action bind
/// @brief Register, replace or clear the device key commitment for admission.
/// @param id Unused ticket NFT without an outstanding offer.
/// @label id NftId
/// @param revision Current ticket revision. Zero is allowed only for an unbound ticket accepted in this transaction.
/// @param key SHA-256 digest of the compressed admission public key, exactly 32 bytes. Send an empty value to clear it.
/// @auth Only the current ticket owner may change the binding.
/// @emits Ticket privately to the owner and Changed publicly.
extern "C" void cpp_bind(u32 id, u64 revision, const u8* key, u32 size) {
    require(size == 0 || size == 32, "invalid ticket key commitment");
    Ticket t = ticket(id);
    check_owner(t, tk_sender(), false);
    const bool acquired = !revision && !t.keySize && size &&
                          tk_scan_actions(tk_sender(), id, 0, 0, false);
    require(revision == t.revision || acquired, "ticket revision changed");
    for (u32 i = 0; i < size; ++i) t.key[i] = key[i];
    t.keySize = size;
    change(t, false);
    save(t);
}

/// @action consume
/// @brief Admit the holder once using the current ticket binding and a signed presentation verified by verify-tkt.
/// @param event Event where the usher is checking admission.
/// @label event EventId
/// @param id Ticket NFT presented by the holder.
/// @label id NftId
/// @param issued Signed issue time. The code expires after 60 seconds and may be up to 5 seconds ahead of chain time.
/// @label issued UnixSeconds
/// @param scan Nonzero scan ID used to match the admission receipt.
/// @label scan ScanId
/// @auth An assigned usher must submit the matching claim and proof during the event's entry window.
/// @emits Admitted to the usher, Stats to the organizer, Ticket to the owner and Changed publicly.
extern "C" void cpp_consume(u64 event, u32 id, u32 issued, u64 scan) {
    const auto usher = tk_sender();
    require(scan, "missing scan id");
    require(tk_assigned(event, usher), "usher not assigned");
    Event e;
    event_row(event, e);
    const u32 now = tk_now();
    require(now >= e.starts && now < e.ends, "outside entry window");
    Ticket t = ticket(id);
    require(t.event == event, "wrong event");
    check_owner(t, t.owner, false);
    Listing listing;
    __builtin_memset(&listing, 0, sizeof listing);
    require(!tk_listing(id, listing), "ticket listed");
    require(t.keySize == 32, "ticket not prepared");
    // Use 64-bit arithmetic even at the last representable Unix second.
    require(u64(now) + 5 >= issued && now < u64(issued) + 60, "code expired or clock ahead");
    require(tk_has_claim(t, issued), "invalid entry code");
    tk_receipt(event, id, usher, scan, now);
    t.used = now;
    change(t, true);
    save(t);
    require(e.admitted != ~u32(0), "admission count overflow");
    ++e.admitted;
    tk_update_counts(e);
    tk_emit_stats(e);
    tk_emit_admitted(id);
}
} // namespace tickets
