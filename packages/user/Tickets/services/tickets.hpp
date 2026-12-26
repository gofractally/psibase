#pragma once

// Typed interface to Psibase in tickets_host.rs. The SDK owns serialization,
// table indexes, contract calls and hash primitives. The ledger policy lives
// in tickets.cpp. All references here are borrowed for the current call.
namespace tickets {
using u8 = unsigned char;
using u32 = unsigned;
using u64 = unsigned long long;
using Account = u64;

struct Text {
    const char* data;
    u32 size;
};
struct Price {
    u64 amount;
    u32 token;
};
struct Prices {
    Price entries[8];
    u32 count;

    bool contains(u32 token, u64 amount) const {
        for (u32 i = 0; i < count && i < 8; ++i)
            if (entries[i].token == token && entries[i].amount == amount) return true;
        return false;
    }
};
struct Event {
    u64 id;
    Account organizer;
    u64 revision;
    u32 starts, ends, sale, capacity, issued, admitted;
    Prices prices;
};
struct Brochure {
    Text title, venue, zone, markdown;
};
struct Ticket {
    u64 event;
    Account owner, recipient;
    u64 revision;
    u32 id, serial, used, offered, keySize;
    u8 key[32];
};
struct Listing {
    u64 event;
    Account seller;
    u64 revision;
    u32 id;
    Prices prices;
};
struct Nft { Account issuer, owner; };
struct Offer { Account creditor, debitor; };

// The host decodes the current transaction once. A malformed transfer or
// debit is reported as Other, so it cannot satisfy a checkout.
struct Action {
    enum : u32 { Other, Transfer, Debit };
    Account sender;
    u64 amount;
    Account fromBeneficiary, toTrustee, toBeneficiary;
    u64 tag;
    u32 kind, id, type, current;
};
static_assert(sizeof(Prices) == 136 && sizeof(Event) == 184);
static_assert(sizeof(Ticket) == 88 && sizeof(Listing) == 168 && sizeof(Action) == 64);

extern "C" {
[[noreturn]] void tk_abort(const char* message, u32 size);
bool tk_nonblank(const Text&);
Account tk_sender();
Account tk_issuer();
Account tk_nft();
u32 tk_now();

u64 tk_latest();
void tk_set_latest(u64 id);
bool tk_event(u64 id, Event& out);
void tk_insert_event(const Event&, const Brochure&);
void tk_update_counts(const Event&);
bool tk_assigned(u64 event, Account);
bool tk_account_exists(Account);
void tk_assign(u64 event, Account organizer, Account usher, bool active);
bool tk_ticket(u32 id, Ticket& out);
void tk_write(const Ticket&);
void tk_erase(u32 id);
bool tk_listing(u32 id, Listing& out);
void tk_write_listing(const Listing&);
void tk_erase_listing(u32 id);
void tk_receipt(u64 event, u32 id, Account usher, u64 scan, u32 used);

void tk_emit_event(u64 id);
void tk_emit_issued(const Event&);
void tk_emit_stats(const Event&);
void tk_emit_assigned(u64 event, Account organizer, Account usher, bool active);
void tk_emit_ticket(const Ticket&, Account reader, bool incoming);
void tk_emit_changed(u32 id);
void tk_emit_lost(u32 id, Account reader);
void tk_emit_listing(const Listing&);
void tk_emit_unlisted(u32 id);
void tk_emit_admitted(u32 id);

void tk_set_notify(u32 mask);
u32 tk_notify();
bool tk_get_nft(u32 id, Nft& out);
bool tk_get_offer(u32 id, Offer& out);
void tk_mint(u32 id);
void tk_debit(u32 id);
void tk_credit(u32 id, Account buyer);

bool tk_token(u32 token, bool& cancelled, u32& proxies);
void tk_accept(u32 token);
void tk_set_terms(u32 token);
bool tk_lands(u32 token, Account seller);
bool tk_payment_lands(u32 token, Account buyer, Account seller);
u64 tk_transfer(u32 token, u64 amount, Account buyer, Account seller);
bool tk_escrow(u32 token, Account seller, u64 sequence);
bool tk_scan_actions(Account buyer, u32 id, u32 token, u64 amount, bool checkout);
bool tk_has_claim(const Ticket&, u32 issued);
}
} // namespace tickets
