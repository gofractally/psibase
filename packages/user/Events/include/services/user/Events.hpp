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
   /// A column has exactly the name of its field. A name that SQL reserves
   /// (`order`, `group`, `index`, ...), or one that is not a plain word, is
   /// written in double quotes in a query, a quote inside it doubled:
   /// `SELECT "order" FROM "history.example.sold" WHERE "group" = 'a'`.
   /// SQL compares names without regard to case: an event with two fields
   /// named alike, or with a field named `any_account`, has no table, and a
   /// query of it fails with the event's name and that reason.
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
          psibase::ServiceTables<SecondaryIndexTable, EventNumberTable, EventMerkleTable, BlockStartTable>;
      using WriteOnly = psibase::WriteOnlyTables<EventTable, EventTable>;

      void init();

      /// Requests an index. Indexes can improve the performance of queries involving
      /// the column. The indexes are subjective and MAY be adjusted by individual nodes.
      ///
      /// What an index costs, and who pays for it TODAY: nobody. Every
      /// index of an event is one more key written for each such event.
      /// By the design of the event pipeline the cost of indexing a kind
      /// of event is to be priced objectively into publishing that kind
      /// (by its size and the number of its indexes), and when the
      /// indexer cannot keep up the chain waits and the price of that
      /// kind rises (gofractally/psibase#2223, #2218). None of that is
      /// built. As it is, history events are indexed by the node's
      /// indexer (`x-index`, which calls `deliver` below) on a thread of
      /// its own, in a call that belongs to the block and to no
      /// transaction (native EventIndexer::run,
      /// BlockContext::execIndexerAction): the transaction that emitted
      /// the event is charged for emitting it and nothing for any index,
      /// and the work is every node's, in every block that has such
      /// events. So an index is not free because no one is billed for
      /// it. Measured (roughly, on a loaded machine, in the tester): the
      /// two indexes of a group over tokens's activity (addGroupIndex:
      /// two tuples of four columns and the token) are about 10 us and
      /// 118 to 182 bytes of keys for each movement, on top of the eight
      /// indexes that event had.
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

      /// Declares a column group: a name for "any of these tuples of
      /// columns". `members` are tuples of the event's columns, all of
      /// one length k and alike in type position by position; `second`
      /// is one more column. For each member the reader keeps an index
      /// whose keys are the values of the member's columns, then
      /// `second`'s value, then the row. The query
      ///
      ///   <name>_0 = ? AND ... AND <name>_{k-1} = ? AND <second> = ?
      ///
      /// (`<name>_i` is a hidden column of the event's table that stands
      /// for component i of any member; a text parameter that is a number
      /// is that number where the component is an integer) holds for a
      /// row in which the columns of ANY member have those values and
      /// `second` has its value. It is answered by reading the members'
      /// indexes side by side in row order, as `any_account` reads its
      /// columns': a row that matches in several members is returned
      /// once, bounds on ROWID and `ORDER BY ROWID` either way are taken
      /// from the indexes, and the query comes to the rows it returns.
      /// Every component and `second` are asked with `=`; asked any other
      /// way the query is refused and says so.
      ///
      /// - A member is a list of column NUMBERS (the first column is 0),
      ///   and so it is written in a package's install script:
      ///   `"members": [[2, 3, 6, 8], [4, 5, 7, 9]]`. A number that is not
      ///   a column of the event is refused.
      /// - Limits: at most 4 members of at most 6 columns each, any of
      ///   the event's columns; at most 15 members in all the groups of
      ///   one event. The columns, and `second`, are integers of at most
      ///   64 bits, accounts, strings or bytes, and not optional.
      /// - The key: the values of a member's columns and of `second` are
      ///   at most 88 bytes in a key (an integer its size, an account 8,
      ///   a string or bytes its length and 2, and one more for each zero
      ///   byte in it). A row whose values are more is NOT in that
      ///   member's index, and a query whose values are more is refused
      ///   and says so: so no query that is answered misses a row.
      /// - A group asked for when the table has rows is built from them,
      ///   a bounded number of rows in each block that has history events
      ///   (as addCompositeIndex's is). Until every member's index is
      ///   built the query is refused with a message that says the index
      ///   is being built; it is never answered by reading other rows.
      ///   STATED LIMIT: only a block in which some service emits a
      ///   history event moves the building on. On a chain where nothing
      ///   happens the index is not built, and the query goes on being
      ///   refused until blocks with history events have come. The
      ///   request itself is taken up by such a block too: a group
      ///   declared while the table has no rows is ready from the first
      ///   later block that has a history event (of any service), and is
      ///   refused as being built until then.
      /// - A group is declared once: the same declaration again does
      ///   nothing, another under the same name is refused. `name` is a
      ///   lower-case letter and then letters, digits and `_`, at most 32
      ///   characters; no column of the event may be named `<name>_...`.
      /// - Cost: one more key for each member for each such event (see
      ///   addIndex for who bears it).
      void addGroupIndex(EventDb                                db,
                         psibase::AccountNumber                 service,
                         psibase::MethodNumber                  event,
                         std::string                            name,
                         std::vector<std::vector<std::uint16_t>> members,
                         std::uint8_t                            second);

      /// Writes a history event to the event log. A merkle event is
      /// not taken here: it is emitted with `merkle.emit`.
      psibase::EventNumber event(EventDb db, psibase::MethodNumber type, std::vector<char> rawData);

      /// Appends a leaf to the block's merkle tree and returns its place
      /// in it (0 for the block's first). From the merkle service and
      /// nobody else (gofractally/psibase#2447): that service forms the
      /// leaf of a merkle event, numbers it and keeps it; the tree of the
      /// block, which transact reads into the header, is kept here.
      std::uint32_t merkleLeaf(psibase::Checksum256 leaf);

      /// Whether a merkle event can be emitted now: this service holds the
      /// tree of the block's merkle events, which it does from its `init`
      /// or its first block on. False only in the transactions of a boot
      /// that come before either, where `merkleLeaf` (and so `merkle.emit`)
      /// fails. For a service that emits on a change that also happens
      /// while the chain boots (`setcode`, `ipfs`: gofractally/psibase#2482).
      bool merkleOpen();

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

      /// Asks to be called (`blockStart`) at the start of each block, or
      /// to be called no more. From the merkle service and nobody else:
      /// it asks when it is installed with that action. A block cannot
      /// start if that call fails, so a service that has asked must keep
      /// the action for as long as it is registered.
      void callAtBlockStart(bool enable);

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
                method(addGroupIndex, db, service, event, attr(name, utf8), members, second),
                method(event, db, type, rawData),
                method(merkleLeaf, leaf),
                method(merkleOpen),
                method(saveMerkle),
                method(startBlock),
                method(callAtBlockStart, enable),
                method(sync),
                method(deliver, blockNum, first, events, maxDynamicData(0xffffffff)))
   PSIBASE_REFLECT_TABLES(EventConfig, EventConfig::Tables, EventConfig::WriteOnly)

   using Events = EventConfig;

}  // namespace UserService
