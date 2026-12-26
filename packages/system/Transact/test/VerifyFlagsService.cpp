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
      Native::tables().open<ConfigTable>().put({});
   }
   // Accepted, as a verify service says it
   return true;
}

PSIBASE_DISPATCH(VerifyFlagsService)
