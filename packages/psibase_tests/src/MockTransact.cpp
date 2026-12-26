#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <services/system/Producers.hpp>
#include <services/system/Transact.hpp>

namespace TestService
{

   // A bare bones implementation of transact that
   // is used to test the consensus algorithm.
   struct MockTransact : psibase::Service
   {
      static constexpr auto service = SystemService::Transact::service;
      void setConsensus(psibase::ConsensusData consensus);
      // Makes `service` a verify service with this code (a test of a
      // change of the auth services needs no more).
      void setVerify(psibase::AccountNumber service, std::vector<char> code);
   };
   PSIO_REFLECT(MockTransact)

}  // namespace TestService

using namespace TestService;
using namespace SystemService;
using namespace psibase;

void MockTransact::setConsensus(ConsensusData consensus)
{
   auto table  = Native::tablesDirect().open<StatusTable>();
   auto status = table.get({});
   check(status.has_value(), "Missing status row");
   check(!status->consensus.next || status->consensus.next->blockNum == status->current.blockNum,
         "Consensus update pending");
   status->consensus.next = {{std::move(consensus), status->consensus.current.services,
                              status->consensus.current.wasmConfig},
                             status->current.blockNum};
   table.put(*status);
}

void MockTransact::setVerify(AccountNumber service, std::vector<char> code)
{
   // `code` is the module: it is stored in a stream, not compressed
   auto native   = Native::tablesDirect();
   auto stated   = notCompressed(code);
   auto codeHash = sha256(stated.code.data(), stated.code.size());
   native.open<CodeByHashTable>().put(
       CodeByHashRow{.codeHash     = codeHash,
                     .vmType       = 0,
                     .vmVersion    = 0,
                     .inflatedSize = stated.inflatedSize,
                     .code         = {stated.code.begin(), stated.code.end()}});
   native.open<CodeTable>().put(CodeRow{.codeNum   = service,
                                        .flags     = CodeRow::isVerify,
                                        .codeHash  = codeHash,
                                        .vmType    = 0,
                                        .vmVersion = 0});
}

extern "C" [[clang::export_name("processTransaction")]] void processTransaction(
    const char*   argsPtr,
    std::uint32_t argsLen)
{
   psibase::EntryArguments given{argsPtr, argsLen};
   std::span<const char>   packedArgs = given.bytes();
   check(psio::validate_pssz<ProcessTransactionArgs>(packedArgs).ok(),
         "invalid arguments of processTransaction");
   auto args                   = psio::pssz_view<ProcessTransactionArgs>(packedArgs);
   psibase::internal::receiver = Transact::service;

   for (auto act : args.transaction()->actions())
   {
      if (isStartBlock(act))
         continue;
      if (act.service() == Transact::service && act.method() == MethodNumber{"setVerify"})
      {
         auto [service, code] =
             psio::from_pssz<std::tuple<AccountNumber, std::vector<char>>>(act.rawData());
         MockTransact{}.setVerify(service, std::move(code));
         continue;
      }
      check(act.service() == Producers::service, "wrong service");
      check(act.method() == MethodNumber{"setConsensus"}, "wrong method");
      auto [consensus] = psio::from_pssz<std::tuple<ConsensusData>>(act.rawData());
      MockTransact{}.setConsensus(std::move(consensus));
   }
}

PSIBASE_DISPATCH(MockTransact)
