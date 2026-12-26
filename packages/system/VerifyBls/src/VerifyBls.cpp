#include <services/system/VerifyBls.hpp>

#include <psibase/api.hpp>
#include <psibase/check.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serviceEntry.hpp>

#include <span>

extern "C"
{
#include <blst/blst.h>
}

// Verifies BLS signatures over BLS12-381 with blst. See the header for the
// scheme and the encodings.
//
// Only what verification needs is used: decoding a point of G1 and of G2,
// the two subgroup checks, the sum of points of G1, and one pairing check
// (blst_core_verify_pk_in_g1, which hashes the message to G2). blst does not
// allocate and its tables are constants, so there is nothing to set up at
// start.
//
// What blst's decoding already refuses (blst_p1_uncompress,
// blst_p2_uncompress): a length other than the compressed one, the
// uncompressed form, a coordinate that is not below the field's prime, flag
// bits that do not fit the point, a point that is not on the curve. So a
// point has one encoding. What is refused here in addition: the point at
// infinity, and a point outside the subgroup of prime order.

using namespace psibase;
using SystemService::VerifyBls;

namespace
{
   using Bytes = std::span<const unsigned char>;

   Bytes bytes(const std::vector<char>& v)
   {
      return {reinterpret_cast<const unsigned char*>(v.data()), v.size()};
   }

   Bytes bytes(std::string_view v)
   {
      return {reinterpret_cast<const unsigned char*>(v.data()), v.size()};
   }

   blst_p1_affine key(Bytes encoded)
   {
      blst_p1_affine result;
      check(encoded.size() == VerifyBls::keySize, "invalid public key");
      check(blst_p1_uncompress(&result, encoded.data()) == BLST_SUCCESS, "invalid public key");
      check(!blst_p1_affine_is_inf(&result), "invalid public key");
      check(blst_p1_affine_in_g1(&result), "invalid public key");
      return result;
   }

   blst_p2_affine signature(Bytes encoded)
   {
      blst_p2_affine result;
      check(encoded.size() == VerifyBls::signatureSize, "signature invalid");
      check(blst_p2_uncompress(&result, encoded.data()) == BLST_SUCCESS, "signature invalid");
      check(!blst_p2_affine_is_inf(&result), "signature invalid");
      check(blst_p2_affine_in_g2(&result), "signature invalid");
      return result;
   }

   // e(key, H(message)) == e(G1, signature), with H under `tag`
   void verify(const blst_p1_affine& k, const blst_p2_affine& sig, Bytes message, Bytes tag)
   {
      check(blst_core_verify_pk_in_g1(&k, &sig, true, message.data(), message.size(), tag.data(),
                                      tag.size(), nullptr, 0) == BLST_SUCCESS,
            "signature invalid");
   }
}  // namespace

extern "C" void called(AccountNumber sender,
                       AccountNumber thisService,
                       MethodNumber  method,
                       const char*   args,
                       std::uint32_t argsLen)
{
   psibase::EntryArguments given{args, argsLen};
   // Accepted: the answer is `true`, the one byte 01. A refusal is an abort;
   // "it returned" alone is taken for nothing by whoever asked
   // (doc/consensus/claims-build.md, 3.2 and 3.3). `verifyAgg` has no caller
   // among the services and still accepts by returning: it moves with the
   // producers' claims.
   auto accept = []
   {
      const char accepted = 1;
      psibase::raw::setRetval(&accepted, 1);
   };
   if (method == MethodNumber{"verifySys"})
   {
      auto data = psio::from_pssz<VerifyArgs>(given.bytes());
      auto k    = key(bytes(data.claim.rawData));
      auto sig  = signature(bytes(data.proof));
      verify(k, sig, {data.transactionHash.data(), data.transactionHash.size()},
             bytes(VerifyBls::signatureTag));
      accept();
   }
   else if (method == MethodNumber{"verifyAgg"})
   {
      auto data = psio::from_pssz<SystemService::VerifyAggArgs>(given.bytes());
      check(!data.keys.empty(), "no public keys");
      blst_p1 sum;
      bool    first = true;
      for (const auto& encoded : data.keys)
      {
         auto k = key(bytes(encoded));
         if (first)
            blst_p1_from_affine(&sum, &k);
         else
            blst_p1_add_or_double_affine(&sum, &sum, &k);
         first = false;
      }
      blst_p1_affine all;
      blst_p1_to_affine(&all, &sum);
      // Keys that add up to nothing: no signature is one of theirs.
      check(!blst_p1_affine_is_inf(&all), "invalid public key");
      auto sig = signature(bytes(data.proof));
      verify(all, sig, {data.hash.data(), data.hash.size()}, bytes(VerifyBls::signatureTag));
   }
   else if (method == MethodNumber{"verifyPop"})
   {
      auto data = psio::from_pssz<SystemService::VerifyPopArgs>(given.bytes());
      auto k    = key(bytes(data.key));
      auto sig  = signature(bytes(data.proof));
      auto msg  = VerifyBls::possessionMessage(data.account, data.key);
      verify(k, sig, bytes(msg), bytes(VerifyBls::possessionTag));
      accept();
   }
   else
      check(false, "Unknown action");
}

extern "C" void __wasm_call_ctors();

// Caution! Don't replace with version in dispatcher!
extern "C" void start(AccountNumber thisService)
{
   __wasm_call_ctors();
}

#ifdef PSIBASE_GENERATE_SCHEMA

int main(int argc, const char* const* argv)
{
   return ::psibase::serviceMain<SystemService::VerifyBls>(argc, argv);
}

#endif
