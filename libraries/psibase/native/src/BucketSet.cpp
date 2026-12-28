#include <psibase/BucketSet.hpp>

#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/check.hpp>
#include <psibase/indexRequests.hpp>
#include <psio/to_hex.hpp>

using namespace psibase;

std::vector<char> Bucket::key(std::span<const char> subkey) const
{
   std::vector<char> result;
   result.reserve(subkey.size() + prefix.size());
   result.insert(result.end(), prefix.begin(), prefix.end());
   result.insert(result.end(), subkey.begin(), subkey.end());
   return result;
}

std::string Bucket::to_string() const
{
   return "db=" + std::to_string(static_cast<std::uint32_t>(db)) +
          " prefix=" + psio::to_hex(prefix) +
          " mode=" + std::to_string(static_cast<std::uint32_t>(mode));
}

std::optional<Database::KVResult> Bucket::trimResult(std::optional<Database::KVResult> result) const
{
   if (result)
   {
      result->key = result->key.subspan(prefix.size());
   }
   return result;
}

BucketSet BucketSet::startingWith(std::vector<Bucket> entries)
{
   BucketSet result;
   result.started = entries.size();
   result.buckets = std::move(entries);
   return result;
}

std::vector<Bucket> psibase::startingHandles(AccountNumber account, const DbMode& dbMode)
{
   if (dbMode.verifyOnly)
      return {};
   // Thread 0 is the history index, whose `events` database is the
   // write-only one; no run mode names it, and none names a thread above 3.
   const DbId        db = !dbMode.indexThread        ? DbId::service
                          : *dbMode.indexThread == 0 ? DbId::writeOnly
                                                     : eventsDb(*dbMode.indexThread);
   std::vector<char> own(sizeof(account.value));
   for (std::size_t i = 0; i < own.size(); ++i)
      own[i] = static_cast<char>(account.value >> (8 * (own.size() - 1 - i)));
   std::vector<char> family(own.begin(), own.end() - 1);
   return {Bucket{db, std::move(own), KvMode::readWrite},
           Bucket{db, std::move(family), KvMode::read}};
}

KvHandle BucketSet::open(DbId db, std::vector<char> prefix, KvMode mode, std::uint32_t limit)
{
   check(mode != KvMode::none, Cause::argument, "Invalid mode");
   for (auto& bucket : buckets)
   {
      if (!bucket)
      {
         bucket = {db, std::move(prefix), mode};
         return static_cast<KvHandle>(&bucket - &buckets[0]);
      }
   }
   check(buckets.size() < limit, Cause::limit, "Too many database handles");
   buckets.push_back({db, std::move(prefix), mode});
   return static_cast<KvHandle>(buckets.size() - 1);
}

std::vector<KvHandle> BucketSet::add(std::vector<Bucket>&& src, std::uint32_t limit)
{
   std::vector<KvHandle> result;
   auto                  srcIter  = src.begin();
   auto                  srcEnd   = src.end();
   auto                  destIter = buckets.begin();
   auto                  destEnd  = buckets.end();
   while (srcIter != srcEnd)
   {
      while (destIter != destEnd && *destIter)
      {
         ++destIter;
      }
      if (destIter == destEnd)
      {
         check(srcEnd - srcIter <= limit - buckets.size(), Cause::limit, "Too many database handles");
         while (srcIter != srcEnd)
         {
            result.push_back(static_cast<KvHandle>(buckets.size()));
            buckets.push_back(*srcIter);
            ++srcIter;
         }
         break;
      }
      *destIter = std::move(*srcIter);
      result.push_back(static_cast<KvHandle>(destIter - buckets.begin()));
      ++srcIter;
      ++destIter;
   }
   src.clear();
   return result;
}

void BucketSet::close(KvHandle handle)
{
   auto idx = static_cast<std::size_t>(handle);
   // A handle the table started with is not closed
   check(idx >= started, Cause::refused, startingHandlesStay);
   check(idx < buckets.size() && buckets[idx].mode != KvMode::none, Cause::refused, "Invalid bucket");
   //buckets[idx] = {};
   buckets[idx].mode = KvMode::none;
}

const Bucket& BucketSet::operator[](KvHandle handle) const
{
   auto idx = static_cast<std::size_t>(handle);
   check(idx < buckets.size() && buckets[idx].mode != KvMode::none, Cause::refused, "Invalid bucket");
   return buckets[idx];
}
