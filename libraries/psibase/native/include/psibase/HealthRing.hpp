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

#include <psibase/HealthRecord.hpp>

#include <algorithm>
#include <cassert>
#include <filesystem>
#include <optional>
#include <vector>

namespace psibase::health
{
   class Ring
   {
     public:
      static constexpr std::string_view fileName   = "health.ring";
      static constexpr char             magic[9]   = "psihlth1";
      static constexpr std::uint16_t    version    = 1;
      static constexpr std::size_t      headerSize = 4096;
      // A week of seconds
      static constexpr std::uint32_t fullCapacity = 604800;
      // The capacity of the example file ring-small.bin and of tests. A
      // node never uses it.
      static constexpr std::uint32_t testCapacity = 16;
      static constexpr std::uint32_t intervalMs   = 1000;
      // Where the recorder's on/off byte lies in the header
      static constexpr std::uint64_t enabledOffset = 32;

      using Header = std::array<std::uint8_t, headerSize>;

      // The header of a new file
      static Header header(std::uint32_t capacity, std::uint64_t created, bool enabled);
      // Why a header is not this format's, or null if it is. The created
      // time and the enabled byte are not judged (any non-zero byte is
      // "enabled").
      static const char* headerFault(std::span<const std::uint8_t> header, std::uint32_t capacity);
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
      };
      struct OpenResult
      {
         Opened                what = Opened::existing;
         const char*           why  = "";
         std::filesystem::path aside;
      };

      // Opens `path`, or makes it. A file that is not a ring of this
      // version, record size, header size, capacity and interval, or whose
      // length is not header + capacity records, is renamed to
      // `<path>.bad-<now, unix seconds>` and a new file is made. A new file
      // has the recorder enabled and is sparse: no record's block exists
      // until the record is written. Throws std::system_error.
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
      // The recorder byte of the header: any value but 0 is "on"
      bool enabled() const;
      // Writes the recorder byte (1 or 0)
      void setEnabled(bool enabled);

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
