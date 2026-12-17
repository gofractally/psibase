#include <services/test/SdkConform.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>

using namespace psibase;
using namespace TestService;

// See SdkConform.hpp: every action here does what the action of the same
// name does in rust/node/conformance/sdk/src/lib.rs, with what the C++ SDK
// offers for it.

namespace
{
   auto notes()
   {
      return SdkConform::Tables{getReceiver()}.open<SdkNoteTable>();
   }

   // The other instance, or this one, called as this service
   Actor<SdkConform> instance(AccountNumber service)
   {
      return {getReceiver(), service};
   }

   // Table 3: raw rows
   UniqueKvHandle rawTable()
   {
      auto prefix = psio::encode(psio::key{}, getReceiver());
      prefix.push_back(0);
      prefix.push_back(3);
      return proxyKvOpen(DbId::service, prefix, KvMode::readWrite);
   }

   // The database with this number, if it is one a handle can name
   std::optional<DbId> namedDb(std::uint32_t db)
   {
      switch (static_cast<DbId>(db))
      {
         case DbId::service:
         case DbId::writeOnly:
         case DbId::native:
         case DbId::blockLog:
         case DbId::blockProof:
         case DbId::prevAuthServices:
         case DbId::events1:
         case DbId::events2:
         case DbId::events3:
         case DbId::subjective:
         case DbId::nativeSubjective:
         case DbId::session:
         case DbId::nativeSession:
         case DbId::temporary:
         case DbId::blockConfirm:
         case DbId::producerChange:
         case DbId::firstBlock:
         case DbId::deltaReveal:
            return static_cast<DbId>(db);
         default:
            return std::nullopt;
      }
   }
}  // namespace

SdkConform::Echo SdkConform::echo(std::uint8_t                 a,
                                  std::uint32_t                b,
                                  std::uint64_t                c,
                                  SdkText                      s,
                                  std::optional<std::uint32_t> o,
                                  Pairs                        v)
{
   return {a, b, c, std::move(s), o, std::move(v)};
}

void SdkConform::nothing() {}

void SdkConform::put(std::uint32_t id, AccountNumber owner, SdkText note)
{
   notes().put(SdkNote{id, owner, std::move(note)});
}

std::optional<SdkNote> SdkConform::get(std::uint32_t id)
{
   return notes().getIndex<0>().get(id);
}

void SdkConform::remove(std::uint32_t id)
{
   notes().erase(id);
}

std::vector<SdkNote> SdkConform::byOwner(AccountNumber owner)
{
   std::vector<SdkNote> rows;
   for (auto row : notes().getIndex<1>().subindex(owner))
      rows.push_back(std::move(row));
   return rows;
}

std::vector<SdkNote> SdkConform::range(std::uint32_t lower,
                                       std::uint32_t upper,
                                       bool          reverse,
                                       std::uint32_t limit)
{
   std::vector<SdkNote> rows;
   if (lower >= upper)
      return rows;
   auto index = notes().getIndex<0>();
   auto first = index.lower_bound(lower);
   auto last  = index.lower_bound(upper);
   if (reverse)
   {
      while (last != first && rows.size() < limit)
      {
         --last;
         rows.push_back(*last);
      }
   }
   else
   {
      for (; first != last && rows.size() < limit; ++first)
         rows.push_back(*first);
   }
   return rows;
}

std::uint32_t SdkConform::removeRange(std::uint32_t lower, std::uint32_t upper)
{
   auto                 table = notes();
   std::vector<SdkNote> rows;
   if (lower < upper)
   {
      auto index = table.getIndex<0>();
      auto last  = index.lower_bound(upper);
      for (auto first = index.lower_bound(lower); first != last; ++first)
         rows.push_back(*first);
   }
   for (const auto& row : rows)
      table.remove(row);
   return rows.size();
}

void SdkConform::nextPut(std::uint32_t id)
{
   Tables{getReceiver()}.open<SdkNextTable>().put(SdkNext{id});
}

void SdkConform::onePut(std::uint64_t value)
{
   Tables{getReceiver()}.open<SdkOneTable>().put(SdkOne{value});
}

std::optional<std::uint64_t> SdkConform::oneGet()
{
   if (auto row = Tables{getReceiver()}.open<SdkOneTable>().getIndex<0>().get(std::tuple{}))
      return row->value;
   return std::nullopt;
}

void SdkConform::oneRemove()
{
   Tables{getReceiver()}.open<SdkOneTable>().erase(std::tuple{});
}

bool SdkConform::putNew(std::vector<char> key, std::vector<char> value)
{
   auto table = rawTable();
   return kvPutRaw(table, key, value, putInsertOnly).absent();
}

bool SdkConform::putExisting(std::vector<char> key, std::vector<char> value)
{
   auto table = rawTable();
   return kvPutRaw(table, key, value, putUpdateOnly).existed();
}

std::tuple<AccountNumber, AccountNumber> SdkConform::who()
{
   return {getSender(), getReceiver()};
}

SdkText SdkConform::callEcho(AccountNumber service, SdkText s)
{
   auto answer = instance(service).echo(1, 2, 3, std::move(s), std::nullopt, Pairs{});
   return std::get<3>(std::move(answer));
}

void SdkConform::callSelf()
{
   instance(SdkConform::service).nothing();
}

std::tuple<AccountNumber, AccountNumber> SdkConform::callSelfAllowed()
{
   auto open = recurse();
   return instance(SdkConform::service).who();
}

void SdkConform::reenter(MethodNumber method, std::vector<char> args, bool allowed)
{
   std::optional<RecursiveActor<SdkConform>> open;
   if (allowed)
      open.emplace(getReceiver(), getReceiver());
   callIgnoringResult(getReceiver(), getReceiver(), method, args);
}

void SdkConform::fail(SdkText text)
{
   abortMessage(text.storage());
}

void SdkConform::callFail(AccountNumber service, SdkText text)
{
   instance(service).fail(std::move(text));
}

void SdkConform::check(bool ok, SdkText text)
{
   if (!ok)
      abortMessage(text.storage());
}

void SdkConform::trap()
{
   // (not known at compile time, as in the twin)
   if (getSender() != getReceiver())
      __builtin_trap();
}

std::vector<std::uint8_t> SdkConform::big(std::uint32_t n)
{
   std::vector<std::uint8_t> bytes(n);
   for (std::uint32_t i = 0; i < n; ++i)
      bytes[i] = i % 251;
   return bytes;
}

std::uint32_t SdkConform::callBig(AccountNumber service, std::uint32_t n)
{
   auto bytes = instance(service).big(n);
   for (std::size_t i = 0; i < bytes.size(); ++i)
      if (bytes[i] != i % 251)
         abortMessage("the answer is not what was returned");
   return bytes.size();
}

void SdkConform::emit(std::uint32_t a, SdkText s)
{
   // (this action has the name of the base's emitter)
   EventEmitter<SdkConform>{}.history().noted(a, std::move(s));
}

std::tuple<std::uint32_t, std::int64_t> SdkConform::status()
{
   auto native = proxyKvOpen(DbId::native, {}, KvMode::read);
   auto status = kvGet<StatusRow>(native, statusKey()).value();
   // The block time's count: seconds since 1970 (32 unsigned bits in the
   // row, widened here; the Rust twin returns the same number).
   return {status.current.blockNum, secondsOf(status.current.time)};
}

void SdkConform::tagPut(std::uint32_t id, SdkText tag)
{
   Tables{getReceiver()}.open<SdkTagTable>().put(SdkTag{id, std::move(tag)});
}

void SdkConform::rawPut(std::vector<char> key, std::vector<char> value)
{
   auto table = rawTable();
   kvPutRaw(table, key, value);
}

std::tuple<std::uint32_t, bool> SdkConform::rawRemoveRange(std::vector<char> lower,
                                                           std::vector<char> upper,
                                                           std::uint32_t     maxRows)
{
   auto table = rawTable();
   auto did   = kvRemoveRangeRaw(table, lower, upper, 0, maxRows);
   return {did.removed, did.more};
}

std::tuple<AccountNumber, AccountNumber> SdkConform::callThenWho(AccountNumber service)
{
   instance(service).nothing();
   return {getSender(), getReceiver()};
}

std::uint32_t SdkConform::nest(std::uint32_t depth)
{
   if (depth == 0)
      return 0;
   auto open = recurse();
   return instance(SdkConform::service).nest(depth - 1) + 1;
}

std::optional<std::vector<char>> SdkConform::readRaw(std::uint32_t     db,
                                                     std::vector<char> prefix,
                                                     std::vector<char> key)
{
   auto named = namedDb(db);
   if (!named)
      abortMessage("no such database");
   auto handle = proxyKvOpen(*named, prefix, KvMode::read);
   return kvGetRaw(handle, key);
}

PSIBASE_DISPATCH(SdkConform)
