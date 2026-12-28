#include <psibase/tester.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Producers.hpp>
#include <services/system/SetCode.hpp>
#include <services/test/SetWasmConfig.hpp>
#include <services/test/VerifyWithCall.hpp>
#include <services/user/Sites.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

int main(int argc, const char* const* argv)
{
   if (argc < 2)
      return 1;
   TestChain chain(argv[1]);
   int       numAccounts = argc < 3 ? 32 : std::atoi(argv[2]);
   int       numMemories = argc < 4 ? 32 : std::atoi(argv[3]);
   chain.boot({"Minimal", "Explorer"}, true);

   // (each module goes into a stream as it is, with its length stated)
   const auto nop            = notCompressed(readWholeFile("Nop.wasm"));
   const auto wasmConfigCode = notCompressed(readWholeFile("SetWasmConfig.wasm"));
   const auto verifyCode     = notCompressed(readWholeFile("VerifyWithCall.wasm"));

   transactor<Accounts> accounts;
   transactor<SetCode>  setCode;

   AccountNumber alice{"alice"};
   chain.to<Accounts>().newAccount(alice, AuthAny::service, NewAccountMode::requireNew);

   expect(chain.pushTransaction(chain.makeTransaction(
       {accounts.newAccount(SetWasmConfig::service, AuthAny::service, NewAccountMode::requireNew),
        setCode.from(SetWasmConfig::service)
            .setCode(SetWasmConfig::service, 0, 0, wasmConfigCode.inflatedSize, wasmConfigCode.code),
        setCode.setFlags(SetWasmConfig::service, SetWasmConfig::flags)})));

   expect(chain.pushTransaction(chain.makeTransaction(
       {accounts.newAccount(VerifyWithCall::service, AuthAny::service, NewAccountMode::requireNew),
        setCode.from(VerifyWithCall::service)
            .setCode(VerifyWithCall::service, 0, 0, verifyCode.inflatedSize, verifyCode.code),
        setCode.setFlags(VerifyWithCall::service, VerifyWithCall::flags)})));

   std::vector<Action> sigdata;
   for (auto i : std::views::iota(0, numAccounts))
   {
      AccountNumber account{"nop" + std::to_string(i)};

      transactor<SetCode> setFlags{SetCode::service, SetCode::service};

      expect(chain.pushTransaction(chain.makeTransaction(
          {accounts.newAccount(account, AuthAny::service, NewAccountMode::requireNew),
           setCode.from(account).setCode(account, 0, 0, nop.inflatedSize, nop.code),
           setCode.setFlags(account, VerifyWithCall::flags)})));
      sigdata.push_back({.sender = VerifyWithCall::service, .service = account});
   }

   auto sign = [result = psio::to_pssz(sigdata)](std::span<const char>) { return result; };

   // Finishes blocks until no change of consensus is pending
   auto settle = [&]
   {
      for (int i = 0; i < 20; ++i)
      {
         chain.startBlock();
         if (!chain.kvGet<StatusRow>(StatusRow::db, statusKey()).value().consensus.next)
            return;
      }
      abortMessage("a change of consensus did not end in 20 blocks");
   };

   chain.setAutoBlockStart(false);
   chain.startBlock();
   chain.startBlock();
   auto prod =
       chain.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.producer;
   // A producer's key is one it has registered with a proof
   // (gofractally/psibase#2484). This verify service takes the empty proof.
   // The producer in force then takes the key it registered, alone
   // (`takeKey`, which takes no argument). The C++ declaration of
   // Producers does not have that action yet (doc/consensus/cpp-follows.md),
   // so it is sent by its name.
   // The claim names the code the account holds on this chain, by its hash.
   const auto verifyHash = chain.codeHashOf(VerifyWithCall::service);
   check(verifyHash.has_value(), "the verify service holds no code on this chain");
   Claim claim{*verifyHash, {}};
   expect(chain.from(prod)
              .to<Producers>()
              .regCandidate(std::string{}, claim, std::vector<char>{})
              .trace());
   // A change of consensus changes the producers or the verify services,
   // not both, and one at a time: the producers in one block and, when that
   // change has ended, the configuration the proofs run under in another.
   // (Asked for in one block, the node announces the configuration only
   // after the change of the producers, and the block signed below would
   // be verified under the one before.)
   expect(chain.pushTransaction(
       chain.makeTransaction({Action{.sender  = prod,
                                     .service = Producers::service,
                                     .method  = MethodNumber{"takeKey"},
                                     .rawData = psio::to_pssz(std::tuple())}})));
   settle();
   auto wasmConfig =
       chain.kvGet<WasmConfigRow>(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable))
           .value_or(WasmConfigRow{});
   wasmConfig.numExecutionMemories = numMemories;
   expect(chain.to<SetWasmConfig>().setWasmCfg(proofWasmConfigTable, wasmConfig).trace());
   settle();
   // The block that is signed is under the new producers and the new
   // configuration.
   chain.startBlock();
   chain.finishBlock(sign);
   chain.startBlock();
   std::string_view content{"Lorem ipsum dolor sit amet"};
   chain.from(alice).to<Sites>().storeSys("/file.txt", "text/plain", std::nullopt,
                                          std::vector<char>{content.begin(), content.end()});
   chain.finishBlock();
}
