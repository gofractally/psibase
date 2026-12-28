#include <psibase/serviceEntry.hpp>

#include <cassert>
#include <tuple>
#include <utility>

namespace psibase
{
   Action actionByHash(const Checksum256&    codeHash,
                       MethodNumber          method,
                       std::span<const char> arguments)
   {
      std::vector<char> data;
      data.reserve(codeHash.size() + arguments.size());
      for (const auto byte : codeHash)
         data.push_back(static_cast<char>(byte));
      data.insert(data.end(), arguments.begin(), arguments.end());
      return {.sender  = AccountNumber{},
              .service = AccountNumber{},
              .method  = method,
              .rawData = std::move(data)};
   }

   CodeNamed codeNamed(const Action& action)
   {
      if (action.service != AccountNumber{})
         return {.refusal = byHashHasService0};
      CodeNamed named;
      if (action.rawData.size() < named.codeHash.size())
         return {.refusal = byHashHasTheHash};
      for (std::size_t i = 0; i < named.codeHash.size(); ++i)
         named.codeHash[i] = static_cast<std::uint8_t>(action.rawData[i]);
      named.arguments = std::span<const char>(action.rawData).subspan(named.codeHash.size());
      return named;
   }

   CodeNamed verifyRunNames(const Action& action)
   {
      if (action.service != AccountNumber{})
         return {.refusal = byHashHasService0};
      if (action.sender != AccountNumber{})
         return {.refusal = verifyRunHasSender0};
      return codeNamed(action);
   }

   Action makeVerify(const Checksum256&    transactionHash,
                     const Claim&          claim,
                     std::span<const char> proof)
   {
      return actionByHash(claim.verifier, MethodNumber{"verifySys"},
                          psio::to_pssz(std::tie(transactionHash, claim, proof)));
   }

   Action makeVerifyByHash(const SignedTransaction& trx,
                           const Checksum256&       transactionHash,
                           std::size_t              i)
   {
      auto claims = trx.transaction->claims();
      assert(trx.proofs.size() == claims.size());
      assert(i < trx.proofs.size());
      return makeVerify(transactionHash, claims[i].unpack(), trx.proofs[i]);
   }
}  // namespace psibase
