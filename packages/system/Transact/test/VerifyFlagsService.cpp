#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <vector>

using namespace psibase;

struct VerifyFlagsService : Service
{
   static constexpr auto sudoAccount = AccountNumber{"other"};
   bool verifySys(Checksum256 transactionHash, Claim claim, std::vector<char> proof);
   void sudo() { check(getSender() == sudoAccount, "wrong sender"); }
   void setRow()
   {
      auto handle =
          kvOpen(DbId::writeOnly, psio::encode(psio::key{}, getReceiver()), KvMode::write);
      kvPutRaw(handle, {}, std::vector<char>{});
      kvClose(handle);
   }
   void recv() {}
};
PSIO_REFLECT(VerifyFlagsService,
             method(verifySys, transactionHash, claim, proof),
             method(sudo),
             method(setRow),
             method(recv))

bool VerifyFlagsService::verifySys(Checksum256       transactionHash,
                                   Claim             claim,
                                   std::vector<char> proof)
{
   auto flags = psio::from_pssz<std::uint64_t>(proof);
   if (flags & CodeRow::isPrivileged)
   {
      // A write that only privileged code may make, and the database is
      // opened by this code ITSELF (the node's `kvOpen`), which the node
      // allows privileged code alone: `service may not open databases`.
      // `Native::tables()` would ASK THE `db` SERVICE to open it, and a
      // call is refused to the code of a claim before any privilege is
      // looked at (it may call code by its hash only, and `db` is the
      // hash of none): that would show nothing of the privilege.
      Native::tablesDirect().open<ConfigTable>().put({});
   }
   // Accepted, as a verify service says it
   return true;
}

PSIBASE_DISPATCH(VerifyFlagsService)
