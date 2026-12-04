#pragma once

// A range of the health ring reduced to buckets (gofractally/psibase#2396;
// doc/node-files/health-ring.md, "A range"), and the frames of the stream
// ("The stream").

#include <psibase/HealthRecord.hpp>
#include <psibase/HealthRing.hpp>

#include <functional>
#include <string>
#include <string_view>
#include <vector>

namespace psibase::health
{
   inline constexpr std::uint64_t maxPoints = 2000;
   // Bytes of the answer's header and of one bucket
   inline constexpr std::size_t rangeHeaderSize = 16;
   inline constexpr std::size_t bucketSize      = 8 + 3 * recordSize;

   // A range as asked for, checked: what the answer's header will say
   struct RangePlan
   {
      // The first bucket's start (the request's `from`, moved forward if
      // the range was wider than the ring)
      std::uint64_t start = 0;
      // Seconds per bucket
      std::uint32_t length  = 0;
      std::uint32_t buckets = 0;
      friend bool   operator==(const RangePlan&, const RangePlan&) = default;
   };

   // Checks a request and lays out its buckets. Returns null and fills
   // `out`, or the reason for the 400.
   //
   // * from < to, 1 <= points <= 2000;
   // * a range wider than the ring is clipped to its last `capacity`
   //   seconds: from = to - capacity;
   // * bucket length = max(1, ceil((to - from) / points));
   // * buckets = ceil((to - from) / length), which is at most `points`.
   //
   // Bucket i covers [start + i*length, start + (i+1)*length), whole: the
   // last bucket may reach past `to` by up to length - 1 seconds, and takes
   // the records that lie there.
   const char* planRange(std::uint64_t from,
                         std::uint64_t to,
                         std::uint64_t points,
                         std::uint32_t capacity,
                         RangePlan&    out);

   // The query of `GET /native/admin/health/range` (what follows the `?`):
   // `from`, `to` and `points`, each required, each once, each decimal
   // digits only. Returns an empty string and fills `out`, or the text of
   // the 400.
   std::string parseRangeQuery(std::string_view query, std::uint32_t capacity, RangePlan& out);

   using EachRecord = std::function<void(std::span<const std::uint8_t, recordSize>)>;
   // Reduces records to the answer of a range. `records(first, last, each)`
   // gives every record of the seconds [first, last) it is asked for,
   // oldest first.
   std::vector<char> reduce(
       const RangePlan&                                                          plan,
       const std::function<void(std::uint64_t, std::uint64_t, const EachRecord&)>& records);

   // The answer of `GET /native/admin/health/range` from a ring file
   std::vector<char> range(const Ring& ring, const RangePlan& plan);

   // The stream's frames. Every frame is one binary WebSocket message whose
   // first byte is its type.
   namespace frame
   {
      inline constexpr std::uint8_t record   = 1;
      inline constexpr std::uint8_t backfill = 2;
      inline constexpr std::uint8_t segments = 3;
      inline constexpr std::uint8_t notice   = 4;
      // Seconds of history sent after a client connects
      inline constexpr std::uint64_t backfillSeconds = 300;
      // The least seconds between two segment frames
      inline constexpr std::uint64_t segmentsEvery = 10;
      // The notice when the recorder is off. Exactly this text.
      inline constexpr std::string_view noticeOff = "recorder off";
      // What the notice of a failed write starts with; the system's words
      // for the failure follow, as `<strerror> (os error <errno>)`
      inline constexpr std::string_view noticeWriteError = "write error: ";

      // One segment as the store reports it
      struct Segment
      {
         // The store's flags (1 read-only, 2 pinned, 4 active, 8 pending,
         // 16 free, 32 queued)
         std::uint32_t flags = 0;
         // Bytes freed in the segment
         std::uint32_t freed = 0;
         // The segment's age stamp: milliseconds of the store's clock (the
         // machine's monotonic clock; see the format document)
         std::uint64_t vageMs = 0;
      };

      // Type 1: the record
      std::vector<char> makeRecord(const RecordBytes& record);
      // Type 2: u32 count, then the records, oldest first. `records` is
      // the records' bytes one after another.
      std::vector<char> makeBackfill(std::span<const std::uint8_t> records);
      // The first word of a segment's entry: the flags' low 6 bits, and
      // the freed bytes divided by 64 (rounded down) in the high 26
      inline std::uint32_t segmentWord(const Segment& segment)
      {
         return (segment.flags & 0x3f) | ((segment.freed / 64) << 6);
      }
      // The second word: the segment's age in whole seconds at `nowMs` of
      // the store's clock. 0 if the segment has no stamp (0) or a stamp
      // ahead of the clock (written before the machine restarted); at
      // most 4294967295.
      inline std::uint32_t segmentAge(const Segment& segment, std::uint64_t nowMs)
      {
         if (segment.vageMs == 0 || segment.vageMs > nowMs)
            return 0;
         auto seconds = (nowMs - segment.vageMs) / 1000;
         return seconds > 0xffffffffu ? 0xffffffffu : static_cast<std::uint32_t>(seconds);
      }
      // Type 3: u32 unix seconds, u32 count, then 8 bytes per segment
      std::vector<char> makeSegments(std::uint64_t            unixSeconds,
                                     std::uint64_t            nowMs,
                                     std::span<const Segment> segments);
      // Type 4: UTF-8 text
      std::vector<char> makeNotice(std::string_view text);
      // The system's words for a failed write as the notice gives them:
      // `<strerror(code)> (os error <code>)`, which is what the Rust node's
      // error type prints
      std::string systemError(int code);
   }  // namespace frame
}  // namespace psibase::health
