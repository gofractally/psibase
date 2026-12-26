#pragma once

#include <psibase/psibase.hpp>

// This service and its Rust sibling share the same public action signatures,
// PSSZ record order, dynamic data bounds, table numbers and secondary indexes.
// The query service and client can therefore read a ledger written by either.
namespace UserService
{
   using u8      = std::uint8_t;
   using u32     = std::uint32_t;
   using u64     = std::uint64_t;
   using Account = psibase::AccountNumber;

   struct Price
   {
      u32 token;
      u64 amount;
   };
   PSIO_REFLECT(Price, token, amount)
   using Prices = std::vector<Price>;

   struct Event
   {
      u64         id;
      Account     organizer;
      std::string title, venue, zone;
      u32         starts, ends, sale, capacity, issued;
      u64         revision;
      Prices      prices;
   };
   PSIO_REFLECT(Event, id, organizer, attr(title, utf8), attr(venue, utf8), attr(zone, utf8),
                starts, ends, sale, capacity, issued, revision, prices, maxDynamicData(640))

   struct Ticket
   {
      u32                     id;
      u64                     event;
      u32                     serial;
      Account                 owner;
      std::optional<Account>  offered;
      u64                     revision;
      std::vector<u8>         key, context;
      u32                     used;
   };
   PSIO_REFLECT(Ticket, id, event, serial, owner, offered, revision, key, context, used, maxDynamicData(128))

   struct Listing
   {
      u32     id;
      u64     event;
      Account seller;
      u64     revision;
      Prices  prices;
   };
   PSIO_REFLECT(Listing, id, event, seller, revision, prices, maxDynamicData(128))

   struct Receipt
   {
      u64     event;
      u32     id;
      Account usher;
      u64     scan;
      u32     used, block;
   };
   PSIO_REFLECT(Receipt, event, id, usher, scan, used, block)

   struct EventRow
   {
      u64     id;
      Account organizer;
      Event   data;
      u32     admitted;
   };
   PSIO_REFLECT(EventRow, id, organizer, data, admitted)
   using EventTable = psibase::Table<EventRow, &EventRow::id,
       psibase::CompositeKey<&EventRow::organizer, &EventRow::id>{}>;

   struct BrochureRow
   {
      u64         event, revision;
      std::string markdown;
   };
   PSIO_REFLECT(BrochureRow, event, revision, attr(markdown, utf8))
   using BrochureTable = psibase::Table<BrochureRow,
       psibase::CompositeKey<&BrochureRow::event, &BrochureRow::revision>{}>;

   struct TicketRow
   {
      u32     id;
      Account owner, recipient;
      Ticket  data;
   };
   PSIO_REFLECT(TicketRow, id, owner, recipient, data)
   using TicketTable = psibase::Table<TicketRow, &TicketRow::id,
       psibase::CompositeKey<&TicketRow::owner, &TicketRow::id>{},
       psibase::CompositeKey<&TicketRow::recipient, &TicketRow::id>{}>;

   struct ListingRow
   {
      u32     id;
      Listing data;
   };
   PSIO_REFLECT(ListingRow, id, data)
   using ListingTable = psibase::Table<ListingRow, &ListingRow::id>;

   struct UsherRow
   {
      u64     event;
      Account account, organizer;
   };
   PSIO_REFLECT(UsherRow, event, account, organizer)
   using UsherTable = psibase::Table<UsherRow,
       psibase::CompositeKey<&UsherRow::event, &UsherRow::account>{},
       psibase::CompositeKey<&UsherRow::organizer, &UsherRow::event, &UsherRow::account>{},
       psibase::CompositeKey<&UsherRow::account, &UsherRow::event>{}>;

   struct ReceiptRow
   {
      u32     id;
      Receipt data;
   };
   PSIO_REFLECT(ReceiptRow, id, data)
   using ReceiptTable = psibase::Table<ReceiptRow, &ReceiptRow::id>;

   struct SequenceRow { u64 latest; };
   PSIO_REFLECT(SequenceRow, latest)
   using SequenceTable = psibase::Table<SequenceRow, psibase::SingletonKey{}>;

   class Tickets : public psibase::Service
   {
     public:
      static constexpr auto service = Account("tickets");
      using Tables = psibase::ServiceTables<EventTable, BrochureTable, TicketTable,
                                            ListingTable, UsherTable, ReceiptTable, SequenceTable>;

      void init();
      u64  create(std::string title, std::string venue, std::string zone,
                  u32 starts, u32 ends, u32 sale, u32 capacity, Prices prices, std::string brochure);
      void assign(u64 event, Account account, bool active);
      void open(u32 token);
      void buy(u64 event, u32 id, u64 revision, bool resale, u32 token, u64 amount);
      void list(u32 id, Prices prices);
      void nftMoved(u32 nft_id, u8 what, Account from, Account to);
      void bind(u32 id, u64 revision, std::vector<u8> key);
      void consume(u64 event, u32 id, u32 issued, u64 scan);
   };
   PSIO_REFLECT(Tickets,
                method(init),
                method(create, attr(title, utf8), attr(venue, utf8), attr(zone, utf8),
                       starts, ends, sale, capacity, prices, attr(brochure, utf8)),
                method(assign, event, account, active),
                method(open, token),
                method(buy, event, id, revision, resale, token, amount),
                method(list, id, prices),
                method(nftMoved, nft_id, what, from, to),
                method(bind, id, revision, key),
                method(consume, event, id, issued, scan))
   PSIBASE_REFLECT_TABLES(Tickets, Tickets::Tables)
} // namespace UserService
