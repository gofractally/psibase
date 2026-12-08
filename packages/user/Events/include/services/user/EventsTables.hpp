#pragma once

#include <cstddef>
#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/Table.hpp>
#include <psibase/crypto.hpp>
#include <psibase/db.hpp>
#include <psibase/schema.hpp>
#include <psio/reflect.hpp>
#include <span>
#include <string>
#include <vector>

namespace UserService
{
   using psibase::EventDb;
   using psibase::ServiceSchema;

   struct EventNumberRecord
   {
      EventDb              type;
      psibase::EventNumber nextEventNumber;
      PSIO_REFLECT(EventNumberRecord, type, nextEventNumber)
   };
   using EventNumberTable = psibase::Table<EventNumberRecord, &EventNumberRecord::type>;
   PSIO_REFLECT_TYPENAME(EventNumberTable)

   struct EventRecord
   {
      psibase::EventNumber   id;
      psibase::AccountNumber service;
      psibase::MethodNumber  type;
      std::vector<char>      rawData;
      PSIO_REFLECT(EventRecord, id, service, type, rawData);
   };
   using EventTable = psibase::Table<EventRecord, &EventRecord::id>;
   PSIO_REFLECT_TYPENAME(EventTable)

   struct EventMerkleRecord
   {
      psibase::Merkle merkle;
      PSIO_REFLECT(EventMerkleRecord, merkle)
   };
   using EventMerkleTable = psibase::Table<EventMerkleRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(EventMerkleTable)

   // The service called at the start of each block, if one has asked to
   // be: the merkle service, for its range tree. No row: none is called.
   struct BlockStartRecord
   {
      psibase::AccountNumber service;
      PSIO_REFLECT(BlockStartRecord, service)
   };
   using BlockStartTable = psibase::Table<BlockStartRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(BlockStartTable)

   // One index of an event table. The record is one byte, and that byte is
   // what stands for the index in its keys (it is stored on every chain
   // that has an index: a second member would be a record no chain's
   // stored rows decode as):
   // - 0xff: no column, the rows themselves
   // - below 0x80: the index over that column
   // - 0x80 | first << 4 | second: the index over two columns, `first`
   //   one of the event's first 7 and `second` one of its first 16
   //   (Events::addCompositeIndex)
   // - 0xf0 | slot (slot below 15): the index of one member of a column
   //   group (Events::addGroupIndex). Its columns are not in the byte:
   //   they are in the event's SecondaryIndexRecord::groups.
   // Within the keys of one value of its columns an index has the rows in
   // their order.
   struct SecondaryIndexInfo
   {
      std::uint8_t indexNum = 0xff;

      static constexpr std::uint8_t maxColumn          = 0x7f;
      static constexpr std::uint8_t maxCompositeFirst  = 6;
      static constexpr std::uint8_t maxCompositeSecond = 15;
      static constexpr SecondaryIndexInfo composite(std::uint8_t first, std::uint8_t second)
      {
         return {static_cast<std::uint8_t>(0x80 | (first << 4) | second)};
      }
      static constexpr std::uint8_t tupleBase          = 0xf0;
      static constexpr std::uint8_t maxTupleSlots      = 15;
      static constexpr SecondaryIndexInfo tuple(std::uint8_t slot)
      {
         return {static_cast<std::uint8_t>(tupleBase | slot)};
      }
      constexpr bool isComposite() const { return indexNum >= 0x80 && indexNum < tupleBase; }
      // The index of a member of a column group
      constexpr bool         isTuple() const { return indexNum >= tupleBase && indexNum != 0xff; }
      constexpr std::uint8_t slot() const { return indexNum & 15; }
      // The columns of an index over two
      constexpr std::uint8_t first() const { return (indexNum >> 4) & 7; }
      constexpr std::uint8_t second() const { return indexNum & 15; }
      struct Columns
      {
         std::uint8_t        values[2];
         std::uint8_t        count;
         const std::uint8_t* begin() const { return values; }
         const std::uint8_t* end() const { return values + count; }
         std::size_t         size() const { return count; }
      };
      // The columns whose values are in the index's keys, in their order.
      // (Not to be asked of a group member's index: indexColumns.)
      constexpr Columns columns() const
      {
         if (indexNum == 0xffu)
            return {{0, 0}, 0};
         else if (isComposite())
            return {{first(), second()}, 2};
         else
            return {{indexNum, 0}, 1};
      }
      // The byte that stands for the index in its keys
      constexpr std::uint8_t id() const { return indexNum; }
      // An index over one column: the column's number and one; 0 for the
      // rows themselves. (Not to be asked of an index over two.)
      int getPos() const
      {
         if (indexNum == 0xff)
            return 0;
         else
            return indexNum + 1;
      }
      friend auto operator<=>(const SecondaryIndexInfo&, const SecondaryIndexInfo&) = default;
   };
   PSIO_REFLECT(SecondaryIndexInfo, indexNum)

   // A column group (Events::addGroupIndex): a name for "any of these
   // tuples of columns", and one more column. Member i has the index
   // SecondaryIndexInfo::tuple(firstSlot + i), whose keys are the values of
   // the member's columns, then `second`'s, then the row.
   struct ColumnGroup
   {
      std::string                            name;
      std::uint8_t                           second = 0;
      std::vector<std::vector<std::uint8_t>> members;
      std::uint8_t                           firstSlot = 0;

      static constexpr std::size_t maxMembers    = 4;
      static constexpr std::size_t maxComponents = 6;
      static constexpr std::size_t maxNameSize   = 32;
      // The most bytes the values of a member's columns and of `second`
      // have in a key. (A key of the node is at most 128 bytes; before
      // them are 28 of the table and the index, after them 8 of the row.)
      // A row with more is not in that member's index, and a query for a
      // value with more is refused: no query that is answered misses a row.
      static constexpr std::size_t maxKeySize = 88;

      friend bool operator==(const ColumnGroup&, const ColumnGroup&) = default;
   };
   PSIO_REFLECT(ColumnGroup, name, second, members, firstSlot)

   struct SecondaryIndexRecord
   {
      EventDb                         db;
      psibase::AccountNumber          service;
      psibase::MethodNumber           event;
      std::vector<SecondaryIndexInfo> indexes;
      std::vector<ColumnGroup>        groups;

      // The columns whose values are in the keys of one of the event's
      // indexes, in their order. (None for a group member's index whose
      // group is not known: nothing is written to it.)
      std::vector<std::uint8_t> indexColumns(SecondaryIndexInfo info) const
      {
         if (!info.isTuple())
         {
            auto columns = info.columns();
            return {columns.begin(), columns.end()};
         }
         for (const auto& group : groups)
            if (info.slot() >= group.firstSlot &&
                info.slot() < group.firstSlot + group.members.size())
            {
               auto result = group.members[info.slot() - group.firstSlot];
               result.push_back(group.second);
               return result;
            }
         return {};
      }
      using PrimaryKey = psibase::CompositeKey<&SecondaryIndexRecord::db,
                                               &SecondaryIndexRecord::service,
                                               &SecondaryIndexRecord::event>;
   };
   PSIO_REFLECT(SecondaryIndexRecord, db, service, event, indexes, groups);

   // The queue of indexes being added or removed
   struct PendingIndexRecord
   {
      std::uint64_t          seq;
      EventDb                db;
      psibase::AccountNumber service;
      psibase::MethodNumber  event;
      SecondaryIndexInfo     info;
      // There are three different operations that might be queued:
      // Init: nextKey.size() == 0, endKey > 0, operates in reverse order
      // Add: nextKey.size() == 8, endKey > 0
      // Remove: endKey == 0
      std::vector<char> nextKey;
      std::uint64_t     endKey;
      using ByIndex = psibase::CompositeKey<&PendingIndexRecord::db,
                                            &PendingIndexRecord::service,
                                            &PendingIndexRecord::event,
                                            &PendingIndexRecord::info>;
      auto byIndex() const { return ByIndex{}(*this); }
   };
   PSIO_REFLECT(PendingIndexRecord, seq, db, service, event, info, nextKey, endKey)

   // For each db, tracks the lowest event number that has not been indexed.
   struct DbIndexStatus
   {
      EventDb       db;
      std::uint64_t nextEventNumber;
   };
   PSIO_REFLECT(DbIndexStatus, db, nextEventNumber);

   // Used to pass information about index changes from objective to subjective.
   //
   // Whenever an index is added or removed, a row in this table is created.
   // onBlock will clear entries as it processes them.
   struct IndexDirtyRecord
   {
      EventDb                db;
      psibase::AccountNumber service;
      psibase::MethodNumber  event;
      using PrimaryKey = psibase::
          CompositeKey<&IndexDirtyRecord::db, &IndexDirtyRecord::service, &IndexDirtyRecord::event>;
      auto primaryKey() const { return PrimaryKey{}(*this); }
   };
   PSIO_REFLECT(IndexDirtyRecord, db, service, event)

   using ServiceSchemaTable = psibase::Table<ServiceSchema, &ServiceSchema::service>;
   using DbIndexStatusTable = psibase::Table<DbIndexStatus, &DbIndexStatus::db>;
   PSIO_REFLECT_TYPENAME(DbIndexStatusTable)
   using SecondaryIndexTable =
       psibase::Table<SecondaryIndexRecord, SecondaryIndexRecord::PrimaryKey{}>;
   PSIO_REFLECT_TYPENAME(SecondaryIndexTable)
   using PendingIndexTable =
       psibase::Table<PendingIndexRecord, &PendingIndexRecord::seq, PendingIndexRecord::ByIndex{}>;
   PSIO_REFLECT_TYPENAME(PendingIndexTable)
   using IndexDirtyTable = psibase::Table<IndexDirtyRecord, IndexDirtyRecord::PrimaryKey{}>;
   PSIO_REFLECT_TYPENAME(IndexDirtyTable)

   // A history event that is stored and has no index entries yet: its
   // service had no schema when it arrived (it was installed in the same
   // block), or had one that did not list it. Looked at again when a later
   // block is indexed: indexed if the schema now has it, removed if the
   // service has a schema that does not, and kept waiting for a while if
   // the service still has none.
   struct UnindexedRecord
   {
      std::uint64_t id;
      PSIO_REFLECT(UnindexedRecord, id)
   };
   using UnindexedTable = psibase::Table<UnindexedRecord, &UnindexedRecord::id>;
   PSIO_REFLECT_TYPENAME(UnindexedTable)

   using EventsTables =
       psibase::WriteOnlyTables<DbIndexStatusTable,
                                void,  // The actual indexes are not a regular table
                                SecondaryIndexTable,
                                PendingIndexTable,
                                IndexDirtyTable,
                                void,  // objective
                                ServiceSchemaTable,
                                SecondaryIndexTable,
                                UnindexedTable>;

   constexpr std::uint16_t eventIndexesNum{1};
   // There are three copies of the list of secondary indexes:
   // - spec: The indexes requested by services
   // - all: Derived from spec by applying subjective rules
   // - ready: A subset of all containing only indexes that are fully synced
   constexpr std::uint16_t secondaryIndexTableNum{2};
   //constexpr std::uint16_t secondaryIndexSpecTableNum{5};
   constexpr std::uint16_t secondaryIndexReadyTableNum{7};

}  // namespace UserService

namespace psibase
{
   PSIO_REFLECT_TYPENAME(UserService::ServiceSchemaTable)
}
