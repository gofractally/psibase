#include <psibase/api.hpp>
#include <psibase/crypto.hpp>
#include <psibase/testerApi.hpp>

#include <unistd.h>
#include <algorithm>
#include <cstring>
#include <vector>

using namespace psibase;
using std::uint32_t;

namespace psibase::tester::raw
{
   extern uint32_t getSelectedChain();
}  // namespace psibase::tester::raw

// THE NEW FORMS ON THE TESTER'S OWN FUNCTIONS. A test module has no node
// under it: what the SDK asks of `psibase::raw` is answered here from the
// functions the tester offers (`psibase::tester::raw`: a search or a read
// leaves its row with the tester, which `getKey` and `getResult` copy out).
// Only the caller's own buffer is a destination: nothing here calls an
// export of the module (doc/consensus/host-api.md, section 1).
//
// Two answers are the tester's and not a node's. The tester keeps one
// result for everything, so after a database read here `getResult` is that
// read's, where a node goes on answering the rest of the last result that
// was not a database's. And a test reads every database, so `kvPut` always
// knows what was there: it never answers -2.

namespace
{
   constexpr std::uint32_t notFound = 0xffff'ffffu;

   std::uint32_t room(std::int32_t destSize)
   {
      psibase::check(destSize > 0, "Tester does not support the alloc form of a destination");
      return static_cast<std::uint32_t>(destSize);
   }

   // The key the tester's last search found, as the tester has it
   std::vector<char> foundKey()
   {
      std::vector<char> key(psibase::tester::raw::getKey(nullptr, 0));
      psibase::tester::raw::getKey(key.data(), key.size());
      return key;
   }

   // The first `size` bytes of what the tester's last call answered
   std::vector<char> result(std::uint32_t size)
   {
      std::vector<char> bytes(size);
      if (size)
         psibase::tester::raw::getResult(bytes.data(), size, 0);
      return bytes;
   }
}  // namespace

std::int64_t psibase::raw::getResult(char* dest, std::int32_t destSize, std::uint32_t offset)
{
   return psibase::tester::raw::getResult(dest, room(destSize), offset);
}

void psibase::raw::abortMessage(const char* message, uint32_t len)
{
   psibase::tester::raw::abortMessage(message, len);
}

void psibase::raw::writeConsole(const char* message, uint32_t len)
{
   ::write(1, message, len);
}

std::int64_t psibase::raw::call(std::uint64_t sender,
                                std::uint64_t service,
                                std::uint64_t method,
                                const char*   args,
                                std::uint32_t argsLen,
                                CallFlags     flags,
                                char*         dest,
                                std::int32_t  destSize)
{
   psibase::abortMessage("Tester does not support call");
}

std::int64_t psibase::callInto(AccountNumber         sender,
                               AccountNumber         service,
                               MethodNumber          method,
                               std::span<const char> args,
                               CallFlags             flags,
                               std::span<char>       dest)
{
   psibase::abortMessage("Tester does not support call");
}

void psibase::raw::setRetval(const char* retval, std::uint32_t len)
{
   psibase::abortMessage("Tester does not support setRetval");
}

struct KvBucket
{
   DbId              db;
   std::vector<char> prefix;
   KvMode            mode;
   std::vector<char> key(const char* key, uint32_t len) const
   {
      std::vector<char> result;
      result.reserve(prefix.size() + len);
      result.insert(result.end(), prefix.begin(), prefix.end());
      result.insert(result.end(), key, key + len);
      return result;
   }
   KvHandle handle() const { return static_cast<KvHandle>(reinterpret_cast<std::uintptr_t>(this)); }
   static const KvBucket* from(KvHandle handle)
   {
      return reinterpret_cast<const KvBucket*>(static_cast<std::uintptr_t>(handle));
   }
};

KvHandle psibase::raw::kvOpen(DbId db, const char* prefix, uint32_t len, KvMode mode)
{
   return (new KvBucket{.db = db, .prefix{prefix, prefix + len}, .mode = mode})->handle();
}

KvHandle psibase::raw::kvOpenAt(KvHandle handle, const char* prefix, uint32_t len, KvMode mode)
{
   auto src = KvBucket::from(handle);
   return (new KvBucket{.db = src->db, .prefix = src->key(prefix, len), .mode = mode})->handle();
}

void psibase::raw::kvClose(KvHandle handle)
{
   delete KvBucket::from(handle);
}

std::int64_t psibase::raw::kvGet(KvHandle      db,
                                 const char*   key,
                                 std::uint32_t keyLen,
                                 char*         dest,
                                 std::int32_t  destSize,
                                 std::uint32_t offset)
{
   const auto* bucket  = KvBucket::from(db);
   auto        fullKey = bucket->key(key, keyLen);
   auto        space   = room(destSize);
   auto size = psibase::tester::raw::kvGet(psibase::tester::raw::getSelectedChain(), bucket->db,
                                           fullKey.data(), fullKey.size());
   if (size == notFound)
      return -1;
   // Copies nothing when the offset is at or beyond the size
   psibase::tester::raw::getResult(dest, space, offset);
   return size;
}

namespace
{
   // The end of the keys that start with `prefix`; empty, which is no
   // bound, when there is no such key.
   std::vector<char> prefixEnd(std::vector<char> prefix)
   {
      while (!prefix.empty() && static_cast<unsigned char>(prefix.back()) == 0xff)
         prefix.pop_back();
      if (!prefix.empty())
         ++prefix.back();
      return prefix;
   }

   bool less(const std::vector<char>& lhs, const std::vector<char>& rhs)
   {
      auto byte = [](char c) { return static_cast<unsigned char>(c); };
      return std::ranges::lexicographical_compare(
          lhs, rhs, [&](char a, char b) { return byte(a) < byte(b); });
   }

   // The rows a scan or a range removal goes over: `[lower, upper)` of the
   // handle, by the flags, one search of the tester at a time. `row` is
   // given each row's key (without the handle's prefix) and value and says
   // whether to go on.
   void walk(const KvBucket&       bucket,
             std::span<const char> lower,
             std::span<const char> upper,
             std::uint32_t         flags,
             auto&&                row)
   {
      using namespace psibase;
      check((flags & ~7u) == 0, "kvScan: unknown flags");
      auto chain  = psibase::tester::raw::getSelectedChain();
      auto prefix = bucket.prefix.size();
      // The flags, by one zero byte on the node's own copy of a bound
      auto low = bucket.key(lower.data(), lower.size());
      if (flags & scanLowerExcluded)
         low.push_back(0);
      std::vector<char> high;
      if (upper.empty())
      {
         // The end of the handle's own keys (empty: the end of all)
         high = prefixEnd(bucket.prefix);
      }
      else
      {
         high = bucket.key(upper.data(), upper.size());
         if (flags & scanUpperIncluded)
            high.push_back(0);
      }
      bool unbounded = high.empty();
      bool reverse   = (flags & scanReverse) != 0;
      for (;;)
      {
         if (!unbounded && !less(low, high))
            return;
         std::uint32_t size;
         if (!reverse)
            size = psibase::tester::raw::kvGreaterEqual(chain, bucket.db, low.data(), low.size(),
                                                        0);
         else if (high.empty())
            size = psibase::tester::raw::kvMax(chain, bucket.db, low.data(), 0);
         else
            size = psibase::tester::raw::kvLessThan(chain, bucket.db, high.data(), high.size(), 0);
         if (size == notFound)
            return;
         auto value = result(size);
         auto key   = foundKey();
         if (!reverse)
         {
            if (!unbounded && !less(key, high))
               return;
         }
         else if (less(key, low))
         {
            return;
         }
         if (!row(std::span<const char>{key}.subspan(prefix), value))
            return;
         if (!reverse)
         {
            low = std::move(key);
            low.push_back(0);
         }
         else
         {
            // Never empty: a key in the range is not below `low`, and the
            // walk ends when the two meet
            high = std::move(key);
            if (high.empty())
               return;
         }
      }
   }

   void put32(std::vector<char>& out, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(value >> (8 * i)));
   }
   void set32(std::vector<char>& out, std::size_t pos, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out[pos + i] = static_cast<char>(value >> (8 * i));
   }
}  // namespace

std::int64_t psibase::raw::kvScan(KvHandle      db,
                                  const char*   lower,
                                  std::uint32_t lowerLen,
                                  const char*   upper,
                                  std::uint32_t upperLen,
                                  std::uint32_t flags,
                                  char*         dest,
                                  std::int32_t  destSize,
                                  std::uint32_t maxRows,
                                  std::uint32_t maxValue)
{
   check(maxRows != 0, "kvScan: maxRows is 0");
   auto space = room(destSize);
   check(space >= ScanResultView::fixedSize, "kvScan: no room for a result");
   maxRows = std::min<std::uint32_t>(maxRows, 64);
   struct Row
   {
      std::vector<char> key;
      std::vector<char> value;
      std::uint32_t     valueSize;
   };
   std::vector<Row> rows;
   bool             more = false;
   std::uint32_t    need = 0;
   std::uint32_t    size = ScanResultView::fixedSize;
   walk(*KvBucket::from(db), {lower, lowerLen}, {upper, upperLen}, flags,
        [&](std::span<const char> key, std::vector<char>& value)
        {
           auto copied = std::min<std::uint32_t>(value.size(), maxValue);
           auto with   = size + 4 + 2 + static_cast<std::uint32_t>(key.size()) +
                         (maxValue != 0 ? 4 + copied : 0);
           if (with > space)
           {
              more = true;
              need = with;
              return false;
           }
           size           = with;
           auto valueSize = static_cast<std::uint32_t>(value.size());
           value.resize(copied);
           rows.push_back({{key.begin(), key.end()}, std::move(value), valueSize});
           // Stopped by maxRows: true without looking further, so a range
           // of exactly maxRows rows says there is more and the next call
           // returns no row (doc/consensus/host-api.md, section 2)
           more = rows.size() == maxRows;
           return !more;
        });
   // The packed ScanResult (doc/consensus/host-api-vectors/scan-result.json)
   std::vector<char> packed;
   packed.reserve(size);
   packed.push_back(more ? 1 : 0);
   put32(packed, need);
   put32(packed, ScanResultView::fixedSize);
   put32(packed, 0);
   put32(packed, 0);
   for (const auto& row : rows)
      put32(packed, row.valueSize);
   set32(packed, 9, packed.size());
   std::uint32_t at = 2 * rows.size();
   for (const auto& row : rows)
   {
      packed.push_back(static_cast<char>(at));
      packed.push_back(static_cast<char>(at >> 8));
      at += row.key.size();
   }
   for (const auto& row : rows)
      packed.insert(packed.end(), row.key.begin(), row.key.end());
   set32(packed, 13, packed.size());
   if (maxValue != 0)
   {
      at = 4 * rows.size();
      for (const auto& row : rows)
      {
         put32(packed, at);
         at += row.value.size();
      }
      for (const auto& row : rows)
         packed.insert(packed.end(), row.value.begin(), row.value.end());
   }
   check(packed.size() == size, "kvScan: the size of the result is not what was counted");
   std::memcpy(dest, packed.data(), packed.size());
   return packed.size();
}

std::int64_t psibase::raw::kvRemoveRange(KvHandle      db,
                                         const char*   lower,
                                         std::uint32_t lowerLen,
                                         const char*   upper,
                                         std::uint32_t upperLen,
                                         std::uint32_t flags,
                                         std::uint32_t maxRows)
{
   check(maxRows != 0, "kvRemoveRange: maxRows is 0");
   maxRows            = std::min<std::uint32_t>(maxRows, 1024);
   const auto* bucket = KvBucket::from(db);
   std::vector<std::vector<char>> keys;
   bool                           more = false;
   walk(*bucket, {lower, lowerLen}, {upper, upperLen}, flags,
        [&](std::span<const char> key, std::vector<char>&)
        {
           keys.push_back(bucket->key(key.data(), key.size()));
           // (as kvScan: true whenever maxRows stopped it)
           more = keys.size() == maxRows;
           return !more;
        });
   for (const auto& key : keys)
      psibase::tester::raw::kvRemove(psibase::tester::raw::getSelectedChain(), bucket->db,
                                     key.data(), key.size());
   return (static_cast<std::int64_t>(more) << 32) | static_cast<std::int64_t>(keys.size());
}

std::int64_t psibase::raw::kvGetStorageUsage(char* dest, std::int32_t destSize)
{
   auto size = psibase::tester::raw::kvGetStorageUsage(psibase::tester::raw::getSelectedChain());
   psibase::tester::raw::getResult(dest, room(destSize), 0);
   return size;
}

std::int64_t psibase::raw::kvPut(KvHandle      db,
                                 const char*   key,
                                 std::uint32_t keyLen,
                                 const char*   value,
                                 std::uint32_t valueLen,
                                 std::uint32_t flags)
{
   check(flags <= 2, "kvPut: unknown flags");
   const auto* bucket  = KvBucket::from(db);
   auto        fullKey = bucket->key(key, keyLen);
   auto        chain   = psibase::tester::raw::getSelectedChain();
   auto found = psibase::tester::raw::kvGet(chain, bucket->db, fullKey.data(), fullKey.size());
   std::int64_t was = found == notFound ? -1 : static_cast<std::int64_t>(found);
   bool write = flags == putInsertOnly ? was < 0 : flags == putUpdateOnly ? was >= 0 : true;
   if (write)
      psibase::tester::raw::kvPut(chain, bucket->db, fullKey.data(), fullKey.size(), value,
                                  valueLen);
   return was;
}

void psibase::raw::kvRemove(KvHandle db, const char* key, uint32_t keyLen)
{
   const auto* bucket  = KvBucket::from(db);
   auto        fullKey = bucket->key(key, keyLen);
   psibase::tester::raw::kvRemove(psibase::tester::raw::getSelectedChain(), bucket->db,
                                  fullKey.data(), fullKey.size());
}

std::int32_t psibase::raw::socketSend(std::int32_t  fd,
                                      const void*   data,
                                      std::size_t   size,
                                      std::uint32_t flags)
{
   psibase::abortMessage("Tester does not support socketSend");
}

// A test is not a transaction: there is nobody to send a UI event to.
void psibase::raw::emitEvent(std::uint32_t kind, const char* event, std::uint32_t size) {}

// A test module has no node under it for this call: the digest is the
// service library's own.
void psibase::raw::sha256(const char* data, std::uint32_t size, char* out)
{
   auto digest = psibase::sha256(data, size);
   std::memcpy(out, digest.data(), digest.size());
}

// A test is not a transaction and not an index service.
std::uint32_t psibase::raw::indexEvent(std::uint64_t gas,
                                       std::uint32_t thread,
                                       std::uint64_t service,
                                       const char*   key,
                                       std::uint32_t keySize,
                                       const char*   value,
                                       std::uint32_t valueSize,
                                       std::uint32_t flags)
{
   psibase::abortMessage("Tester does not support indexEvent");
}

void psibase::raw::indexSetRoot(const char* root, std::uint32_t size)
{
   psibase::abortMessage("Tester does not support indexSetRoot");
}

std::uint64_t psibase::raw::indexGasStated()
{
   psibase::abortMessage("Tester does not support indexGasStated");
}

std::uint64_t psibase::raw::getSequence()
{
   psibase::abortMessage("Tester does not support getSequence");
}

std::int32_t psibase::raw::socketSubscribe(std::int32_t  fd,
                                           const char*   subscription,
                                           std::uint32_t size)
{
   psibase::abortMessage("Tester does not support socketSubscribe");
}

std::uint32_t psibase::raw::eventsRegion(char* region, std::uint32_t size)
{
   psibase::abortMessage("Tester does not support eventsRegion");
}

std::uint32_t psibase::raw::eventsWait(char* region, std::uint32_t size, std::uint32_t consumed)
{
   psibase::abortMessage("Tester does not support eventsWait");
}

std::uint32_t psibase::raw::vault(const char* request, std::uint32_t size)
{
   psibase::abortMessage("Tester does not support vault");
}

// PSIBASE_NATIVE(setMaxCpuTime) void setMaxCpuTime(uint64_t ns);

void psibase::raw::checkoutSubjective()
{
   psibase::tester::raw::checkoutSubjective(psibase::tester::raw::getSelectedChain());
}

bool psibase::raw::commitSubjective()
{
   return psibase::tester::raw::commitSubjective(psibase::tester::raw::getSelectedChain());
}

void psibase::raw::abortSubjective()
{
   return psibase::tester::raw::abortSubjective(psibase::tester::raw::getSelectedChain());
}

AccountNumber psibase::internal::sender;
AccountNumber psibase::internal::receiver;
