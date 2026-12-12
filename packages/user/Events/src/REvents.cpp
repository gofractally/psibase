#include <services/user/REvents.hpp>

#include <alloca.h>
#include <sqlite3.h>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <regex>
#include <services/local/XAdmin.hpp>
#include <services/system/HttpServer.hpp>
#include <services/user/EventIndex.hpp>
#include <services/user/Events.hpp>
#include <services/user/EventsTables.hpp>

#include "SchemaCache.hpp"
#include "eventKeys.hpp"
#include "numericBounds.hpp"
#include "types.hpp"

using namespace psibase;
namespace ir = psio::pssz_ir;
using psio::schema_types::Float;
using psio::schema_types::Int;
using namespace UserService;

int compare_account_number(void*, int lsize, const void* ldata, int rsize, const void* rdata)
{
   auto lhs = AccountNumber{std::string_view{(const char*)ldata, static_cast<std::size_t>(lsize)}};
   auto rhs = AccountNumber{std::string_view{(const char*)rdata, static_cast<std::size_t>(rsize)}};
   if (lhs < rhs)
      return -1;
   else if (rhs < lhs)
      return 1;
   else
      return 0;
}

// The collation of a column, if it is not the default
const char* custom_collation(const EventColumn& column)
{
   return column.kind == ColumnKind::account ? "ACCOUNT" : nullptr;
}

void register_collation(void*, sqlite3* db, int eTextRep, const char* name)
{
   if (name == std::string_view{"ACCOUNT"})
   {
      sqlite3_create_collation(db, name, SQLITE_UTF8, nullptr, compare_account_number);
   }
}

// A name that a schema or a declaration gives, as it is written in SQL: in
// double quotes, a quote inside it doubled. So a column with the name of a
// reserved word (order, group, index, ...) is a column like any other, and
// no name ends the declaration it stands in.
std::string quoteIdentifier(std::string_view name)
{
   std::string result;
   result.reserve(name.size() + 2);
   result.push_back('"');
   for (char c : name)
   {
      if (c == '"')
         result.push_back('"');
      result.push_back(c);
   }
   result.push_back('"');
   return result;
}

void getColumns(const EventSchema& type, auto& stream)
{
   bool first = true;
   for (const auto& column : type.columns)
   {
      if (first)
         first = false;
      else
         stream.write(',');
      const std::string name = quoteIdentifier(column.name);
      stream.write(name.data(), name.size());
      if (const char* collate = custom_collation(column))
      {
         stream.write(" TEXT COLLATE ", 14);
         stream.write(collate, std::strlen(collate));
      }
   }
}

// Every row a cursor comes to is read out of the event table, whether or
// not the query keeps it. A query asks for a page (every list query has a
// page size, and it is capped), and is to come to about as many rows as
// the page holds, times what its filters leave out: one that comes to very
// many more is walking a table it has no index for. So the rows are
// counted, and a query that has come to more than this many is stopped,
// with a message that says why. (Measured with the allocator that never
// freed, a walk ran out of the service's memory between 8000 and 16000
// rows of a small event; the reader now frees, and this is a bound on the
// work of one page, not on memory.)
constexpr std::uint64_t maxRowsVisited = 5000;
// by the statement that is running, and by all of them so far
std::uint64_t rowsVisited      = 0;
std::uint64_t rowsVisitedInAll = 0;

// The name of the column that is not one of the event's: `any_account = ?`
// holds for a row in which any of the event's indexed account columns is
// that account. It is answered from those columns' indexes, read side by
// side in row order: see EventCursor::merge.
constexpr const char anyAccountColumn[] = "any_account";
// How a query is to be answered (xBestIndex's idxNum): by one column's
// index (its number), by the rows themselves (-1), by the indexes of all
// the account columns, merged (mergePlan), or, with an equality on
// another column as well, by the indexes over (account column, that
// column), merged: mergePlan - 1 - that column's number
constexpr int mergePlan = -2;
// A column group (Events::addGroupIndex): the hidden columns <name>_0, ...
// stand for the components of any of its members. With `=` on every one of
// them and on the group's second column, the query is answered by the
// members' indexes, merged as any_account's are: groupPlan - the group's
// number among the table's.
constexpr int groupPlan = -1000;

struct EventVTab : sqlite3_vtab
{
   EventVTab(EventDb db, AccountNumber service, MethodNumber event, const EventSchema* type)
       : index{db, service, event}, rowType(type)
   {
      auto secondary = SecondaryIndexTable(
          DbId::writeOnly,
          psio::encode(psio::key{}, std::tuple(EventIndex::service, secondaryIndexReadyTableNum)));
      std::vector<ColumnGroup> readyGroups;
      if (auto row = secondary.getIndex<0>().get(std::tuple(db, service, event)))
      {
         indexes     = std::move(row->indexes);
         readyGroups = std::move(row->groups);
      }
      else
         indexes = std::vector{SecondaryIndexInfo{}};
      // The groups the service declared. One is ready when the indexer
      // has taken it up as it is declared and every member's index is
      // built; until then a query for it is refused.
      if (auto row = EventConfig{}.open<SecondaryIndexTable>(KvMode::read).getIndex<0>().get(
              std::tuple(db, service, event)))
         for (auto& group : row->groups)
         {
            // (A schema that has changed since: the group is not one of
            // this table's)
            bool valid = group.second < type->columns.size() && !group.members.empty();
            for (const auto& member : group.members)
               for (auto column : member)
                  valid = valid && column < type->columns.size();
            for (const auto& column : type->columns)
               valid = valid && !column.name.starts_with(group.name + "_");
            if (!valid)
               continue;
            bool ready = std::ranges::find(readyGroups, group) != readyGroups.end();
            for (std::size_t m = 0; m < group.members.size(); ++m)
               ready = ready &&
                       std::ranges::find(indexes, SecondaryIndexInfo::tuple(static_cast<std::uint8_t>(
                                                      group.firstSlot + m))) != indexes.end();
            groups.push_back({std::move(group), ready});
         }
   }
   struct Group
   {
      ColumnGroup def;
      bool        ready;
      std::size_t size() const { return def.members[0].size(); }
   };
   // The groups' hidden columns follow any_account's, group by group
   std::vector<Group> groups;
   // The group and the component that a hidden column is, if it is one
   bool groupColumn(int column, std::size_t& group, std::size_t& component) const
   {
      auto at = static_cast<std::size_t>(column);
      if (column < 0 || at <= rowType->columns.size())
         return false;
      at -= rowType->columns.size() + 1;
      for (group = 0; group < groups.size(); ++group)
      {
         if (at < groups[group].size())
         {
            component = at;
            return true;
         }
         at -= groups[group].size();
      }
      return false;
   }
   std::string tableName() const
   {
      return std::string(index.db == EventDb::historyEvent ? "history." : "merkle.") +
             index.service.str() + "." + index.event.str();
   }
   // The indexed columns that hold accounts: the ones `any_account` reads
   std::vector<int> accountColumns() const
   {
      std::vector<int> result;
      for (const auto& index : indexes)
         if (!index.isComposite())
            if (int pos = index.getPos();
                pos > 0 && rowType->columns[pos - 1].kind == ColumnKind::account)
               result.push_back(pos - 1);
      return result;
   }
   // The indexes over (an account column, `other`), if there is one for
   // every indexed account column: then `any_account = ? AND other = ?`
   // is answered from them. Empty otherwise.
   std::vector<SecondaryIndexInfo> composites(int other) const
   {
      std::vector<SecondaryIndexInfo> result;
      for (int column : accountColumns())
      {
         bool found = false;
         for (const auto& index : indexes)
            if (index.isComposite() && index.first() == column && index.second() == other)
            {
               result.push_back(index);
               found = true;
            }
         if (!found)
            return {};
      }
      return result;
   }
   EventIndexTable                 index;
   std::vector<SecondaryIndexInfo> indexes;
   const EventSchema*              rowType;
   std::vector<char>               key() const { return psio::encode(psio::key{}, index); }
   std::string_view                get_collation(int column) const
   {
      if (const char* collate = custom_collation(rowType->columns[column]))
      {
         return collate;
      }
      return "BINARY";
   }
};

struct EventCursor : sqlite3_vtab_cursor
{
   std::vector<char> key;
   std::vector<char> end;
   std::vector<char> data;
   // The arguments of the current event, decoded when a column is first read
   std::optional<ir::Value> value;
   bool                     invalid = false;
   std::size_t              prefixLen;
   bool              descending = false;
   EventIndexHandle  handle{KvMode::read};
   EventTable        events;
   EventCursor(const EventVTab& vtab)
       : key(vtab.key()),
         prefixLen(key.size() + 1),
         events(EventConfig{}.openEvents(vtab.index.db, KvMode::read))
   {
   }
   EventVTab* vtab() { return static_cast<EventVTab*>(pVtab); }
   int        setEof()
   {
      key.resize(prefixLen - 1);
      return SQLITE_OK;
   }
   // The merge of several indexes (`any_account = ?`): one position in
   // each, all within the keys of one value, where the rows are in the
   // order of their numbers. The cursor is at the row with the greatest
   // number among them (descending; the least, ascending); a row that is
   // in more than one of them is come to once. Nothing is read ahead and
   // nothing is sorted: what the query costs is the rows it comes to.
   struct Part
   {
      std::vector<char> key;    // where it is; empty: at its end
      std::vector<char> lower;  // the first key of its value
      std::vector<char> upper;  // and the first key after them (empty: none)
      std::uint64_t     id = 0;
   };
   std::vector<Part> parts;
   bool              merging  = false;
   bool              mergeEof = true;
   std::uint64_t     mergeId  = 0;
   // The rows wanted are those with numbers in [idLow, idHigh]
   std::uint64_t idLow  = 0;
   std::uint64_t idHigh = ~std::uint64_t{0};

   bool          eof() { return merging ? mergeEof : key.size() < prefixLen; }
   std::uint64_t eventId() const { return merging ? mergeId : keyToEventId(key, prefixLen); }
   void          loadRow(std::uint64_t id)
   {
      ++rowsVisitedInAll;
      if (++rowsVisited > maxRowsVisited)
         abortMessage(
             "This query would read the whole table: it has come to more than " +
             std::to_string(maxRowsVisited) +
             " rows. Constrain a column that has an index (Events::addIndex), by equality or "
             "a range; for rows that name an account in any of several columns, ask for "
             "any_account = ? and not for an OR of them");
      auto row = events.getView(id);
      if (!row)
      {
         check(false, "Internal error: indexed event does not exist");
      }
      // Extract just the data
      if ((*row)->service() != vtab()->index.service)
      {
         check(false, "Internal error: event service does not match index");
      }
      data = (*row)->rawData().unpack();
      value.reset();
      invalid = false;
   }
   void load(std::uint32_t sz)
   {
      if (sz == 0xffffffffu)
         setEof();
      else
      {
         auto key_size = psibase::raw::getKey(nullptr, 0);
         key.resize(key_size);
         psibase::raw::getKey(key.data(), key.size());
         bool outOfRange = descending ? compare_blob(key, end) < 0
                                      : (!end.empty() && compare_blob(key, end) >= 0);
         if (outOfRange)
            setEof();
         else
            loadRow(eventId());
      }
   }
   // ---- the merge ----
   static void appendId(std::vector<char>& key, std::uint64_t id)
   {
      for (int shift = 56; shift >= 0; shift -= 8)
         key.push_back(static_cast<char>(id >> shift));
   }
   // Takes what the last kv call found as the part's position, if it is
   // one of its value's keys and its row is wanted
   void partFound(Part& part, std::uint32_t sz)
   {
      part.key.clear();
      if (sz == 0xffffffffu)
         return;
      std::vector<char> found(psibase::raw::getKey(nullptr, 0));
      psibase::raw::getKey(found.data(), found.size());
      if (compare_blob(found, part.lower) < 0 ||
          (!part.upper.empty() && compare_blob(found, part.upper) >= 0))
         return;
      const auto id = keyToEventId(found, part.lower.size());
      if (id < idLow || id > idHigh)
         return;
      part.id  = id;
      part.key = std::move(found);
   }
   // The part's first row in the order asked for
   void partStart(Part& part)
   {
      auto at = part.lower;
      if (descending)
      {
         if (idHigh == ~std::uint64_t{0})
         {
            if (part.upper.empty())
               partFound(part, psibase::raw::kvMax(handle, at.data(), at.size()));
            else
               partFound(part, psibase::raw::kvLessThan(handle, part.upper.data(),
                                                        part.upper.size(), prefixLen));
         }
         else
         {
            appendId(at, idHigh + 1);
            partFound(part, psibase::raw::kvLessThan(handle, at.data(), at.size(), prefixLen));
         }
      }
      else
      {
         appendId(at, idLow);
         partFound(part, psibase::raw::kvGreaterEqual(handle, at.data(), at.size(), prefixLen));
      }
   }
   void partNext(Part& part)
   {
      if (descending)
         partFound(part,
                   psibase::raw::kvLessThan(handle, part.key.data(), part.key.size(), prefixLen));
      else
      {
         auto after = part.key;
         after.push_back('\0');
         partFound(part, psibase::raw::kvGreaterEqual(handle, after.data(), after.size(), prefixLen));
      }
   }
   // The next row of the merge: the one that comes first among the
   // parts' positions
   void mergeLoad()
   {
      bool any = false;
      for (const auto& part : parts)
      {
         if (part.key.empty())
            continue;
         if (!any || (descending ? part.id > mergeId : part.id < mergeId))
            mergeId = part.id;
         any = true;
      }
      mergeEof = !any;
      if (any)
         loadRow(mergeId);
   }
   void mergeNext()
   {
      // Every part that is at this row goes on: the row is come to once
      for (auto& part : parts)
         if (!part.key.empty() && part.id == mergeId)
            partNext(part);
      mergeLoad();
   }
   void seek() { load(psibase::raw::kvGreaterEqual(handle, key.data(), key.size(), prefixLen)); }
   void seekPrev() { load(psibase::raw::kvLessThan(handle, key.data(), key.size(), prefixLen)); }
   void seekLast() { load(psibase::raw::kvMax(handle, key.data(), prefixLen)); }
};

int event_eof(sqlite3_vtab_cursor* cursor)
{
   auto* c = static_cast<EventCursor*>(cursor);
   return c->eof() ? 1 : 0;
}

int event_next(sqlite3_vtab_cursor* cursor)
{
   auto* c = static_cast<EventCursor*>(cursor);
   if (c->eof())
   {
      return SQLITE_ERROR;
   }
   if (c->merging)
   {
      c->mergeNext();
   }
   else if (c->descending)
   {
      c->seekPrev();
   }
   else
   {
      c->key.push_back('\0');
      c->seek();
   }
   return SQLITE_OK;
}

int event_rowid(sqlite3_vtab_cursor* cursor, sqlite_int64* result)
{
   auto* c = static_cast<EventCursor*>(cursor);
   if (c->eof())
      return SQLITE_ERROR;
   *result = c->eventId();
   return SQLITE_OK;
}

int number_to_sql(const ir::Value& value, sqlite3_context* ctx)
{
   if (auto* v = std::get_if<ir::Signed>(&value.value))
   {
      sqlite3_result_int64(ctx, static_cast<sqlite3_int64>(v->value));
   }
   else if (auto* v = std::get_if<ir::Unsigned>(&value.value))
   {
      auto result = static_cast<std::uint64_t>(v->value);
      if (result & (1ull << 63))
         sqlite3_result_double(ctx, result);
      else
         sqlite3_result_int64(ctx, static_cast<sqlite_int64>(result));
   }
   else if (auto* v = std::get_if<float>(&value.value))
   {
      sqlite3_result_double(ctx, *v);
   }
   else if (auto* v = std::get_if<double>(&value.value))
   {
      sqlite3_result_double(ctx, *v);
   }
   else
   {
      sqlite3_result_text(ctx, "Internal error: unhandled scalar type", -1, SQLITE_STATIC);
      return SQLITE_ERROR;
   }
   return SQLITE_OK;
}

std::string_view jsonPrefix("\x2f\x0a\xc4\x5b\xc1\xe1\x4d\xcc\x60\x02\xd4\xbe\x67\xb9\x06\xd4", 16);

int event_column(sqlite3_vtab_cursor* cursor, sqlite3_context* ctx, int n)
{
   auto*       c    = static_cast<EventCursor*>(cursor);
   const auto& type = *c->vtab()->rowType;
   // `any_account` and a group's columns are asked about, not read
   if (n >= 0 && static_cast<std::size_t>(n) >= type.columns.size())
   {
      sqlite3_result_null(ctx);
      return SQLITE_OK;
   }
   if (!c->value && !c->invalid)
   {
      c->value.emplace();
      if (!decodeEvent(type, c->data, *c->value))
      {
         c->value.reset();
         c->invalid = true;
      }
   }
   if (c->invalid || n < 0 || static_cast<std::size_t>(n) >= type.columns.size())
   {
      sqlite3_result_text(ctx, "The event does not match its schema", -1, SQLITE_STATIC);
      return SQLITE_ERROR;
   }
   const auto&      column = type.columns[n];
   const ir::Value* value  = &eventMember(*c->value, n);
   if (column.optional)
   {
      auto* optional = std::get_if<ir::Optional>(&value->value);
      if (!optional || !optional->some)
      {
         sqlite3_result_null(ctx);
         return SQLITE_OK;
      }
      value = optional->some.get();
   }
   switch (column.kind)
   {
      case ColumnKind::integer:
      case ColumnKind::real:
         return number_to_sql(*value, ctx);
      case ColumnKind::boolean:
         if (auto* v = std::get_if<bool>(&value->value))
         {
            sqlite3_result_int(ctx, *v ? 1 : 0);
            return SQLITE_OK;
         }
         break;
      case ColumnKind::text:
         if (auto* v = std::get_if<std::string>(&value->value))
         {
            sqlite3_result_text64(ctx, v->data(), v->size(), SQLITE_TRANSIENT, SQLITE_UTF8);
            return SQLITE_OK;
         }
         break;
      case ColumnKind::blob:
         if (auto* v = std::get_if<ir::Bytes>(&value->value))
         {
            sqlite3_result_blob64(ctx, v->data(), v->size(), SQLITE_TRANSIENT);
            return SQLITE_OK;
         }
         break;
      case ColumnKind::account:
         // The wire type of an AccountNumber is a record of one u64
         if (auto* v = std::get_if<ir::Record>(&value->value); v && v->size() == 1)
            if (auto* number = std::get_if<ir::Unsigned>(&(*v)[0].second.value))
            {
               auto s = AccountNumber{static_cast<std::uint64_t>(number->value)}.str();
               sqlite3_result_text64(ctx, s.data(), s.size(), SQLITE_TRANSIENT, SQLITE_UTF8);
               return SQLITE_OK;
            }
         break;
      case ColumnKind::json:
         break;
   }
   // json as text
   std::string result(jsonPrefix);
   if (auto status = ir::value_to_json(*type.types, *column.value, psio::ijson{}, *value, result,
                                       &psibase_builtins());
       !status.ok())
   {
      sqlite3_result_text(ctx, "The column has no JSON text", -1, SQLITE_STATIC);
      return SQLITE_ERROR;
   }
   sqlite3_result_text64(ctx, result.data(), result.size(), SQLITE_TRANSIENT, SQLITE_UTF8);
   return SQLITE_OK;
}

int event_connect(sqlite3*           db,
                  void*              pAux,
                  int                args,
                  const char* const* argv,
                  sqlite3_vtab**     ppVtab,
                  char**             err)
{
   AccountNumber service  = {};
   MethodNumber  event    = {};
   EventDb       event_db = EventDb::historyEvent;
   for (int i = 3; i < args; ++i)
   {
      std::string_view arg = argv[i];
      if (arg.starts_with("service="))
      {
         service = AccountNumber{arg.substr(8)};
      }
      else if (arg.starts_with("db="))
      {
         if (arg == "db=history")
         {
            event_db = EventDb::historyEvent;
         }
         else
         {
            check(false, "Unknown db: " + std::string(arg.substr(3)));
         }
      }
      else if (arg.starts_with("type="))
      {
         event = MethodNumber{arg.substr(5)};
      }
      else
      {
         check(false, "Unknown argument: " + std::string(arg));
      }
   }
   auto* user = (const AccountNumber*)sqlite3_get_clientdata(db, "user");
   check(user != nullptr, "username not set");
   const EventSchema* type =
       SchemaCache::instance().getSchemaType(*user, event_db, service, event);
   if (type == nullptr)
      return SQLITE_ERROR;
   auto                vtab = std::make_unique<EventVTab>(event_db, service, event, type);
   std::vector<char>   index;
   psio::vector_stream stream{index};
   stream.write("CREATE TABLE e(", 15);
   getColumns(*vtab->rowType, stream);
   // (a table with no column has none before it to follow)
   if (!vtab->rowType->columns.empty())
      stream.write(",", 1);
   stream.write(anyAccountColumn, sizeof(anyAccountColumn) - 1);
   stream.write(" HIDDEN TEXT COLLATE ACCOUNT", 28);
   for (const auto& group : vtab->groups)
      for (std::size_t i = 0; i < group.size(); ++i)
      {
         const auto&       column = vtab->rowType->columns[group.def.members[0][i]];
         const std::string text =
             "," + quoteIdentifier(group.def.name + "_" + std::to_string(i)) + " HIDDEN" +
             (column.kind == ColumnKind::account
                  ? " TEXT COLLATE ACCOUNT"
                  : column.kind == ColumnKind::integer ? " INTEGER"
                                                       : column.kind == ColumnKind::text ? " TEXT" : " BLOB");
         stream.write(text.data(), text.size());
      }
   stream.write(")", 2);
   if (int failed = sqlite3_declare_vtab(db, index.data()))
   {
      // Kept, with the event's name and in SQLite's words, for the
      // statement that fails for want of the table: see sqlQueryImpl.
      // (What can still fail: two columns with one name, as SQL compares
      // names, or a column named as a hidden one is; a name with a zero
      // byte in it, which ends the text.)
      if (auto* undeclared =
              static_cast<std::vector<std::string>*>(sqlite3_get_clientdata(db, "undeclared")))
         undeclared->push_back("the table of the event " + vtab->tableName() +
                               " cannot be declared: " + sqlite3_errmsg(db));
      return failed;
   }
   *ppVtab = vtab.release();
   return SQLITE_OK;
}

int event_disconnect(sqlite3_vtab* vtab)
{
   delete static_cast<EventVTab*>(vtab);
   return SQLITE_OK;
}

struct IndexConstraints
{
   bool usable : 1;
   bool unique : 1;
   bool eq : 1;
   bool upper : 1;
   bool lower : 1;
   int  limit = -1;
   int  estimatedCost() const
   {
      if (!usable)
         return 1000000;
      int cost;
      if (eq && unique)
         cost = 1;
      else if (eq && !unique)
         cost = 10;
      else if (lower && upper)
         cost = 300;
      else if (lower || upper)
         cost = 500;
      else
         cost = 1000;
      if (limit >= 0 && limit < cost)
         cost = limit;
      return cost;
   }
   friend bool operator==(const IndexConstraints&, const IndexConstraints&) = default;
};
auto operator<=>(const IndexConstraints& lhs, const IndexConstraints& rhs)
{
   return lhs.estimatedCost() <=> rhs.estimatedCost();
}

// A single-column ORDER BY can be satisfied by scanning that column's index.
// If the query also has a LIMIT, the scan stops after that many rows, so lower
// that column's cost accordingly.
void applyOrderByLimitCost(sqlite3_index_info* info, IndexConstraints& orderByCol)
{
   auto constraintRange =
       std::ranges::subrange(info->aConstraint, info->aConstraint + info->nConstraint);
   auto limitConstraint = std::ranges::find_if(
       constraintRange, [](auto& c) { return c.op == SQLITE_INDEX_CONSTRAINT_LIMIT; });
   if (limitConstraint == constraintRange.end())
      return;

   const int      i     = static_cast<int>(limitConstraint - info->aConstraint);
   sqlite3_value* value = nullptr;
   if (sqlite3_vtab_rhs_value(info, i, &value) == SQLITE_OK)
      orderByCol.limit = sqlite3_value_int64(value);
}

// The bounds on the row number that a query has, as arguments of the plan
void appendRowBounds(sqlite3_index_info* info, char* buf, int& argc)
{
   for (int j = 0; j < info->nConstraint; ++j)
   {
      if (!info->aConstraint[j].usable || info->aConstraint[j].iColumn != -1)
         continue;
      char type = 0;
      switch (info->aConstraint[j].op)
      {
         case SQLITE_INDEX_CONSTRAINT_EQ: type = '='; break;
         case SQLITE_INDEX_CONSTRAINT_LT: type = ')'; break;
         case SQLITE_INDEX_CONSTRAINT_LE: type = ']'; break;
         case SQLITE_INDEX_CONSTRAINT_GT: type = '('; break;
         case SQLITE_INDEX_CONSTRAINT_GE: type = '['; break;
      }
      if (type)
      {
         buf[++argc]                         = type;
         info->aConstraintUsage[j].argvIndex = argc;
      }
   }
}

// A query that constrains a group's hidden column: every component of the
// group and its second column with `=`, answered from the members'
// indexes, or refused in words. (SQLITE_CONSTRAINT, no plan, only where a
// value is not to be had in this order of a join.)
int group_best_index(EventVTab* vtab, sqlite3_index_info* info, std::size_t g)
{
   const auto&       group = vtab->groups[g];
   const std::string name  = group.def.name;
   const auto&       second = vtab->rowType->columns[group.def.second];
   const std::string how =
       "The columns " + name + "_0 ... " + name + "_" + std::to_string(group.size() - 1) +
       " of " + vtab->tableName() + " are asked all together, each with =, and with " +
       second.name + " = a value";
   std::vector<int> found(group.size(), -1);
   int              foundSecond = -1;
   for (int i = 0; i < info->nConstraint; ++i)
   {
      const auto& constraint = info->aConstraint[i];
      std::size_t cg, component;
      if (vtab->groupColumn(constraint.iColumn, cg, component))
      {
         if (cg != g)
            abortMessage(how + ", and with no other group's");
         if (!constraint.usable)
            return SQLITE_CONSTRAINT;
         // (What a component equals is this reader's to say, in
         // event_filter: the constraint is not checked again by SQLite,
         // whatever collation the query names.)
         if (constraint.op != SQLITE_INDEX_CONSTRAINT_EQ || found[component] != -1)
            abortMessage(how + " (" + name + "_" + std::to_string(component) + " is not)");
         found[component] = i;
      }
      else if (constraint.iColumn == group.def.second && constraint.usable &&
               constraint.op == SQLITE_INDEX_CONSTRAINT_EQ && foundSecond == -1 &&
               sqlite3_vtab_collation(info, i) == vtab->get_collation(constraint.iColumn))
         foundSecond = i;
   }
   if (foundSecond == -1)
      abortMessage(how + " (" + second.name + " is not)");
   if (auto missing = std::ranges::find(found, -1); missing != found.end())
      abortMessage(how + " (" + name + "_" + std::to_string(missing - found.begin()) +
                   " is not)");
   // Never answered by reading other rows
   if (!group.ready)
      abortMessage("The index " + name + " of " + vtab->tableName() +
                   " is being built: ask again later");
   auto buf  = static_cast<char*>(alloca(info->nConstraint + 3));
   int  argc = 0;
   bool desc = false;
   if (info->nOrderBy == 1 && info->aOrderBy[0].iColumn == -1)
   {
      info->orderByConsumed = 1;
      desc                  = info->aOrderBy[0].desc;
   }
   buf[0] = desc ? '-' : '+';
   for (int i : found)
   {
      buf[++argc]                         = '=';
      info->aConstraintUsage[i].argvIndex = argc;
      info->aConstraintUsage[i].omit      = 1;
   }
   buf[++argc]                                   = '#';
   info->aConstraintUsage[foundSecond].argvIndex = argc;
   appendRowBounds(info, buf, argc);
   buf[argc + 1] = '\0';
   info->idxNum  = groupPlan - static_cast<int>(g);
   info->idxStr  = (char*)sqlite3_malloc(argc + 2);
   if (!info->idxStr)
      return SQLITE_NOMEM;
   std::memcpy(info->idxStr, buf, argc + 2);
   info->needToFreeIdxStr = 1;
   info->estimatedCost    = 5;
   return SQLITE_OK;
}

int event_best_index(sqlite3_vtab* base_vtab, sqlite3_index_info* info)
{
   auto vtab = static_cast<EventVTab*>(base_vtab);
   for (int i = 0; i < info->nConstraint; ++i)
   {
      std::size_t group, component;
      if (vtab->groupColumn(info->aConstraint[i].iColumn, group, component))
         return group_best_index(vtab, info, group);
   }
   // `any_account = ?`: the indexes of the account columns, merged in the
   // order of the rows. With it go the bounds on the row number (paging).
   const int anyAccount = static_cast<int>(vtab->rowType->columns.size());
   for (int i = 0; i < info->nConstraint; ++i)
   {
      if (info->aConstraint[i].iColumn != anyAccount)
         continue;
      // Asked for any other way, or of a table that has no indexed
      // account column, there is no plan: the query is refused
      if (!info->aConstraint[i].usable || info->aConstraint[i].op != SQLITE_INDEX_CONSTRAINT_EQ ||
          vtab->accountColumns().empty())
         return SQLITE_CONSTRAINT;
      auto buf  = static_cast<char*>(alloca(info->nConstraint + 3));
      int  argc = 0;
      bool desc = false;
      if (info->nOrderBy == 1 && info->aOrderBy[0].iColumn == -1)
      {
         info->orderByConsumed = 1;
         desc                  = info->aOrderBy[0].desc;
      }
      buf[0]                                 = desc ? '-' : '+';
      buf[++argc]                            = '=';
      info->aConstraintUsage[i].argvIndex    = argc;
      info->aConstraintUsage[i].omit         = 1;
      // With an equality on another column for which every account
      // column has an index over the two: those indexes are merged, and
      // the query comes to the rows that have both
      int plan = mergePlan;
      for (int j = 0; j < info->nConstraint && plan == mergePlan; ++j)
      {
         const auto& other = info->aConstraint[j];
         if (!other.usable || other.op != SQLITE_INDEX_CONSTRAINT_EQ || other.iColumn < 0 ||
             other.iColumn >= anyAccount ||
             sqlite3_vtab_collation(info, j) != vtab->get_collation(other.iColumn) ||
             vtab->composites(other.iColumn).empty())
            continue;
         // (a value of these has no key to seek: value_to_key)
         if (const auto kind = vtab->rowType->columns[other.iColumn].kind;
             kind == ColumnKind::boolean || kind == ColumnKind::json)
            continue;
         buf[++argc]                         = '#';
         info->aConstraintUsage[j].argvIndex = argc;
         plan                                = mergePlan - 1 - other.iColumn;
      }
      appendRowBounds(info, buf, argc);
      buf[argc + 1] = '\0';
      info->idxNum  = plan;
      info->idxStr  = (char*)sqlite3_malloc(argc + 2);
      if (!info->idxStr)
         return SQLITE_NOMEM;
      std::memcpy(info->idxStr, buf, argc + 2);
      info->needToFreeIdxStr = 1;
      info->estimatedCost    = 5;
      return SQLITE_OK;
   }
   std::vector<IndexConstraints> constraints(vtab->rowType->columns.size() + 1);
   constraints[0] = {.usable = true, .unique = true};
   // (An index over two columns has its rows in the order of the second
   // column within a value of the first: it is not what answers a
   // constraint on the first alone here.)
   for (const auto& index : vtab->indexes)
   {
      if (!index.isComposite())
         constraints[index.getPos()].usable = true;
   }
   auto usableConstraint = [&](int idx)
   {
      if (!info->aConstraint[idx].usable)
         return false;
      auto column = info->aConstraint[idx].iColumn;
      if (column < 0)
         return true;
      return sqlite3_vtab_collation(info, idx) == vtab->get_collation(column);
   };
   for (int i = 0; i < info->nConstraint; ++i)
   {
      if (usableConstraint(i) && constraints[info->aConstraint[i].iColumn + 1].usable)
      {
         switch (info->aConstraint[i].op)
         {
            case SQLITE_INDEX_CONSTRAINT_EQ:
               constraints[info->aConstraint[i].iColumn + 1].eq = true;
               break;
            case SQLITE_INDEX_CONSTRAINT_LT:
            case SQLITE_INDEX_CONSTRAINT_LE:
               constraints[info->aConstraint[i].iColumn + 1].lower = true;
               break;
            case SQLITE_INDEX_CONSTRAINT_GT:
            case SQLITE_INDEX_CONSTRAINT_GE:
               constraints[info->aConstraint[i].iColumn + 1].upper = true;
               break;
         }
      }
   }

   // The limit is credited to walking the ordered column only when no
   // equality on an indexed column can be used instead: the limit counts
   // the rows the whole WHERE clause lets through, and a walk that looks
   // for a few of them goes on to the table's end.
   const bool anyEquality =
       std::ranges::any_of(constraints, [](const auto& c) { return c.usable && c.eq; });
   if (!anyEquality && info->nOrderBy == 1 && info->aOrderBy[0].iColumn < anyAccount &&
       constraints[info->aOrderBy[0].iColumn + 1].usable)
      applyOrderByLimitCost(info, constraints[info->aOrderBy[0].iColumn + 1]);

   int  best = std::ranges::min_element(constraints) - constraints.begin() - 1;
   bool desc = false;
   if (info->nOrderBy == 1 && best == info->aOrderBy[0].iColumn)
   {
      info->orderByConsumed = 1;
      desc                  = info->aOrderBy[0].desc;
   }
   auto buf  = static_cast<char*>(alloca(info->nConstraint + 2));
   int  argc = 0;
   buf[0]    = desc ? '-' : '+';
   for (int i = 0; i < info->nConstraint; ++i)
   {
      auto appendArg = [&](char type)
      {
         buf[argc + 1]                       = type;
         info->aConstraintUsage[i].argvIndex = argc + 1;
         ++argc;
      };
      if (info->aConstraint[i].iColumn == best && usableConstraint(i))
      {
         switch (info->aConstraint[i].op)
         {
            case SQLITE_INDEX_CONSTRAINT_EQ:
               appendArg('=');
               break;
            case SQLITE_INDEX_CONSTRAINT_LT:
               appendArg(')');
               break;
            case SQLITE_INDEX_CONSTRAINT_LE:
               appendArg(']');
               break;
            case SQLITE_INDEX_CONSTRAINT_GT:
               appendArg('(');
               break;
            case SQLITE_INDEX_CONSTRAINT_GE:
               appendArg('[');
               break;
         }
      }
   }
   buf[argc + 1] = '\0';
   info->idxNum  = best;
   info->idxStr  = (char*)sqlite3_malloc(argc + 2);
   if (!info->idxStr)
      return SQLITE_NOMEM;
   std::memcpy(info->idxStr, buf, argc + 2);
   info->needToFreeIdxStr = 1;
   info->estimatedCost    = constraints[best + 1].estimatedCost();
   return SQLITE_OK;
}

int event_open(sqlite3_vtab* vtab, sqlite3_vtab_cursor** result)
{
   *result = new EventCursor{*static_cast<EventVTab*>(vtab)};
   return SQLITE_OK;
}

int event_close(sqlite3_vtab_cursor* cursor)
{
   delete static_cast<EventCursor*>(cursor);
   return SQLITE_OK;
}

enum class KeyResult
{
   underflow,
   overflow,
   exact,
   rounded,
};

KeyResult int64_to_key(const Int& type, sqlite_int64 value, std::vector<char>& out)
{
   auto bytes = (type.bits + 7) / 8;
   if (type.isSigned)
   {
      std::uint64_t limit = 1ull << (type.bits - 1);
      if (value < static_cast<sqlite3_int64>(-limit))
         return KeyResult::underflow;
      if (value > static_cast<sqlite3_int64>(limit - 1))
         return KeyResult::overflow;
      value ^= (1ull << (bytes * 8 - 1));
   }
   else
   {
      if (value < 0)
         return KeyResult::underflow;
      if (static_cast<std::uint64_t>(value) > (2ull << (type.bits - 1)) - 1)
         return KeyResult::overflow;
   }
   for (int i = 0; i < bytes; ++i)
   {
      out.push_back((value >> 8 * (bytes - i - 1)) & 0xFF);
   }
   return KeyResult::exact;
}

KeyResult sql_to_key(const Int& type, sqlite3_value* key, std::vector<char>& out)
{
   switch (sqlite3_value_numeric_type(key))
   {
      case SQLITE_INTEGER:
         return int64_to_key(type, sqlite3_value_int64(key), out);
      case SQLITE_FLOAT:
      {
         double value = sqlite3_value_double(key);
         if (value >= -static_cast<double>(std::numeric_limits<sqlite3_int64>::min()))
            return KeyResult::overflow;
         if (value < static_cast<double>(std::numeric_limits<sqlite3_int64>::min()))
            return KeyResult::underflow;
         // round-to-zero
         sqlite_int64 ivalue = static_cast<sqlite_int64>(value);
         // Adjust to round-to-positive-inf
         if (static_cast<double>(ivalue) < value)
         {
            ++ivalue;
         }
         auto result = int64_to_key(type, ivalue, out);
         if (result == KeyResult::exact && static_cast<double>(ivalue) != value)
            return KeyResult::rounded;
         return result;
      }
      case SQLITE_TEXT:
      case SQLITE_BLOB:
         return KeyResult::overflow;
      case SQLITE_NULL:
         return KeyResult::underflow;
      default:
         abortMessage("Unknown sqlite3_value");
   }
}

KeyResult double_to_key(const Float& type, double value, std::vector<char>& out)
{
   if (type == Float{.exp = 11, .mantissa = 53})
   {
      psio::to_key(value, out);
      return KeyResult::exact;
   }
   else if (type == Float{.exp = 8, .mantissa = 24})
   {
      // The first float that is not below the value: its key is the key
      // of that float, not the key of the float below with a byte changed
      // (which is no neighbour when that byte is ff, or the float negative)
      const auto bound = numeric_bounds::floatAtOrAbove(value);
      psio::to_key(bound.value, out);
      return bound.above ? KeyResult::rounded : KeyResult::exact;
   }
   abortMessage("Only single and double precision floating-point are supported");
}

KeyResult sql_to_key(const Float& type, sqlite3_value* key, std::vector<char>& out)
{
   switch (sqlite3_value_numeric_type(key))
   {
      case SQLITE_INTEGER:
      {
         // An integer that no double is: the key is that of the first
         // double above it (SQLite compares the two exactly)
         const auto bound  = numeric_bounds::doubleAtOrAbove(sqlite3_value_int64(key));
         const auto result = double_to_key(type, bound.value, out);
         return bound.above ? KeyResult::rounded : result;
      }
      case SQLITE_FLOAT:
         return double_to_key(type, sqlite3_value_double(key), out);
      case SQLITE_TEXT:
      case SQLITE_BLOB:
         return KeyResult::overflow;
      case SQLITE_NULL:
         return KeyResult::underflow;
      default:
         abortMessage("Unknown sqlite3_value");
   }
}

KeyResult string_to_key(sqlite3_value* key, std::vector<char>& out)
{
   psio::to_key(std::string{reinterpret_cast<const char*>(sqlite3_value_text(key)),
                            static_cast<std::size_t>(sqlite3_value_bytes(key))},
                out);
   return KeyResult::exact;
}

KeyResult account_to_key(sqlite3_value* key, std::vector<char>& out)
{
   auto s = std::string_view{reinterpret_cast<const char*>(sqlite3_value_text(key)),
                             static_cast<std::size_t>(sqlite3_value_bytes(key))};
   psio::to_key(AccountNumber{s}, out);
   return KeyResult::exact;
}

// Whether the value is the text of an account: of the account the column
// is sought for with it. A text that is not a name is no account (it
// would be sought as account zero, the account of the columns that name
// nobody: what was minted came from nowhere), and equals none.
bool is_account_name(sqlite3_value* value)
{
   if (sqlite3_value_type(value) == SQLITE_NULL)
      return false;
   auto s = std::string_view{reinterpret_cast<const char*>(sqlite3_value_text(value)),
                             static_cast<std::size_t>(sqlite3_value_bytes(value))};
   return AccountNumber{s}.str() == s;
}

// A bound on the row number, as SQLite compares a row number with a
// value: exactly, whatever the value is (numeric_bounds::boundRow has the
// rule). A text that is a number is that number (a row number has integer
// affinity). Narrows [low, high]; false: no row is admitted.
bool boundRowId(char op, sqlite3_value* value, std::uint64_t& low, std::uint64_t& high)
{
   using numeric_bounds::ValueKind;
   switch (sqlite3_value_numeric_type(value))
   {
      case SQLITE_NULL:
         return numeric_bounds::boundRow(op, ValueKind::null, 0, 0, low, high);
      case SQLITE_INTEGER:
         return numeric_bounds::boundRow(op, ValueKind::integer, sqlite3_value_int64(value), 0, low,
                                         high);
      case SQLITE_FLOAT:
         // (never a NaN: SQLite has none, a NaN is NULL)
         return numeric_bounds::boundRow(op, ValueKind::real, 0, sqlite3_value_double(value), low,
                                         high);
      default:
         return numeric_bounds::boundRow(op, ValueKind::other, 0, 0, low, high);
   }
}

KeyResult blob_to_key(sqlite3_value* key, std::vector<char>& out)
{
   auto data = static_cast<const unsigned char*>(sqlite3_value_blob(key));
   psio::to_key(std::vector<unsigned char>{data, data + sqlite3_value_bytes(key)}, out);
   return KeyResult::exact;
}

// The key (psio::key) of an SQL value as the value of a column
KeyResult value_to_key(const EventColumn& column, sqlite3_value* key, std::vector<char>& out)
{
   switch (column.kind)
   {
      case ColumnKind::integer:
         return sql_to_key(std::get<Int>(column.scalar->value), key, out);
      case ColumnKind::real:
         return sql_to_key(std::get<Float>(column.scalar->value), key, out);
      case ColumnKind::text:
         return string_to_key(key, out);
      case ColumnKind::blob:
         return blob_to_key(key, out);
      case ColumnKind::account:
         return account_to_key(key, out);
      case ColumnKind::boolean:
      case ColumnKind::json:
         break;
   }
   abortMessage("Not implemented: a key of the column " + column.name);
}

KeyResult sql_to_key(const EventColumn& column, sqlite3_value* key, std::vector<char>& out)
{
   if (column.optional)
   {
      // psio::key of an optional: 00, or 01 and the key of the value
      if (sqlite3_value_type(key) == SQLITE_NULL)
      {
         out.push_back(0);
         return KeyResult::exact;
      }
      else
      {
         out.push_back(1);
         auto result = value_to_key(column, key, out);
         if (result == KeyResult::underflow)
            return KeyResult::rounded;
         return result;
      }
   }
   else
   {
      return value_to_key(column, key, out);
   }
}

int event_filter(sqlite3_vtab_cursor* cursor,
                 int                  index,
                 const char*          argTypes,
                 int                  argc,
                 sqlite3_value**      argv)
{
   auto*             c    = static_cast<EventCursor*>(cursor);
   auto*             vtab = static_cast<EventVTab*>(cursor->pVtab);
   c->merging             = index <= mergePlan;
   if (c->merging)
   {
      // A group's members' indexes, or any_account's
      const EventVTab::Group* group =
          index <= groupPlan ? &vtab->groups[groupPlan - index] : nullptr;
      // The second column of the indexes that are merged, if they have one
      const int other = group ? group->def.second : mergePlan - 1 - index;
      // The values that are in the indexes' keys come first
      const int first = group ? static_cast<int>(group->size()) + 1 : other >= 0 ? 2 : 1;
      c->descending = argTypes[0] == '-';
      c->idLow      = 0;
      c->idHigh     = ~std::uint64_t{0};
      c->mergeEof   = true;
      c->parts.clear();
      // The account: a text that is the name of one. NULL equals nothing,
      // and neither a number nor a text that is no name is an account; the
      // empty name is the account of the columns that name nobody, which
      // is not asked for here.
      bool none = false;
      if (!group)
         none = sqlite3_value_type(argv[0]) != SQLITE_TEXT || !is_account_name(argv[0]) ||
                sqlite3_value_bytes(argv[0]) == 0;
      else
         // A group's component equals a value of its own type: an account
         // the name of one, a string a text, bytes a blob, and an integer
         // a number or a text that is one (sql_to_key). NULL equals nothing.
         for (std::size_t i = 0; i < group->size() && !none; ++i)
            switch (vtab->rowType->columns[group->def.members[0][i]].kind)
            {
               case ColumnKind::account:
                  none = sqlite3_value_type(argv[i]) != SQLITE_TEXT || !is_account_name(argv[i]);
                  break;
               case ColumnKind::text:
                  none = sqlite3_value_type(argv[i]) != SQLITE_TEXT;
                  break;
               case ColumnKind::blob:
                  none = sqlite3_value_type(argv[i]) != SQLITE_BLOB;
                  break;
               default:
                  none = sqlite3_value_type(argv[i]) == SQLITE_NULL;
            }
      // The value of the second column: NULL equals nothing
      if (other >= 0 && sqlite3_value_type(argv[first - 1]) == SQLITE_NULL)
         none = true;
      // The bounds on the row number (before them: the account, and the
      // value of the second column)
      for (int i = first; i < argc && !none; ++i)
         none = !boundRowId(argTypes[i + 1], argv[i], c->idLow, c->idHigh);
      if (none || c->idLow > c->idHigh)
         return SQLITE_OK;
      // The indexes that are merged, and the columns in the keys of each:
      // the value of the i-th of them is argv[i]
      struct Merged
      {
         std::uint8_t              id;
         std::vector<std::uint8_t> columns;
      };
      std::vector<Merged> merged;
      if (group)
         for (std::size_t m = 0; m < group->def.members.size(); ++m)
         {
            const auto info =
                SecondaryIndexInfo::tuple(static_cast<std::uint8_t>(group->def.firstSlot + m));
            merged.push_back({info.id(), group->def.members[m]});
            merged.back().columns.push_back(group->def.second);
         }
      else if (other >= 0)
         for (const auto& info : vtab->composites(other))
            merged.push_back({info.id(), {info.first(), info.second()}});
      else
         for (int column : vtab->accountColumns())
            merged.push_back({static_cast<std::uint8_t>(column), {static_cast<std::uint8_t>(column)}});
      for (const auto& info : merged)
      {
         EventCursor::Part part;
         part.lower = vtab->key();
         part.lower.push_back(static_cast<char>(info.id));
         c->prefixLen = part.lower.size();
         // An account that cannot be one (the text is no account name) is
         // in no row; nor is a value a column cannot have
         bool exact = true;
         for (std::size_t i = 0; i < info.columns.size() && exact; ++i)
            exact = sql_to_key(vtab->rowType->columns[info.columns[i]], argv[i], part.lower) ==
                    KeyResult::exact;
         if (!exact)
            continue;
         // A row whose values are more bytes than a group's key has is
         // not in the index: a query for such values is not answered
         if (group && part.lower.size() - c->prefixLen > ColumnGroup::maxKeySize)
            abortMessage("The values asked of " + group->def.name + " of " + vtab->tableName() +
                         " are more than " + std::to_string(ColumnGroup::maxKeySize) +
                         " bytes in a key: rows with such values are not in the index");
         part.upper = part.lower;
         {
            // The first key after the value's: its last byte that is not
            // 0xff, one greater
            std::size_t i = part.upper.size();
            bool        more = false;
            while (i > c->prefixLen)
               if (++part.upper[--i] != 0)
               {
                  more = true;
                  break;
               }
            if (!more)
               part.upper.clear();
         }
         c->partStart(part);
         c->parts.push_back(std::move(part));
      }
      c->mergeLoad();
      return SQLITE_OK;
   }
   std::vector<char> key = vtab->key();
   key.push_back(static_cast<char>(index));
   c->prefixLen = key.size();
   c->key       = key;
   // xFilter may be called multiple times to restart a scan on the same
   // cursor; the upper bound must not leak from a previous filter.
   c->end.clear();
   const EventColumn& keyType =
       index >= 0 ? vtab->rowType->columns[index] : eventNumberColumn();
   auto incKey  = [&](std::vector<char>& k)
   {
      std::size_t i = k.size();
      while (i > c->prefixLen)
      {
         if (++k[--i] != 0)
         {
            return true;
         }
      }
      return false;
   };
   auto incExactKey = [&](std::vector<char>& k, KeyResult& adj)
   {
      if (adj == KeyResult::exact)
         if (!incKey(key))
            adj = KeyResult::overflow;
   };
   for (int i = 0; i < argc; ++i)
   {
      // A comparison with NULL admits no row (IS NULL is not asked here)
      if (sqlite3_value_type(argv[i]) == SQLITE_NULL)
         return c->setEof();
      key.resize(c->prefixLen);
      auto adj = sql_to_key(keyType, argv[i], key);
      switch (argTypes[i + 1])
      {
         case '=':
            // An account column equals the name of an account, and no
            // other text (which would be sought, and compared, as account
            // zero)
            if (keyType.kind == ColumnKind::account && !is_account_name(argv[i]))
               return c->setEof();
            if (adj != KeyResult::exact)
               return c->setEof();
            c->key = key;
            c->end = c->key;
            if (!incKey(c->end))
               c->end.clear();
            break;
         case '(':
            incExactKey(key, adj);
            [[fallthrough]];
         case '[':
            if (adj == KeyResult::overflow)
               return c->setEof();
            if (compare_blob(key, c->key) > 0)
               c->key = key;
            break;
         case ']':
            incExactKey(key, adj);
            [[fallthrough]];
         case ')':
            if (adj == KeyResult::underflow)
               return c->setEof();
            if (adj != KeyResult::overflow && (c->end.empty() || compare_blob(key, c->end) < 0))
               c->end = key;
            break;
      }
   }
   c->descending = (argTypes[0] == '-');
   if (c->descending)
   {
      std::vector<char> upper = std::move(c->end);
      c->end                  = std::move(c->key);
      if (upper.empty())
      {
         c->key.assign(c->end.begin(), c->end.begin() + c->prefixLen);
         c->seekLast();
      }
      else
      {
         c->key = std::move(upper);
         c->seekPrev();
      }
   }
   else
   {
      c->seek();
   }
   return SQLITE_OK;
}

sqlite3_module eventModule = {
    .iVersion    = 4,
    .xCreate     = event_connect,
    .xConnect    = event_connect,
    .xBestIndex  = event_best_index,
    .xDisconnect = event_disconnect,
    .xDestroy    = event_disconnect,
    .xOpen       = event_open,
    .xClose      = event_close,
    .xFilter     = event_filter,
    .xNext       = event_next,
    .xEof        = event_eof,
    .xColumn     = event_column,
    .xRowid      = event_rowid,
};

// Appends `"<column name>":<value>` of column i of the current row.
// INTEGER and REAL are numbers (a 64-bit integer beyond 2^53 - 1 is a
// decimal string, as everywhere in I-JSON), TEXT a string (a JSON column
// is its value), BLOB upper-case hex. A value with no JSON text (a
// non-finite REAL, TEXT that is not UTF-8) is null.
void column_to_json(sqlite3_stmt* stmt, int i, std::vector<char>& out)
{
   auto write = [&](std::string_view text) { out.insert(out.end(), text.begin(), text.end()); };
   auto value = [&](const auto& v)
   {
      if (!psio::encode_json_checked(psio::ijson{}, v, out).ok())
         write("null");
   };
   value(std::string_view{sqlite3_column_name(stmt, i)});
   write(":");
   switch (sqlite3_column_type(stmt, i))
   {
      case SQLITE_INTEGER:
         value(static_cast<std::int64_t>(sqlite3_column_int64(stmt, i)));
         break;
      case SQLITE_FLOAT:
         value(sqlite3_column_double(stmt, i));
         break;
      case SQLITE_TEXT:
      {
         auto result = std::string_view{reinterpret_cast<const char*>(sqlite3_column_text(stmt, i)),
                                        static_cast<std::size_t>(sqlite3_column_bytes(stmt, i))};
         if (result.starts_with(jsonPrefix))
         {
            result.remove_prefix(jsonPrefix.size());
            write(result);
         }
         else
            value(result);
         break;
      }
      case SQLITE_BLOB:
         value(std::span<const char>{reinterpret_cast<const char*>(sqlite3_column_blob(stmt, i)),
                                     static_cast<std::size_t>(sqlite3_column_bytes(stmt, i))});
         break;
      case SQLITE_NULL:
         write("null");
         break;
   }
}

int ignore_row(void*, int, char**, char**)
{
   return SQLITE_OK;
}

using namespace psibase;
using namespace UserService;

void load_tables(sqlite3* db, std::string_view sql)
{
   std::regex          table_re("\"(history|ui|events).([-a-zA-Z0-9]+).([_a-zA-Z0-9]+)\"");
   std::regex_iterator iter(sql.begin(), sql.end(), table_re);
   decltype(iter)      end;
   std::string         stmt;
   for (const auto& match : std::ranges::subrange(iter, end))
   {
      std::string serviceStr = match[2].str();
      if (serviceStr != AccountNumber{serviceStr}.str())
         continue;
      std::string typeStr = match[3].str();
      if (MethodNumber{typeStr} == MethodNumber{})
         continue;
      // (The table's name is quoted, and so are the columns' where the
      // table is declared: event_connect. No part of this name has a quote
      // in it to double, by the pattern above.)
      stmt += "CREATE VIRTUAL TABLE IF NOT EXISTS \"";
      stmt += match[1].str();
      stmt += '.';
      stmt += serviceStr;
      stmt += '.';
      stmt += typeStr;
      stmt += "\" USING events(db=";
      stmt += match[1].str();
      stmt += ",service=";
      stmt += serviceStr;
      stmt += ",type=";
      stmt += typeStr;
      stmt += ")";
      // ignore errors. the error will be reported later as
      // accessing a table that doesn't exist in the main query (and with
      // it why the table could not be declared, if that is what failed)
      sqlite3_exec(db, stmt.c_str(), ignore_row, nullptr, nullptr);
      stmt.clear();
   }
}

static std::vector<char> sqlQueryImpl(AccountNumber                   user,
                                      std::string_view                query,
                                      const std::vector<std::string>& params)
{
   sqlite3* db;
   if (int err = sqlite3_open(":memory:", &db))
   {
      abortMessage(std::string("sqlite3_open: ") + sqlite3_errstr(err));
   }
   // How many rows the statements so far have come to: what a query
   // costs, for whoever writes one and for tests
   //   SELECT ...; SELECT events_rows_visited()
   if (int err = sqlite3_create_function(
           db, "events_rows_visited", 0, SQLITE_UTF8, nullptr,
           [](sqlite3_context* ctx, int, sqlite3_value**)
           { sqlite3_result_int64(ctx, static_cast<sqlite3_int64>(rowsVisitedInAll)); },
           nullptr, nullptr))
   {
      abortMessage(std::string("sqlite3_create_function: ") + sqlite3_errstr(err));
   }
   if (int err = sqlite3_create_module(db, "events", &eventModule, nullptr))
   {
      abortMessage(std::string("sqlite3_create_module: ") + sqlite3_errstr(err));
   }
   if (int err = sqlite3_collation_needed(db, nullptr, &register_collation))
   {
      abortMessage(std::string("sqlite3_collation_needed: ") + sqlite3_errstr(err));
   }
   if (int err = sqlite3_set_clientdata(db, "user", &user, nullptr))
   {
      abortMessage(std::string("sqlite3_set_clientdata: ") + sqlite3_errstr(err));
   }
   // The event tables that could not be declared, each with its event's
   // name and what SQLite said of the declaration (event_connect). A
   // statement that needs one fails with no more than "no such table":
   // what is kept here is said with it.
   std::vector<std::string> undeclared;
   if (int err = sqlite3_set_clientdata(db, "undeclared", &undeclared, nullptr))
   {
      abortMessage(std::string("sqlite3_set_clientdata: ") + sqlite3_errstr(err));
   }
   auto failed = [&](const char* what)
   {
      std::string message = std::string(what) + ": " + sqlite3_errmsg(db);
      for (const auto& why : undeclared)
         message += " (" + why + ")";
      abortMessage(message);
   };
   load_tables(db, query);
   std::vector<char> result;
   {
      check(query.size() <= std::numeric_limits<int>::max(), "Query too large");
      const char*         ptr = query.data();
      const char*         end = query.data() + query.size();
      bool                firstRow = true;
      result.push_back('[');
      while (ptr != end)
      {
         sqlite3_stmt* stmt;
         if (int err = sqlite3_prepare_v2(db, ptr, static_cast<int>(end - ptr), &stmt, &ptr))
         {
            failed("sqlite3_prepare_v2");
         }
         // Each statement is a page of its own
         rowsVisited = 0;
         for (std::size_t i = 0; i < params.size(); ++i)
         {
            if (int err = sqlite3_bind_text64(stmt, static_cast<int>(i + 1), params[i].c_str(),
                                              static_cast<sqlite3_uint64>(params[i].size()),
                                              SQLITE_STATIC, SQLITE_UTF8))
            {
               abortMessage(std::string("sqlite3_bind_text64: ") + sqlite3_errmsg(db));
            }
         }
         while (true)
         {
            int err = sqlite3_step(stmt);
            if (err == SQLITE_ROW)
            {
               if (firstRow)
                  firstRow = false;
               else
                  result.push_back(',');
               result.push_back('{');
               int nColumns = sqlite3_column_count(stmt);
               for (int i = 0; i < nColumns; ++i)
               {
                  if (i != 0)
                     result.push_back(',');
                  column_to_json(stmt, i, result);
               }
               result.push_back('}');
            }
            else
            {
               if (err != SQLITE_DONE)
               {
                  failed("sqlite3_prepare_v2");
               }
               break;
            }
         }
         if (int err = sqlite3_finalize(stmt))
         {
            abortMessage(std::string("sqlite3_prepare_v2: ") + sqlite3_errmsg(db));
         }
      }
      result.push_back(']');
   }

   return result;
}

std::vector<char> REvents::sqlQuery(const std::string&              query,
                                    const std::vector<std::string>& params)
{
   return sqlQueryImpl(getSender(), query, params);
}

std::optional<HttpReply> REvents::serveSys(const HttpRequest&           request,
                                           std::optional<std::int32_t>  socket,
                                           std::optional<AccountNumber> user)
{
   check(getSender() == SystemService::HttpServer::service, "wrong sender");

   if (request.target != "/sql")
      return {};

   if (!to<LocalService::XAdmin>().isAdmin(user, socket, forwardedFor(request)))
   {
      std::string_view msg = "Not authorized";
      return HttpReply{.status      = user ? HttpStatus::forbidden : HttpStatus::unauthorized,
                       .contentType = "text/html",
                       .body        = std::vector(msg.begin(), msg.end())};
   }

   return HttpReply{
       .contentType = "application/json",
       .body = sqlQueryImpl(AccountNumber{}, {request.body.data(), request.body.size()}, {})};
}

PSIBASE_DISPATCH(UserService::REvents)
