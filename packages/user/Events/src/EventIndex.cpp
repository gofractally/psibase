#include <services/user/EventIndex.hpp>

#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <regex>
#include <services/user/Events.hpp>

#include "SchemaCache.hpp"
#include "eventKeys.hpp"
#include "types.hpp"

using namespace psibase;
using namespace UserService;

void EventIndex::update(EventDb db, psibase::AccountNumber service, psibase::MethodNumber event)
{
   // Only the events service marks a table: this runs in callback mode,
   // where the row written is charged to nobody
   // (gofractally/psibase#2416).
   check(getSender() == Events::service, "wrong sender");
   // mark the table as dirty
   auto dirtyTable = EventIndex{}.open<IndexDirtyTable>();
   dirtyTable.put(IndexDirtyRecord{db, service, event});
}

namespace
{
   std::uint64_t getNextEventNumber(EventDb db)
   {
      if (auto row = EventConfig{}.open<EventNumberTable>(KvMode::read).get(db))
      {
         return row->nextEventNumber;
      }
      else
      {
         return 1;
      }
   }

   std::vector<SecondaryIndexInfo> lookupIndexes(const SecondaryIndexTable& table, auto&& key)
   {
      if (auto row = table.getIndex<0>().get(key))
         return std::move(row->indexes);
      return {SecondaryIndexInfo{}};
   }

   SecondaryIndexRecord lookupIndexRecord(const SecondaryIndexTable& table, auto&& key)
   {
      if (auto row = table.getIndex<0>().get(key))
         return std::move(*row);
      auto [db, service, event] = key;
      return {db, service, event, {SecondaryIndexInfo{}}};
   }

   // Appends the key (psio::key) of one column of a decoded event
   void columnToKey(const EventSchema&          type,
                    const psio::pssz_ir::Value& event,
                    std::uint8_t                column,
                    std::vector<char>&          key)
   {
      check(column < type.columns.size(), "Unknown column");
      const auto& member = eventMember(event, column);
      if (auto status =
              psio::pssz_ir::to_key(*type.types, *type.columns[column].type, member, key);
          !status.ok())
         abortMessage("Cannot index column " + type.columns[column].name + ": " +
                      std::string(status.error().what));
   }

   // Appends the values of an index's columns to a key that ends with the
   // index's byte. False if the row is not in the index: it is a group
   // member's index, and the values are more bytes than a group's key has
   // (ColumnGroup::maxKeySize), or the group is not known.
   bool indexToKey(const SecondaryIndexRecord& record,
                   SecondaryIndexInfo          index,
                   const EventSchema&          type,
                   const psio::pssz_ir::Value& event,
                   std::vector<char>&          key)
   {
      if (!index.isTuple())
      {
         for (const auto& column : index.columns())
            columnToKey(type, event, column, key);
         return true;
      }
      const auto columns = record.indexColumns(index);
      const auto start   = key.size();
      for (const auto& column : columns)
         columnToKey(type, event, column, key);
      return !columns.empty() && key.size() - start <= ColumnGroup::maxKeySize;
   }

   struct IndexWriter
   {
      std::vector<char>   key;
      std::vector<char>   data;
      SchemaCache&        cache = SchemaCache::instance();
      SecondaryIndexTable secondary{
          DbId::writeOnly,
          psio::encode(psio::key{}, std::tuple(EventIndex::service, secondaryIndexTableNum))};
      EventIndexHandle handle{KvMode::write};
      // Set when the last event was not indexed because its service has
      // no schema at all (yet)
      bool noSchema = false;
      // Set when the last event was not indexed because its service has a
      // schema and the schema lists no such event: bytes a service handed
      // to emitEvent as history without their being one of its events
      bool unknownName = false;
      bool operator()(EventTable& events, EventDb db, std::uint64_t eventNum)
      {
         noSchema    = false;
         unknownName = false;
         auto row    = events.getView(eventNum);
         if (!row)
            return false;

         const EventSchema* type =
             cache.getSchemaType({}, db, (*row)->service(), (*row)->type());
         if (!type)
         {
            noSchema    = !cache.cache.contains((*row)->service().unpack());
            unknownName = !noSchema;
            return true;
         }

         // An event whose bytes are not its argument list is not indexed
         psio::pssz_ir::Value value;
         if (!decodeEvent(*type, (*row)->rawData(), value))
            return true;

         auto indexes = secondary.getIndex<0>().get(
             std::tuple(db, (*row)->service().unpack(), (*row)->type().unpack()));
         if (!indexes)
            indexes.emplace(SecondaryIndexRecord{.indexes = std::vector{SecondaryIndexInfo{}}});
         for (const auto& index : indexes->indexes)
         {
            psio::to_key(EventIndexTable{db, (*row)->service(), (*row)->type()}, key);
            psio::to_key(index.id(), key);
            if (indexToKey(*indexes, index, *type, value, key))
            {
               psio::to_key(eventNum, key);
               psibase::raw::kvPut(handle, key.data(), key.size(), nullptr, 0, 0);
            }
            key.clear();
         }
         return true;
      }
   };

   bool processInit(EventDb db, std::uint32_t& max_steps, std::uint64_t& end)
   {
      IndexWriter writer;
      auto        events = Events{}.openEvents(db, KvMode::read);
      for (; max_steps; --max_steps)
      {
         if (--end == 0)
         {
            return false;
         }
         if (!writer(events, db, end))
            return false;
      }
      return true;
   }

   bool processIndex(std::uint32_t& maxSteps, PendingIndexRecord& item)
   {
      EventIndexTable id{item.db, item.service, item.event};
      auto            handle = EventIndexHandle{KvMode::readWrite};
      auto            key    = psio::encode(psio::key{}, id);
      if (item.endKey != 0)
      {
         key.push_back(0xff);
      }
      else
      {
         key.push_back(item.info.id());
      }
      auto prefixLen = key.size();
      key.insert(key.end(), item.nextKey.begin(), item.nextKey.end());
      auto processRows = [&](auto&& f)
      {
         while (maxSteps)
         {
            if (!f())
               return false;
            --maxSteps;
            // The next row of the index after `key`: its key alone
            auto next = psibase::kvGreaterEqualRow(handle, key, prefixLen, 0, true);
            if (!next)
            {
               return false;
            }
            key.assign(next->key.begin(), next->key.end());
         }
         item.nextKey.assign(key.begin() + prefixLen, key.end());
         return true;
      };
      if (item.endKey != 0)
      {
         auto&              cache  = SchemaCache::instance();
         auto               events = EventConfig{}.openEvents(item.db, KvMode::read);
         const EventSchema* type   = cache.getSchemaType({}, item.db, item.service, item.event);
         std::vector<char>  subkey{key.begin(), key.begin() + prefixLen};
         subkey.back() = item.info.id();
         // (a group member's columns are in the event's record)
         const auto record = lookupIndexRecord(
             SecondaryIndexTable{
                 DbId::writeOnly,
                 psio::encode(psio::key{},
                              std::tuple(EventIndex::service, secondaryIndexTableNum))},
             std::tuple(item.db, item.service, item.event));
         bool more     = processRows(
             [&]
             {
                auto eventNum = keyToEventId(key, prefixLen);
                if (eventNum >= item.endKey)
                   return false;
                auto event = events.getView(eventNum);
                if (!event || !type)
                   return true;
                psio::pssz_ir::Value value;
                if (!decodeEvent(*type, (*event)->rawData(), value))
                   return true;
                if (indexToKey(record, item.info, *type, value, subkey))
                {
                   psio::to_key(eventNum, subkey);
                   psibase::raw::kvPut(handle, subkey.data(), subkey.size(), nullptr, 0, 0);
                }
                subkey.resize(prefixLen);
                return true;
             });
         if (!more)
         {
            // mark index as ready
            auto secondary = SecondaryIndexTable{
                DbId::writeOnly,
                psio::encode(psio::key{},
                             std::tuple(EventIndex::service, secondaryIndexReadyTableNum)),
                KvMode::readWrite};
            auto row = lookupIndexRecord(secondary, std::tuple(item.db, item.service, item.event));
            row.indexes.push_back(item.info);
            secondary.put(row);
         }
         return more;
      }
      else
      {
         return processRows(
             [&]
             {
                psibase::kvRemoveRaw(handle, key);
                return true;
             });
      }
   }

   bool processQueue(std::uint32_t maxSteps)
   {
      auto queue = EventIndex{}.open<PendingIndexTable>();

      for (auto item : queue.getIndex<0>())
      {
         bool more = (item.endKey != 0 && item.nextKey.empty())
                         ? processInit(item.db, maxSteps, item.endKey)
                         : processIndex(maxSteps, item);
         if (more)
         {
            queue.put(item);
            return true;
         }
         else
         {
            queue.remove(item);
         }
      }
      return false;
   }

   DbIndexStatus initStatus(DbIndexStatusTable& table, EventDb db)
   {
      if (auto result = table.get(db))
         return *result;

      auto queue = EventIndex{}.open<PendingIndexTable>();

      auto queueRow = PendingIndexRecord{.seq = 0, .db = db, .endKey = getNextEventNumber(db)};
      // Find the first available sequence number
      {
         if (auto last = queue.getIndex<0>().last())
            queueRow.seq = (*last).seq + 1;
      }
      queue.put(queueRow);
      DbIndexStatus result{.db = db, .nextEventNumber = queueRow.endKey};
      table.put(result);
      return result;
   }
}  // namespace

// Checks event tables that have been marked as dirty and
// queues any required index updates.
//
// `historyEnd`: the number of the first history event that is indexed with
// the new set of indexes as it arrives; an index that is added is filled in
// for the events before it.
void queueIndexChanges(std::uint64_t historyEnd)
{
   auto status          = EventIndex{}.open<DbIndexStatusTable>().getIndex<0>();
   auto getNextEventNum = [&](EventDb db)
   {
      if (auto result = status.get(db))
         return result->nextEventNumber;
      return static_cast<std::uint64_t>(1);
   };

   auto objective  = EventConfig{}.open<SecondaryIndexTable>();
   auto subjective = EventIndex{}.open<DbId::writeOnly, secondaryIndexTableNum>();
   auto ready      = EventIndex{}.open<DbId::writeOnly, secondaryIndexReadyTableNum>();
   auto dirtyTable = EventIndex{}.open<IndexDirtyTable>();
   auto queue      = EventIndex{}.open<PendingIndexTable>();

   auto handle = EventIndexHandle{KvMode::read};

   std::uint64_t nextSeq;
   {
      if (auto last = queue.getIndex<0>().last())
         nextSeq = last->seq + 1;
      else
         nextSeq = 0;
   }
   for (auto dirty : dirtyTable.getIndex<0>())
   {
      auto requestRecord = lookupIndexRecord(objective, dirty.primaryKey());
      subjective.put(requestRecord);
      auto requested      = requestRecord.indexes;
      auto existingRecord = lookupIndexRecord(ready, dirty.primaryKey());
      auto existing       = existingRecord.indexes;
      for (const auto& pending : queue.getIndex<1>().subindex(dirty.primaryKey()))
      {
         if (pending.endKey != 0)
         {
            existing.push_back(pending.info);
         }
      }
      // TODO: apply subjective filters
      std::vector<SecondaryIndexInfo> added;
      std::vector<SecondaryIndexInfo> removed;
      std::ranges::sort(requested);
      std::ranges::sort(existing);
      std::ranges::set_difference(existing, requested, std::back_inserter(removed));
      std::ranges::set_difference(requested, existing, std::back_inserter(added));
      // The reader is told of the event's groups with its ready indexes
      bool completedSome      = existingRecord.groups != requestRecord.groups;
      existingRecord.groups   = requestRecord.groups;
      auto processDifferences = [&](const auto& items, bool add)
      {
         for (const auto& info : items)
         {
            PendingIndexRecord queueItem{nextSeq, dirty.db, dirty.service, dirty.event, info};
            if (add)
            {
               queueItem.endKey = dirty.db == EventDb::historyEvent
                                      ? historyEnd
                                      : getNextEventNum(dirty.db);
            }
            auto existing = queue.getIndex<1>().get(queueItem.byIndex());
            if (existing && (existing->endKey != 0) != add)
            {
               // cancel pending opposite operation on the same index
               queue.remove(*existing);
               existing.reset();
            }
            if (!existing)
            {
               auto key =
                   psio::encode(psio::key{}, EventIndexTable{dirty.db, dirty.service, dirty.event});
               if (add)
               {
                  key.push_back(0xFF);
               }
               else
               {
                  key.push_back(info.id());
               }
               // Where the work starts: the first row of the index. Its
               // key after the prefix is kept at once (the row found is
               // in the SDK's buffer only until the next read).
               std::optional<std::vector<char>> firstKey;
               if (auto first = psibase::kvGreaterEqualRow(handle, key, key.size(), 0))
                  firstKey.emplace(first->key.begin() + key.size(), first->key.end());
               if (!add)
               {
                  std::erase(existingRecord.indexes, info);
                  completedSome = true;
               }
               if (!firstKey)
               {
                  if (add)
                  {
                     existingRecord.indexes.push_back(info);
                     completedSome = true;
                  }
               }
               else
               {
                  queueItem.nextKey = std::move(*firstKey);
                  queue.put(queueItem);
                  ++nextSeq;
               }
            }
         }
      };
      processDifferences(added, true);
      processDifferences(removed, false);
      if (completedSome)
      {
         std::ranges::sort(existingRecord.indexes);
         ready.put(existingRecord);
      }
      dirtyTable.remove(dirty);
   }
}

void EventIndex::sync()
{
   auto        table = EventIndex{}.open<DbIndexStatusTable>();
   IndexWriter writer;
   for (auto db : {EventDb::historyEvent, EventDb::merkleEvent})
   {
      auto events = Events{}.openEvents(db, KvMode::read);
      auto status = initStatus(table, db);

      auto eventNum = status.nextEventNumber;
      auto eventEnd = getNextEventNumber(db);
      for (; eventNum != eventEnd; ++eventNum)
      {
         if (!writer(events, db, eventNum))
            abortMessage(std::format("Missing event {}", eventNum));
      }
      if (eventNum != status.nextEventNumber)
      {
         status.nextEventNumber = eventNum;
         table.put(status);
      }
   }
}

std::vector<std::uint64_t> EventIndex::indexNew(std::uint64_t first, std::uint32_t count)
{
   check(getSender() == Events::service, "wrong sender");
   // Events that are not to be kept (see below)
   std::vector<std::uint64_t> refused;
   // The first events of a block: index requests made by earlier blocks
   // are taken up here, on the indexer's thread, where every event up to
   // the last block is in view and the ones of this block follow.
   if ((first & 0xffffffffu) == 0)
   {
      queueIndexChanges(first);
      processQueue(1000);
   }
   IndexWriter writer;
   auto        events    = Events{}.openEvents(EventDb::historyEvent, KvMode::read);
   auto        unindexed = EventIndex{}.open<UnindexedTable>();

   // Earlier events whose service had no schema: a few at a time, and not
   // for ever (a service may never have one)
   constexpr std::uint64_t keepBlocks = 4096;
   std::vector<std::uint64_t> done;
   std::uint32_t              tried = 0;
   for (auto row : unindexed.getIndex<0>())
   {
      if (++tried > 256 || row.id >= first)
         break;
      // An event of this very block is looked at with the schemas this
      // block began with, as it was when it arrived: nothing new to learn
      const bool earlierBlock = (row.id >> 32) < (first >> 32);
      if (!earlierBlock)
         break;
      if (!writer(events, EventDb::historyEvent, row.id))
         done.push_back(row.id);
      else if (writer.unknownName)
      {
         // Its service has a schema, as of a later block than the one
         // that emitted it, and the schema knows no such history event:
         // these are not an event of the service. It is not kept.
         refused.push_back(row.id);
         done.push_back(row.id);
      }
      else if (!writer.noSchema || (row.id >> 32) + keepBlocks < (first >> 32))
         done.push_back(row.id);
   }
   for (auto id : done)
      unindexed.erase(id);

   for (std::uint64_t id = first, end = first + count; id != end; ++id)
   {
      if (!writer(events, EventDb::historyEvent, id))
         abortMessage(std::format("Missing event {}", id));
      // No schema (the service was installed in this block, or the chain
      // is booting), or a schema that does not list the event, which may
      // be because the schema that does was set in this block: either way
      // it is looked at again once a later block is being indexed.
      if (writer.noSchema || writer.unknownName)
         unindexed.put({id});
   }
   return refused;
}

void EventIndex::onBlock()
{
   // Index everything the block emitted. One pass per block: each emitting
   // service's schema is fetched and compiled once, not once per transaction.
   // (Index requests are taken up by the indexer's thread: indexNew.)
   sync();
}

PSIBASE_DISPATCH(UserService::EventIndex)
