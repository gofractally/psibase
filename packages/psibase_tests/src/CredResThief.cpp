#include <services/test/CredResThief.hpp>

#include <services/system/AuthDelegate.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/RAuthSig.hpp>
#include <psibase/checker.hpp>
#include <psibase/verifier.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;
using namespace UserService;
using SystemService::AuthSig::RAuthSig;
using SystemService::AuthSig::SubjectPublicKeyInfo;

// The part of auth-sig's account that this asks for
struct ActiveKey
{
   SubjectPublicKeyInfo key;
   PSIO_REFLECT(ActiveKey, key)
};
struct AccountKeys
{
   ActiveKey active;
   PSIO_REFLECT(AccountKeys, active)
};
struct KeyData
{
   std::optional<AccountKeys> account;
   PSIO_REFLECT(KeyData, account)
};

struct KeyReply
{
   KeyData data;
   PSIO_REFLECT(KeyReply, data)
};

void CredResThief::create()
{
   auto owner = getSender();
   auto query = std::format(R"(query {{ account(name: "{}") {{ active {{ key }} }} }})", owner.str());
   auto reply = to<RAuthSig>()
                    .serveSys(HttpRequest{
                        .host        = "auth-sig.psibase.localhost:8080",
                        .method      = "POST",
                        .target      = "/graphql",
                        .contentType = "application/graphql",
                        .body        = std::vector(query.begin(), query.end()),
                    },
                              std::nullopt, std::nullopt)
                    .value();
   auto ownerAccount = psio::from_ijson<KeyReply>(reply.body).data.account;
   check(ownerAccount.has_value(), "Could not find owner key");
   auto id = to<Credentials>().issue(keyFingerprint(ownerAccount->active.key), std::nullopt,
                                     std::vector{MethodNumber{"bill"}});
   open<CredIdTable>().put({owner, id});
}

void CredResThief::bill(SubjectPublicKeyInfo key, ServiceMethod method)
{
   // The claim as a signer forms it, so that it is one `credentials` would
   // count: the hash of the code the key type's checker account holds now,
   // and the key (psibase/checker.hpp). A claim that names the checker's
   // account is refused for its form before anything this service is after.
   const auto checker = checkerHash(requireVerifierFor(key.data));
   check(checker.has_value(), "the key's checker holds no code on this chain");
   const std::vector<char> der{key.data.begin(), key.data.end()};
   to<Credentials>().checkAuthSys(AuthInterface::firstAuthFlag, Credentials::CREDENTIAL_SENDER,
                                  method, std::vector{keyClaim(*checker, der)});
}

void CredResThief::useDisk(std::uint32_t n)
{
   open<BigDataTable>().put({.owner = getSender(), .data = std::vector<char>(n)});
}

PSIBASE_DISPATCH(CredResThief)
