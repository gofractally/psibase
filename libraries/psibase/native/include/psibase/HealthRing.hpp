#pragma once

// The ring file `health.ring` (gofractally/psibase#2396;
// doc/node-files/health-ring.md, "The ring file"): a header of 4096 bytes,
// then `capacity` records of 384 bytes. The record of unix second `t` lies in
// slot `t mod capacity`.
//
// A slot holds second `t` only if the record in it says so: its time is `t`
// and its check is right. Anything else in the slot (zeros, a record of a
// week before, a torn write) is "no record for `t`".
//
// One writer (the sampler thread), any number of readers; all through
// pread/pwrite on one descriptor, no lock, no fsync: the last second before a
// power loss may be lost.
//
// The capacity is the node's `health-span` (gofractally/psibase#2400): a
// ring of another capacity than the one asked for is made anew with the
// records that fit (Ring::resized). A node whose record is off has no file.

#include <psibase/HealthRecord.hpp>

#include <algorithm>
#include <cassert>
#include <filesystem>
#include <optional>
#include <string_view>
#include <vector>

namespace psibase::health
{
   // The text of the option `health-span` as a span: a whole number of
   // seconds, digits only, 0 (no record) or Ring::minCapacity to
   // Ring::maxCapacity. Throws std::runtime_error with what the node says
   // before it does not start (the Rust node says the same:
   // psinode_options::options::parse_health_span).
   std::uint32_t parseSpan(std::string_view text);

   class Ring
   {
     public:
      static constexpr std::string_view fileName   = "health.ring";
      static constexpr char             magic[9]   = "psihlth1";
      static constexpr std::uint16_t    version    = 1;
      static constexpr std::size_t      headerSize = 4096;
      // A week of seconds: the default span, and the longest
      static constexpr std::uint32_t fullCapacity = 604800;
      // The longest and the shortest span a node may be configured with
      // (`health-span`; 0 is "no record" and is not a capacity)
      static constexpr std::uint32_t maxCapacity = fullCapacity;
      static constexpr std::uint32_t minCapacity = 60;
      // What is added to the ring's path for the file a resize writes
      // before it takes the ring's name
      static constexpr std::string_view resizeSuffix = ".resize";
      // The capacity of the example file ring-small.bin and of tests. A
      // node never uses it.
      static constexpr std::uint32_t testCapacity = 16;
      static constexpr std::uint32_t intervalMs   = 1000;

      using Header = std::array<std::uint8_t, headerSize>;

      // The header of a new file. The byte at offset 32 was the recorder's
      // setting in the first form of the format; it is written as 1 and
      // not read (the setting is the node's configuration: a node whose
      // record is off has no file).
      static Header header(std::uint32_t capacity, std::uint64_t created);
      // Why a header is not this format's, or null if it is; then
      // `capacity` is the capacity it gives. The created time and the byte
      // at offset 32 are not judged.
      static const char* headerFault(std::span<const std::uint8_t> header, std::uint32_t& capacity);
      // A ring of `capacity` records made from the whole bytes of another
      // ring (`old`: a header and its capacity of records, as headerFault
      // and the length say); `kept`: the number of records it took over.
      // The constructor does the same from file to file.
      //
      // The records kept are those of the last `capacity` seconds up to
      // the newest record the old ring holds: a record is one whose check
      // is right, whose time is not 0 and which lies in the slot of its
      // time; the newest is the one with the greatest time, n; those with
      // time > n - capacity are kept, each in slot time mod capacity (no
      // two of them share a slot). The header is the old one with the new
      // capacity (`created` stays) and 1 at offset 32. Both nodes make the
      // same bytes (doc/node-files/vectors/health/resize.json).
      static std::vector<std::uint8_t> resized(std::span<const std::uint8_t> old,
                                               std::uint32_t                 capacity,
                                               std::uint32_t*                kept = nullptr);
      // The path of the file a resize of the ring at `path` writes
      static std::filesystem::path resizePath(const std::filesystem::path& path);
      // Removes the ring file at `path` and what a resize may have left
      // beside it, each by its own name. true: there was a ring file.
      // Throws std::system_error.
      static bool remove(const std::filesystem::path& path);
      static std::uint64_t fileSize(std::uint32_t capacity)
      {
         return headerSize + std::uint64_t{capacity} * recordSize;
      }

      // What opening found
      enum class Opened
      {
         // The file was there and is this format's
         existing,
         // There was no file
         created,
         // The file was not this format's (`why`): it was renamed to
         // `aside` and a new one made
         replaced,
         // The file was a ring of another capacity (`from`): a ring of
         // the capacity asked for took its place, with `kept` of its
         // records
         resized,
      };
      struct OpenResult
      {
         Opened                what = Opened::existing;
         const char*           why  = "";
         std::filesystem::path aside;
         std::uint32_t         from = 0;
         std::uint32_t         kept = 0;
      };

      // Opens `path`, or makes it.
      //
      // * A file left by a resize that did not finish (`<path>.resize`) is
      //   removed first.
      // * A file that is not a ring of this version, record size, header
      //   size and interval, or whose length is not header + its capacity
      //   of records, is renamed to `<path>.bad-<now, unix seconds>` and a
      //   new file is made.
      // * A ring of another capacity than `capacity` is replaced by one of
      //   `capacity` that holds its records of the last `capacity` seconds
      //   up to its newest (see `resized`): written whole beside it as
      //   `<path>.resize`, then renamed over it. A stop in between leaves
      //   the old ring or the new one.
      //
      // A new file is sparse: no record's block exists until the record is
      // written. Throws std::system_error.
      Ring(const std::filesystem::path& path,
           std::uint32_t                capacity,
           std::uint64_t                now,
           OpenResult*                  result = nullptr);
      ~Ring();
      Ring(const Ring&)            = delete;
      Ring& operator=(const Ring&) = delete;

      const std::filesystem::path& path() const { return path_; }
      std::uint32_t                capacity() const { return capacity_; }
      // The slot of unix second `second`
      std::uint32_t slot(std::uint64_t second) const
      {
         return static_cast<std::uint32_t>(second % capacity_);
      }

      // The header's `created`
      std::uint64_t created() const;

      // Writes a record into the slot of its time. One pwrite, no fsync.
      // Throws std::system_error.
      void write(const RecordBytes& record);
      // What lies in `slot`, whatever it is
      RecordBytes readSlot(std::uint32_t slot) const;
      // The record of `second`, if its slot holds it
      std::optional<RecordBytes> read(std::uint64_t second) const;

      // Calls `each` with every record of the seconds [from, to), oldest
      // first. `to - from` may not exceed the capacity (a slot would be
      // asked for twice). Reads the slots in runs of up to 1024.
      template <typename F>
      void forEach(std::uint64_t from, std::uint64_t to, F&& each) const
      {
         assert(to <= from || to - from <= capacity_);
         constexpr std::uint64_t   run = 1024;
         std::vector<std::uint8_t> buffer;
         std::uint64_t             second = from;
         while (second < to)
         {
            auto at = slot(second);
            // up to the end of the range, of the file, and of the buffer
            auto n = std::min({to - second, std::uint64_t{capacity_ - at}, run});
            buffer.resize(n * recordSize);
            readAt(buffer.data(), buffer.size(), offset(at));
            for (std::uint64_t i = 0; i < n; ++i)
            {
               std::span<const std::uint8_t, recordSize> record{buffer.data() + i * recordSize,
                                                               recordSize};
               if (timeOf(record) == second + i && isValid(record))
                  each(record);
            }
            second += n;
         }
      }

     private:
      std::uint64_t offset(std::uint32_t slot) const
      {
         return headerSize + std::uint64_t{slot} * recordSize;
      }
      void readAt(std::uint8_t* out, std::size_t size, std::uint64_t at) const;
      void writeAt(const std::uint8_t* data, std::size_t size, std::uint64_t at);

      int                   fd_ = -1;
      std::filesystem::path path_;
      std::uint32_t         capacity_;
   };
}  // namespace psibase::health
