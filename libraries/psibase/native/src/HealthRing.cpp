// The health ring file (gofractally/psibase#2396). Node-local: not consensus.

#include <psibase/HealthRing.hpp>

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include <cerrno>
#include <cstring>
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

   Ring::Header Ring::header(std::uint32_t capacity, std::uint64_t created, bool enabled)
   {
      Header h = {};
      std::memcpy(h.data(), magic, 8);
      writeLe(h, 8, 2, version);
      writeLe(h, 10, 2, recordSize);
      writeLe(h, 12, 4, headerSize);
      writeLe(h, 16, 4, capacity);
      writeLe(h, 20, 4, intervalMs);
      writeLe(h, 24, 8, created);
      h[enabledOffset] = enabled ? 1 : 0;
      return h;
   }

   const char* Ring::headerFault(std::span<const std::uint8_t> h, std::uint32_t capacity)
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
      if (readLe(h, 16, 4) != capacity)
         return "another capacity";
      if (readLe(h, 20, 4) != intervalMs)
         return "another interval";
      return nullptr;
   }

   Ring::Ring(const std::filesystem::path& path,
              std::uint32_t                capacity,
              std::uint64_t                now,
              OpenResult*                  result)
       : path_(path), capacity_(capacity)
   {
      OpenResult opened{.what = Opened::created};
      int        fd = ::open(path.c_str(), O_RDWR | O_CLOEXEC);
      if (fd >= 0)
      {
         const char* fault = nullptr;
         Header      h;
         std::size_t got = 0;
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
         else if (!(fault = headerFault(h, capacity)))
         {
            struct stat st;
            if (::fstat(fd, &st) != 0 || static_cast<std::uint64_t>(st.st_size) != fileSize(capacity))
               fault = "another length";
         }
         if (!fault)
         {
            fd_ = fd;
            if (result)
               *result = OpenResult{.what = Opened::existing};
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
         auto h = header(capacity, now, true);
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

   bool Ring::enabled() const
   {
      std::uint8_t b;
      readAt(&b, 1, enabledOffset);
      return b != 0;
   }

   void Ring::setEnabled(bool enabled)
   {
      std::uint8_t b = enabled ? 1 : 0;
      writeAt(&b, 1, enabledOffset);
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
