#include <services/system/Credentials.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/system/VerifyK1.hpp>

using namespace SystemService;
using namespace psibase;
using SystemService::AuthSig::PrivateKeyInfo;

TEST_CASE("schema")
{
   CHECK_SCHEMA(Credentials);
}

TEST_CASE("A credential is issued with the verify service of its key")
{
   // (Credentials is named: TestDefault does not bring it.)
   DefaultTestChain t{{"TestDefault", "TestUsers", "Credentials"}};

   auto bob   = AccountNumber{"bob"};
   auto key   = getSubjectPublicKeyInfo(PrivateKeyInfo::create());
   auto issue = [&](AccountNumber verifier)
   {
      return t.from(bob).to<Credentials>().issue(key.fingerprint(), verifier, std::nullopt,
                                                 std::vector{MethodNumber{"createAccount"}});
   };

   CHECK(issue(AuthSig::AuthSig::service).failed("auth-sig is not a verify service of this chain"));
   CHECK(issue(VerifyK1::service).succeeded());
}
