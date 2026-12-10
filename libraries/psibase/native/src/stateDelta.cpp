#include <psibase/stateDelta.hpp>

#include <psibase/db.hpp>

#include <algorithm>
#include <cstdio>
#include <cstring>

namespace psibase::state_delta
{
   namespace
   {
      [[noreturn]] void fault(const std::string& what)
      {
         throw Fault("state delta: " + what);
      }

      int compare(View a, View b)
      {
         auto n = std::min(a.size(), b.size());
         if (n)
            if (int c = std::memcmp(a.data(), b.data(), n))
               return c;
         return a.size() < b.size() ? -1 : a.size() > b.size() ? 1 : 0;
      }

      std::uint64_t readLength(View& in)
      {
         std::uint64_t result = 0;
         for (unsigned shift = 0; shift < 64; shift += 7)
         {
            if (in.empty())
               fault("the bytes end inside a length");
            auto b = in.front();
            in     = in.subspan(1);
            if (shift == 63 && b > 1)
               fault("a length is more than 64 bits");
            result |= std::uint64_t(b & 0x7f) << shift;
            if (!(b & 0x80))
            {
               if (b == 0 && shift != 0)
                  fault("a length is not in its shortest form");
               return result;
            }
         }
         fault("a length is more than 64 bits");
      }

      void append(Bytes& out, View in)
      {
         out.insert(out.end(), in.begin(), in.end());
      }

      void writeU32(Bytes& out, std::uint32_t v)
      {
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<unsigned char>(v >> (8 * i)));
      }

      bool covered(std::uint32_t database)
      {
         return database <= dbLast;
      }
   }  // namespace

   void writeLength(Bytes& out, std::uint64_t value)
   {
      while (value >= 0x80)
      {
         out.push_back(static_cast<unsigned char>(value) | 0x80);
         value >>= 7;
      }
      out.push_back(static_cast<unsigned char>(value));
   }

   Bytes encodeRuns(View x)
   {
      Bytes       out;
      std::size_t i = 0, n = x.size();
      while (i < n)
      {
         std::size_t zeros = 0;
         while (i + zeros < n && x[i + zeros] == 0)
            ++zeros;
         i += zeros;
         // The literal run: from a byte that is not zero, over gaps of one
         // or two zero bytes that a byte that is not zero follows.
         std::size_t end = i;
         while (end < n)
         {
            // x[end] is not zero
            ++end;
            std::size_t gap = 0;
            while (end + gap < n && x[end + gap] == 0)
               ++gap;
            if (gap <= 2 && end + gap < n)
               end += gap;  // the next byte is not zero: go on
            else
               break;
         }
         writeLength(out, zeros);
         writeLength(out, end - i);
         append(out, x.subspan(i, end - i));
         i = end;
      }
      return out;
   }

   Bytes decodeRuns(View runs, std::uint64_t valueLength, bool byTheRule)
   {
      // (A part's value is a row: it fits in memory.)
      auto  in = runs;
      Bytes x;
      x.reserve(valueLength);
      while (x.size() < valueLength)
      {
         auto zeros   = readLength(in);
         auto literal = readLength(in);
         if (zeros > valueLength - x.size() || literal > valueLength - x.size() - zeros)
            fault("the runs of a part are longer than its value");
         if (literal > in.size())
            fault("the bytes end inside a part");
         x.insert(x.end(), zeros, 0);
         append(x, in.first(literal));
         in = in.subspan(literal);
      }
      if (!in.empty())
         fault("the runs of a part are longer than its value");
      if (byTheRule)
         if (auto again = encodeRuns(x);
             again.size() != runs.size() || !std::equal(again.begin(), again.end(), runs.begin()))
            fault("the runs of a part are not written by the run rule");
      return x;
   }

   // ---- Reader ----

   Reader::Reader(View delta) : _in(delta)
   {
      if (_in.size() < 14 || std::memcmp(_in.data(), magic, 4) != 0)
         fault("not a state delta (no PSSD at its beginning)");
      if (_in[4] != version)
         fault("version " + std::to_string(_in[4]) + " is not known");
      auto u32 = [&](std::size_t at)
      {
         return std::uint32_t(_in[at]) | std::uint32_t(_in[at + 1]) << 8 |
                std::uint32_t(_in[at + 2]) << 16 | std::uint32_t(_in[at + 3]) << 24;
      };
      _first = u32(5);
      _last  = u32(9);
      if (_first > _last)
         fault("the first block of the range is after the last");
      _in = _in.subspan(13);
   }

   std::uint64_t Reader::length()
   {
      return readLength(_in);
   }

   View Reader::take(std::uint64_t n)
   {
      if (n > _in.size())
         fault("the bytes end inside a record");
      auto result = _in.first(n);
      _in         = _in.subspan(n);
      return result;
   }

   std::optional<Record> Reader::next()
   {
      if (_done)
         return std::nullopt;
      bool newDatabase = false;
      for (;;)
      {
         if (_in.empty())
            fault("the bytes end with no end record");
         auto tag = take(1)[0];
         if (tag == static_cast<unsigned char>(Kind::end))
         {
            if (newDatabase)
               fault("a database record has no row");
            if (!_in.empty())
               fault("bytes follow the end record");
            _done = true;
            return std::nullopt;
         }
         if (tag == static_cast<unsigned char>(Kind::database))
         {
            if (newDatabase)
               fault("a database record has no row");
            auto          b = take(4);
            std::uint32_t database =
                std::uint32_t(b[0]) | std::uint32_t(b[1]) << 8 | std::uint32_t(b[2]) << 16 |
                std::uint32_t(b[3]) << 24;
            if (!covered(database))
               fault("database " + std::to_string(database) + " is not one a delta covers");
            if (_anyDatabase && database <= _database)
               fault("the databases are not in ascending order");
            _database    = database;
            _anyDatabase = true;
            _anyKey      = false;
            newDatabase  = true;
            continue;
         }
         if (tag != static_cast<unsigned char>(Kind::put) &&
             tag != static_cast<unsigned char>(Kind::remove) &&
             tag != static_cast<unsigned char>(Kind::part))
            fault("record type " + std::to_string(tag) + " is not known");
         if (!_anyDatabase)
            fault("a row comes before any database record");
         Record r;
         r.kind     = static_cast<Kind>(tag);
         r.database = _database;
         r.key      = take(length());
         if (_anyKey && compare(_key, r.key) >= 0)
            fault("the keys of a database are not in ascending order");
         _key    = r.key;
         _anyKey = true;
         if (r.kind == Kind::put)
         {
            r.valueLength = length();
            r.body        = take(r.valueLength);
         }
         else if (r.kind == Kind::part)
         {
            r.valueLength = length();
            // The runs end where they cover the value.
            auto          start   = _in;
            std::uint64_t covered = 0;
            while (covered < r.valueLength)
            {
               auto zeros   = length();
               auto literal = length();
               if (zeros > r.valueLength - covered || literal > r.valueLength - covered - zeros)
                  fault("the runs of a part are longer than its value");
               take(literal);
               covered += zeros + literal;
            }
            r.body = start.first(start.size() - _in.size());
         }
         return r;
      }
   }

   // ---- Writer ----

   Writer::Writer(std::uint32_t first, std::uint32_t last)
   {
      if (first > last)
         fault("the first block of the range is after the last");
      _out.assign(magic, magic + 4);
      _out.push_back(version);
      writeU32(_out, first);
      writeU32(_out, last);
   }

   void Writer::row(Kind kind, std::uint32_t database, View key)
   {
      if (!covered(database))
         fault("database " + std::to_string(database) + " is not one a delta covers");
      if (!_anyDatabase || database != _database)
      {
         if (_anyDatabase && database < _database)
            fault("the databases are not in ascending order");
         _out.push_back(static_cast<unsigned char>(Kind::database));
         writeU32(_out, database);
         _database    = database;
         _anyDatabase = true;
         _anyKey      = false;
      }
      if (_anyKey && compare(_key, key) >= 0)
         fault("the keys of a database are not in ascending order");
      _key.assign(key.begin(), key.end());
      _anyKey = true;
      _out.push_back(static_cast<unsigned char>(kind));
      writeLength(_out, key.size());
      append(_out, key);
   }

   void Writer::put(std::uint32_t database, View key, View value)
   {
      row(Kind::put, database, key);
      writeLength(_out, value.size());
      append(_out, value);
   }

   void Writer::remove(std::uint32_t database, View key)
   {
      row(Kind::remove, database, key);
   }

   void Writer::part(std::uint32_t database, View key, View x)
   {
      row(Kind::part, database, key);
      writeLength(_out, x.size());
      append(_out, encodeRuns(x));
   }

   void Writer::partAsRead(std::uint32_t database, View key, std::uint64_t valueLength, View runs)
   {
      row(Kind::part, database, key);
      writeLength(_out, valueLength);
      append(_out, runs);
   }

   Bytes Writer::finish()
   {
      _out.push_back(static_cast<unsigned char>(Kind::end));
      return std::move(_out);
   }

   Bytes blockDelta(std::uint32_t block, std::span<const Change> changes)
   {
      Writer out{block, block};
      for (const auto& change : changes)
      {
         if (!change.after)
            out.remove(change.database, change.key);
         else if (change.before && change.before->size() == change.after->size())
         {
            Bytes x(change.after->size());
            for (std::size_t i = 0; i < x.size(); ++i)
               x[i] = (*change.before)[i] ^ (*change.after)[i];
            // A part only when its runs are fewer bytes than the value
            if (encodeRuns(x).size() < x.size())
               out.part(change.database, change.key, x);
            else
               out.put(change.database, change.key, *change.after);
         }
         else
            out.put(change.database, change.key, *change.after);
      }
      return out.finish();
   }

   FileId fileId(View delta)
   {
      std::vector<std::pair<Checksum256, std::uint32_t>> chunks;
      for (std::size_t at = 0; at < delta.size() || chunks.empty(); at += site_files::chunkSize)
      {
         auto n = std::min(site_files::chunkSize, delta.size() - at);
         chunks.push_back({sha256(delta.data() + at, n), static_cast<std::uint32_t>(n)});
      }
      auto [root, nodes] = site_files::buildTree(chunks);
      FileId result;
      result.ref   = {root.digest, delta.size()};
      result.cid   = root;
      result.tsize = nodes.empty() ? delta.size() : nodes.back().tsize;
      return result;
   }

   // ---- the merge ----

   Bytes merge(std::span<const View> inputs, bool toBase)
   {
      if (toBase && inputs.empty())
         fault("the merge is refused: the base is merged from one delta or more");
      if (!toBase && inputs.size() < 2)
         fault("the merge is refused: a merge has two inputs or more");
      std::vector<Reader> readers;
      for (auto input : inputs)
      {
         readers.emplace_back(input);
         if (readers.size() > 1 &&
             (readers[readers.size() - 2].last() == 0xffffffffu ||
              readers.back().first() != readers[readers.size() - 2].last() + 1))
            fault("the merge is refused: the range " + entryName(readers.back().first(),
                                                                  readers.back().last()) +
                  " does not adjoin " +
                  entryName(readers[readers.size() - 2].first(),
                            readers[readers.size() - 2].last()));
      }
      Writer                             out{readers.front().first(), readers.back().last()};
      std::vector<std::optional<Record>> at;
      for (auto& reader : readers)
         at.push_back(reader.next());
      auto less = [](const Record& a, const Record& b)
      { return a.database != b.database ? a.database < b.database : compare(a.key, b.key) < 0; };
      for (;;)
      {
         const Record* low = nullptr;
         for (const auto& r : at)
            if (r && (!low || less(*r, *low)))
               low = &*r;
         if (!low)
            break;
         auto database = low->database;
         auto key      = low->key;
         // The records of this key, newest first
         std::vector<Record> records;
         for (std::size_t i = at.size(); i-- > 0;)
            if (at[i] && at[i]->database == database && compare(at[i]->key, key) == 0)
            {
               records.push_back(*at[i]);
               at[i] = readers[i].next();
            }
         const auto& newest = records.front();
         if (newest.kind == Kind::put)
            out.put(database, key, newest.body);  // older records are not looked at
         else if (newest.kind == Kind::remove)
         {
            if (!toBase)
               out.remove(database, key);
         }
         else if (records.size() == 1)
         {
            // A part that one input alone has: copied as it is
            if (toBase)
               fault("the merge is refused: a part with no put beneath it in the base");
            out.partAsRead(database, key, newest.valueLength, newest.body);
         }
         else
         {
            auto  n = newest.valueLength;
            Bytes x(n, 0);
            bool  done = false;
            for (const auto& r : records)
            {
               if (r.kind == Kind::remove)
                  fault("the merge is refused: a part over a row that was removed");
               if (r.valueLength != n)
                  fault("the merge is refused: a part of " + std::to_string(n) +
                        " bytes over a " + (r.kind == Kind::put ? "put" : "part") + " of " +
                        std::to_string(r.valueLength));
               if (r.kind == Kind::put)
               {
                  for (std::size_t j = 0; j < n; ++j)
                     x[j] ^= r.body[j];
                  out.put(database, key, x);
                  done = true;
                  break;
               }
               auto part = decodeRuns(r.body, n);
               for (std::size_t j = 0; j < n; ++j)
                  x[j] ^= part[j];
            }
            if (!done)
            {
               if (toBase)
                  fault("the merge is refused: a part with no put beneath it in the base");
               out.part(database, key, x);
            }
         }
      }
      return out.finish();
   }

   // ---- the delta set ----

   std::string entryName(std::uint32_t first, std::uint32_t last)
   {
      char name[20];
      std::snprintf(name, sizeof(name), "%08x-%08x", first, last);
      return name;
   }

   Bytes setBlock(std::span<const SetEntry> entries)
   {
      std::vector<site_files::Entry> links;
      for (const auto& entry : entries)
         links.push_back({entryName(entry.first, entry.last), entry.file.cid, entry.file.tsize});
      std::ranges::sort(links, {}, &site_files::Entry::name);
      return site_files::folderNode(links);
   }

   Checksum256 setId(std::span<const SetEntry> entries)
   {
      auto block = setBlock(entries);
      return sha256(block.data(), block.size());
   }

   // ---- which ranges are merged ----

   Schedule::Schedule(Parameters parameters, Load load, Store store)
       : _p(parameters), _load(std::move(load)), _store(std::move(store))
   {
      if (_p.fanOut < 2 || _p.lowestLevel < 1 || _p.rate == 0)
         fault("the fan-out is at least 2, the lowest level at least 1, the rate more than 0");
      // 3 <= F^L <= 2^30: the first range holds a block (block 2), and a
      // checkpoint's number fits
      if (span(_p.lowestLevel) < 3 || span(_p.lowestLevel) > 0x40000000u)
         fault("the lowest level's range is 3 blocks at least and 2^30 at most");
   }

   // The blocks of a range of a level; saturates.
   std::uint64_t Schedule::span(std::uint32_t level) const
   {
      std::uint64_t s = 1;
      for (std::uint32_t i = 0; i < level; ++i)
      {
         s *= _p.fanOut;
         if (s > (std::uint64_t(1) << 40))
            return std::uint64_t(1) << 40;
      }
      return s;
   }

   Schedule::Standing Schedule::run(std::span<const Standing> inputs,
                                    std::uint32_t             level,
                                    bool                      toBase)
   {
      // One delta alone in a range (a chain whose first range holds one
      // block) is that range's delta as it is.
      if (inputs.size() == 1 && !toBase)
      {
         Standing same = inputs.front();
         same.level    = level;
         same.reserved = false;
         return same;
      }
      std::vector<Bytes> files;
      for (const auto& input : inputs)
         files.push_back(_load(input.file.ref.id));
      std::vector<View> views(files.begin(), files.end());
      auto              merged = merge(views, toBase);
      Standing          result;
      result.first = inputs.front().first;
      result.last  = inputs.back().last;
      result.level = level;
      result.file  = fileId(merged);
      _store(result.file.ref.id, merged);
      return result;
   }

   void Schedule::decide(std::uint32_t         checkpoint,
                         std::vector<Standing> inputs,
                         std::uint32_t         level,
                         bool                  toBase)
   {
      std::uint64_t bytes = 0;
      for (const auto& input : inputs)
         bytes += input.file.ref.size;
      auto delay = std::max<std::uint64_t>((bytes + _p.rate - 1) / _p.rate, 1);
      auto s     = span(_p.lowestLevel);
      // The first checkpoint at or after checkpoint + delay
      auto place = (checkpoint + delay + 1 + s - 1) / s * s - 1;
      if (place > 0xffffffffu)
         fault("a merge would take its place after the last block number");
      for (const auto& input : inputs)
      {
         if (_base && _base->first == input.first && _base->last == input.last)
            _base->reserved = true;
         for (auto& standing : _merged)
            if (standing.first == input.first && standing.last == input.last)
               standing.reserved = true;
      }
      _decided.push_back({static_cast<std::uint32_t>(place), inputs.front().first,
                          inputs.back().last, level, toBase, std::move(inputs)});
   }

   std::optional<std::vector<SetEntry>> Schedule::block(std::uint32_t number, const FileId& file)
   {
      if (number != _next)
         fault("the delta of block " + std::to_string(_next) + " is the next, not that of " +
               std::to_string(number));
      ++_next;
      _tail.push_back({number, number, 0, file, false});
      auto s = span(_p.lowestLevel);
      if ((std::uint64_t(number) + 1) % s != 0)
         return std::nullopt;

      // 0. Decided merges whose place has come
      std::ranges::stable_sort(_decided, [](const Decided& a, const Decided& b)
                               { return a.place != b.place ? a.place < b.place : a.first < b.first; });
      while (!_decided.empty() && _decided.front().place <= number)
      {
         auto decided = std::move(_decided.front());
         _decided.erase(_decided.begin());
         auto result = run(decided.inputs, decided.level, decided.toBase);
         std::erase_if(_merged, [&](const Standing& standing)
                       { return standing.first >= decided.first && standing.last <= decided.last; });
         if (decided.toBase)
            _base = result;
         else
            _merged.insert(std::ranges::lower_bound(_merged, result.first, {}, &Standing::first),
                           result);
      }

      // 1. The level L delta of the range that ends here
      _merged.push_back(run(_tail, _p.lowestLevel, false));
      _tail.clear();

      // 2. Upward: a range of level k of which all F deltas of level k - 1
      //    stand and none is in a decided merge
      std::uint32_t top = _p.lowestLevel;
      for (const auto& standing : _merged)
         top = std::max(top, standing.level);
      for (std::uint32_t k = _p.lowestLevel + 1; k <= top + 1; ++k)
      {
         auto                                           wide = span(k);
         std::map<std::uint64_t, std::vector<Standing>> groups;
         for (const auto& standing : _merged)
            if (standing.level == k - 1)
               groups[standing.first / wide].push_back(standing);
         for (auto& [m, group] : groups)
         {
            if (group.size() != _p.fanOut ||
                std::ranges::any_of(group, [](const Standing& x) { return x.reserved; }))
               continue;
            decide(number, std::move(group), k, false);
         }
      }

      // 3. The base
      if (std::ranges::none_of(_decided, [](const Decided& d) { return d.toBase; }))
      {
         std::vector<Standing> inputs;
         std::uint64_t         expected = _base ? std::uint64_t(_base->last) + 1 : firstBlock;
         std::uint64_t         sum      = 0;
         for (const auto& standing : _merged)
         {
            if (standing.first != expected || standing.reserved)
               break;
            inputs.push_back(standing);
            sum += standing.file.ref.size;
            expected = std::uint64_t(standing.last) + 1;
         }
         if (!inputs.empty() && 2 * sum >= (_base ? _base->file.ref.size : 0))
         {
            if (_base)
               inputs.insert(inputs.begin(), *_base);
            decide(number, std::move(inputs), 0, true);
         }
      }

      // 4. The set
      std::vector<SetEntry> set;
      if (_base)
         set.push_back({_base->first, _base->last, _base->file});
      for (const auto& standing : _merged)
         set.push_back({standing.first, standing.last, standing.file});
      return set;
   }
   std::optional<std::uint32_t> numberOf(DbId db)
   {
      switch (db)
      {
         case DbId::native:
            return dbNative;
         case DbId::service:
            return dbService;
         case DbId::writeOnly:
            return dbEvents0;
         case DbId::events1:
            return dbEvents1;
         case DbId::events2:
            return dbEvents2;
         case DbId::events3:
            return dbEvents3;
         default:
            return std::nullopt;
      }
   }
   std::optional<DbId> databaseOf(std::uint32_t number)
   {
      switch (number)
      {
         case dbNative:
            return DbId::native;
         case dbService:
            return DbId::service;
         case dbEvents0:
            return DbId::writeOnly;
         case dbEvents1:
            return DbId::events1;
         case dbEvents2:
            return DbId::events2;
         case dbEvents3:
            return DbId::events3;
         default:
            return std::nullopt;
      }
   }
   bool isCovered(DbId db)
   {
      return db == DbId::native || db == DbId::service || db == DbId::events1 ||
             db == DbId::events2 || db == DbId::events3;
   }

   Applied apply(Database& database, View delta)
   {
      Reader  reader{delta};
      Applied applied{.first = reader.first(), .last = reader.last()};
      // The reader has refused every number the form does not define. Of
      // those it defines this node applies all but `events0` (2), which
      // here is the history index, each node's own: a delta is refused
      // at its first record of that database, of any kind (section 14,
      // rule 10). What was written for the records before it is the
      // caller's to drop with the session.
      auto covered = [](std::uint32_t number)
      {
         if (auto db = databaseOf(number); db && isCovered(*db))
            return *db;
         throw Fault("state delta: database " + std::to_string(number) + " (events" +
                     std::to_string(number >= dbEvents0 ? number - dbEvents0 : 0) +
                     ") is in the delta and is no part of the chain's state");
      };
      auto chars = [](View v)
      { return std::span<const char>{reinterpret_cast<const char*>(v.data()), v.size()}; };
      while (auto record = reader.next())
      {
         auto db = covered(record->database);
         switch (record->kind)
         {
            case Kind::put:
               database.kvPutRaw(db, chars(record->key), chars(record->body));
               ++applied.records[0];
               break;
            case Kind::remove:
               database.kvRemoveRaw(db, chars(record->key));
               ++applied.records[1];
               break;
            case Kind::part:
            {
               auto row = database.kvGetRaw(db, chars(record->key));
               if (!row)
                  throw Fault("state delta: a part record of a row that is not there");
               if (row->size() != record->valueLength)
                  throw Fault(
                      "state delta: a part record of a row whose value has another length");
               Bytes value(row->begin(), row->end());
               auto  x = decodeRuns(record->body, record->valueLength);
               for (std::size_t i = 0; i < value.size(); ++i)
                  value[i] ^= x[i];
               database.kvPutRaw(db, chars(record->key), chars(value));
               ++applied.records[2];
               break;
            }
            default:
               throw Fault("state delta: a record of an unknown kind");
         }
      }
      return applied;
   }
}  // namespace psibase::state_delta
