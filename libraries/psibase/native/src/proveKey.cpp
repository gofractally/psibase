#include <psibase/proveKey.hpp>

#include <psibase/Prover.hpp>
#include <psibase/candidateKey.hpp>
#include <psio/json.hpp>

#include <exception>
#include <string>

namespace psibase
{
   std::optional<std::pair<Checksum256, std::vector<char>>> proveCandidateKey(const Prover& prover,
                                                                              AccountNumber account,
                                                                              const Claim&  claim)
   {
      if (claim.service == AccountNumber{})
         return {};
      // (a prover signs the SHA-256 of what it is given)
      const auto preimage = candidateKeyPreimage(account, claim);
      auto       proof    = prover.prove(preimage, claim);
      if (proof.empty())
         return {};
      return std::pair{sha256(preimage.data(), preimage.size()), std::move(proof)};
   }

   ProveKeyAnswer answerProveKey(const Prover& prover, std::span<const char> json)
   {
      const auto refuse = [](unsigned status, std::string_view why)
      { return ProveKeyAnswer{status, std::vector<char>(why.begin(), why.end())}; };
      ProveKeyRequest asked;
      if (auto status = psio::decode_json_checked(
              psio::ijson{}, std::string_view{json.data(), json.size()}, asked);
          !status.ok())
         return refuse(400, status.error().what);
      try
      {
         auto proved = proveCandidateKey(prover, asked.account, asked.claim);
         if (!proved)
            return refuse(404, noKeyForClaim);
         ProveKeyAnswer result{200, {}};
         if (auto status =
                 psio::encode_json_checked(psio::ijson{},
                                           ProveKeyReply{asked.account, std::move(asked.claim),
                                                         proved->first, std::move(proved->second)},
                                           result.body);
             !status.ok())
            return refuse(500, status.error().what);
         return result;
      }
      catch (std::exception& e)
      {
         return refuse(500, e.what());
      }
   }
}  // namespace psibase
