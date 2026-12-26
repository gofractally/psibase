#include "tickets.hpp"

#include <psibase/crypto.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Nft.hpp>
#include <services/user/Tokens.hpp>

// The published Tickets interface must match exactly. Check only the methods
// we use on dependency accounts so they can add actions independently.
#include <generated/services/user/Accounts.hpp>
#include <generated/services/user/Nft.hpp>
#include <generated/services/user/Tickets.hpp>
#include <generated/services/user/Tokens.hpp>
#include <generated/services/user/Transact.hpp>
static_assert(pside::interfaces::tickets::matches<UserService::Tickets>());
static_assert(pside::interfaces::accounts::matches_required<
              SystemService::Accounts, "getAccount">());
static_assert(pside::interfaces::nft::matches_required<
              UserService::Nft, "credit", "debit", "getCredRecord", "getNft", "getNotify",
              "mint", "setNotify">());
static_assert(pside::interfaces::tokens::matches_required<
              UserService::Tokens, "accept", "canReceive", "getEscrow", "getToken", "setOffer",
              "transfer">());
static_assert(pside::interfaces::transact::matches_required<
              SystemService::Transact, "getTransaction">());

namespace UserService
{
   using namespace psibase;
   using SystemService::Accounts;
   using SystemService::Transact;

   namespace
   {
      constexpr auto issuer = Tickets::service;
      constexpr auto verify = Account("verify-tkt");
      enum Movement : u8 { Offered = 1, TakenBack = 2, Taken = 4, Burned = 8 };
      constexpr u8 all = Offered | TakenBack | Taken | Burned;

      // These bit numbers and the ordering of each payload are part of the
      // Tickets client protocol. Public invalidations deliberately carry no key.
      enum Notice : u64 {
         published = 1, updated = 2, lost = 4, listed = 8, unlisted = 16,
         assigned = 32, stats = 64, admitted = 128, changed = 256, issuance = 512
      };
      struct Usher { u64 event; Account account; };
      PSIO_REFLECT(Usher, event, account)
      struct Stats { u64 event; u32 admitted; };
      PSIO_REFLECT(Stats, event, admitted)
      struct Issued { u64 event, revision; u32 issued; };
      PSIO_REFLECT(Issued, event, revision, issued)
      struct Assignment { Usher usher; bool active; };
      PSIO_REFLECT(Assignment, usher, active)
      template <typename T>
      struct Data { T value; PSIO_REFLECT(Data, value) };

      template <typename T>
      void broadcast(Notice bit, const T& value)
      {
         emitPublicUiEvent(bit, psio::to_pssz(Data<T>{value}));
      }

      template <typename T>
      void notify(Notice bit, Account reader, const T& value)
      {
         emitUiEvent(bit, std::array{reader}, psio::to_pssz(Data<T>{value}));
      }

      StatusRow status()
      {
         return Native::tables(KvMode::read).open<StatusTable>().get({}).value();
      }

      u32 now() { return status().current.time.time_since_epoch().count(); }

      template <class T>
      auto table()
      {
         return Tickets::Tables{}.open<T>();
      }

      EventRow eventRow(u64 id)
      {
         auto row = table<EventTable>().get(id);
         check(row.has_value(), "unknown event");
         return std::move(*row);
      }

      Ticket ticket(u32 id)
      {
         auto row = table<TicketTable>().get(id);
         check(row.has_value(), "unknown ticket");
         return std::move(row->data);
      }

      void checkOwner(const Ticket& t, Account owner, std::optional<Account> offered)
      {
         check(!t.used, "already used");
         auto nft = to<Nft>().getNft(t.id);
         check(nft.has_value(), "missing NFT");
         check(nft->issuer == issuer && nft->owner == owner && t.owner == owner,
               "not the ticket owner");
         auto pending = to<Nft>().getCredRecord(t.id);
         check(t.offered == offered && pending.has_value() == offered.has_value() &&
                   (!pending || (pending->creditor == owner && pending->debitor == *offered)),
               "ticket offer changed");
      }

      u64 bump(u64 value)
      {
         check(value != ~u64{0}, "revision exhausted");
         return value + 1;
      }

      // The admission protocol signs this fixed-width little-endian message.
      // Wasm is little endian. Only these exact bytes go into the digest.
      Checksum256 context(const Ticket& t)
      {
         check(t.key.size() == 32, "ticket not prepared");
         std::array<u8, 100> data;
         auto chain = status().chainId;
         std::memcpy(data.data(), chain.data(), 32);
         std::memcpy(data.data() + 32, &issuer.value, 8);
         std::memcpy(data.data() + 40, &t.event, 8);
         std::memcpy(data.data() + 48, &t.id, 4);
         std::memcpy(data.data() + 52, &t.owner.value, 8);
         std::memcpy(data.data() + 60, &t.revision, 8);
         std::memcpy(data.data() + 68, t.key.data(), 32);
         return sha256(data.data(), data.size());
      }

      bool hasClaim(const Ticket& t, u32 issued)
      {
         std::array<u8, 52> data;
         std::memcpy(data.data(), "tickets/admit/v1", 16);
         std::memcpy(data.data() + 16, context(t).data(), 32);
         std::memcpy(data.data() + 48, &issued, 4);
         auto digest = sha256(data.data(), data.size());
         std::vector<char> claim(t.key.begin(), t.key.end());
         claim.insert(claim.end(), digest.begin(), digest.end());
         auto tx = to<Transact>().getTransaction();
         for (const auto& c : tx.claims)
            if (c.service == verify && c.rawData == claim) return true;
         return false;
      }

      void change(Ticket& t, bool clear)
      {
         t.revision = bump(t.revision);
         if (clear) t.key.clear();
         t.context.clear();
         if (!t.key.empty())
         {
            auto hash = context(t);
            t.context.assign(hash.begin(), hash.end());
         }
      }

      void save(const Ticket& t)
      {
         table<TicketTable>().put(TicketRow{t.id, t.owner, t.offered.value_or(Account{}), t});
         if (t.owner != issuer) notify(updated, t.owner, t);
         if (t.offered && *t.offered != issuer)
         {
            auto incoming = t;
            incoming.key.clear();
            incoming.context.clear();
            notify(updated, *t.offered, incoming);
         }
         broadcast(changed, t.id);
      }

      void checkToken(u32 token)
      {
         auto row = to<Tokens>().getToken(token);
         check(row.has_value(), "token not found");
         check(!row->cancelled, "cancelled token");
         auto proxies = Tokens::Proxies::transfer | Tokens::Proxies::read;
         check(!(row->proxies.value & proxies.value), "this token uses external settlement");
      }

      TokensAddress deposit(Account buyer)
      {
         return TokensAddress::held(issuer, buyer, Tokens::Kind::firstFree);
      }

      void checkPrices(const Prices& prices)
      {
         check(!prices.empty() && prices.size() <= 8, "choose one to eight tokens");
         for (auto it = prices.begin(); it != prices.end(); ++it)
         {
            check(it->amount && std::none_of(prices.begin(), it, [&](const Price& p) {
               return p.token == it->token;
            }), "invalid or duplicate price");
            checkToken(it->token);
            check(to<Tokens>().canReceive(it->token, TokensAddress::own(issuer),
                                          TokensAddress::own(getSender())) == Tokens::Receive::lands,
                  "In Wallet, enable automatic payments for every sale token before publishing");
         }
      }

      bool contains(const Prices& prices, u32 token, u64 amount)
      {
         return std::any_of(prices.begin(), prices.end(), [&](const Price& p) {
            return p.token == token && p.amount == amount;
         });
      }

      void pay(u32 token, u64 amount, Account buyer, Account seller)
      {
         checkToken(token);
         auto from = deposit(buyer);
         auto recipient = TokensAddress::own(seller);
         check(to<Tokens>().canReceive(token, from, recipient) == Tokens::Receive::lands,
               "seller must allow immediate payment in this token");
         auto seq = to<Tokens>().transfer(token, from, recipient, Quantity{amount}, Memo{"Tickets"},
                                          std::vector<u8>{}, Tokens::TransferFlags{}, Tokens::Terms{});
         check(seq.value != 0, "unconfirmed payment");
         auto waiting = TokensAddress::tagged(issuer, seller, Tokens::Kind::waiting, Tokens::Tag{seq.value});
         check(!to<Tokens>().getEscrow(token, waiting).exists, "payment waiting");
      }

      // Checkout is one transaction. Match the exact Wallet payment, this
      // action and the buyer's NFT debit, in order and with no intervening call.
      constexpr auto debit = psio::reflect<Nft>::find_method_index("debit");
      constexpr auto transfer = psio::reflect<Tokens>::find_method_index("transfer");
      using Debit = psio::reflect<Nft>::method_arg_tuple<debit>;
      using Transfer = psio::reflect<Tokens>::method_arg_tuple<transfer>;

      bool accepts(const Action& action, Account buyer, u32 id)
      {
         return action.sender == buyer && action.service == Nft::service &&
                action.method == MethodNumber("debit") &&
                psio::validate_method_args<Nft, debit>(action.rawData).ok() &&
                std::get<0>(psio::from_pssz<Debit>(psio::trusted{action.rawData})) == id;
      }

      bool checkout(Account buyer, u32 id, u32 token, u64 amount)
      {
         auto tx = to<Transact>().getTransaction();
         auto order = getCurrentAction();
         for (u32 i = 2; i < tx.actions.size(); ++i)
         {
            const auto& payment = tx.actions[i - 2];
            if (payment.sender != buyer || payment.service != Tokens::service ||
                payment.method != MethodNumber("transfer") || tx.actions[i - 1] != order ||
                !accepts(tx.actions[i], buyer, id) ||
                !psio::validate_method_args<Tokens, transfer>(payment.rawData).ok())
               continue;
            auto [currency, from, recipient, paid, memo, data, flags, terms] =
                psio::from_pssz<Transfer>(psio::trusted{payment.rawData});
            if (currency == token && paid.value == amount &&
                recipient == deposit(buyer) && from.beneficiary == buyer)
               return true;
         }
         return false;
      }

      void unlist(u32 id)
      {
         auto listings = table<ListingTable>();
         if (auto row = listings.get(id))
         {
            listings.remove(*row);
            broadcast(unlisted, id);
         }
      }

      // Match Rust str::trim for Unicode White_Space. This is called after
      // the dispatcher's UTF-8 validation of title, venue and zone.
      bool nonblank(std::string_view text)
      {
         rapidjson::MemoryStream in(text.data(), text.size());
         while (in.Tell() < text.size())
         {
            unsigned cp;
            if (!rapidjson::UTF8<>::Decode(in, &cp)) return false;
            if ((cp >= 9 && cp <= 13) || cp == 32 || cp == 0x85 || cp == 0xa0 ||
                cp == 0x1680 || (cp >= 0x2000 && cp <= 0x200a) || cp == 0x2028 ||
                cp == 0x2029 || cp == 0x202f || cp == 0x205f || cp == 0x3000) continue;
            return true;
         }
         return false;
      }
   } // namespace

   /// @action init
   /// @brief Register for all NFT movement notifications without resetting the ticket ledger.
   /// @auth Only the tickets service account may initialize or renew this policy.
   void Tickets::init()
   {
      check(getSender() == issuer, "only Tickets may initialize");
      to<Nft>().setNotify(all);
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
   u64 Tickets::create(std::string title, std::string venue, std::string zone, u32 starts,
                       u32 ends, u32 sale, u32 capacity, Prices prices, std::string brochure)
   {
      check(title.size() <= 120 && nonblank(title), "invalid event name");
      check(venue.size() <= 240 && nonblank(venue), "invalid venue");
      check(zone.size() <= 64 && nonblank(zone), "invalid time zone");
      check(brochure.size() <= 7168, "brochure too long");
      check(capacity && sale <= starts && starts < ends && ends > now(),
            "invalid event dates or capacity");
      checkPrices(prices);
      check(to<Nft>().getNotify(service) == all, "ticket policy not installed");
      const auto organizer = getSender();
      auto sequence = table<SequenceTable>();
      auto id = bump(sequence.get({}).value_or(SequenceRow{}).latest);
      sequence.put(SequenceRow{id});
      Event data{id, organizer, title, venue, zone, starts, ends, sale, capacity, 0, 1, prices};
      table<BrochureTable>().put(BrochureRow{id, 1, brochure});
      table<EventTable>().put(EventRow{id, organizer, data, 0});
      broadcast(published, data);
      notify(stats, organizer, Stats{id, 0});
      return id;
   }

   /// @action assign
   /// @brief Appoint an usher or revoke their authority to admit guests.
   /// @param event Event whose usher roster will change.
   /// @label event EventId
   /// @param account Account to appoint or remove.
   /// @param active True to appoint the usher, false to remove them.
   /// @auth Only the event organizer may change the roster.
   /// @emits Assigned to the organizer and affected account when the assignment changes.
   void Tickets::assign(u64 event, Account account, bool active)
   {
      auto organizer = eventRow(event).organizer;
      check(organizer == getSender(), "only the organizer may assign ushers");
      auto ushers = table<UsherTable>();
      auto row = ushers.get({event, account});
      if (row.has_value() == active) return;
      if (active)
      {
         check(to<Accounts>().getAccount(account).has_value(), "unknown usher account");
         ushers.put(UsherRow{event, account, organizer});
      }
      else ushers.remove(*row);
      std::array readers{organizer, account};
      emitUiEvent(assigned, std::span{readers}.first(organizer == account ? 1 : 2),
                  psio::to_pssz(Assignment{Usher{event, account}, active}));
   }

   /// @action open
   /// @brief Prepare a Wallet deposit for checkout. The buyer can withdraw an unused deposit.
   /// @param token Payment token for the deposit.
   /// @label token TokenId
   /// @auth Anyone may prepare a supported token for checkout.
   void Tickets::open(u32 token)
   {
      checkToken(token);
      to<Tokens>().accept(token);
      auto terms = Tokens::Terms::trusteeWithdraws | Tokens::Terms::beneficiaryWithdraws;
      to<Tokens>().setOffer(token, Tokens::Kind::firstFree, std::optional{terms});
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
   /// @emits Issued on a primary sale or Unlisted and Lost on resale, followed by ticket updates.
   void Tickets::buy(u64 event, u32 id, u64 revision, bool resale, u32 token, u64 amount)
   {
      auto buyer = getSender();
      auto row = eventRow(event);
      auto& e = row.data;
      auto time = now();
      check(time >= e.sale && time < e.ends, "sales are closed");
      check(checkout(buyer, id, token, amount), "checkout needs Wallet payment and NFT acceptance");
      Ticket t{};
      if (resale)
      {
         auto listing = table<ListingTable>().get(id);
         check(listing.has_value(), "listing no longer available");
         const auto& l = listing->data;
         t = ticket(id);
         check(l.event == event && t.event == event && l.revision == revision &&
               t.revision == revision && contains(l.prices, token, amount), "resale terms changed");
         check(buyer != l.seller, "you already own this ticket");
         checkOwner(t, l.seller, service);
         pay(token, amount, buyer, l.seller);
         to<Nft>().debit(id, Memo{});
         unlist(id);
         notify(lost, l.seller, id);
         t.owner = service;
         change(t, true);
      }
      else
      {
         check(e.revision == revision && contains(e.prices, token, amount), "sale terms changed");
         check(e.issued < e.capacity, "sold out");
         pay(token, amount, buyer, e.organizer);
         to<Nft>().mint(std::optional{id});
         ++e.issued;
         table<EventTable>().put(row);
         emitPublicUiEvent(issuance, psio::to_pssz(Issued{event, e.revision, e.issued}));
         t.id = id;
         t.event = event;
         t.serial = e.issued;
         t.owner = service;
         t.revision = 1;
      }
      to<Nft>().credit(id, buyer, Memo{});
      t.offered = buyer;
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
   void Tickets::list(u32 id, Prices prices)
   {
      auto t = ticket(id);
      auto seller = getSender();
      checkOwner(t, seller, service);
      check(now() < eventRow(t.event).data.ends, "event ended");
      checkPrices(prices);
      change(t, false);
      Listing listing{id, t.event, seller, t.revision, prices};
      table<ListingTable>().put(ListingRow{id, listing});
      save(t);
      broadcast(listed, listing);
   }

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
   void Tickets::nftMoved(u32 nft_id, u8 what, Account from, Account to)
   {
      check(getSender() == Nft::service, "only nft may report movement");
      auto id = nft_id;
      auto t = ticket(id);
      check(!t.used, "used tickets cannot move");
      check(t.owner == from, "ticket owner changed");
      switch (what)
      {
         case Offered:
            check(!t.offered, "ticket already offered");
            t.offered = to;
            break;
         case TakenBack:
            check(t.offered == to, "different offer");
            t.offered.reset();
            unlist(id);
            if (to != service) notify(lost, to, id);
            break;
         case Taken:
            check(t.offered == to, "different recipient");
            if (from != service) notify(lost, from, id);
            unlist(id);
            t.offered.reset();
            t.owner = to;
            break;
         case Burned:
            table<TicketTable>().erase(id);
            notify(lost, from, id);
            broadcast(changed, id);
            return;
         default: abortMessage("invalid NFT movement");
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
   void Tickets::bind(u32 id, u64 revision, std::vector<u8> key)
   {
      check(key.empty() || key.size() == 32, "invalid ticket key commitment");
      auto t = ticket(id);
      auto owner = getSender();
      checkOwner(t, owner, std::nullopt);
      bool acquired = false;
      if (!revision && t.key.empty() && !key.empty())
         for (const auto& act : to<Transact>().getTransaction().actions)
            if (accepts(act, owner, id)) acquired = true;
      check(revision == t.revision || acquired, "ticket revision changed");
      t.key = std::move(key);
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
   void Tickets::consume(u64 event, u32 id, u32 issued, u64 scan)
   {
      auto usher = getSender();
      check(scan, "missing scan id");
      check(table<UsherTable>().get({event, usher}).has_value(), "usher not assigned");
      auto row = eventRow(event);
      auto current = status().current;
      auto time = current.time.time_since_epoch().count();
      check(time >= row.data.starts && time < row.data.ends, "outside entry window");
      auto t = ticket(id);
      check(t.event == event, "wrong event");
      checkOwner(t, t.owner, std::nullopt);
      check(!table<ListingTable>().get(id), "ticket listed");
      check(t.key.size() == 32, "ticket not prepared");
      check(u64(time) + 5 >= issued && time < u64(issued) + 60, "code expired or clock ahead");
      check(hasClaim(t, issued), "invalid entry code");
      Receipt receipt{event, id, usher, scan, time, current.blockNum};
      table<ReceiptTable>().put(ReceiptRow{id, receipt});
      t.used = time;
      change(t, true);
      save(t);
      check(row.admitted != ~u32{0}, "admission count overflow");
      ++row.admitted;
      table<EventTable>().put(row);
      notify(stats, row.organizer, Stats{event, row.admitted});
      notify(admitted, usher, receipt);
   }
} // namespace UserService

PSIBASE_DISPATCH(UserService::Tickets)
