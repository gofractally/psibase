#include <services/user/Events.hpp>

#include <psibase/dispatch.hpp>
#include <services/system/Transact.hpp>
#include <services/user/EventIndex.hpp>
#include <algorithm>
#include "SchemaCache.hpp"

using namespace psibase;
using namespace UserService;
using namespace SystemService;

// What `events` calls on the merkle service at the start of a block.
struct MerkleBlockStart
{
   std::optional<psibase::Checksum256> blockStart();
};
PSIO_REFLECT(MerkleBlockStart, method(blockStart))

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

// EVERY ROW THIS SERVICE MAKES ON A FIRST EMIT IS MADE HERE. A first event
// can come from any context, one that may not allocate among them: the
// billing service settles a transaction after its user's billing is over,
// and a settlement that emits the chain's first merkle event (a payer's
// standing order on what it prepaid asks for one) would make the row that
// numbers merkle events there, and fail (gofractally/psibase#2404). So:
// the merkle tree's row, and the number of the next event of each kind.
void Events::init()
{
   auto table = open<EventMerkleTable>();
   if (!table.get({}))
      table.put({});
   auto numbers = open<EventNumberTable>();
   for (auto db : {EventDb::historyEvent, EventDb::merkleEvent})
      if (!numbers.get(db))
         numbers.put(EventNumberRecord{db, 1});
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

namespace
{
   // The type of a column a group may have, and how many bytes its value
   // has in a key at least
   std::size_t groupColumnKeySize(const EventColumn& column)
   {
      check(!column.optional, "A group's column is not optional: " + column.name);
      switch (column.kind)
      {
         case ColumnKind::integer:
            return (std::get<psio::schema_types::Int>(column.scalar->value).bits + 7) / 8;
         case ColumnKind::account:
            return 8;
         case ColumnKind::text:
         case ColumnKind::blob:
            return 2;
         default:
            abortMessage(
                "A group's column is an integer, an account, a string or bytes: " +
                column.name);
      }
   }
   bool alike(const EventColumn& lhs, const EventColumn& rhs)
   {
      if (lhs.kind != rhs.kind)
         return false;
      if (lhs.kind == ColumnKind::integer)
         return std::get<psio::schema_types::Int>(lhs.scalar->value) ==
                std::get<psio::schema_types::Int>(rhs.scalar->value);
      return true;
   }
}  // namespace

void Events::addGroupIndex(psibase::EventDb                       db,
                           psibase::AccountNumber                 service,
                           psibase::MethodNumber                  event,
                           std::string                            name,
                           std::vector<std::vector<std::uint16_t>> asked,
                           std::uint8_t                            second)
{
   check(getSender() == service, "Wrong sender");
   const EventSchema* type = SchemaCache::instance().getSchemaType({}, db, service, event);
   check(!!type, "Unknown event");
   const auto& columns = type->columns;

   // The name: what the hidden columns <name>_0, ... are called in SQL
   check(!name.empty() && name.size() <= ColumnGroup::maxNameSize && name[0] >= 'a' &&
             name[0] <= 'z' &&
             std::ranges::all_of(name,
                                 [](char c)
                                 {
                                    return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') ||
                                           c == '_';
                                 }),
         "A group's name is a lower-case letter and then letters, digits and _, at most 32 "
         "characters");
   check(name != "any_account", "any_account is not a group's name");
   for (const auto& column : columns)
      check(!column.name.starts_with(name + "_"),
            "The event has a column named as the group's would be: " + column.name);

   check(!asked.empty() && asked.size() <= ColumnGroup::maxMembers,
         "A group has from 1 to 4 members");
   // The columns are numbers in the declaration (a list of bytes is hex
   // text in JSON, where a reader expects column numbers); a record and
   // a key have a byte for each
   std::vector<std::vector<std::uint8_t>> members;
   for (const auto& member : asked)
   {
      auto& out = members.emplace_back();
      for (auto column : member)
      {
         check(column < columns.size(),
               "Unknown column " + std::to_string(column) + ": the event has " +
                   std::to_string(columns.size()));
         check(column <= 0xff, "A group's column is one of an event's first 256");
         out.push_back(static_cast<std::uint8_t>(column));
      }
   }
   const auto k = members[0].size();
   check(k >= 1 && k <= ColumnGroup::maxComponents, "A group's member is from 1 to 6 columns");
   check(second < columns.size(), "Unknown column");
   std::size_t keySize = groupColumnKeySize(columns[second]);
   for (std::size_t m = 0; m < members.size(); ++m)
   {
      const auto& member = members[m];
      check(member.size() == k, "A group's members are of one length");
      for (std::size_t i = 0; i < k; ++i)
      {
         check(member[i] < columns.size(), "Unknown column");
         check(member[i] != second, "A group's second column is in none of its members");
         check(std::ranges::count(member, member[i]) == 1, "A member with a column twice");
         const auto size = groupColumnKeySize(columns[member[i]]);
         if (m == 0)
            keySize += size;
         check(alike(columns[member[i]], columns[members[0][i]]),
               "A group's members are alike in type, column by column: " +
                   columns[member[i]].name + " and " + columns[members[0][i]].name);
      }
      check(std::ranges::count(members, member) == 1, "A group with a member twice");
   }
   check(keySize <= ColumnGroup::maxKeySize,
         "The values of a group's member and its second column are at most 88 bytes in a key");

   auto secondary = EventConfig{}.open<SecondaryIndexTable>();
   auto row       = secondary.getIndex<0>().get(std::tuple(db, service, event));
   if (!row)
      row = SecondaryIndexRecord{db, service, event, std::vector{SecondaryIndexInfo{}}};
   std::size_t slot = 0;
   for (const auto& group : row->groups)
   {
      if (group.name == name)
      {
         // Declared once
         check(group.members == members && group.second == second,
               "The group is declared, with other columns: " + name);
         return;
      }
      slot += group.members.size();
   }
   check(slot + members.size() <= SecondaryIndexInfo::maxTupleSlots,
         "The groups of an event have at most 15 members in all");
   for (std::size_t m = 0; m < members.size(); ++m)
      row->indexes.push_back(SecondaryIndexInfo::tuple(static_cast<std::uint8_t>(slot + m)));
   row->groups.push_back(ColumnGroup{.name      = std::move(name),
                                     .second    = second,
                                     .members   = std::move(members),
                                     .firstSlot = static_cast<std::uint8_t>(slot)});
   secondary.put(*row);
   to<EventIndex>().withFlags(CallFlags::runModeCallback).update(db, service, event);
}

EventNumber Events::event(EventDb db, psibase::MethodNumber type, std::vector<char> rawData)
{
   // A merkle event's leaf names its emitter, is numbered and is kept for
   // its receipt by the merkle service (gofractally/psibase#2447).
   check(db == EventDb::historyEvent, "a merkle event is emitted with merkle.emit");
   auto table = open<EventNumberTable>();
   auto row   = table.get(db).value_or(EventNumberRecord{db, 1});
   auto id    = row.nextEventNumber++;
   table.put(row);
   auto events = openEvents(db, KvMode::write);
   events.put(EventRecord{id, getSender(), type, std::move(rawData)});
   return id;
}

std::uint32_t Events::merkleLeaf(Checksum256 leaf)
{
   check(getSender() == AccountNumber{"merkle"}, "wrong sender");
   auto& m     = getMerkle();
   auto  index = static_cast<std::uint32_t>(m.i);
   m.push_impl(leaf);
   return index;
}

bool Events::merkleOpen()
{
   return open<EventMerkleTable>(KvMode::read).get({}).has_value();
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
   // The block's tree of merkle events starts empty. It is written only
   // where the block before left something in it: a block in which no
   // merkle event was emitted (nearly every block) leaves the row as it
   // is, and an unchanged row is not written again
   // (gofractally/psibase#2476).
   {
      auto table = open<EventMerkleTable>();
      auto row   = table.get({});
      if (!row || psio::to_pssz(*row) != psio::to_pssz(EventMerkleRecord{}))
         table.put({});
   }
   // THE RANGE ROOT (the design book's services/relay.md, "One proof of
   // finality for a range of blocks"; gofractally/psibase#2448). The
   // merkle service takes the event root of the block before into its
   // range tree, and in a checkpoint block whose range held a merkle event
   // gives the leaf that commits to the range's root: the first leaf of
   // this block's tree.
   //
   // ONLY A SERVICE THAT ASKED IS CALLED (callAtBlockStart). A block cannot
   // start if this call fails, so it is not made on the strength of an
   // account having code: a merkle service without the action never asks,
   // and a chain without the merkle service starts its blocks as before.
   if (auto asked = open<BlockStartTable>().get({}))
   {
      if (auto leaf = to<MerkleBlockStart>(asked->service).blockStart())
         getMerkle().push_impl(*leaf);
   }
}

void Events::callAtBlockStart(bool enable)
{
   static constexpr AccountNumber merkle{"merkle"};
   check(getSender() == merkle, "wrong sender");
   auto table = open<BlockStartTable>();
   if (enable)
      table.put({merkle});
   else if (auto row = table.get({}))
      table.remove(*row);
}

void Events::sync()
{
   // Indexing is not part of a transaction. The log is appended to as events
   // are emitted; the indexer catches up from it once, at the end of the
   // block (EventIndex::onBlock). Kept so that existing callers still link.
}

PSIBASE_DISPATCH(UserService::EventConfig)
