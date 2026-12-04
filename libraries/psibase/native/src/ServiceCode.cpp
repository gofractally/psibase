#include <psibase/ServiceCode.hpp>

#include <psibase/ExecutionContext.hpp>
#include <psibase/check.hpp>
#include <psio/key.hpp>

#include <cstdint>
#include <functional>
#include <optional>
#include <unordered_map>

namespace psibase
{
#ifdef PSIBASE_SERVICE_CODE_TEST_HOOK
   thread_local std::function<void(DbId)> serviceCodeTestHook;
#endif

   namespace
   {
      // What this thread found when it opened services, for one epoch of
      // each database (ServiceCode.hpp). One thread's own: nothing here is
      // shared, locked or counted.
      struct Remembered
      {
         // The masked row of a chain service whose record exists.
         std::uint64_t                              chainEpoch = 0;
         std::unordered_map<std::uint64_t, CodeRow> chain;
         // The masked row of a node-local service whose record exists, or
         // nothing: the account has no node-local code.
         std::uint64_t                                             localEpoch = 0;
         std::unordered_map<std::uint64_t, std::optional<CodeRow>> local;
      };
      // No more accounts than this are remembered per database: any name
      // can be asked for.
      constexpr std::size_t maxRemembered = 4096;

      thread_local Remembered remembered;

      template <typename Map>
      auto* find(std::uint64_t epoch, std::uint64_t held, Map& map, AccountNumber service)
      {
         if (epoch == 0 || epoch != held)
            return static_cast<typename Map::mapped_type*>(nullptr);
         auto it = map.find(service.value);
         return it == map.end() ? nullptr : &it->second;
      }

      // `epoch` is what the database read at before the rows were read. It
      // is kept only if the database still reads at that epoch: then no
      // write of the code tables came between the reads.
      template <typename Map, typename Value>
      void keep(Database&      database,
                DbId           db,
                std::uint64_t  epoch,
                std::uint64_t& held,
                Map&           map,
                AccountNumber  service,
                Value&&        value)
      {
         if (epoch == 0 || database.codeEpoch(db) != epoch)
            return;
         if (held != epoch || map.size() >= maxRemembered)
         {
            map.clear();
            held = epoch;
         }
         map.insert_or_assign(service.value, std::forward<Value>(value));
      }

      // Tests only (a build of this file with the macro, which the node's
      // is not): called after the epoch was read and before the rows are,
      // with the database about to be read, so that a test can make a
      // write of the code tables fall between the two.
#ifdef PSIBASE_SERVICE_CODE_TEST_HOOK
      void betweenEpochAndRows(DbId db)
      {
         if (serviceCodeTestHook)
            serviceCodeTestHook(db);
      }
#else
      void betweenEpochAndRows(DbId) {}
#endif

      bool hasRecord(Database& database, DbId db, const CodeRow& code)
      {
         return database.kvContains(
             db, psio::encode(psio::key{},
                              codeByHashKey(code.codeHash, code.vmType, code.vmVersion)));
      }
   }  // namespace

   std::pair<CodeRow, DbId> openServiceCode(Database&     database,
                                            AccountNumber service,
                                            bool          subjective)
   {
      auto& mine = remembered;
      if (subjective)
      {
         // Check subjective first, then objective
         const auto epoch = database.codeEpoch(DbId::nativeSubjective);
         if (auto* known = find(epoch, mine.localEpoch, mine.local, service))
         {
            if (*known)
               return {**known, DbId::nativeSubjective};
         }
         else
         {
            betweenEpochAndRows(DbId::nativeSubjective);
            auto ca = database.kvGet<CodeRow>(DbId::nativeSubjective, codeKey(service));
            if (ca.has_value() && ca->codeHash != Checksum256{})
            {
               ca->flags &= CodeRow::localServiceFlags;
               ca->flags |= ExecutionContext::isLocal;
               check(hasRecord(database, DbId::nativeSubjective, *ca),
                     "service code record is missing");
               keep(database, DbId::nativeSubjective, epoch, mine.localEpoch, mine.local, service,
                    std::optional<CodeRow>{*ca});
               return {std::move(*ca), DbId::nativeSubjective};
            }
            keep(database, DbId::nativeSubjective, epoch, mine.localEpoch, mine.local, service,
                 std::optional<CodeRow>{});
         }
      }
      // Use objective service
      const auto epoch = database.codeEpoch(DbId::native);
      if (auto* known = find(epoch, mine.chainEpoch, mine.chain, service))
         return {*known, DbId::native};
      betweenEpochAndRows(DbId::native);
      auto ca = database.kvGet<CodeRow>(DbId::native, codeKey(service));
      check(ca.has_value(), "unknown service account: " + service.str());
      check(ca->codeHash != Checksum256{}, "service account has no code");
      ca->flags &= CodeRow::chainServiceFlags;
      check(hasRecord(database, DbId::native, *ca), "service code record is missing");
      keep(database, DbId::native, epoch, mine.chainEpoch, mine.chain, service, *ca);
      return {std::move(*ca), DbId::native};
   }
}  // namespace psibase
