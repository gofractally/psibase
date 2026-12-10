#include <psibase/stateDelta.hpp>

#include <psibase/NativeFunctions.hpp>
#include <psibase/db.hpp>

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <limits>
#include <system_error>
#include <thread>

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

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

   void Writer::drain(Bytes& out)
   {
      if (out.empty())
         out.swap(_out);
      else
         out.insert(out.end(), _out.begin(), _out.end());
      _out.clear();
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
      return fileIdOfChunks(chunks);
   }

   FileId fileIdOfChunks(std::span<const std::pair<Checksum256, std::uint32_t>> chunks)
   {
      if (chunks.empty())
         fault("a file has a chunk at least");
      std::uint64_t size = 0;
      for (const auto& chunk : chunks)
         size += chunk.second;
      auto [root, nodes] = site_files::buildTree(chunks);
      FileId result;
      result.ref   = {root.digest, size};
      result.cid   = root;
      result.tsize = nodes.empty() ? size : nodes.back().tsize;
      return result;
   }

   site_files::Cid cidOf(const Ref& ref)
   {
      return {ref.size <= site_files::chunkSize ? site_files::codecRaw : site_files::codecDagPb,
              ref.id};
   }

   FileId fileIdOf(const Ref& ref, std::uint64_t tsize)
   {
      return {ref, cidOf(ref), tsize};
   }

   // ---- the merge ----

   Merge::Merge(std::vector<View> inputs, bool toBase) : _toBase(toBase)
   {
      if (toBase && inputs.empty())
         fault("the merge is refused: the base is merged from one delta or more");
      if (!toBase && inputs.size() < 2)
         fault("the merge is refused: a merge has two inputs or more");
      _readers.reserve(inputs.size());
      for (auto input : inputs)
      {
         _readers.emplace_back(input);
         if (_readers.size() > 1 &&
             (_readers[_readers.size() - 2].last() == 0xffffffffu ||
              _readers.back().first() != _readers[_readers.size() - 2].last() + 1))
            fault("the merge is refused: the range " +
                  entryName(_readers.back().first(), _readers.back().last()) +
                  " does not adjoin " +
                  entryName(_readers[_readers.size() - 2].first(),
                            _readers[_readers.size() - 2].last()));
      }
      _first = _readers.front().first();
      _last  = _readers.back().last();
      _out.emplace(_first, _last);
      for (auto& reader : _readers)
         _at.push_back(reader.next());
   }

   bool Merge::step(Bytes& out, std::size_t atLeast)
   {
      if (_done)
         return true;
      const auto from = out.size();
      auto&      at   = _at;
      auto       less = [](const Record& a, const Record& b)
      { return a.database != b.database ? a.database < b.database : compare(a.key, b.key) < 0; };
      for (;;)
      {
         _out->drain(out);
         if (out.size() - from >= atLeast)
            return false;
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
               at[i] = _readers[i].next();
            }
         const auto& newest = records.front();
         if (newest.kind == Kind::put)
            _out->put(database, key, newest.body);  // older records are not looked at
         else if (newest.kind == Kind::remove)
         {
            if (!_toBase)
               _out->remove(database, key);
         }
         else if (records.size() == 1)
         {
            // A part that one input alone has: copied as it is
            if (_toBase)
               fault("the merge is refused: a part with no put beneath it in the base");
            _out->partAsRead(database, key, newest.valueLength, newest.body);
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
                  _out->put(database, key, x);
                  done = true;
                  break;
               }
               auto part = decodeRuns(r.body, n);
               for (std::size_t j = 0; j < n; ++j)
                  x[j] ^= part[j];
            }
            if (!done)
            {
               if (_toBase)
                  fault("the merge is refused: a part with no put beneath it in the base");
               _out->part(database, key, x);
            }
         }
      }
      auto rest = _out->finish();
      out.insert(out.end(), rest.begin(), rest.end());
      _done = true;
      return true;
   }

   Bytes merge(std::span<const View> inputs, bool toBase)
   {
      Merge merge{std::vector<View>(inputs.begin(), inputs.end()), toBase};
      Bytes out;
      while (!merge.step(out, std::numeric_limits<std::size_t>::max()))
      {
      }
      return out;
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

   void Parameters::check() const
   {
      if (fanOut < 2 || lowestLevel < 1 || rate < 1)
         fault(
             "merge: the fan-out is 2 or more, the lowest level and the rate 1 or more");
      // 3 <= F^L <= 2^30: the first range holds a block (block 2), and a
      // checkpoint's number fits
      auto lowest = span(lowestLevel);
      if (!lowest || *lowest < 3 || *lowest > (std::uint64_t(1) << 30))
         fault("merge: a range of the lowest level has from 3 to 2^30 blocks");
   }

   std::optional<std::uint64_t> Parameters::span(std::uint32_t level) const
   {
      const std::uint64_t most = std::uint64_t(1) << 32;
      std::uint64_t       s    = 1;
      for (std::uint32_t i = 0; i < level; ++i)
      {
         // (s <= 2^32 and the fan-out is below 2^32: no overflow)
         s *= fanOut;
         if (s > most || s == 0)
            return std::nullopt;
         if (fanOut == 1)
            break;
      }
      return s;
   }

   std::uint64_t Parameters::lowestSpan() const
   {
      auto s = span(lowestLevel);
      if (!s || *s == 0)
         fault("merge: a range of the lowest level has from 3 to 2^30 blocks");
      return *s;
   }

   std::uint64_t Parameters::checkpointAtOrAfter(std::uint64_t block) const
   {
      const auto s = lowestSpan();
      const auto n = std::max<std::uint64_t>(block + 1, std::uint64_t(firstBlock) + 1);
      return (n / s + (n % s != 0)) * s - 1;
   }

   std::pair<std::uint32_t, std::uint32_t> Parameters::rangeAt(std::uint32_t checkpoint) const
   {
      const auto s   = lowestSpan();
      const auto end = std::uint64_t(checkpoint) + 1;
      const auto first = std::max<std::uint64_t>(end > s ? end - s : 0, firstBlock);
      return {static_cast<std::uint32_t>(first), checkpoint};
   }

   std::uint64_t Schedule::nextCheckpoint() const
   {
      if (checkpoint)
         return std::uint64_t(*checkpoint) + params.lowestSpan();
      return params.checkpointAtOrAfter(firstBlock);
   }

   std::vector<Decided> Schedule::due(std::uint32_t at) const
   {
      std::vector<Decided> due;
      for (const auto& d : decided)
         if (d.place <= at)
            due.push_back(d);
      std::ranges::stable_sort(due, [](const Decided& a, const Decided& b)
                               { return a.place != b.place ? a.place < b.place : a.first < b.first; });
      return due;
   }

   std::vector<Standing> Schedule::inputsOf(const Decided& d) const
   {
      std::vector<Standing> inputs;
      for (const auto& e : entries)
         if (e.first >= d.first && e.last <= d.last)
            inputs.push_back(e);
      return inputs;
   }

   void Schedule::place(const Decided& d, const FileId& made)
   {
      auto from = std::ranges::find(entries, d.first, &Standing::first);
      auto to   = std::ranges::find(entries, d.last, &Standing::last);
      if (from == entries.end() || to == entries.end() || to < from)
         fault("merge: the inputs of a decided merge do not stand");
      *from = Standing{d.first, d.last, d.rank, made, false};
      entries.erase(from + 1, to + 1);
      std::erase(decided, d);
   }

   void Schedule::stand(std::uint32_t first, std::uint32_t last, const FileId& made)
   {
      if (!entries.empty() && std::uint64_t(entries.back().last) + 1 != first)
         fault("merge: the ranges adjoin");
      entries.push_back(Standing{first, last, Rank::of(params.lowestLevel), made, false});
   }

   Decided Schedule::decide(std::uint32_t at, std::size_t from, std::size_t to, Rank rank)
   {
      std::uint64_t bytes = 0;
      for (std::size_t i = from; i < to; ++i)
         bytes += entries[i].file.ref.size;
      // PROVISIONAL: R. The result is never in the deciding checkpoint's set.
      const auto delay =
          std::max<std::uint64_t>(bytes / params.rate + (bytes % params.rate != 0), 1);
      const auto place = params.checkpointAtOrAfter(std::uint64_t(at) + delay);
      for (std::size_t i = from; i < to; ++i)
         entries[i].reserved = true;
      Decided result{entries[from].first, entries[to - 1].last, rank,
                     place > 0xffffffffu ? 0xffffffffu : static_cast<std::uint32_t>(place), bytes};
      decided.push_back(result);
      return result;
   }

   std::vector<Decided> Schedule::decideAt(std::uint32_t at)
   {
      std::vector<Decided> out;
      const std::size_t    fanOut = params.fanOut;
      // Step 2. A level-k range: F deltas of level k - 1 that stand side
      // by side, none reserved, the first at the range's first block.
      for (std::uint32_t level = params.lowestLevel + 1;; ++level)
      {
         const auto span = params.span(level);
         if (!span)
            break;
         std::size_t i = 0;
         while (i + fanOut <= entries.size())
         {
            const auto& first = entries[i];
            // (the chain's first range begins at its first block)
            const std::uint64_t nominal = first.first == firstBlock ? 0 : first.first;
            bool                whole   = nominal % *span == 0;
            for (std::size_t j = i; whole && j < i + fanOut; ++j)
               whole = entries[j].rank == Rank::of(level - 1) && !entries[j].reserved;
            if (whole)
            {
               out.push_back(decide(at, i, i + fanOut, Rank::of(level)));
               i += fanOut;
            }
            else
               ++i;
         }
      }
      // Step 3. The base: the merged deltas that adjoin it, up to the
      // first that is reserved.
      if (std::ranges::none_of(decided, [](const Decided& d) { return d.rank.base; }))
      {
         const bool        hasBase = !entries.empty() && entries.front().rank.base;
         const std::size_t from    = hasBase ? 1 : 0;
         std::size_t       run     = 0;
         std::uint64_t     sum     = 0;
         while (from + run < entries.size() && !entries[from + run].reserved)
         {
            sum += entries[from + run].file.ref.size;
            ++run;
         }
         const std::uint64_t base = hasBase ? entries.front().file.ref.size : 0;
         if (run > 0 && 2 * sum >= base)
            out.push_back(decide(at, 0, from + run, Rank::theBase()));
      }
      return out;
   }

   std::string hexOf(const Checksum256& id)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (auto b : id)
      {
         out += digits[static_cast<unsigned char>(b) >> 4];
         out += digits[static_cast<unsigned char>(b) & 15];
      }
      return out;
   }

   namespace
   {
      std::string rankText(Rank rank)
      {
         return rank.base ? std::string("base") : std::to_string(rank.level);
      }

      [[noreturn]] void notAState()
      {
         throw Fault("not the state of a state delta merge");
      }

      // A number as the Rust node reads one: decimal digits, a `+` before
      // them allowed, nothing else
      template <typename T>
      T number(std::string_view text)
      {
         if (text.starts_with('+'))
            text.remove_prefix(1);
         if (text.empty())
            notAState();
         std::uint64_t value = 0;
         for (char ch : text)
         {
            if (ch < '0' || ch > '9')
               notAState();
            const std::uint64_t digit = ch - '0';
            if (value > (std::numeric_limits<T>::max() - digit) / 10)
               notAState();
            value = value * 10 + digit;
         }
         return static_cast<T>(value);
      }

      Rank rankOf(std::string_view text)
      {
         return text == "base" ? Rank::theBase() : Rank::of(number<std::uint32_t>(text));
      }

      // 64 hexadecimal digits of either case
      std::optional<Checksum256> digestOfHex(std::string_view text)
      {
         Checksum256 result;
         if (text.size() != 2 * result.size())
            return std::nullopt;
         auto nibble = [](char ch) -> int
         {
            if (ch >= '0' && ch <= '9')
               return ch - '0';
            if (ch >= 'a' && ch <= 'f')
               return ch - 'a' + 10;
            if (ch >= 'A' && ch <= 'F')
               return ch - 'A' + 10;
            return -1;
         };
         for (std::size_t i = 0; i < result.size(); ++i)
         {
            int high = nibble(text[2 * i]), low = nibble(text[2 * i + 1]);
            if (high < 0 || low < 0)
               return std::nullopt;
            result[i] = static_cast<Checksum256::value_type>(high * 16 + low);
         }
         return result;
      }

      // The lines of a text as the Rust node's `lines` gives them: ended
      // by a line feed, a carriage return before it not part of the
      // line; nothing after the last line feed is no line
      std::vector<std::string_view> linesOf(std::string_view text)
      {
         std::vector<std::string_view> lines;
         while (!text.empty())
         {
            auto end  = text.find('\n');
            auto line = text.substr(0, end);
            text      = end == std::string_view::npos ? std::string_view{} : text.substr(end + 1);
            if (end != std::string_view::npos && line.ends_with('\r'))
               line.remove_suffix(1);
            lines.push_back(line);
         }
         return lines;
      }

      std::vector<std::string_view> wordsOf(std::string_view line)
      {
         std::vector<std::string_view> words;
         for (;;)
         {
            auto end = line.find(' ');
            words.push_back(line.substr(0, end));
            if (end == std::string_view::npos)
               return words;
            line = line.substr(end + 1);
         }
      }

      std::string pathText(const std::filesystem::path& path)
      {
         return path.string();
      }

      [[noreturn]] void fileFault(const std::filesystem::path& path, const std::string& why)
      {
         throw Fault(pathText(path) + ": " + why);
      }

      std::string errnoText()
      {
         return std::error_code{errno, std::generic_category()}.message();
      }

      void writeWhole(const std::filesystem::path& path, std::span<const char> bytes)
      {
         std::ofstream file{path, std::ios::binary | std::ios::trunc};
         file.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
         file.close();
         if (!file)
            fileFault(path, "cannot be written");
      }

      // Written under another name and renamed when whole
      void writeThenName(const std::filesystem::path& partial,
                         const std::filesystem::path& path,
                         std::string_view             text)
      {
         writeWhole(partial, text);
         std::error_code ec;
         std::filesystem::rename(partial, path, ec);
         if (ec)
            fileFault(path, ec.message());
      }

      std::optional<std::string> readText(const std::filesystem::path& path)
      {
         std::ifstream file{path, std::ios::binary};
         if (!file)
            return std::nullopt;
         std::string text{std::istreambuf_iterator<char>{file}, std::istreambuf_iterator<char>{}};
         if (file.bad())
            return std::nullopt;
         return text;
      }
   }  // namespace

   std::optional<Checksum256> idOfHex(std::string_view word)
   {
      auto id = digestOfHex(word);
      if (!id || hexOf(*id) != word)
         return std::nullopt;
      return id;
   }

   std::string Schedule::toText() const
   {
      std::string out = "state-delta-merge 1\nparams " + std::to_string(params.fanOut) + " " +
                        std::to_string(params.lowestLevel) + " " + std::to_string(params.rate) +
                        "\ncheckpoint " + (checkpoint ? std::to_string(*checkpoint) : "none") +
                        "\n";
      for (const auto& e : entries)
         out += "entry " + std::to_string(e.first) + " " + std::to_string(e.last) + " " +
                rankText(e.rank) + " " + hexOf(e.file.ref.id) + " " +
                std::to_string(e.file.ref.size) + " " + std::to_string(e.file.tsize) + " " +
                (e.reserved ? "1" : "0") + "\n";
      for (const auto& d : decided)
         out += "decided " + std::to_string(d.first) + " " + std::to_string(d.last) + " " +
                rankText(d.rank) + " " + std::to_string(d.place) + " " + std::to_string(d.bytes) +
                "\n";
      return out;
   }

   Schedule Schedule::fromText(std::string_view text, const Other& other)
   {
      const auto lines = linesOf(text);
      if (lines.empty() || lines.front() != "state-delta-merge 1")
         notAState();
      Schedule schedule{Parameters{}};
      for (std::size_t i = 1; i < lines.size(); ++i)
      {
         const auto words = wordsOf(lines[i]);
         const auto n     = words.size();
         if (words[0] == "params" && n == 4)
         {
            schedule.params = Parameters{number<std::uint32_t>(words[1]),
                                         number<std::uint32_t>(words[2]),
                                         number<std::uint64_t>(words[3])};
            schedule.params.check();
         }
         else if (words[0] == "checkpoint" && n == 2)
         {
            if (words[1] == "none")
               schedule.checkpoint.reset();
            else
               schedule.checkpoint = number<std::uint32_t>(words[1]);
         }
         else if (words[0] == "entry" && n == 8)
         {
            Standing e;
            e.first = number<std::uint32_t>(words[1]);
            e.last  = number<std::uint32_t>(words[2]);
            e.rank  = rankOf(words[3]);
            // (exactly the hex this node writes: idOfHex)
            auto id = idOfHex(words[4]);
            if (!id)
               notAState();
            const auto size  = number<std::uint64_t>(words[5]);
            const auto tsize = number<std::uint64_t>(words[6]);
            e.file           = fileIdOf(Ref{*id, size}, tsize);
            e.reserved       = words[7] == "1";
            schedule.entries.push_back(e);
         }
         else if (words[0] == "decided" && n == 6)
         {
            Decided d;
            d.first = number<std::uint32_t>(words[1]);
            d.last  = number<std::uint32_t>(words[2]);
            d.rank  = rankOf(words[3]);
            d.place = number<std::uint32_t>(words[4]);
            d.bytes = number<std::uint64_t>(words[5]);
            schedule.decided.push_back(d);
         }
         else if (!other || !other(words))
            notAState();
      }
      return schedule;
   }

   Bytes setDirectory(std::span<const Standing> entries)
   {
      std::vector<site_files::Entry> links;
      for (const auto& e : entries)
         links.push_back({e.name(), e.file.cid, e.file.tsize});
      return site_files::folderNode(links);
   }

   std::string SetAt::line() const
   {
      std::string line = "checkpoint " + std::to_string(checkpoint) + " set " + hexOf(id) + " :";
      for (const auto& e : entries)
         line += " " + e.name() + " " + hexOf(e.file.ref.id) + " " + std::to_string(e.file.ref.size);
      return line;
   }

   // ---- the files ----

   std::filesystem::path fileOf(const std::filesystem::path& directory, const Checksum256& id)
   {
      return directory / (hexOf(id) + ".delta");
   }

   std::filesystem::path scheduleFile(const std::filesystem::path& sets, std::uint32_t checkpoint)
   {
      char name[16];
      std::snprintf(name, sizeof(name), "%08x.state", checkpoint);
      return sets / name;
   }

   void keepSchedule(const std::filesystem::path& sets, const Schedule& schedule)
   {
      if (!schedule.checkpoint)
         return;
      auto path    = scheduleFile(sets, *schedule.checkpoint);
      auto partial = path;
      partial.replace_extension("state-partial");
      writeThenName(partial, path, schedule.toText());
   }

   std::optional<std::uint32_t> checkpointOfName(std::string_view name, std::string_view suffix)
   {
      if (name.size() != 8 + suffix.size() || !name.ends_with(suffix))
         return std::nullopt;
      std::uint32_t checkpoint = 0;
      for (char ch : name.substr(0, 8))
      {
         const int v = ch >= '0' && ch <= '9' ? ch - '0' : ch >= 'a' && ch <= 'f' ? ch - 'a' + 10 : -1;
         if (v < 0)
            return std::nullopt;
         checkpoint = checkpoint * 16 + static_cast<std::uint32_t>(v);
      }
      return checkpoint;
   }

   std::optional<std::uint32_t> blockOfDeltaName(std::string_view name)
   {
      constexpr std::string_view suffix = ".delta";
      if (name.size() != 64 + suffix.size() || !name.ends_with(suffix))
         return std::nullopt;
      std::uint32_t number = 0;
      for (std::size_t i = 0; i < 64; ++i)
      {
         const char ch = name[i];
         const int  v  = ch >= '0' && ch <= '9' ? ch - '0' : ch >= 'A' && ch <= 'F' ? ch - 'A' + 10 : -1;
         if (v < 0)
            return std::nullopt;
         if (i < 8)
            number = number * 16 + static_cast<std::uint32_t>(v);
      }
      return number;
   }

   std::optional<Schedule> scheduleBefore(const std::filesystem::path& sets, std::uint32_t before)
   {
      std::optional<std::uint32_t> found;
      std::error_code              ec;
      for (std::filesystem::directory_iterator it{sets, ec}, end; !ec && it != end;
           it.increment(ec))
      {
         const auto checkpoint = checkpointOfName(it->path().filename().string(), ".state");
         if (!checkpoint)
            continue;
         if (*checkpoint < before && (!found || *checkpoint > *found))
            found = *checkpoint;
      }
      if (!found)
         return std::nullopt;
      auto text = readText(scheduleFile(sets, *found));
      if (!text)
         return std::nullopt;
      try
      {
         auto schedule = Schedule::fromText(*text);
         if (schedule.checkpoint != found)
            return std::nullopt;
         return schedule;
      }
      catch (Fault&)
      {
         return std::nullopt;
      }
   }

   Mapped::Mapped(const std::filesystem::path& path)
   {
      int fd = ::open(path.c_str(), O_RDONLY | O_CLOEXEC);
      if (fd < 0)
         fileFault(path, errnoText());
      struct stat info;
      if (::fstat(fd, &info) != 0)
      {
         auto why = errnoText();
         ::close(fd);
         fileFault(path, why);
      }
      _size = static_cast<std::size_t>(info.st_size);
      if (_size != 0)
      {
         // A private read-only mapping of a file this process has open
         void* at = ::mmap(nullptr, _size, PROT_READ, MAP_PRIVATE, fd, 0);
         if (at == MAP_FAILED)
         {
            auto why = errnoText();
            ::close(fd);
            fileFault(path, why);
         }
         _at = static_cast<const unsigned char*>(at);
      }
      ::close(fd);
   }

   Mapped::Mapped(Mapped&& other) noexcept
       : _at(std::exchange(other._at, nullptr)), _size(std::exchange(other._size, 0))
   {
   }

   Mapped::~Mapped()
   {
      if (_size != 0)
         ::munmap(const_cast<unsigned char*>(_at), _size);
   }

   namespace
   {
      // The file of a merged delta as it is written: cut every 1 MiB,
      // each chunk hashed, then written. Named by its id when it is whole.
      struct Output
      {
         Output(const std::filesystem::path& directory, std::uint32_t first, std::uint32_t last)
             : directory(directory)
         {
            std::error_code ec;
            std::filesystem::create_directories(directory, ec);
            if (ec)
               fileFault(directory, ec.message());
            partial = directory / (entryName(first, last) + ".partial");
            file.open(partial, std::ios::binary | std::ios::trunc);
            if (!file)
               fileFault(partial, "cannot be written");
            buffer.reserve(2 * site_files::chunkSize);
         }
         // Hashes and writes the whole chunks of the buffer (all of it at
         // the end)
         void flush(bool end)
         {
            std::size_t at = 0;
            while (buffer.size() - at >= site_files::chunkSize || (end && at < buffer.size()))
            {
               const auto n = std::min(site_files::chunkSize, buffer.size() - at);
               chunks.push_back({sha256(buffer.data() + at, n), static_cast<std::uint32_t>(n)});
               file.write(reinterpret_cast<const char*>(buffer.data() + at),
                          static_cast<std::streamsize>(n));
               if (!file)
                  fileFault(partial, "cannot be written");
               at += n;
            }
            buffer.erase(buffer.begin(), buffer.begin() + static_cast<std::ptrdiff_t>(at));
         }
         FileId finish()
         {
            flush(true);
            auto made = fileIdOfChunks(chunks);
            file.close();
            if (!file)
               fileFault(partial, "cannot be written");
            std::error_code ec;
            std::filesystem::rename(partial, fileOf(directory, made.ref.id), ec);
            if (ec)
               fileFault(partial, ec.message());
            return made;
         }
         std::filesystem::path                              directory;
         std::filesystem::path                              partial;
         std::ofstream                                      file;
         Bytes                                              buffer;
         std::vector<std::pair<Checksum256, std::uint32_t>> chunks;
      };
   }  // namespace

   // One merge into a file, a step at a time
   struct Merger::Job
   {
      Job(std::vector<Mapped>          mapped,
          std::vector<Bytes>           owned,
          bool                         toBase,
          const std::filesystem::path& directory,
          std::uint32_t                first,
          std::uint32_t                last)
          : mapped(std::move(mapped)),
            owned(std::move(owned)),
            merge(views(), toBase),
            output(directory, first, last)
      {
      }
      std::vector<View> views() const
      {
         std::vector<View> result;
         for (const auto& input : mapped)
            result.push_back(input.view());
         for (const auto& input : owned)
            result.push_back(input);
         return result;
      }
      bool step(std::size_t atLeast)
      {
         bool done = merge.step(output.buffer, atLeast);
         output.flush(false);
         return done;
      }
      // (the inputs: files, or bytes in memory; one kind in a job)
      std::vector<Mapped> mapped;
      std::vector<Bytes>  owned;
      Merge               merge;
      Output              output;
   };

   Merger::Merger(Parameters                           params,
                  std::filesystem::path                merged,
                  std::optional<std::filesystem::path> sets,
                  std::optional<std::filesystem::path> state)
       : schedule(params), _merged(std::move(merged)), _sets(std::move(sets)), _state(std::move(state))
   {
      params.check();
      std::error_code ec;
      std::filesystem::create_directories(_merged, ec);
      if (ec)
         fileFault(_merged, ec.message());
      // What a merge that was under way left
      for (std::filesystem::directory_iterator it{_merged, ec}, end; !ec && it != end;
           it.increment(ec))
      {
         if (it->path().extension() == ".partial")
         {
            std::error_code ignored;
            std::filesystem::remove(it->path(), ignored);
         }
      }
      if (_state)
      {
         if (auto text = readText(*_state))
         {
            adopt(*text);
            if (schedule.params != params)
               throw Fault("state delta merge: this node's merged deltas were made with fan-out " +
                           std::to_string(schedule.params.fanOut) + ", lowest level " +
                           std::to_string(schedule.params.lowestLevel) + " and rate " +
                           std::to_string(schedule.params.rate) + ", and it is started with " +
                           std::to_string(params.fanOut) + ", " +
                           std::to_string(params.lowestLevel) + " and " +
                           std::to_string(params.rate));
         }
      }
   }

   Merger::~Merger()                 = default;
   Merger::Merger(Merger&&) noexcept = default;

   void Merger::adopt(std::string_view text)
   {
      std::map<Range, FileId> ready;
      schedule = Schedule::fromText(
          text, [&](std::span<const std::string_view> words)
          {
             if (words[0] != "ready" || words.size() != 6)
                return false;
             try
             {
                auto id = idOfHex(words[3]);
                if (!id)
                   return false;
                const auto made = fileIdOf(Ref{*id, number<std::uint64_t>(words[4])},
                                           number<std::uint64_t>(words[5]));
                ready[{number<std::uint32_t>(words[1]), number<std::uint32_t>(words[2])}] = made;
                return true;
             }
             catch (Fault&)
             {
                return false;
             }
          });
      // (a result whose file is not there is made again)
      std::erase_if(ready, [&](const auto& item)
                    {
                       std::error_code ec;
                       return !std::filesystem::exists(fileOf(_merged, item.second.ref.id), ec);
                    });
      _ready = std::move(ready);
      _jobs.clear();
   }

   std::string Merger::stateText() const
   {
      auto text = schedule.toText();
      // (in the order of their ranges)
      for (const auto& [range, made] : _ready)
         text += "ready " + std::to_string(range.first) + " " + std::to_string(range.second) + " " +
                 hexOf(made.ref.id) + " " + std::to_string(made.ref.size) + " " +
                 std::to_string(made.tsize) + "\n";
      return text;
   }

   void Merger::keepState() const
   {
      if (!_state)
         return;
      auto partial = *_state;
      partial.replace_extension("partial");
      writeThenName(partial, *_state, stateText());
   }

   std::set<Checksum256> Merger::names() const
   {
      std::set<Checksum256> result;
      for (const auto& entry : schedule.entries)
         result.insert(entry.file.ref.id);
      for (const auto& [range, made] : _ready)
         result.insert(made.ref.id);
      return result;
   }

   std::set<std::filesystem::path> Merger::writing() const
   {
      std::set<std::filesystem::path> result;
      for (const auto& [range, job] : _jobs)
         result.insert(job->output.partial);
      return result;
   }

   Merger::Job& Merger::jobOf(const Decided& decided)
   {
      const Range range{decided.first, decided.last};
      auto        found = _jobs.find(range);
      if (found == _jobs.end())
      {
         std::vector<Mapped> inputs;
         for (const auto& entry : schedule.inputsOf(decided))
         {
            const auto path = fileOf(_merged, entry.file.ref.id);
            inputs.emplace_back(path);
            if (inputs.back().view().size() != entry.file.ref.size)
               fileFault(path, "not the " + std::to_string(entry.file.ref.size) +
                                   " bytes of the delta");
         }
         found = _jobs
                     .emplace(range, std::make_unique<Job>(std::move(inputs), std::vector<Bytes>{},
                                                           decided.rank.base, _merged,
                                                           decided.first, decided.last))
                     .first;
      }
      return *found->second;
   }

   bool Merger::step(const Decided& decided, std::size_t atLeast)
   {
      const Range range{decided.first, decided.last};
      if (_ready.contains(range))
         return true;
      try
      {
         auto& job = jobOf(decided);
         if (!job.step(atLeast))
            return false;
         if (pause)
            std::this_thread::sleep_for(*pause);
         auto made = job.output.finish();
         _jobs.erase(range);
         _ready[range] = made;
         keepState();
         return true;
      }
      catch (std::exception& e)
      {
         // A refused merge writes nothing
         if (auto found = _jobs.find(range); found != _jobs.end())
         {
            auto partial = found->second->output.partial;
            _jobs.erase(found);
            std::error_code ignored;
            std::filesystem::remove(partial, ignored);
         }
         throw Fault("blocks " + std::to_string(decided.first) + " to " +
                     std::to_string(decided.last) + ": " + e.what());
      }
   }

   bool Merger::work(std::size_t atLeast)
   {
      const Decided* next = nullptr;
      for (const auto& d : schedule.decided)
      {
         if (_ready.contains({d.first, d.last}))
            continue;
         if (!next || d.place < next->place || (d.place == next->place && d.first < next->first))
            next = &d;
      }
      if (!next)
         return false;
      const Decided decided = *next;
      step(decided, atLeast);
      return true;
   }

   SetAt Merger::checkpoint(std::uint32_t at, const BlockDelta& blockDelta)
   {
      if (at != schedule.nextCheckpoint())
         fault("merge: checkpoints are done in order");
      // The level-L merge first, into its file: nothing of the schedule
      // is changed until every result of this checkpoint is at hand.
      const auto [first, last] = schedule.params.rangeAt(at);
      std::vector<Bytes> inputs;
      for (std::uint64_t block = first; block <= last; ++block)
         inputs.push_back(blockDelta(static_cast<std::uint32_t>(block)));
      const std::size_t step8 = 8 * site_files::chunkSize;
      FileId            level;
      if (inputs.size() == 1)
      {
         // A range of one block: its delta is the block's
         level           = fileId(inputs.front());
         const auto path = fileOf(_merged, level.ref.id);
         writeWhole(path, {reinterpret_cast<const char*>(inputs.front().data()),
                           inputs.front().size()});
      }
      else
      {
         std::unique_ptr<Job> job;
         try
         {
            job = std::make_unique<Job>(std::vector<Mapped>{}, std::move(inputs), false, _merged,
                                        first, last);
            while (!job->step(step8))
            {
            }
            if (pause)
               std::this_thread::sleep_for(*pause);
            level = job->output.finish();
         }
         catch (std::exception& e)
         {
            if (job)
            {
               auto partial = job->output.partial;
               job.reset();
               std::error_code ignored;
               std::filesystem::remove(partial, ignored);
            }
            throw Fault("blocks " + std::to_string(first) + " to " + std::to_string(last) + ": " +
                        e.what());
         }
      }
      // Step 0: what takes its place here is finished first
      const auto due = schedule.due(at);
      for (const auto& decided : due)
         while (!step(decided, step8))
         {
         }
      for (const auto& decided : due)
      {
         auto found = _ready.find({decided.first, decided.last});
         auto made  = found->second;
         _ready.erase(found);
         schedule.place(decided, made);
      }
      // Step 1
      schedule.stand(first, last, level);
      // Steps 2 and 3
      schedule.decideAt(at);
      // Step 4
      schedule.done(at);
      SetAt set;
      set.checkpoint = at;
      set.directory  = setDirectory(schedule.entries);
      set.id         = sha256(set.directory.data(), set.directory.size());
      set.entries    = schedule.entries;
      if (_sets)
      {
         std::error_code ec;
         std::filesystem::create_directories(*_sets, ec);
         if (ec)
            fileFault(*_sets, ec.message());
         char name[16];
         std::snprintf(name, sizeof(name), "%08x.set", at);
         writeWhole(*_sets / name, {reinterpret_cast<const char*>(set.directory.data()),
                                    set.directory.size()});
         // The schedule at this checkpoint, beside its set: what a node
         // that joins from this set (and not from the newest) is given
         // to go on merging from.
         keepSchedule(*_sets, schedule);
      }
      keepState();
      return set;
   }

   std::optional<SetAt> Merger::set() const
   {
      if (!schedule.checkpoint)
         return std::nullopt;
      SetAt set;
      set.checkpoint = *schedule.checkpoint;
      set.directory  = setDirectory(schedule.entries);
      set.id         = sha256(set.directory.data(), set.directory.size());
      set.entries    = schedule.entries;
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

   std::filesystem::path joinMark(const std::filesystem::path& database)
   {
      return database / "join-unfinished";
   }

   bool joinIsUnfinished(const std::filesystem::path& database)
   {
      std::error_code ec;
      return std::filesystem::exists(joinMark(database), ec);
   }

   void refuseUnfinishedJoin(const std::filesystem::path& database)
   {
      if (joinIsUnfinished(database))
         throw Fault(joinUnfinished);
   }

   namespace
   {
      // The directory's own record of a file made or removed in it
      void syncDirectory(const std::filesystem::path& directory, const std::filesystem::path& mark)
      {
         const int fd = ::open(directory.c_str(), O_RDONLY | O_CLOEXEC);
         if (fd < 0)
            throw Fault(mark.string() + ": " + std::strerror(errno));
         const bool synced = ::fsync(fd) == 0;
         const int  error  = errno;
         ::close(fd);
         if (!synced)
            throw Fault(mark.string() + ": " + std::strerror(error));
      }
   }  // namespace

   void markJoin(const std::filesystem::path&      database,
                 const std::optional<Checksum256>& trustedHead)
   {
      const auto      mark = joinMark(database);
      std::error_code ec;
      std::filesystem::create_directories(database, ec);
      std::string line = "-";
      if (trustedHead)
      {
         static const char digits[] = "0123456789ABCDEF";
         line.clear();
         for (auto b : *trustedHead)
         {
            line += digits[static_cast<unsigned char>(b) >> 4];
            line += digits[static_cast<unsigned char>(b) & 15];
         }
      }
      line += '\n';
      const int fd = ::open(mark.c_str(), O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
      if (fd < 0)
         throw Fault(mark.string() + ": " + std::strerror(errno));
      std::size_t written = 0;
      bool        good    = true;
      int         error   = 0;
      while (good && written < line.size())
      {
         const auto n = ::write(fd, line.data() + written, line.size() - written);
         if (n < 0 && errno == EINTR)
            continue;
         if (n <= 0)
         {
            good  = false;
            error = n < 0 ? errno : EIO;
         }
         else
            written += static_cast<std::size_t>(n);
      }
      if (good && ::fsync(fd) != 0)
      {
         good  = false;
         error = errno;
      }
      ::close(fd);
      if (!good)
         throw Fault(mark.string() + ": " + std::strerror(error));
      syncDirectory(database, mark);
   }

   void unmarkJoin(const std::filesystem::path& database)
   {
      const auto mark = joinMark(database);
      if (::unlink(mark.c_str()) != 0)
      {
         if (errno == ENOENT)
            return;
         throw Fault(mark.string() + ": " + std::strerror(errno));
      }
      syncDirectory(database, mark);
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
      // A record of `native` is a peer's bytes that the node reads
      // afterwards as a row it wrote: the row it leaves (of a part record,
      // the row after the change) is held to the write check of its
      // table before it is written, and a removal to its table
      // (verifyNativeRowOfDelta, NativeFunctions.hpp). The refusal is the
      // write check's own text after the table the key names ("none": a
      // key too short to name one).
      auto held = [](std::span<const char> key, auto&& check)
      {
         try
         {
            check();
         }
         catch (std::exception& e)
         {
            const std::string table =
                key.size() < 2 ? "none"
                               : std::to_string((static_cast<unsigned char>(key[0]) << 8) |
                                                static_cast<unsigned char>(key[1]));
            fault("native table " + table + ": " + e.what());
         }
      };
      while (auto record = reader.next())
      {
         auto db  = covered(record->database);
         auto key = chars(record->key);
         switch (record->kind)
         {
            case Kind::put:
               if (db == DbId::native)
                  held(key, [&] { verifyNativeRowOfDelta(key, chars(record->body)); });
               database.kvPutRaw(db, key, chars(record->body));
               ++applied.records[0];
               break;
            case Kind::remove:
               if (db == DbId::native)
                  held(key, [&] { verifyNativeRemovalOfDelta(key); });
               database.kvRemoveRaw(db, key);
               ++applied.records[1];
               break;
            case Kind::part:
            {
               auto row = database.kvGetRaw(db, key);
               if (!row)
                  throw Fault("state delta: a part record of a row that is not there");
               if (row->size() != record->valueLength)
                  throw Fault(
                      "state delta: a part record of a row whose value has another length");
               Bytes value(row->begin(), row->end());
               auto  x = decodeRuns(record->body, record->valueLength);
               for (std::size_t i = 0; i < value.size(); ++i)
                  value[i] ^= x[i];
               if (db == DbId::native)
                  held(key, [&] { verifyNativeRowOfDelta(key, chars(value)); });
               database.kvPutRaw(db, key, chars(value));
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
