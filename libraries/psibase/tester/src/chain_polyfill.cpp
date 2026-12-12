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

uint32_t psibase::raw::getResult(const char* dest, uint32_t destSize, uint32_t offset)
{
   return psibase::tester::raw::getResult(dest, destSize, offset);
}

// The size of the prefix of the handle that the last key was found through.
// A key is reported as the handle sees it: without that prefix.
static std::uint32_t keyPrefixSize = 0;

uint32_t psibase::raw::getKey(const char* dest, uint32_t destSize)
{
   auto size = psibase::tester::raw::getKey(nullptr, 0);
   if (size < keyPrefixSize)
      return 0;
   std::vector<char> key(size);
   psibase::tester::raw::getKey(key.data(), key.size());
   size -= keyPrefixSize;
   std::memcpy(const_cast<char*>(dest), key.data() + keyPrefixSize, std::min(size, destSize));
   return size;
}

void psibase::raw::abortMessage(const char* message, uint32_t len)
{
   psibase::tester::raw::abortMessage(message, len);
}

void psibase::raw::writeConsole(const char* message, uint32_t len)
{
   ::write(1, message, len);
}

std::uint32_t psibase::raw::getCurrentAction()
{
   psibase::abortMessage("Tester does not support getCurrentAction");
}

std::uint32_t psibase::raw::call(const char* action, std::uint32_t len, CallFlags flags)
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

uint32_t psibase::raw::kvGet(KvHandle db, const char* key, uint32_t keyLen)
{
   const auto* bucket  = KvBucket::from(db);
   auto        fullKey = bucket->key(key, keyLen);
   return psibase::tester::raw::kvGet(psibase::tester::raw::getSelectedChain(), bucket->db,
                                      fullKey.data(), fullKey.size());
}

uint32_t psibase::raw::kvGreaterEqual(KvHandle    db,
                                      const char* key,
                                      uint32_t    keyLen,
                                      uint32_t    matchKeySize)
{
   const auto* bucket  = KvBucket::from(db);
   keyPrefixSize        = bucket->prefix.size();
   auto        fullKey = bucket->key(key, keyLen);
   return psibase::tester::raw::kvGreaterEqual(psibase::tester::raw::getSelectedChain(), bucket->db,
                                               fullKey.data(), fullKey.size(),
                                               bucket->prefix.size() + matchKeySize);
}

uint32_t psibase::raw::kvLessThan(KvHandle    db,
                                  const char* key,
                                  uint32_t    keyLen,
                                  uint32_t    matchKeySize)
{
   const auto* bucket  = KvBucket::from(db);
   keyPrefixSize        = bucket->prefix.size();
   auto        fullKey = bucket->key(key, keyLen);
   return psibase::tester::raw::kvLessThan(psibase::tester::raw::getSelectedChain(), bucket->db,
                                           fullKey.data(), fullKey.size(),
                                           bucket->prefix.size() + matchKeySize);
}

uint32_t psibase::raw::kvMax(KvHandle db, const char* key, uint32_t keyLen)
{
   const auto* bucket  = KvBucket::from(db);
   keyPrefixSize        = bucket->prefix.size();
   auto        fullKey = bucket->key(key, keyLen);
   return psibase::tester::raw::kvMax(psibase::tester::raw::getSelectedChain(), bucket->db,
                                      fullKey.data(), fullKey.size());
}

uint32_t psibase::raw::kvGetStorageUsage()
{
   return psibase::tester::raw::kvGetStorageUsage(psibase::tester::raw::getSelectedChain());
}

void psibase::raw::kvPut(KvHandle    db,
                         const char* key,
                         uint32_t    keyLen,
                         const char* value,
                         uint32_t    valueLen)
{
   const auto* bucket  = KvBucket::from(db);
   auto        fullKey = bucket->key(key, keyLen);
   psibase::tester::raw::kvPut(psibase::tester::raw::getSelectedChain(), bucket->db, fullKey.data(),
                               fullKey.size(), value, valueLen);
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
