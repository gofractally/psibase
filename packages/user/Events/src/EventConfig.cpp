#include <services/user/Events.hpp>

#include <psibase/dispatch.hpp>
#include <services/system/Transact.hpp>
#include <services/user/EventIndex.hpp>
#include "SchemaCache.hpp"

using namespace psibase;
using namespace UserService;
using namespace SystemService;

namespace
{
   bool    merkleSaved = false;
   Merkle& getMerkle()
   {
      check(!merkleSaved,
            "Merkle events cannot be published after the state has already been saved");
      auto fn = []
      {
         if (auto row = Events{}.open<EventMerkleTable>().get({}))
            return std::move(row->merkle);
         else
            abortMessage(
                "Merkle events cannot be published before the events service is initialized");
      };
      static Merkle result = fn();
      return result;
   }
}  // namespace

void Events::init()
{
   auto table = open<EventMerkleTable>();
   if (!table.get({}))
      table.put({});
}

void Events::addIndex(psibase::EventDb       db,
                      psibase::AccountNumber service,
                      psibase::MethodNumber  event,
                      std::uint8_t           column)
{
   check(getSender() == service, "Wrong sender");
   const EventSchema* type = SchemaCache::instance().getSchemaType({}, db, service, event);
   check(!!type, "Unknown event");
   check(column < type->columns.size(), "Unknown column");
   // (The byte that stands for an index in its keys is the column's number;
   // from 0x80 it is an index over two columns)
   check(column <= SecondaryIndexInfo::maxColumn,
         "An index is over one of an event's first 128 columns");
   auto secondary = EventConfig{}.open<SecondaryIndexTable>();
   auto row       = secondary.getIndex<0>().get(std::tuple(db, service, event));
   if (!row)
      row = SecondaryIndexRecord{db, service, event, std::vector{SecondaryIndexInfo{}}};
   // Don't add duplicate indexes
   for (const auto& index : row->indexes)
   {
      if (index.indexNum == column)
         return;
   }
   row->indexes.push_back(SecondaryIndexInfo{column});
   secondary.put(*row);
   to<EventIndex>().withFlags(CallFlags::runModeCallback).update(db, service, event);
}

void Events::addCompositeIndex(psibase::EventDb       db,
                               psibase::AccountNumber service,
                               psibase::MethodNumber  event,
                               std::uint8_t           column,
                               std::uint8_t           second)
{
   check(getSender() == service, "Wrong sender");
   const EventSchema* type = SchemaCache::instance().getSchemaType({}, db, service, event);
   check(!!type, "Unknown event");
   check(column < type->columns.size() && second < type->columns.size(), "Unknown column");
   check(column != second, "An index over a column twice");
   // (The two are in one byte of the index's keys: SecondaryIndexInfo)
   check(column <= SecondaryIndexInfo::maxCompositeFirst &&
             second <= SecondaryIndexInfo::maxCompositeSecond,
         "A composite index is over one of an event's first 7 columns and one of its first 16");
   const auto info = SecondaryIndexInfo::composite(column, second);
   auto secondary = EventConfig{}.open<SecondaryIndexTable>();
   auto row       = secondary.getIndex<0>().get(std::tuple(db, service, event));
   if (!row)
      row = SecondaryIndexRecord{db, service, event, std::vector{SecondaryIndexInfo{}}};
   for (const auto& index : row->indexes)
   {
      if (index == info)
         return;
   }
   row->indexes.push_back(info);
   secondary.put(*row);
   to<EventIndex>().withFlags(CallFlags::runModeCallback).update(db, service, event);
}

EventNumber Events::event(EventDb db, psibase::MethodNumber type, std::vector<char> rawData)
{
   auto table = open<EventNumberTable>();
   auto row   = table.get(db).value_or(EventNumberRecord{db, 1});
   auto id    = row.nextEventNumber++;
   table.put(row);
   auto events = openEvents(db, KvMode::write);
   auto value  = EventRecord{id, getSender(), type, std::move(rawData)};
   events.put(value);
   if (db == EventDb::merkleEvent)
   {
      getMerkle().push(value);
   }
   return id;
}

void Events::deliver(std::uint32_t blockNum, std::uint32_t first, std::vector<IndexedEvent> batch)
{
   // The node's indexer (a node-local service: no account of the chain can
   // have its name)
   check(getSender() == AccountNumber{"x-index"}, "wrong sender");
   auto                events  = openEvents(EventDb::historyEvent, KvMode::write);
   const std::uint64_t firstId = (std::uint64_t{blockNum} << 32) | first;
   auto                id      = firstId;
   for (auto& event : batch)
      events.put(EventRecord{id++, event.service, event.type, std::move(event.data)});
   // A history event is one of its service's events: its name is in the
   // service's schema. Bytes a service emitted as history under a name its
   // schema does not have are not kept. (That is known for certain only
   // once a later block is indexed: a schema set in the block that emits
   // is not in view yet. A service that has no schema at all yet is the
   // one case that is kept and indexed later.)
   for (auto id : to<EventIndex>().indexNew(firstId, static_cast<std::uint32_t>(batch.size())))
      events.erase(id);
}

Checksum256 Events::saveMerkle()
{
   check(getSender() == Transact::service, "wrong sender");
   auto& m = getMerkle();
   open<EventMerkleTable>().put({m});
   merkleSaved = true;
   return m.root();
}

void Events::startBlock()
{
   check(getSender() == Transact::service, "wrong sender");
   open<EventMerkleTable>().put({});
}

void Events::sync()
{
   // Indexing is not part of a transaction. The log is appended to as events
   // are emitted; the indexer catches up from it once, at the end of the
   // block (EventIndex::onBlock). Kept so that existing callers still link.
}

PSIBASE_DISPATCH(UserService::EventConfig)
