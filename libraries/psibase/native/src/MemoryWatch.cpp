#include <psibase/MemoryWatch.hpp>

#include <algorithm>
#include <cstring>

namespace psibase
{
   namespace
   {
      // Where a memory holds bytes that are not zero. A new memory is zero
      // except for the module's data, and stays mostly zero.
      struct Touched
      {
         std::size_t low   = 0;  // offset of the first such byte
         std::size_t high  = 0;  // one past the last; 0 if there is none
         std::size_t bytes = 0;  // 64-byte blocks holding one, times 64
      };

      Touched scan(std::span<const char> memory)
      {
         constexpr std::size_t block = 64;
         Touched               result;
         std::size_t           first = memory.size(), last = 0;
         for (std::size_t at = 0; at < memory.size(); at += block)
         {
            const auto    size = std::min(block, memory.size() - at);
            std::uint64_t any  = 0;
            if (size == block)
            {
               std::uint64_t words[block / 8];
               std::memcpy(words, memory.data() + at, block);
               for (auto word : words)
                  any |= word;
            }
            else
               for (std::size_t i = 0; i < size; ++i)
                  any |= static_cast<unsigned char>(memory[at + i]);
            if (any)
            {
               result.bytes += block;
               first = std::min(first, at);
               last  = at + size;
            }
         }
         if (result.bytes)
         {
            while (!memory[first])
               ++first;
            while (!memory[last - 1])
               --last;
            result.low  = first;
            result.high = last;
         }
         return result;
      }
   }  // namespace

   void MemoryWatch::record(AccountNumber         service,
                            std::uint32_t         initialPages,
                            std::span<const char> memory)
   {
      const auto pages   = static_cast<std::uint32_t>(memory.size() / wasmPageBytes);
      const auto touched = scan(memory);

      std::lock_guard lock{mutex};
      auto&           s = recorded[service];
      ++s.instances;
      s.maxPages     = std::max(s.maxPages, pages);
      s.initialPages = std::max(s.initialPages, initialPages);
      if (pages > initialPages)
      {
         ++s.grownInstances;
         s.grownPages += pages - initialPages;
      }
      if (touched.bytes)
      {
         s.lowestTouched  = std::min(s.lowestTouched, static_cast<std::uint32_t>(touched.low));
         s.highestTouched = std::max(s.highestTouched, static_cast<std::uint32_t>(touched.high));
         s.mostTouched    = std::max(s.mostTouched, static_cast<std::uint32_t>(touched.bytes));
      }
   }

   MemoryStats MemoryWatch::stats(AccountNumber service) const
   {
      std::lock_guard lock{mutex};
      auto            it = recorded.find(service);
      return it == recorded.end() ? MemoryStats{} : it->second;
   }

   std::map<AccountNumber, MemoryStats> MemoryWatch::all() const
   {
      std::lock_guard lock{mutex};
      return recorded;
   }

   void MemoryWatch::reset()
   {
      std::lock_guard lock{mutex};
      recorded.clear();
   }

   void MemoryWatch::limit(AccountNumber service, std::optional<std::uint32_t> pages)
   {
      std::lock_guard lock{mutex};
      if (pages)
         limits[service] = *pages;
      else
         limits.erase(service);
   }

   std::optional<std::uint32_t> MemoryWatch::limit(AccountNumber service) const
   {
      std::lock_guard lock{mutex};
      auto            it = limits.find(service);
      if (it == limits.end())
         return std::nullopt;
      return it->second;
   }
}  // namespace psibase
