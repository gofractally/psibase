// The health record's bytes and the reduction of a range
// (gofractally/psibase#2396). Node-local: not consensus.

#include <psibase/HealthRecord.hpp>
#include <psibase/HealthReduce.hpp>

#include <algorithm>
#include <charconv>
#include <cstring>
#include <optional>

namespace psibase::health
{
   RecordBytes Record::encode() const
   {
      RecordBytes out = {};
#define PSIBASE_HEALTH_PUT(offset, name, type, rule) \
   if (Rule::rule != Rule::zero && Rule::rule != Rule::check) \
      writeLe(out, offset, sizeof(type), name);
      PSIBASE_HEALTH_FIELDS(PSIBASE_HEALTH_PUT)
#undef PSIBASE_HEALTH_PUT
      writeLe(out, checkOffset, 2, checkOf(out));
      return out;
   }

   Record Record::decode(const RecordBytes& bytes)
   {
      Record result;
#define PSIBASE_HEALTH_GET(offset, name, type, rule) \
   result.name = static_cast<type>(readLe(bytes, offset, sizeof(type)));
      PSIBASE_HEALTH_FIELDS(PSIBASE_HEALTH_GET)
#undef PSIBASE_HEALTH_GET
      std::memcpy(result.reserved, bytes.data() + 356, sizeof(result.reserved));
      return result;
   }

   std::uint32_t& operation(Record& record, std::size_t kind)
   {
      static constexpr std::uint32_t Record::* members[operations] = {
          &Record::op_cursor_get,
          &Record::op_cursor_find,
          &Record::op_cursor_lower_bound,
          &Record::op_cursor_upper_bound,
          &Record::op_cursor_seek,
          &Record::op_cursor_next,
          &Record::op_cursor_prev,
          &Record::op_cursor_value,
          &Record::op_cursor_value_size,
          &Record::op_cursor_count_keys,
          &Record::op_cursor_key_info,
          &Record::op_txn_get,
          &Record::op_txn_lower_bound,
          &Record::op_txn_upper_bound,
          &Record::op_txn_insert,
          &Record::op_txn_update,
          &Record::op_txn_upsert,
          &Record::op_txn_upsert_sorted,
          &Record::op_txn_remove,
          &Record::op_txn_remove_range_any,
          &Record::op_txn_remove_range_counted,
          &Record::op_tree_upsert,
          &Record::op_tree_remove,
          &Record::op_tree_remove_range_any,
          &Record::op_tree_remove_range_counted,
      };
      return record.*members[kind];
   }

   std::uint16_t checkOf(std::span<const std::uint8_t, recordSize> bytes)
   {
      std::uint32_t sum = 0;
      for (std::size_t at = 0; at < recordSize; ++at)
         if (at != checkOffset && at != checkOffset + 1)
            sum += bytes[at];
      return static_cast<std::uint16_t>(sum % 65536);
   }

   bool isValid(std::span<const std::uint8_t, recordSize> bytes)
   {
      return timeOf(bytes) != 0 && readLe(bytes, checkOffset, 2) == checkOf(bytes);
   }

   const char* planRange(std::uint64_t from,
                         std::uint64_t to,
                         std::uint64_t points,
                         std::uint32_t capacity,
                         RangePlan&    out)
   {
      if (from >= to)
         return "from must be less than to";
      if (points < 1 || points > maxPoints)
         return "points must be 1 to 2000";
      from        = std::max(from, to - std::min<std::uint64_t>(to - from, capacity));
      auto span   = to - from;
      auto ceil   = [](std::uint64_t a, std::uint64_t b) { return a / b + (a % b != 0); };
      auto length = std::max<std::uint64_t>(ceil(span, points), 1);
      out         = RangePlan{.start   = from,
                              .length  = static_cast<std::uint32_t>(length),
                              .buckets = static_cast<std::uint32_t>(ceil(span, length))};
      return nullptr;
   }

   std::string parseRangeQuery(std::string_view query, std::uint32_t capacity, RangePlan& out)
   {
      static constexpr std::string_view names[3] = {"from", "to", "points"};
      std::optional<std::uint64_t>      values[3];
      while (!query.empty())
      {
         auto end  = query.find('&');
         auto pair = query.substr(0, end);
         query     = end == std::string_view::npos ? std::string_view{} : query.substr(end + 1);
         if (pair.empty())
            continue;
         auto eq    = pair.find('=');
         auto name  = pair.substr(0, eq);
         auto value = eq == std::string_view::npos ? std::string_view{} : pair.substr(eq + 1);
         auto which = std::find(std::begin(names), std::end(names), name) - std::begin(names);
         if (which == 3)
            return "Unknown parameter " + std::string(name);
         // Decimal digits only
         std::uint64_t number = 0;
         bool          digits = !value.empty() && std::all_of(value.begin(), value.end(), [](char c)
                                                              { return c >= '0' && c <= '9'; });
         if (digits)
         {
            auto res = std::from_chars(value.data(), value.data() + value.size(), number);
            digits   = res.ec == std::errc() && res.ptr == value.data() + value.size();
         }
         if (!digits)
            return std::string(name) + " must be a whole number";
         if (values[which])
            return std::string(name) + " is given twice";
         values[which] = number;
      }
      if (!values[0] || !values[1] || !values[2])
         return "from, to and points are required";
      if (auto why = planRange(*values[0], *values[1], *values[2], capacity, out))
         return why;
      return {};
   }

   namespace
   {
      void append(std::vector<char>& out, std::uint64_t value, std::size_t size)
      {
         for (std::size_t i = 0; i < size; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
      }

      // The records of one bucket being reduced
      struct Bucket
      {
         std::uint32_t     count = 0;
         RecordBytes       first = {};
         RecordBytes       last  = {};
         std::uint64_t     min[fieldCount];
         std::uint64_t     max[fieldCount];
         unsigned __int128 sum[fieldCount];
         std::uint64_t     andFlags = ~std::uint64_t{0};
         std::uint64_t     orFlags  = 0;

         Bucket()
         {
            for (std::size_t i = 0; i < fieldCount; ++i)
            {
               min[i] = ~std::uint64_t{0};
               max[i] = 0;
               sum[i] = 0;
            }
         }
         // Records come oldest first
         void add(std::span<const std::uint8_t, recordSize> record)
         {
            if (count == 0)
               std::copy(record.begin(), record.end(), first.begin());
            std::copy(record.begin(), record.end(), last.begin());
            ++count;
            for (std::size_t i = 0; i < fieldCount; ++i)
            {
               const auto& field = fields[i];
               auto        value = readLe(record, field.offset, field.size);
               if (field.rule == Rule::stat)
               {
                  min[i] = std::min(min[i], value);
                  max[i] = std::max(max[i], value);
                  sum[i] += value;
               }
               else if (field.rule == Rule::flags)
               {
                  andFlags &= value;
                  orFlags |= value;
               }
            }
         }
         // count u32, zero u32, minimum, maximum, mean
         void finish(std::uint64_t start, std::vector<char>& out) const
         {
            append(out, count, 4);
            append(out, 0, 4);
            if (count == 0)
            {
               out.resize(out.size() + 3 * recordSize, 0);
               return;
            }
            RecordBytes records[3] = {};
            for (std::size_t i = 0; i < fieldCount; ++i)
            {
               const auto&   field   = fields[i];
               auto          ofFirst = readLe(first, field.offset, field.size);
               auto          ofLast  = readLe(last, field.offset, field.size);
               std::uint64_t values[3] = {0, 0, 0};
               switch (field.rule)
               {
                  case Rule::time:
                     values[0] = values[1] = values[2] = start;
                     break;
                  case Rule::stat:
                     values[0] = min[i];
                     values[1] = max[i];
                     values[2] = static_cast<std::uint64_t>(sum[i] / count);
                     break;
                  case Rule::firstLast:
                     values[0] = ofFirst;
                     values[1] = values[2] = ofLast;
                     break;
                  case Rule::flags:
                     values[0] = andFlags & 0xffff;
                     values[1] = values[2] = orFlags;
                     break;
                  case Rule::last:
                     values[0] = values[1] = values[2] = ofLast;
                     break;
                  case Rule::check:
                  case Rule::zero:
                     break;
               }
               for (int n = 0; n < 3; ++n)
                  writeLe(records[n], field.offset, field.size, values[n]);
            }
            for (auto& record : records)
            {
               writeLe(record, checkOffset, 2, checkOf(record));
               out.insert(out.end(), record.begin(), record.end());
            }
         }
      };
   }  // namespace

   std::vector<char> reduce(
       const RangePlan&                                                          plan,
       const std::function<void(std::uint64_t, std::uint64_t, const EachRecord&)>& records)
   {
      std::vector<char> out;
      out.reserve(rangeHeaderSize + plan.buckets * bucketSize);
      append(out, plan.start, 8);
      append(out, plan.length, 4);
      append(out, plan.buckets, 4);
      for (std::uint64_t i = 0; i < plan.buckets; ++i)
      {
         auto   start = plan.start + i * plan.length;
         Bucket bucket;
         records(start, start + plan.length,
                 [&](std::span<const std::uint8_t, recordSize> record) { bucket.add(record); });
         bucket.finish(start, out);
      }
      return out;
   }

   std::vector<char> range(const Ring& ring, const RangePlan& plan)
   {
      return reduce(plan, [&](std::uint64_t first, std::uint64_t last, const EachRecord& each)
                    { ring.forEach(first, last, each); });
   }

   namespace frame
   {
      std::vector<char> makeRecord(const RecordBytes& record)
      {
         std::vector<char> out;
         out.reserve(1 + recordSize);
         out.push_back(static_cast<char>(frame::record));
         out.insert(out.end(), record.begin(), record.end());
         return out;
      }

      std::vector<char> makeBackfill(std::span<const std::uint8_t> records)
      {
         std::vector<char> out;
         out.reserve(5 + records.size());
         // assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
         out.assign(1, static_cast<char>(frame::backfill));
         append(out, records.size() / recordSize, 4);
         out.insert(out.end(), records.begin(), records.end());
         return out;
      }

      std::vector<char> makeSegments(std::uint64_t            unixSeconds,
                                     std::uint64_t            nowMs,
                                     std::span<const Segment> segments)
      {
         std::vector<char> out;
         out.reserve(9 + segments.size() * 8);
         out.push_back(static_cast<char>(frame::segments));
         append(out, unixSeconds & 0xffffffffu, 4);
         append(out, segments.size(), 4);
         for (const auto& segment : segments)
         {
            append(out, segmentWord(segment), 4);
            append(out, segmentAge(segment, nowMs), 4);
         }
         return out;
      }

      std::vector<char> makeNotice(std::string_view text)
      {
         std::vector<char> out;
         out.reserve(1 + text.size());
         // assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
         out.assign(1, static_cast<char>(frame::notice));
         out.insert(out.end(), text.begin(), text.end());
         return out;
      }

      std::string systemError(int code)
      {
         return std::string(std::strerror(code)) + " (os error " + std::to_string(code) + ")";
      }
   }  // namespace frame
}  // namespace psibase::health
