#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/db.hpp>
#include <psio/reflect.hpp>
#include <services/user/EventsTables.hpp>

namespace UserService
{

   /// The `events` service maintains indexes for all events.
   ///
   /// Queries for events use SQL and are sent to the `/sql` endpoint with
   /// `Content-Type: application/sql`
   ///
   /// There is one table for each type of event, for example, `"history.tokens.transferred"`.
   /// Note that double quotes are required because a `.` is not otherwise allowed
   /// in SQL table names.
   ///
   /// Each field of the event is a column in the table. Types that are represented
   /// in json as a number, string, true, false, or null are represented by an
   /// appropriate SQL value and can be compared. Types that do not have a
   /// simple representation in SQL are represented by an opaque SQL value. The
   /// result of applying any operation to an opaque value other that returning it
   /// as a query result is unspecified.
   ///
   /// The query result is returned as a JSON array of objects.
   ///
   /// Example:
   ///
   /// Given an event
   /// ```c++
   /// void add(uint32_t x, uint32_t y, uint32_t sum);
   /// ```
   /// the query
   /// ```sql
   /// SELECT * FROM "history.example.add" WHERE sum > 10 ORDER BY x
   /// ```
   /// might return a result that looks like
   /// ```json
   /// [{"x":5,"y":7,"sum":12},{"x":6,"y":5,"sum":11}]
   /// ```
   ///
   /// An event as the node's indexer hands it over: who emitted it, its
   /// name and its packed argument list
   struct IndexedEvent
   {
      psibase::AccountNumber service;
      psibase::MethodNumber  type;
      std::vector<char>      data;
      PSIO_REFLECT(IndexedEvent, service, type, data)
   };

   struct EventConfig : psibase::Service
   {
      static constexpr psibase::AccountNumber service{"events"};

      using Tables =
          psibase::ServiceTables<SecondaryIndexTable, EventNumberTable, EventMerkleTable>;
      using WriteOnly = psibase::WriteOnlyTables<EventTable, EventTable>;

      void init();

      /// Requests an index. Indexes can improve the performance of queries involving
      /// the column. The indexes are subjective and MAY be adjusted by individual nodes.
      /// Indexes increase the CPU cost of transactions that create events.
      /// Block producers SHOULD use exactly the indexes requested by services
      /// to ensure consistent billing.
      void addIndex(EventDb                db,
                    psibase::AccountNumber service,
                    psibase::MethodNumber  event,
                    std::uint8_t           column);

      /// Requests an index over two columns: the rows that have one value
      /// in `column` AND one in `second`, in their order. A query for the
      /// rows that name an account in any of several columns and have a
      /// given value in another (`any_account = ? AND second = ?`) is
      /// answered from such indexes, one for each indexed account column,
      /// all with the same second column: it then comes to the rows it
      /// returns, however many rows name the account with other values.
      /// `column` is one of the event's first 7 columns, `second` one of
      /// its first 16.
      ///
      /// The indexes over one column are still needed (addIndex): an
      /// index over two has the rows in the order of the second column's
      /// values, so `any_account = ?` alone is answered from those, and
      /// the account columns that `any_account` means are the ones that
      /// have one. Until every one of them has its index over
      /// (column, second) and that index is built, the query is answered
      /// as without: the account's rows are read and the others left out.
      /// An index asked for when the table has rows is built from them, a
      /// bounded number of rows in each block that has history events.
      void addCompositeIndex(EventDb                db,
                             psibase::AccountNumber service,
                             psibase::MethodNumber  event,
                             std::uint8_t           column,
                             std::uint8_t           second);

      /// Writes an event to the event log
      psibase::EventNumber event(EventDb db, psibase::MethodNumber type, std::vector<char> rawData);

      /// Returns the current event merkle root
      ///
      /// This must be called by transact in every transaction that
      /// sends merkle events. After it is called, no more merkle events
      /// can be sent. transact is responsible for storing the merkle
      /// root in the block header.
      psibase::Checksum256 saveMerkle();

      EventTable openEvents(EventDb db, psibase::KvMode mode)
      {
         auto tables = WriteOnly{service, mode};
         switch (db)
         {
            case EventDb::historyEvent:
               return tables.open<0>();
            case EventDb::merkleEvent:
               return tables.open<1>();
            default:
               psibase::abortMessage("Invalid event db");
         }
      }

      /// Resets merkle state for a new block
      void startBlock();

      /// Forwards to event-index::sync
      void sync();

      /// History events of the block being built or validated, from the
      /// node's indexer thread and nobody else (gofractally/psibase#2311):
      /// the events a transaction that succeeded emitted with the
      /// `emitEvent` host function, in order. `first` is the position of
      /// the first of them among the block's history events. Each is
      /// stored under the number `(blockNum << 32) | position` and
      /// indexed. This runs beside the chain's thread, at most one
      /// transaction behind it; the block waits for it before it is
      /// finished, and what is written here is part of the block.
      void deliver(std::uint32_t blockNum, std::uint32_t first, std::vector<IndexedEvent> events);
   };
   PSIO_REFLECT(EventConfig,
                method(init),
                method(addIndex, db, service, event, column),
                method(addCompositeIndex, db, service, event, column, second),
                method(event, db, type, rawData),
                method(saveMerkle),
                method(startBlock),
                method(sync),
                method(deliver, blockNum, first, events, maxDynamicData(0xffffffff)))
   PSIBASE_REFLECT_TABLES(EventConfig, EventConfig::Tables, EventConfig::WriteOnly)

   using Events = EventConfig;

}  // namespace UserService
