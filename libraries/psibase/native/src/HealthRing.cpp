// The health ring file (gofractally/psibase#2396). Node-local: not consensus.

#include <psibase/HealthRing.hpp>

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include <cerrno>
#include <algorithm>
#include <cstring>
#include <stdexcept>
#include <string>
#include <system_error>

namespace psibase::health
{
   namespace
   {
      [[noreturn]] void fail(int code, const char* what, const std::filesystem::path& path)
      {
         throw std::system_error(code, std::generic_category(),
                                 std::string(what) + " " + path.string());
      }
   }  // namespace

   namespace
   {
      // Records read at once when a ring is gone through
      constexpr std::size_t resizeRun = 1024;

      void preadAll(int fd, std::uint8_t* out, std::size_t size, std::uint64_t at,
                    const std::filesystem::path& path)
      {
         std::size_t got = 0;
         while (got < size)
         {
            auto n = ::pread(fd, out + got, size - got, static_cast<off_t>(at + got));
            if (n < 0 && errno == EINTR)
               continue;
            if (n < 0)
               fail(errno, "read", path);
            if (n == 0)
               fail(EIO, "read past the end of", path);
            got += static_cast<std::size_t>(n);
         }
      }

      void pwriteAll(int fd, const std::uint8_t* data, std::size_t size, std::uint64_t at,
                     const std::filesystem::path& path)
      {
         std::size_t put = 0;
         while (put < size)
         {
            auto n = ::pwrite(fd, data + put, size - put, static_cast<off_t>(at + put));
            if (n < 0 && errno == EINTR)
               continue;
            if (n < 0)
               fail(errno, "write", path);
            put += static_cast<std::size_t>(n);
         }
      }

      // Goes through a ring of `oldCapacity` records (`read(slot, out,
      // count)` fills `out` with `count` whole records from `slot` on) and
      // gives `write(slot, record)` every record a ring of `capacity`
      // records takes over, with its slot there. Returns how many. The
      // rule is Ring::resized's.
      template <typename Read, typename Write>
      std::uint32_t carryOver(std::uint32_t oldCapacity, std::uint32_t capacity, Read&& read,
                              Write&& write)
      {
         std::vector<std::uint8_t> buffer(resizeRun * recordSize);
         auto                      each = [&](auto&& visit)
         {
            std::uint32_t slot = 0;
            while (slot < oldCapacity)
            {
               auto run = std::min<std::size_t>(oldCapacity - slot, resizeRun);
               read(slot, buffer.data(), run);
               for (std::size_t i = 0; i < run; ++i)
               {
                  std::span<const std::uint8_t, recordSize> record{
                      buffer.data() + i * recordSize, recordSize};
                  auto time = timeOf(record);
                  if (time != 0 && time % oldCapacity == slot + i && isValid(record))
                     visit(time, record);
               }
               slot += static_cast<std::uint32_t>(run);
            }
         };
         std::uint64_t newest = 0;
         each([&](std::uint64_t time, auto) { newest = std::max(newest, time); });
         std::uint32_t kept = 0;
         each(
             [&](std::uint64_t time, std::span<const std::uint8_t, recordSize> record)
             {
                if (newest - time < capacity)
                {
                   ++kept;
                   write(static_cast<std::uint32_t>(time % capacity), record);
                }
             });
         return kept;
      }
   }  // namespace

   std::uint32_t parseSpan(std::string_view text)
   {
      auto blank = [](char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; };
      while (!text.empty() && blank(text.front()))
         text.remove_prefix(1);
      while (!text.empty() && blank(text.back()))
         text.remove_suffix(1);
      bool          ok    = !text.empty() && text.size() <= 9;
      std::uint32_t value = 0;
      for (char c : text)
      {
         if (c < '0' || c > '9')
         {
            ok = false;
            break;
         }
         if (ok)
            value = value * 10 + static_cast<std::uint32_t>(c - '0');
      }
      if (ok && (value == 0 || (value >= Ring::minCapacity && value <= Ring::maxCapacity)))
         return value;
      throw std::runtime_error("health-span is " + std::string(text) +
                               ": it is a number of seconds, " + std::to_string(Ring::minCapacity) +
                               " to " + std::to_string(Ring::maxCapacity) +
                               " (a week), or 0 for no health record. The node does not start");
   }

   Ring::Header Ring::header(std::uint32_t capacity, std::uint64_t created)
   {
      Header h = {};
      std::memcpy(h.data(), magic, 8);
      writeLe(h, 8, 2, version);
      writeLe(h, 10, 2, recordSize);
      writeLe(h, 12, 4, headerSize);
      writeLe(h, 16, 4, capacity);
      writeLe(h, 20, 4, intervalMs);
      writeLe(h, 24, 8, created);
      h[32] = 1;
      return h;
   }

   const char* Ring::headerFault(std::span<const std::uint8_t> h, std::uint32_t& capacity)
   {
      if (h.size() < headerSize)
         return "shorter than a header";
      if (std::memcmp(h.data(), magic, 8) != 0)
         return "not the magic";
      if (readLe(h, 8, 2) != version)
         return "another version";
      if (readLe(h, 10, 2) != recordSize)
         return "another record size";
      if (readLe(h, 12, 4) != headerSize)
         return "another header size";
      if (readLe(h, 16, 4) == 0)
         return "no capacity";
      if (readLe(h, 20, 4) != intervalMs)
         return "another interval";
      capacity = static_cast<std::uint32_t>(readLe(h, 16, 4));
      return nullptr;
   }

   std::vector<std::uint8_t> Ring::resized(std::span<const std::uint8_t> old,
                                           std::uint32_t                 capacity,
                                           std::uint32_t*                kept)
   {
      auto oldCapacity = static_cast<std::uint32_t>((old.size() - headerSize) / recordSize);
      std::vector<std::uint8_t> out(fileSize(capacity));
      auto                      h = header(capacity, readLe(old, 24, 8));
      std::memcpy(out.data(), h.data(), h.size());
      auto n = carryOver(
          oldCapacity, capacity,
          [&](std::uint32_t slot, std::uint8_t* to, std::size_t count)
          { std::memcpy(to, old.data() + headerSize + std::size_t{slot} * recordSize, count * recordSize); },
          [&](std::uint32_t slot, std::span<const std::uint8_t, recordSize> record)
          { std::memcpy(out.data() + headerSize + std::size_t{slot} * recordSize, record.data(), recordSize); });
      if (kept)
         *kept = n;
      return out;
   }

   std::filesystem::path Ring::resizePath(const std::filesystem::path& path)
   {
      auto result = path;
      result += std::string(resizeSuffix);
      return result;
   }

   bool Ring::remove(const std::filesystem::path& path)
   {
      auto temporary = resizePath(path);
      if (::unlink(temporary.c_str()) != 0 && errno != ENOENT)
         fail(errno, "remove", temporary);
      if (::unlink(path.c_str()) == 0)
         return true;
      if (errno != ENOENT)
         fail(errno, "remove", path);
      return false;
   }

   Ring::Ring(const std::filesystem::path& path,
              std::uint32_t                capacity,
              std::uint64_t                now,
              OpenResult*                  result)
       : path_(path), capacity_(capacity)
   {
      auto temporary = resizePath(path);
      if (::unlink(temporary.c_str()) != 0 && errno != ENOENT)
         fail(errno, "remove", temporary);
      OpenResult opened{.what = Opened::created};
      int        fd = ::open(path.c_str(), O_RDWR | O_CLOEXEC);
      if (fd >= 0)
      {
         const char*   fault = nullptr;
         std::uint32_t found = 0;
         Header        h;
         std::size_t   got = 0;
         while (got < h.size())
         {
            auto n = ::pread(fd, h.data() + got, h.size() - got, static_cast<off_t>(got));
            if (n < 0 && errno == EINTR)
               continue;
            if (n <= 0)
               break;
            got += static_cast<std::size_t>(n);
         }
         if (got < h.size())
            fault = "shorter than a header";
         else if (!(fault = headerFault(h, found)))
         {
            struct stat st;
            if (::fstat(fd, &st) != 0 || static_cast<std::uint64_t>(st.st_size) != fileSize(found))
               fault = "another length";
         }
         if (!fault && found == capacity)
         {
            fd_ = fd;
            if (result)
               *result = OpenResult{.what = Opened::existing};
            return;
         }
         if (!fault)
         {
            // A ring of another capacity: a new one beside it, then over it
            int made = ::open(temporary.c_str(), O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0644);
            if (made < 0)
            {
               auto code = errno;
               ::close(fd);
               fail(code, "create", temporary);
            }
            std::uint32_t kept = 0;
            try
            {
               if (::ftruncate(made, static_cast<off_t>(fileSize(capacity))) != 0)
                  fail(errno, "set the length of", temporary);
               auto place = [](std::uint32_t slot)
               { return headerSize + std::uint64_t{slot} * recordSize; };
               auto fresh = header(capacity, readLe(h, 24, 8));
               pwriteAll(made, fresh.data(), fresh.size(), 0, temporary);
               // (only records are written: the rest of the new file
               // stays a hole)
               kept = carryOver(
                   found, capacity,
                   [&](std::uint32_t slot, std::uint8_t* to, std::size_t count)
                   { preadAll(fd, to, count * recordSize, place(slot), path); },
                   [&](std::uint32_t slot, std::span<const std::uint8_t, recordSize> record)
                   { pwriteAll(made, record.data(), recordSize, place(slot), temporary); });
               if (::rename(temporary.c_str(), path.c_str()) != 0)
                  fail(errno, "rename", temporary);
            }
            catch (...)
            {
               ::close(fd);
               ::close(made);
               throw;
            }
            ::close(fd);
            fd_ = made;
            if (result)
               *result = OpenResult{.what = Opened::resized, .from = found, .kept = kept};
            return;
         }
         ::close(fd);
         auto aside = path;
         aside += ".bad-" + std::to_string(now);
         if (::rename(path.c_str(), aside.c_str()) != 0)
            fail(errno, "rename", path);
         opened = OpenResult{.what = Opened::replaced, .why = fault, .aside = aside};
      }
      else if (errno != ENOENT)
         fail(errno, "open", path);

      fd = ::open(path.c_str(), O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0644);
      if (fd < 0)
         fail(errno, "create", path);
      fd_ = fd;
      if (::ftruncate(fd, static_cast<off_t>(fileSize(capacity))) != 0)
      {
         auto code = errno;
         ::close(fd);
         fd_ = -1;
         fail(code, "set the length of", path);
      }
      try
      {
         auto h = header(capacity, now);
         writeAt(h.data(), h.size(), 0);
      }
      catch (...)
      {
         ::close(fd);
         fd_ = -1;
         throw;
      }
      if (result)
         *result = std::move(opened);
   }

   Ring::~Ring()
   {
      if (fd_ >= 0)
         ::close(fd_);
   }

   void Ring::readAt(std::uint8_t* out, std::size_t size, std::uint64_t at) const
   {
      std::size_t got = 0;
      while (got < size)
      {
         auto n = ::pread(fd_, out + got, size - got, static_cast<off_t>(at + got));
         if (n < 0 && errno == EINTR)
            continue;
         if (n < 0)
            fail(errno, "read", path_);
         if (n == 0)
            fail(EIO, "read past the end of", path_);
         got += static_cast<std::size_t>(n);
      }
   }

   void Ring::writeAt(const std::uint8_t* data, std::size_t size, std::uint64_t at)
   {
      std::size_t put = 0;
      while (put < size)
      {
         auto n = ::pwrite(fd_, data + put, size - put, static_cast<off_t>(at + put));
         if (n < 0 && errno == EINTR)
            continue;
         if (n < 0)
            fail(errno, "write", path_);
         put += static_cast<std::size_t>(n);
      }
   }

   std::uint64_t Ring::created() const
   {
      std::uint8_t b[8];
      readAt(b, 8, 24);
      return readLe(b, 0, 8);
   }

   void Ring::write(const RecordBytes& record)
   {
      writeAt(record.data(), record.size(), offset(slot(timeOf(record))));
   }

   RecordBytes Ring::readSlot(std::uint32_t slot) const
   {
      RecordBytes b;
      readAt(b.data(), b.size(), offset(slot % capacity_));
      return b;
   }

   std::optional<RecordBytes> Ring::read(std::uint64_t second) const
   {
      auto b = readSlot(slot(second));
      if (timeOf(b) == second && isValid(b))
         return b;
      return std::nullopt;
   }
}  // namespace psibase::health
