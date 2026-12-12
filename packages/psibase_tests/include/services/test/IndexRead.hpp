#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

#include <optional>
#include <vector>

namespace TestService
{
   // An ORDINARY service (not privileged) that asks the db service
   // (SystemService::Db::open) for a database under a prefix it is told, the
   // way an app's query service asks for what its index service keeps in an
   // index thread's database (gofractally/psibase#2405). The same code is
   // installed under several accounts: an app's primary account, its
   // sub-accounts, another app's.
   struct IndexRead : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"idx-read"};

      // Opens `db` under `prefix` for reading and returns the row at
      // `prefix` + `key`, if there is one.
      std::optional<std::vector<char>> read(psibase::DbId     db,
                                            std::vector<char> prefix,
                                            std::vector<char> key);

      // Opens `db` under `prefix` in `mode` and closes it.
      void open(psibase::DbId db, std::vector<char> prefix, psibase::KvMode mode);
   };
   PSIO_REFLECT(IndexRead, method(read, db, prefix, key), method(open, db, prefix, mode))
}  // namespace TestService
