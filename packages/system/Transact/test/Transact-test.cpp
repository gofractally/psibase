#include <catch2/catch_all.hpp>
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <functional>
#include <set>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/jwt.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <services/system/BlockProofRow.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>
#include <services/test/AuthTest.hpp>
#include <services/test/CheckerStub.hpp>
#include <services/test/RemoveCode.hpp>
#include <services/user/Nop.hpp>
#include <services/user/Sites.hpp>

#include <services/system/BillingInterface.hpp>
#include <services/test/Nest.hpp>

#include <psibase/schema.hpp>
#include <psio/graphql/pql_client.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <span>
#include "PqlOnly.hpp"
#include <cstdlib>
#include <fcntl.h>
#include <unistd.h>

using namespace psibase;
using namespace SystemService;
using namespace TestService;
using namespace UserService;

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto aliceKeys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                          "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
                           "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
                           "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
                           "-----END PRIVATE KEY-----\n")};

   auto bobKeys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEjfORN+7dsPa5EocZN+jUEYFwqNNH\n"
                          "C+Tk1RRTUNauVE0SGP+6UMK2QDQyjBjka6XheCyaKjaFQNP87v32zildTA==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQggslLlsITfk40AloZ\n"
                           "LIBPQ6CIYjeRapOKRdm/M3Olx16hRANCAASN85E37t2w9rkShxk36NQRgXCo00cL\n"
                           "5OTVFFNQ1q5UTRIY/7pQwrZANDKMGORrpeF4LJoqNoVA0/zu/fbOKV1M\n"
                           "-----END PRIVATE KEY-----\n")};

   // The verifier for the keys above, and the file holding its code
   const AccountNumber verifysig = requireVerifierFor(aliceKeys.first.data);
   const char*         verifierWasm =
       verifysig == VerifyK1::service ? "VerifyK1.wasm" : "VerifyR1.wasm";

}  // namespace

namespace
{
   // The trace a push's reply carries, or one that says its error (a
   // reply with no trace: expired)
   TransactionTrace traceOf(PushReply reply)
   {
      if (reply.trace)
         return std::move(*reply.trace);
      return TransactionTrace{.error = std::move(reply.error)};
   }

   // The reply to a push. One that waits for `block` is answered when the
   // block the transaction is in has ended (a failure is answered at once).
   HttpReply awaitReply(TestChain& t, AsyncHttpReply reply)
   {
      auto got = reply.poll();
      if (!got)
      {
         t.startBlock();
         got = reply.poll();
      }
      if (!got)
         abortMessage("HTTP response not available");
      return std::move(*got);
   }
   PushReply awaitPush(TestChain& t, AsyncHttpReply reply)
   {
      return unpackReply<PushReply>(awaitReply(t, reply));
   }
   TransactionTrace awaitTrace(TestChain& t, AsyncHttpReply reply)
   {
      return traceOf(awaitPush(t, reply));
   }
   template <typename Body>
   AsyncHttpReply pushAt(TestChain& t, std::string_view level, const Body& body)
   {
      return t.asyncPost(Transact::service, "/push_transaction?wait_for=" + std::string{level},
                         body);
   }

   std::string hexOfBytes(std::string_view bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           result;
      for (auto byte : bytes)
      {
         auto b = static_cast<unsigned char>(byte);
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }

   // A push that RTransact refuses itself before anything is kept for it:
   // status 500 and the refusal as the whole body, with the id, the words
   // and no action (doc/consensus/host-api.md, section 16).
   PushRefusal ownRefusalOf(const HttpReply& reply, std::string_view words)
   {
      const std::string body{reply.body.begin(), reply.body.end()};
      INFO(body);
      CHECK(reply.status == HttpStatus::internalServerError);
      REQUIRE(reply.contentType == "application/json");
      auto refusal = psio::from_json<PushRefusal>(body);
      CHECK(refusal.cause == "service");
      CHECK(refusal.error.trxId.size() == 64);
      CHECK(!refusal.error.actionIndex);
      CHECK(!refusal.error.service);
      CHECK(!refusal.error.method);
      CHECK(refusal.error.bytes == hexOfBytes(words));
      CHECK(refusal.text == words);
      // The text itself: an optional member with no value is written as
      // the reply's other optional members are
      CHECK(body == "{\"cause\":\"service\",\"error\":{\"trxId\":\"" + refusal.error.trxId +
                        "\",\"actionIndex\":null,\"service\":null,\"method\":null,\"bytes\":\"" +
                        hexOfBytes(words) + "\"},\"text\":\"" + std::string{words} + "\"}");
      return refusal;
   }
}  // namespace

struct LoginInterface
{
   void loginSys(std::string rootHost, std::uint32_t nonce);
};
PSIO_REFLECT(LoginInterface, method(loginSys, rootHost, nonce))

namespace
{
   // A request body given as its bytes
   struct RawBody
   {
      std::string       type;
      std::vector<char> bytes;
      std::string       contentType() const { return type; }
      std::vector<char> body() const { return bytes; }
   };

   // What a door says of a proof the claim's code did not answer `true` for
   constexpr std::string_view notAccepted = "the claim's code did not accept the proof";

   // Starts blocks until no change of consensus is pending. A change of
   // the verify services (the flag `isVerify` given or taken, code of an
   // account that carries it replaced or removed) is a change of the
   // chain's consensus, and `setcode` takes no further one in a LATER
   // block until the first has become the chain's own: "Cannot update
   // verify services while a consensus update is pending". A request to
   // a server ends the block a test is in, so a case that changes the
   // verify services twice with a request in between waits here.
   void settle(TestChain& t)
   {
      for (int i = 0; i < 20; ++i)
      {
         t.startBlock();
         auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         if (!status->consensus.next)
            return;
      }
      FAIL("a change of consensus did not end in 20 blocks");
   }
}  // namespace

TEST_CASE("Test login")
{
   DefaultTestChain t;

   auto alice   = t.addAccount("alice"_a);
   auto getUser = t.addService("get-user", "GetUser.wasm");
   t.from(getUser).to<HttpServer>().registerServer(getUser);

   transactor<LoginInterface> login{alice, getUser};
   Tapos       tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                 std::chrono::system_clock::now()) +
                             std::chrono::seconds(10),
                     .flags = Tapos::do_not_broadcast_flag};
   Transaction trx{.tapos = tapos, .actions = {login.loginSys("psibase.io", 1)}};

   // User with no key
   {
      SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};

      auto token = t.post<LoginReply>(Transact::service, "/login", PsszBody{std::move(strx)})
                       .access_token;
      auto client = t.http(getUser).auth_bearer(token);
      auto user   = client.get<std::optional<AccountNumber>>("/");
      CHECK(user == std::optional{alice});
   }

   // A signed login is exchanged once (gofractally/psibase#2390): the
   // same bytes again are refused.
   {
      SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) == 400);
   }

   // Two sign-ins of one second: the same account, host and expiration,
   // told apart by their number alone. The second is another sign-in and
   // is taken; before the number was part of a sign-in it was the same
   // bytes as the first and was refused as spent.
   {
      Transaction other{.tapos = tapos, .actions = {login.loginSys("psibase.io", 2)}};
      REQUIRE(other.tapos.expiration == trx.tapos.expiration);
      SignedTransaction strx{psio::shared_pssz<Transaction>{other}};
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) == 200);
   }
   // A sign-in without its number is not a sign-in
   {
      Action old{.sender  = alice,
                 .service = getUser,
                 .method  = MethodNumber{"loginSys"},
                 .rawData = psio::to_pssz(std::tuple{std::string{"psibase.io"}})};
      Transaction       without{.tapos = tapos, .actions = {old}};
      SignedTransaction strx{psio::shared_pssz<Transaction>{without}};
      bool              refused = false;
      try
      {
         refused = static_cast<int>(
                       t.post(Transact::service, "/login", PsszBody{std::move(strx)}).status) >= 400;
      }
      catch (std::exception&)
      {
         refused = true;
      }
      CHECK(refused);
   }

   // The same as JSON: another login (it expires a second later)
   {
      Transaction second = trx;
      second.tapos.expiration += std::chrono::seconds(1);
      SignedTransaction strx{psio::shared_pssz<Transaction>{second}};

      auto token = t.post<LoginReply>(Transact::service, "/login", JsonBody{std::move(strx)})
                       .access_token;
      auto client = t.http(getUser).auth_bearer(token);
      auto user   = client.get<std::optional<AccountNumber>>("/");
      CHECK(user == std::optional{alice});
   }
   // A body that is not a packed SignedTransaction, and a JSON body whose
   // transaction is not a packed Transaction, are refused
   {
      auto refused = [&](const auto& body)
      {
         try
         {
            auto reply = t.post(Transact::service, "/login", body);
            return static_cast<int>(reply.status) >= 400;
         }
         catch (std::exception&)
         {
            return true;
         }
      };
      auto packed = psio::to_pssz(SignedTransaction{psio::shared_pssz<Transaction>{trx}});
      CHECK(refused(RawBody{"application/octet-stream", {}}));
      CHECK(refused(RawBody{"application/octet-stream", {'\x01', '\x02', '\x03'}}));
      CHECK(refused(RawBody{"application/octet-stream",
                            std::vector<char>(packed.begin(), packed.begin() + packed.size() / 2)}));
      for (std::string_view hex : {"", "00", "FFFFFFFF", "0800FFFFFFFFFFFFFFFF"})
      {
         auto json = "{\"transaction\":\"" + std::string{hex} + "\",\"proofs\":[]}";
         CHECK(refused(RawBody{"application/json", {json.begin(), json.end()}}));
      }
   }

   t.setAuth<AuthSig::AuthSig>(alice, aliceKeys.first);
   // Missing signature
   {
      SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
      auto              reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) >= 400);
   }
   // Claim without signature
   {
      SignedTransaction strx{t.signLogin(trx, {aliceKeys})};
      strx.proofs.clear();
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) >= 400);
   }
   // Signed as a transaction for a block is signed (the hash with a
   // block's id, here one the record holds): no sign-in. What a sign-in's
   // key signs has 32 zero bytes in the block's place.
   {
      Transaction scratch = trx;
      t.fillTapos(scratch, 10);
      const auto row =
          t.kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(scratch.tapos.refBlockIndex));
      REQUIRE(row.has_value());
      Transaction named = trx;
      named.actions     = {login.loginSys("psibase.io", 5)};
      SignedTransaction strx{t.signLogin(named, {aliceKeys})};
      const auto id    = sha256(strx.transaction.data(), strx.transaction.size());
      const auto proof = sign(aliceKeys.second, signedHash(row->blockId, id));
      strx.proofs[0]   = {proof.begin(), proof.end()};
      auto reply       = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      // It is refused WHERE THE PROOF IS CHECKED, and for nothing before
      // that: the claim is alice's own (auth-sig passes it), and the code
      // it names did not accept the signature. (A sign-in refused at the
      // auth service is 400, `Login failed`: with a claim auth-sig does
      // not take, this would pass whatever was signed.)
      const std::string body{reply.body.begin(), reply.body.end()};
      INFO(body);
      CHECK(static_cast<int>(reply.status) == 500);
      CHECK(body.find(notAccepted) != std::string::npos);
   }
   // A sign-in whose header has another index than 0 is refused, though
   // its signature is right (the index is not part of what is signed for
   // a sign-in, so each index would be one more spelling of it)
   for (std::uint8_t index : {std::uint8_t{1}, std::uint8_t{0x80}, std::uint8_t{0xff}})
   {
      Transaction named         = trx;
      named.actions             = {login.loginSys("psibase.io", 6)};
      named.tapos.refBlockIndex = index;
      SignedTransaction strx{t.signLogin(named, {aliceKeys})};
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) == 400);
      const std::string body{reply.body.begin(), reply.body.end()};
      CHECK(body.find(loginNamesBlock) != std::string::npos);
   }
   // (the same sign-in with index 0 is taken: the refusals above did not
   // spend it)
   {
      Transaction named = trx;
      named.actions     = {login.loginSys("psibase.io", 6)};
      SignedTransaction strx{t.signLogin(named, {aliceKeys})};
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) == 200);
   }
   // Signed over the transaction's id alone, as a sign-in was before
   {
      Transaction second = trx;
      second.actions     = {login.loginSys("psibase.io", 3)};
      SignedTransaction strx{t.signLogin(second, {aliceKeys})};
      const auto id    = sha256(strx.transaction.data(), strx.transaction.size());
      const auto proof = sign(aliceKeys.second, id);
      strx.proofs[0]   = {proof.begin(), proof.end()};
      auto reply       = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      // (refused where the proof is checked, as above)
      const std::string body{reply.body.begin(), reply.body.end()};
      INFO(body);
      CHECK(static_cast<int>(reply.status) == 500);
      CHECK(body.find(notAccepted) != std::string::npos);
   }
   // Correct signature: the hash with 32 zero bytes in the block's place
   {
      Transaction second = trx;
      second.actions     = {login.loginSys("psibase.io", 4)};
      SignedTransaction strx{t.signLogin(second, {aliceKeys})};
      // The claim the tester formed names the checker's CODE, by its hash,
      // and not the checker's account: under the account's number auth-sig
      // answers `Login failed` (the old form, in a case further down).
      REQUIRE(strx.transaction->claims().size() == 1);
      CHECK(std::optional<Checksum256>{strx.transaction->claims()[0].unpack().verifier} ==
            t.codeHashOf(verifysig));
      CHECK(strx.transaction->claims()[0].unpack() == t.keyClaim(aliceKeys.first.data));

      auto token = t.post<LoginReply>(Transact::service, "/login", PsszBody{std::move(strx)})
                       .access_token;
      auto client = t.http(getUser).auth_bearer(token);
      auto user   = client.get<std::optional<AccountNumber>>("/");
      CHECK(user == std::optional{alice});
   }
}

namespace
{
   // The body of POST /guest-login, as a browser sends it
   struct GuestSignIn
   {
      std::vector<char> key;
      std::int64_t      exp;
      std::vector<char> sig;
      PSIO_REFLECT(GuestSignIn, key, exp, sig)
   };
   // The same, naming the account of the table of verifiers whose code is
   // to check the signature
   struct GuestSignInBy
   {
      std::vector<char> key;
      std::int64_t      exp;
      std::vector<char> sig;
      AccountNumber     verifier;
      PSIO_REFLECT(GuestSignInBy, key, exp, sig, verifier)
   };

   std::string replyText(const HttpReply& reply)
   {
      return std::string{reply.body.begin(), reply.body.end()};
   }

   // The hash of what `account` holds, all 32 bytes: what a claim names
   // to be checked by it (the hash of the stored bytes, as the chain's
   // row of the account has it).
   Checksum256 hashOfCode(TestChain& t, AccountNumber account)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      return row->codeHash;
   }

   // The claim of `key` that names what has the hash `hash`.
   Claim claimBy(const Checksum256& hash, const std::vector<char>& key)
   {
      return Claim{hash, key};
   }

   // A hash nothing stored has: 32 bytes of 7.
   Checksum256 sevens()
   {
      Checksum256 hash;
      hash.fill(7);
      return hash;
   }

   // The account whose number is the first 8 bytes of `hash`, the first
   // the lowest: what those bytes named while a claim held an account.
   AccountNumber numberedBy(const Checksum256& hash)
   {
      std::uint64_t number = 0;
      for (std::size_t i = 0; i < 8; ++i)
         number |= std::uint64_t{hash[i]} << (8 * i);
      return AccountNumber{number};
   }

   // A sign-in of `claims` as a signer makes it, without its proofs: the
   // header states the budget for one check of a signature for each claim
   // (psibase/claims.hpp, claim_gas). A sign-in names no block: the door
   // that checks it goes by the pair of its node's signing head
   // (doc/consensus/claims-build.md, 3.5), which here is the default pair.
   SignedTransaction signInWith(const Tapos& tapos, Action action, std::vector<Claim> claims)
   {
      Transaction trx{.tapos = tapos, .actions = {std::move(action)}, .claims = std::move(claims)};
      if (!trx.claims.empty())
      {
         const std::vector<std::uint64_t> needs(trx.claims.size(), claim_gas::signatureCheck);
         const auto budget = claim_gas::budget(claim_gas::defaultPair, needs);
         REQUIRE(budget.has_value());
         trx.tapos.claimBudget = *budget;
      }
      return SignedTransaction{psio::shared_pssz<Transaction>{trx}};
   }

   // What a key signs for a sign-in: the hash with 32 zero bytes in the
   // block's place
   Checksum256 signedFor(const SignedTransaction& strx)
   {
      return signedHash(noBlockId, sha256(strx.transaction.data(), strx.transaction.size()));
   }

   // A proof of one byte: what the stand-in code is asked to answer
   std::vector<char> asking(CheckerStub::Answer answer)
   {
      return std::vector<char>(1, static_cast<char>(answer));
   }

   // The trace of the action sent to the ACCOUNT `service`, wherever it is
   // in the trace. (An action by account: what enters a claim's code
   // names no account, and is not looked for here.)
   const ActionTrace* traceOfActionTo(const ActionTrace& action, AccountNumber service)
   {
      if (action.action.service == service)
         return &action;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            if (auto* found = traceOfActionTo(*below, service))
               return found;
      return nullptr;
   }

   // A chain with one account that signs in by key, and a service that
   // says whom a token is for. alice's key is with auth-sig, which stores
   // it beside the hash of what the key type's checker account holds.
   struct KeySignIn
   {
      DefaultTestChain  t;
      AccountNumber     alice   = t.addAccount("alice"_a);
      AccountNumber     getUser = t.addService("get-user", "GetUser.wasm");
      std::vector<char> key{aliceKeys.first.data.begin(), aliceKeys.first.data.end()};
      AccountNumber     checker = requireVerifierFor(aliceKeys.first.data);
      // The hash of what the checker's account holds: what `checkerHash`
      // of that account gives a signer
      Checksum256   checkerCode = {};
      std::uint32_t number      = 0;

      KeySignIn()
      {
         t.from(getUser).to<HttpServer>().registerServer(getUser);
         t.setAuth<AuthSig::AuthSig>(alice, aliceKeys.first);
         checkerCode = hashOfCode(t, checker);
      }

      // A sign-in as alice under the claim every signer of this tree forms
      // for her key: the checker's hash, and the key. Without
      // its proof. (Another sign-in each time: one is exchanged once.)
      SignedTransaction signIn()
      {
         const Tapos tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                             std::chrono::system_clock::now()) +
                                         std::chrono::seconds(10),
                           .flags = Tapos::do_not_broadcast_flag};
         transactor<LoginInterface> login{alice, getUser};
         return signInWith(tapos, login.loginSys("psibase.io", ++number),
                           {claimBy(checkerCode, key)});
      }
      // The signature of alice's key for it
      std::vector<char> signatureOf(const SignedTransaction& strx)
      {
         const auto proof = sign(aliceKeys.second, signedFor(strx));
         return std::vector<char>(proof.begin(), proof.end());
      }
      HttpReply post(const SignedTransaction& strx)
      {
         return t.post(Transact::service, "/login",
                       RawBody{"application/octet-stream", psio::to_pssz(strx)});
      }
      // Whom the token of a sign-in that was taken is for
      std::optional<AccountNumber> signedInAs(const HttpReply& reply)
      {
         auto token  = psio::from_json<LoginReply>(replyText(reply)).access_token;
         auto client = t.http(getUser).auth_bearer(token);
         return client.get<std::optional<AccountNumber>>("/");
      }
   };
}  // namespace

// THE TWO CASES BELOW ARE THAT A SIGN-IN CANNOT BE HAD WITHOUT THE KEY, and
// can be had with it. They were written AFTER the door (r-transact,
// POST /login) was changed to ask what a claim names and no account, and
// committed on the tree as it was BEFORE that change (their commit's
// parent holds no change of the door), so that they could be run there.
// On that tree a claim's first member was 8 bytes, and the door called the
// ACCOUNT whose number they are, while the account's auth service
// (auth-sig) took them for a name of what checks. Each says what it did on
// that tree, by reading: neither was run there. A claim's first member is
// now the 32 bytes of a hash (doc/consensus/claims-build.md, H.2), and the
// cases are written for that.
//
// WRITTEN, NOT BUILT OR RUN. With the door asking by hash they pass only
// on the Rust tester (`Invalid call flags: 3` on the other, as the cases
// further down: gofractally/psibase#3275).

// (a) AN HONEST SIGN-IN BY KEY. alice's key is stored with auth-sig; the
// sign-in's claim is the checker's hash and the key, as every signer
// forms it; the proof is the key's signature. Signed in, as alice.
//
// On the tree whose door called the account of that number: it fails. No
// account has that number, the node ends the request (`unknown service
// account`), and the status is 500 where 200 is required: nobody signed in
// by key through this door.
TEST_CASE("A sign-in by key: the claim names the checker's code by its hash, and the key's "
          "signature signs in")
{
   KeySignIn f;
   auto      strx = f.signIn();
   strx.proofs.push_back(f.signatureOf(strx));
   auto reply = f.post(strx);
   INFO("the reply: " << static_cast<int>(reply.status) << " " << replyText(reply));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(f.signedInAs(reply) == std::optional{f.alice});
}

// (b) NO SIGN-IN WITHOUT THE KEY, ALSO WHERE AN ACCOUNT HAS THE NUMBER
// THAT THE CHECKER'S HASH BEGINS WITH. A claim's 32 bytes are a hash. Its
// first bytes read as an account's number name whatever account has that
// number. This case makes that state, and holds the door to its rule: a
// proof is put to what the whole hash names (the checker's), and to no
// account.
//
// THE TEST PUTS THE STATE THERE. The accounts service is asked for the
// account first, as it is asked for any; where it refuses the number, the
// test writes the account's row with the tester's own access to the
// chain's state. The row of its code is written the same way: the code of
// the stand-in (CheckerStub), which answers `true` to a proof of the one
// byte that asks it to. Whether somebody could REGISTER an account of such
// a number is a question of the coding of names and none of this case's.
//
// Then a sign-in as alice under her own claim (the hash and her stored key)
// with a proof that is no signature. It must be refused; and after it,
// the key's signature of the same sign-in is taken.
//
// On the tree whose door called the account of that number: it fails. The
// account's code answered `true`, auth-sig found the claim to be alice's,
// and the request was signed in as alice: the status is 200 and the token
// is hers. With the door asking by hash: refused, 500, in the door's words
// (the checker's code aborts on a proof that is no signature, and an
// abort's own words do not come through `checkerAccepts`).
TEST_CASE("No sign-in without the key: an account whose number the checker's hash begins with "
          "answers for no claim")
{
   KeySignIn f;
   auto&     t   = f.t;
   auto      bob = t.addAccount("bob"_a);
   t.addService(CheckerStub::service, "CheckerStub.wasm");
   const Claim         claim    = claimBy(f.checkerCode, f.key);
   const AccountNumber numbered = numberedBy(f.checkerCode);
   REQUIRE(!t.kvGet<CodeRow>(CodeRow::db, codeKey(numbered)).has_value());

   // THE STATE. The account: asked of the accounts service, by an account
   // like any other; and written by the test where that service refuses.
   transactor<Accounts> accounts{bob, Accounts::service};
   const bool           registered =
       !t.pushTransaction(t.makeTransaction({accounts.newAccount(
                              numbered, AuthAny::service, NewAccountMode::requireNew)}))
            .error;
   // (the tester writes the chain's state between blocks only)
   t.finishBlock();
   if (!registered)
      Accounts::Tables{Accounts::service, KvMode::readWrite}
          .open<SystemService::AccountTable>()
          .put(SystemService::Account{
              .accountNum = numbered, .authService = AuthAny::service, .authSequence = 0});
   // Its code: the row of the stand-in's code, under that number
   {
      auto code = t.kvGet<CodeRow>(CodeRow::db, codeKey(CheckerStub::service));
      REQUIRE(code.has_value());
      code->codeNum = numbered;
      code->flags   = 0;
      t.kvPut(CodeRow::db, codeKey(numbered), *code);
   }
   tester::raw::commitState(t.nativeHandle());

   // (the state is as said: called by ACCOUNT, the code under that number
   // answers `true` to a proof that is no signature)
   const auto noSignature = asking(CheckerStub::answersTrue);
   {
      transactor<CheckerStub> there{bob, numbered};
      auto                    trace = t.pushTransaction(
          t.makeTransaction({there.verifySys(Checksum256{}, claim, noSignature)}));
      INFO("the state the case needs is not there: " << trace.error.value_or(""));
      REQUIRE(!trace.error);
      const ActionTrace* answered = nullptr;
      for (const auto& action : trace.actionTraces)
         if (!answered)
            answered = traceOfActionTo(action, numbered);
      REQUIRE(answered != nullptr);
      REQUIRE(answered->rawRetval == std::vector<char>{1});
   }

   // THE SIGN-IN: as alice, under her claim, with a proof that is no
   // signature. Refused.
   auto strx = f.signIn();
   REQUIRE(strx.transaction->claims()[0].unpack() == claim);
   strx.proofs.push_back(noSignature);
   auto reply = f.post(strx);
   INFO("the reply: " << static_cast<int>(reply.status) << " " << replyText(reply));
   if (static_cast<int>(reply.status) == 200)
   {
      const auto who = f.signedInAs(reply);
      FAIL("SIGNED IN WITHOUT THE KEY, as " << (who ? who->str() : std::string{"nobody"}));
   }
   CHECK(static_cast<int>(reply.status) == 500);
   CHECK(replyText(reply).find(notAccepted) != std::string::npos);

   // (the refusal spent nothing, and the account of that number is in
   // nobody's way: the key's own signature of the same sign-in is taken)
   strx.proofs[0] = f.signatureOf(strx);
   reply          = f.post(strx);
   INFO("the reply: " << static_cast<int>(reply.status) << " " << replyText(reply));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(f.signedInAs(reply) == std::optional{f.alice});
}

// A SIGN-IN'S CLAIMS NAME CODE BY ITS HASH (doc/consensus/claims-build.md,
// 3.5, "Who moves to it"; H.2). r-transact asks the account's auth service
// first, with the claims as they are: that service says, from its record
// read now, whether these claims (the hash AND the key) are the account's.
// Only then is each claim's proof put to what the claim's 32 bytes name,
// by `psibase::checkerAccepts`, and taken only where that answers `true`.
//
// WRITTEN, NOT BUILT OR RUN: the first whole build runs it. It passes only
// on the Rust tester: the node program written in C++ refuses the value 3
// of `call`'s flags (`Invalid call flags: 3`) until its half of 3.5 is
// built (gofractally/psibase#3275), so on the C++ tester the first sign-in
// with a claim fails (rust/node/psitest/compare.py, RUST_ONLY).
//
// The stand-in code (CheckerStub) answers what a proof of one byte asks
// for. It is stored under an account that is no verifier of the chain (no
// flag, no place in the table of verifiers): stored code that anybody
// could have uploaded.
TEST_CASE("A sign-in's claims are the account's by its auth service, then accepted by the code "
          "each names by hash")
{
   DefaultTestChain t;

   auto alice   = t.addAccount("alice"_a);
   auto bob     = t.addAccount("bob"_a);
   auto getUser = t.addService("get-user", "GetUser.wasm");
   t.from(getUser).to<HttpServer>().registerServer(getUser);
   t.addService(CheckerStub::service, "CheckerStub.wasm");
   // alice's key is with auth-sig, which stores it with the hash of what
   // the key type's checker account holds. bob asks for no key: his auth
   // service (auth-any) takes every claim.
   t.setAuth<AuthSig::AuthSig>(alice, aliceKeys.first);
   const auto&             pub = aliceKeys.first.data;
   const std::vector<char> key(pub.begin(), pub.end());
   const AccountNumber     checker = requireVerifierFor(pub);
   const Checksum256       real    = hashOfCode(t, checker);
   const Checksum256       stub    = hashOfCode(t, CheckerStub::service);
   REQUIRE(real != stub);

   const Tapos   tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                         std::chrono::system_clock::now()) +
                                     std::chrono::seconds(10),
                       .flags = Tapos::do_not_broadcast_flag};
   std::uint32_t number = 0;
   // (another sign-in each time: one is exchanged once)
   auto signInOf = [&](AccountNumber who, std::vector<Claim> claims)
   {
      transactor<LoginInterface> login{who, getUser};
      return signInWith(tapos, login.loginSys("psibase.io", ++number), std::move(claims));
   };
   auto post = [&](const SignedTransaction& strx)
   {
      return t.post(Transact::service, "/login",
                    RawBody{"application/octet-stream", psio::to_pssz(strx)});
   };
   auto signedBy = [&](const SignedTransaction& strx)
   {
      const auto proof = sign(aliceKeys.second, signedFor(strx));
      return std::vector<char>(proof.begin(), proof.end());
   };
   auto refusedWith = [&](const HttpReply& reply, int status, std::string_view words)
   {
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == status);
      CHECK(replyText(reply).find(words) != std::string::npos);
   };

   // (i) BY HASH, WITH THE STORED KEY'S SIGNATURE: signed in, as alice.
   // The hash is the one auth-sig stored beside the key. (The faults: a
   // door that calls an ACCOUNT, which is nobody's; a claim formed
   // otherwise than the code of a transaction's claim is handed it.)
   {
      auto strx = signInOf(alice, {claimBy(real, key)});
      strx.proofs.push_back(signedBy(strx));
      auto reply = post(strx);
      INFO(replyText(reply));
      REQUIRE(static_cast<int>(reply.status) == 200);
      auto token  = psio::from_json<LoginReply>(replyText(reply)).access_token;
      auto client = t.http(getUser).auth_bearer(token);
      CHECK(client.get<std::optional<AccountNumber>>("/") == std::optional{alice});
      // It is spent, and that is said after everything else was checked:
      // the same bytes again pass the auth service and the code, and are
      // refused as used.
      refusedWith(post(strx), 400, "Login already used");
   }

   // (ii) THE OLD FORM: the claim begins with the NUMBER of the checker's
   // account, and zeros fill the rest of the 32 bytes. The signature is
   // the key's own, over this very sign-in. auth-sig has no such claim for
   // alice. THIS HOLDS AUTH-SIG'S RULE, NOT THE DOOR'S: a door that took
   // the first bytes for an account's number would be told the same by
   // auth-sig and answer the same 400.
   Checksum256 old{};
   for (std::size_t i = 0; i < 8; ++i)
      old[i] = static_cast<std::uint8_t>(checker.value >> (8 * i));
   REQUIRE(numberedBy(old) == checker);
   {
      auto strx = signInOf(alice, {Claim{old, key}});
      strx.proofs.push_back(signedBy(strx));
      refusedWith(post(strx), 400, "Login failed");
   }
   // The same form where THE DOOR ALONE decides. bob's auth service takes
   // every claim, so the 32 bytes reach the door's own question. They are
   // the hash of nothing stored: the node ends the request. (The fault: a
   // door that takes the first bytes for an account's number calls the
   // checker's account there, which accepts the key's signature of this
   // sign-in, and signs in: 200.)
   {
      auto strx = signInOf(bob, {Claim{old, key}});
      strx.proofs.push_back(signedBy(strx));
      refusedWith(post(strx), 500, "the claim names code this chain does not hold");
   }
   // A HASH THAT ONLY BEGINS LIKE THE REAL ONE: the same first bytes, and
   // zeros after them. All 32 are compared: for alice auth-sig has no
   // such claim, and for bob it is the hash of nothing stored. (The
   // fault: hashes compared or looked up by their first bytes, where
   // alice is signed in by it.)
   {
      Checksum256 lookAlike{};
      for (std::size_t i = 0; i < 8; ++i)
         lookAlike[i] = real[i];
      REQUIRE(lookAlike != real);
      auto hers = signInOf(alice, {Claim{lookAlike, key}});
      hers.proofs.push_back(signedBy(hers));
      refusedWith(post(hers), 400, "Login failed");
      auto his = signInOf(bob, {Claim{lookAlike, key}});
      his.proofs.push_back(signedBy(his));
      refusedWith(post(his), 500, "the claim names code this chain does not hold");
   }

   // (iii) STORED CODE THAT SAYS YES TO WHOEVER ASKS, named by its hash for
   // alice's key. The auth service refuses the claim, and the code is not
   // asked: the refusal is the auth service's also where the proof is one
   // the code would answer `false` or abort for. Two faults, and which
   // proof shows which:
   //
   // - a door that goes by the word of whatever code a claim names signs
   //   in for the FIRST proof (`true`). That proof says nothing of the
   //   order: asked before or after the auth service, code that says yes
   //   leaves the same refusal.
   // - a door that has the code run BEFORE the auth service has said the
   //   claim is the account's. The `false` proof and the abort proof BOTH
   //   hold the order: either way the code's no is the door's refusal of
   //   the proof (500, `the claim's code did not accept the proof`), and
   //   not the auth service's (400, `Login failed`).
   for (auto answer : {CheckerStub::answersTrue, CheckerStub::answersFalse,
                       CheckerStub::abortsWithText})
   {
      INFO(int{answer});
      auto strx = signInOf(alice, {claimBy(stub, key)});
      strx.proofs.push_back(asking(answer));
      refusedWith(post(strx), 400, "Login failed");
   }

   // (iv) THE RIGHT HASH AND KEY, A WRONG PROOF: the signature with one bit
   // changed. The checker aborts, which the door is answered `false` for,
   // and the door refuses in its own words (an abort's words do not come
   // through `checkerAccepts`). (The fault: a door that goes on whatever
   // it was answered.)
   {
      auto strx  = signInOf(alice, {claimBy(real, key)});
      auto proof = signedBy(strx);
      proof[5] ^= 1;
      strx.proofs.push_back(proof);
      refusedWith(post(strx), 500, notAccepted);
      // (the refusal did not spend it: with its own proof it is taken)
      strx.proofs[0] = signedBy(strx);
      CHECK(static_cast<int>(post(strx).status) == 200);
   }
   // EVERY claim's code is asked, not only the claims the auth service
   // went by: alice's claim with its signature, and beside it a claim that
   // the stored code answers `false` for. (The fault: a door that stops
   // asking at the first claim that was accepted.)
   {
      auto strx = signInOf(alice, {claimBy(real, key), claimBy(stub, key)});
      strx.proofs.push_back(signedBy(strx));
      strx.proofs.push_back(asking(CheckerStub::answersFalse));
      refusedWith(post(strx), 500, notAccepted);
   }

   // (v) A HASH NOTHING STORED ON THIS CHAIN HAS. bob's auth service takes
   // every claim, so the hash reaches the node, which ends the request in
   // its own words: nothing ran and nobody is signed in. The same for the
   // hash of 32 zero bytes: the node's words for a claim that names no
   // code (V1 of 3.2), as for a transaction's claim.
   {
      auto strx = signInOf(bob, {claimBy(sevens(), key)});
      strx.proofs.push_back(asking(CheckerStub::answersTrue));
      refusedWith(post(strx), 500, "the claim names code this chain does not hold");
      auto zero = signInOf(bob, {Claim{Checksum256{}, key}});
      zero.proofs.push_back(std::vector<char>{});
      refusedWith(post(zero), 500, "a transaction's claim names no code");
   }

   // AN ACCOUNT WHOSE AUTH SERVICE TAKES EVERY CLAIM lets a request have
   // any stored code asked, and whoever names code that says yes is signed
   // in as it: that is what asking for no key means. The code's answer
   // still decides, and only the one byte 01 is a yes: `false`, no value,
   // another byte, `true` with a byte after it, and an abort (also one
   // whose message is the byte 01) are each refused. (The fault: a door
   // that takes "the code was asked and the request is still running" for
   // a yes.)
   {
      auto signIn = [&](CheckerStub::Answer answer)
      {
         auto strx = signInOf(bob, {claimBy(stub, key)});
         strx.proofs.push_back(asking(answer));
         return post(strx);
      };
      {
         auto reply = signIn(CheckerStub::answersTrue);
         INFO(replyText(reply));
         REQUIRE(static_cast<int>(reply.status) == 200);
         auto token  = psio::from_json<LoginReply>(replyText(reply)).access_token;
         auto client = t.http(getUser).auth_bearer(token);
         CHECK(client.get<std::optional<AccountNumber>>("/") == std::optional{bob});
      }
      for (auto answer :
           {CheckerStub::answersFalse, CheckerStub::answersNothing, CheckerStub::answersTwo,
            CheckerStub::answersTrueAndMore, CheckerStub::abortsWithTrue,
            CheckerStub::abortsWithText})
      {
         INFO(int{answer});
         refusedWith(signIn(answer), 500, notAccepted);
      }
      // (and the refusals left the door as it was)
      CHECK(static_cast<int>(signIn(CheckerStub::answersTrue).status) == 200);
   }

   // A SIGN-IN HOLDS AT MOST 16 CLAIMS: it is one request that nobody paid
   // for, and the code of each claim is run for it. Sixteen claims that
   // name code which says yes: signed in. Seventeen: refused in words,
   // before the auth service or any code is asked. (The faults: no cap,
   // where the seventeen sign bob in, 200; a cap that is looked at after
   // the auth service, where alice's seventeen, none of which auth-sig
   // takes, are answered `Login failed`.)
   {
      auto holding = [&](AccountNumber who, std::size_t n)
      {
         auto strx = signInOf(who, std::vector<Claim>(n, claimBy(stub, key)));
         strx.proofs.assign(n, asking(CheckerStub::answersTrue));
         return post(strx);
      };
      {
         auto reply = holding(bob, 16);
         INFO(replyText(reply));
         CHECK(static_cast<int>(reply.status) == 200);
      }
      refusedWith(holding(bob, 17), 400, "a sign-in holds at most 16 claims");
      refusedWith(holding(alice, 17), 400, "a sign-in holds at most 16 claims");
   }

   // BENEATH THAT CAP THE HEADER'S BUDGET BOUNDS THE CLAIMS, by the rule
   // for a transaction's proofs (doc/consensus/claims.md, section 7): the
   // setups of all the claims are within the gas the header states under
   // the pair in force, or nothing is asked. alice's claim and signature
   // under a header that states no budget. (The fault: a request whose
   // claims are run whatever its header states.)
   {
      transactor<LoginInterface> login{alice, getUser};
      Transaction trx{.tapos   = tapos,
                      .actions = {login.loginSys("psibase.io", ++number)},
                      .claims  = {claimBy(real, key)}};
      REQUIRE(trx.tapos.claimBudget == 0);
      SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
      strx.proofs.push_back(signedBy(strx));
      refusedWith(post(strx), 400, "the budget is under the setup of its claims");
   }
}

// A GUEST'S SIGN-IN: the signature of a key no service has stored. Its
// checker is an ACCOUNT of the table of verifiers (the request's, or the
// default for the key's type); what checks the signature is the code that
// account holds when the request is answered, asked by its hash
// (`psibase::checkerHash`, then `psibase::checkerAccepts`).
//
// WRITTEN, NOT BUILT OR RUN. It passes only on the Rust tester, as the
// case above (gofractally/psibase#3275).
TEST_CASE("A guest sign-in is taken only where the code its key's checker holds accepts the "
          "signature")
{
   DefaultTestChain t;
   const auto&             spki = aliceKeys.first.data;
   const std::vector<char> key(spki.begin(), spki.end());
   const auto              checker = requireVerifierFor(spki);
   const auto              now     = std::chrono::duration_cast<std::chrono::seconds>(
                                         std::chrono::system_clock::now().time_since_epoch())
                                         .count();
   // The tester's requests are for hosts under psibase.io
   auto signatureFor = [&](std::int64_t exp)
   {
      const auto message = "psibase guest login\npsibase.io\n" + std::to_string(exp);
      const auto proof   = sign(aliceKeys.second, sha256(message.data(), message.size()));
      return std::vector<char>(proof.begin(), proof.end());
   };
   auto signIn = [&](std::int64_t exp, std::vector<char> proof)
   {
      return t.post(Transact::service, "/guest-login",
                    JsonBody{GuestSignIn{key, exp, std::move(proof)}});
   };

   // The key's signature of this request: a session
   {
      auto reply = signIn(now + 60, signatureFor(now + 60));
      INFO(replyText(reply));
      REQUIRE(static_cast<int>(reply.status) == 200);
   }
   // A signature that is not the key's of this request: one bit changed,
   // and the key's signature of another request. The checker's no. (The
   // fault: a door that goes on whatever it was answered.)
   {
      auto changed = signatureFor(now + 61);
      changed[5]  ^= 1;
      auto reply   = signIn(now + 61, changed);
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == 500);
      CHECK(replyText(reply).find(notAccepted) != std::string::npos);
      reply = signIn(now + 62, signatureFor(now + 63));
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == 500);
      CHECK(replyText(reply).find(notAccepted) != std::string::npos);
   }

   // A VERIFIER ACCOUNT THAT HOLDS NO CODE: the request names the second
   // account the table allows for the key's type, and that account has
   // let go of its code. Refused in words, and nothing is asked. (The
   // fault: a door that asks the hash of an account without code, or falls
   // back on another account.)
   {
      const AccountNumber other = verifier::br1;
      REQUIRE(isAllowedVerifier(other, spki));
      REQUIRE(other != checker);
      transactor<SetCode> setCode{other, SetCode::service};
      expect(t.pushTransaction(
          t.makeTransaction({setCode.setCode(other, 0, 0, 0, std::vector<char>{})})));
      auto reply = t.post(Transact::service, "/guest-login",
                          JsonBody{GuestSignInBy{key, now + 64, signatureFor(now + 64), other}});
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == 400);
      CHECK(replyText(reply).find("holds no code") != std::string::npos);
      // (the default checker still answers for the key)
      CHECK(static_cast<int>(signIn(now + 65, signatureFor(now + 65)).status) == 200);
   }

   // THE HASH IS READ WHEN THE REQUEST IS ANSWERED: the default checker's
   // account is given other code, which answers every signature `false`
   // and does not abort (CheckerStub). The signature is the key's, and it
   // is that code which is asked now. (The faults: a hash kept from an
   // earlier request; a door that takes "the code did not abort" for a
   // yes.)
   {
      // (the second change of a verify service of this case: the first
      // must have become the chain's own)
      settle(t);
      transactor<SetCode> setCode{checker, SetCode::service};
      const auto          stated = notCompressed(readWholeFile("CheckerStub.wasm"));
      expect(t.pushTransaction(t.makeTransaction(
          {setCode.setCode(checker, 0, 0, stated.inflatedSize, stated.code)})));
   }
   auto reply = signIn(now + 66, signatureFor(now + 66));
   INFO(replyText(reply));
   CHECK(static_cast<int>(reply.status) == 500);
   CHECK(replyText(reply).find(notAccepted) != std::string::npos);
}

// A VERIFIER OF THE CHAIN IS AN ACCOUNT OF THE TABLE THAT CARRIES THE FLAG
// `isVerify`, which the chain's own authority alone gives
// (psibase/checker.hpp, checkerCode): any sender can make an account of the
// table that the chain does not have, and give it any code. The key type's
// checker account keeps its code here, the real checker, which accepts the
// very signature of the request, and loses the flag: no session.
//
// Fails where the door asks "does the account hold code" and no more: the
// code accepts the signature, 200.
//
// WRITTEN, NOT BUILT OR RUN. It passes only on the Rust tester (the first
// sign-in has the checker's code asked): gofractally/psibase#3275.
TEST_CASE("A guest sign-in is refused where the key's checker account holds code without the "
          "verify flag")
{
   DefaultTestChain t;
   const auto&             spki = aliceKeys.first.data;
   const std::vector<char> key(spki.begin(), spki.end());
   const auto              checker = requireVerifierFor(spki);
   const auto              now     = std::chrono::duration_cast<std::chrono::seconds>(
                                         std::chrono::system_clock::now().time_since_epoch())
                                         .count();
   auto signIn = [&](std::int64_t exp)
   {
      const auto message = "psibase guest login\npsibase.io\n" + std::to_string(exp);
      const auto proof   = sign(aliceKeys.second, sha256(message.data(), message.size()));
      return t.post(Transact::service, "/guest-login",
                    JsonBody{GuestSignIn{key, exp, std::vector<char>(proof.begin(), proof.end())}});
   };

   // With the flag: a session
   {
      auto reply = signIn(now + 60);
      INFO(replyText(reply));
      REQUIRE(static_cast<int>(reply.status) == 200);
   }
   // The chain's authority takes the flag; the account keeps its code
   const auto before = t.kvGet<CodeRow>(CodeRow::db, codeKey(checker));
   REQUIRE(before.has_value());
   REQUIRE((before->flags & CodeRow::isVerify) != 0);
   REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(checker, 0).succeeded());
   const auto after = t.kvGet<CodeRow>(CodeRow::db, codeKey(checker));
   REQUIRE(after.has_value());
   REQUIRE((after->flags & CodeRow::isVerify) == 0);
   REQUIRE(after->codeHash == before->codeHash);
   REQUIRE(after->codeHash != Checksum256{});
   {
      auto reply = signIn(now + 61);
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == 400);
      CHECK(replyText(reply).find("That service holds no code this chain runs to check a key") !=
            std::string::npos);
   }
}

// ---------------------------------------------------------------------
// A SIGN-IN ENDS WHEN THE ACCOUNT'S KEYS CHANGE (gofractally/psibase#2817)
// ---------------------------------------------------------------------
//
// A sign-in gives a token that is good for 30 days. The fault: the token
// went on being the account after the key it was given under had been
// replaced, while a NEW sign-in under that key was refused. The rule the
// cases below hold the lookup to (r-transact, `getSession`): a token that
// names an account is a session only while the number it carries EQUALS
// the `authSequence` of the account's row in the accounts service. An
// account with no row and a token with no number are equal to each other
// and to nothing else. A token that is no session is passed over: the
// request is answered as one that came with no token.
//
// WRITTEN, NOT BUILT OR RUN. The cases that sign in by KEY pass only on
// the Rust tester, as the cases above (gofractally/psibase#3275). The
// others sign in as accounts that need no key and move the number with
// `setAuthServ` (the accounts service counts every call of it), and are
// for both testers.
namespace
{
   HttpHeader bearer(const std::string& token)
   {
      return HttpHeader{"Authorization", "Bearer " + token};
   }
   HttpHeader sessionCookie(const std::string& token)
   {
      return HttpHeader{"Cookie", "__Host-SESSION=" + token};
   }
   HttpHeader visitorCookie(const std::string& token)
   {
      return HttpHeader{"Cookie", "__Secure-VISITOR=" + token};
   }

   // What the service that says whom a request is for answers to a GET
   // with these headers: the status and the body. `200 "alice"` for
   // alice's session and `200 null` for nobody: the read is anybody's.
   std::string whoAnswer(TestChain& t, AccountNumber getUser, std::vector<HttpHeader> headers = {})
   {
      auto reply = t.http(HttpRequest{.host    = getUser.str() + ".psibase.io",
                                      .method  = "GET",
                                      .target  = "/",
                                      .headers = std::move(headers)});
      return std::to_string(static_cast<int>(reply.status)) + " " + replyText(reply);
   }

   // A read that only an account that is signed in is answered: the proof
   // of a transaction, here of one that nobody sent. `200` for a session
   // (the answer says the id is unknown), `401 Not authorized` for none.
   std::string privateRead(TestChain& t, std::vector<HttpHeader> headers = {})
   {
      headers.push_back(HttpHeader{"Accept", "application/octet-stream"});
      auto reply = t.http(HttpRequest{.host        = "transact.psibase.io",
                                      .method      = "POST",
                                      .target      = "/tx_proof",
                                      .contentType = "application/octet-stream",
                                      .headers     = std::move(headers),
                                      .body        = psio::to_pssz(TxProofQuery{})});
      if (reply.status == HttpStatus::ok)
         return "200";
      return std::to_string(static_cast<int>(reply.status)) + " " + replyText(reply);
   }

   // The number in an account's row in the accounts service (table 1, the
   // row as it is stored); nothing for an account that has no row
   std::optional<std::uint64_t> storedAuthSequence(TestChain& t, AccountNumber account)
   {
      auto key = psibase::tablePrefix(Accounts::service, 1);
      key.push_back(0);
      psio::to_key(std::tuple{account}, key);
      auto row = t.kvGetRaw(DbId::service, key);
      if (!row)
         return std::nullopt;
      return psio::from_pssz<SystemService::Account>(*row).authSequence;
   }

   // What the lookup answers for a request with these headers: the action
   // every server of the node asks (`getSession`), run as a query is, on
   // the state of the head block.
   SessionInfo lookup(TestChain& t, std::vector<HttpHeader> headers)
   {
      // (what was pushed before this is in a finished block now)
      t.startBlock();
      transactor<RTransact> asked{HttpServer::service, RTransact::service};
      Action act   = asked.getSession(HttpRequest{.host    = "psibase.io",
                                                  .method  = "GET",
                                                  .target  = "/",
                                                  .headers = std::move(headers)});
      auto   trace = psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, act);
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      REQUIRE(!trace.actionTraces.empty());
      return psio::from_pssz<SessionInfo>(trace.actionTraces.front().rawRetval);
   }
   // The account a lookup's answer names, or `nobody`
   std::string whom(const SessionInfo& session)
   {
      return session.user ? session.user->str() : std::string{"nobody"};
   }

   // A token made by the action `login` for `caller`: what a service
   // gets that signs its own users in (x-admin does, for the node's admin)
   std::string tokenMadeFor(TestChain& t, AccountNumber caller)
   {
      t.startBlock();
      transactor<RTransact> asked{caller, RTransact::service};
      Action                act   = asked.login("psibase.io");
      auto trace = psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, act);
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      REQUIRE(!trace.actionTraces.empty());
      return psio::from_pssz<std::string>(trace.actionTraces.front().rawRetval);
   }

   // The node's key for sign-in tokens. It is answered on the node's own
   // admin connection only, which the tester's is, and never to a session.
   std::vector<char> tokenKey(TestChain& t)
   {
      auto reply = t.get(Transact::service, "/jwt_key");
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(!reply.body.empty());
      return reply.body;
   }

   // What a token says, member for member as r-transact writes it, WITHOUT
   // the account's number: what a token held before tokens carried one,
   // and what anybody could write who had the node's key.
   struct TokenWithoutNumber
   {
      AccountNumber sub;
      std::string   aud;
      std::int64_t  exp;
      std::string   gst;
      std::string   jti;
      std::string   anon;
   };
   PSIO_REFLECT(TokenWithoutNumber,
                sub,
                aud,
                exp,
                attr(gst, utf8),
                attr(jti, utf8),
                attr(anon, utf8))
   // The same with the number, under the name it has in a token: `authSeq`
   struct TokenWithNumber
   {
      AccountNumber                sub;
      std::string                  aud;
      std::int64_t                 exp;
      std::string                  gst;
      std::string                  jti;
      std::string                  anon;
      std::optional<std::uint64_t> authSeq;
   };
   PSIO_REFLECT(TokenWithNumber,
                sub,
                aud,
                exp,
                attr(gst, utf8),
                attr(jti, utf8),
                attr(anon, utf8),
                authSeq)

   // Ten minutes from now, in seconds since 1970: when a token written by
   // a test expires
   std::int64_t tenMinutesOn()
   {
      return std::chrono::duration_cast<std::chrono::seconds>(
                 std::chrono::system_clock::now().time_since_epoch())
                 .count() +
             600;
   }

   // A sign-in as `account` under `keys`: the claim every signer of this
   // tree forms for a key (the hash of what its checker's account
   // holds, and the key) with the key's signature. `number` tells one
   // sign-in from the next: one is exchanged once.
   HttpReply signInUnder(TestChain&     t,
                         AccountNumber  account,
                         AccountNumber  anyService,
                         const KeyPair& keys,
                         std::uint32_t  number)
   {
      const Tapos tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                          std::chrono::system_clock::now()) +
                                      std::chrono::seconds(10),
                        .flags = Tapos::do_not_broadcast_flag};
      transactor<LoginInterface> login{account, anyService};
      const std::vector<char>    key(keys.first.data.begin(), keys.first.data.end());
      auto strx = signInWith(tapos, login.loginSys("psibase.io", number),
                             {claimBy(hashOfCode(t, requireVerifierFor(keys.first.data)), key)});
      const auto proof = sign(keys.second, signedFor(strx));
      strx.proofs.push_back(std::vector<char>(proof.begin(), proof.end()));
      return t.post(Transact::service, "/login",
                    RawBody{"application/octet-stream", psio::to_pssz(strx)});
   }
   // The token of a sign-in that was taken
   std::string tokenOfSignIn(const HttpReply& reply)
   {
      INFO("the reply: " << static_cast<int>(reply.status) << " " << replyText(reply));
      REQUIRE(static_cast<int>(reply.status) == 200);
      return psio::from_json<LoginReply>(replyText(reply)).access_token;
   }
   // A transaction of one action, signed with `keys`, in a block of its
   // own: whether it was applied
   bool pushSigned(TestChain& t, Action action, const KeyPair& keys)
   {
      t.startBlock();
      return TraceResult(t.pushTransaction(t.makeTransaction({std::move(action)}), KeyList{keys}))
          .succeeded();
   }
   // A key pair made for a case, of the type of `aliceKeys`
   KeyPair newKeys()
   {
      const auto priv = AuthSig::PrivateKeyInfo::create("secp256r1");
      return KeyPair{AuthSig::getSubjectPublicKeyInfo(priv), priv};
   }

   // A chain with two accounts that sign in without a key, and a service
   // that says whom a request is for
   struct SignIns
   {
      DefaultTestChain t;
      AccountNumber    alice   = t.addAccount("alice"_a);
      AccountNumber    bob     = t.addAccount("bob"_a);
      AccountNumber    getUser = t.addService("get-user", "GetUser.wasm");

      SignIns() { t.from(getUser).to<HttpServer>().registerServer(getUser); }

      std::string who(std::vector<HttpHeader> headers = {})
      {
         return whoAnswer(t, getUser, std::move(headers));
      }
      // The account's authority is set again, which the accounts service
      // counts: the number in its row moves.
      void moveNumber(AccountNumber account)
      {
         const auto before = storedAuthSequence(t, account);
         REQUIRE(before.has_value());
         REQUIRE(t.from(account).to<Accounts>().setAuthServ(AuthAny::service).succeeded());
         REQUIRE(storedAuthSequence(t, account) == std::optional{*before + 1});
      }
   };

   // A chain with one account whose keys are with auth-sig: an owner key
   // made for the case, and `aliceKeys` as the active key
   struct KeyHolder
   {
      DefaultTestChain t;
      AccountNumber    alice   = t.addAccount("alice"_a);
      AccountNumber    getUser = t.addService("get-user", "GetUser.wasm");
      KeyPair          ownerKeys = newKeys();
      std::uint32_t    number    = 0;

      KeyHolder()
      {
         t.from(getUser).to<HttpServer>().registerServer(getUser);
         REQUIRE(t.from(alice)
                     .to<AuthSig::AuthSig>()
                     .setKeys(AuthSig::KeySpec::of(ownerKeys.first),
                              AuthSig::KeySpec::of(aliceKeys.first))
                     .succeeded());
         REQUIRE(t.from(alice).to<Accounts>().setAuthServ(AuthSig::AuthSig::service).succeeded());
      }

      // A sign-in as alice under `keys` (another each time)
      HttpReply signIn(const KeyPair& keys)
      {
         return signInUnder(t, alice, getUser, keys, ++number);
      }
      std::string tokenOf(const HttpReply& reply) { return tokenOfSignIn(reply); }
      bool push(Action action, const KeyPair& keys)
      {
         return pushSigned(t, std::move(action), keys);
      }
      std::string who(std::vector<HttpHeader> headers = {})
      {
         return whoAnswer(t, getUser, std::move(headers));
      }
   };

   // A chain with one account whose keys are with auth-sig and that has
   // a recovery partner: an owner key made for the case, and `aliceKeys`
   // as the active key. (A name auth-sig takes for a new account has 8
   // characters or more.)
   struct PartneredHolder
   {
      DefaultTestChain t;
      AccountNumber    partner = t.addAccount("partner"_a);
      AccountNumber    getUser = t.addService("get-user", "GetUser.wasm");
      AccountNumber    holder{"keyholder"};
      KeyPair          ownerKeys = newKeys();
      std::uint32_t    number    = 0;

      transactor<AuthSig::AuthSig> sig{holder, AuthSig::AuthSig::service};

      PartneredHolder()
      {
         t.from(getUser).to<HttpServer>().registerServer(getUser);
         REQUIRE(t.from(partner)
                     .to<AuthSig::AuthSig>()
                     .newAccount(holder, AuthSig::KeySpec::of(ownerKeys.first),
                                 AuthSig::KeySpec::of(aliceKeys.first), partner)
                     .succeeded());
      }
      // A sign-in as the account under `keys` (another each time)
      HttpReply signIn(const KeyPair& keys)
      {
         return signInUnder(t, holder, getUser, keys, ++number);
      }
      // That nobody signs in under `keys` now: the auth service's no
      void checkNoSignIn(const KeyPair& keys)
      {
         auto reply = signIn(keys);
         INFO(replyText(reply));
         CHECK(static_cast<int>(reply.status) == 400);
         CHECK(replyText(reply).find("Login failed") != std::string::npos);
      }
      bool push(Action action, const KeyPair& keys)
      {
         return pushSigned(t, std::move(action), keys);
      }
      std::string who(std::vector<HttpHeader> headers = {})
      {
         return whoAnswer(t, getUser, std::move(headers));
      }
   };
}  // namespace

// (i) and (ii) THE FAULT ITSELF. alice signs in under her active key and
// keeps the token. Her owner key replaces the active key (auth-sig,
// `setActive`). From then on the kept token is nobody at a read anybody
// may make and is refused at a read that needs a sign-in, exactly as a
// request with no token is; a new sign-in under the replaced key is
// refused (it was before this change too); and a new sign-in under the
// new key is taken and its token is alice.
//
// Before the rule: the kept token went on being alice at both reads.
TEST_CASE("A sign-in ends when the account's active key is replaced; one under the new key is "
          "a session")
{
   KeyHolder f;
   auto&     t = f.t;

   const auto kept = f.tokenOf(f.signIn(aliceKeys));
   REQUIRE(f.who({bearer(kept)}) == "200 \"alice\"");
   REQUIRE(privateRead(t, {bearer(kept)}) == "200");
   const auto none        = f.who();
   const auto noneRefused = privateRead(t);
   REQUIRE(none == "200 null");
   REQUIRE(noneRefused == "401 Not authorized");

   // The owner key replaces the active key
   transactor<AuthSig::AuthSig> sig{f.alice, AuthSig::AuthSig::service};
   REQUIRE(f.push(sig.setActive(AuthSig::KeySpec::of(bobKeys.first)), f.ownerKeys));

   // The kept token is no session
   CHECK(f.who({bearer(kept)}) == none);
   CHECK(privateRead(t, {bearer(kept)}) == noneRefused);

   // Under the key that was replaced nobody signs in
   {
      auto reply = f.signIn(aliceKeys);
      INFO(replyText(reply));
      CHECK(static_cast<int>(reply.status) == 400);
      CHECK(replyText(reply).find("Login failed") != std::string::npos);
   }
   // Under the new key alice does, and that token is a session
   {
      const auto fresh = f.tokenOf(f.signIn(bobKeys));
      CHECK(f.who({bearer(fresh)}) == "200 \"alice\"");
      CHECK(privateRead(t, {bearer(fresh)}) == "200");
      // (the kept one is still none)
      CHECK(f.who({bearer(kept)}) == none);
   }
}

// (vi) A SIGN-IN MADE AFTER A CHANGE IS NOT ENDED BY IT. The number is
// read when the token is made: a token made after the account's number
// moved carries the number as it is now, and is a session until the next
// change.
TEST_CASE("A sign-in made after a change of the account's authority is a session until the next "
          "change")
{
   SignIns f;
   auto&   t = f.t;
   f.moveNumber(f.alice);
   f.moveNumber(f.alice);
   const auto after = t.login(f.alice, f.getUser);
   CHECK(f.who({bearer(after)}) == "200 \"alice\"");
   CHECK(privateRead(t, {bearer(after)}) == "200");
   f.moveNumber(f.alice);
   CHECK(f.who({bearer(after)}) == "200 null");
   CHECK(privateRead(t, {bearer(after)}) == "401 Not authorized");
}

// (iii) AN OWNED ACCOUNT. carol's authority is her owner's (auth-delg):
// she signs in with what signs her owner in. When she is given another
// owner (`setOwner`, which auth-delg counts in her row), the sign-in from
// before is over, and one made now is a session.
//
// What this does NOT say: a change of the OWNER's own keys moves the
// owner's number and not carol's, and carol's sign-in goes on. That is
// stated in the service's text, and is not held by any case here.
TEST_CASE("A sign-in of an owned account ends when the account is given another owner")
{
   SignIns f;
   auto&   t     = f.t;
   auto    carol = t.addAccount("carol"_a);
   REQUIRE(t.from(carol).to<AuthDelegate>().setOwner(f.alice).succeeded());
   REQUIRE(t.from(carol).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());

   const auto kept = t.login(carol, f.getUser);
   REQUIRE(f.who({bearer(kept)}) == "200 \"carol\"");
   REQUIRE(privateRead(t, {bearer(kept)}) == "200");

   const auto before = storedAuthSequence(t, carol);
   REQUIRE(t.from(carol).to<AuthDelegate>().setOwner(f.bob).succeeded());
   REQUIRE(storedAuthSequence(t, carol) != before);

   CHECK(f.who({bearer(kept)}) == "200 null");
   CHECK(privateRead(t, {bearer(kept)}) == "401 Not authorized");
   const auto fresh = t.login(carol, f.getUser);
   CHECK(f.who({bearer(fresh)}) == "200 \"carol\"");
}

// (iv) ONE ACCOUNT'S CHANGE ENDS NO OTHER ACCOUNT'S SIGN-IN. alice and
// bob are signed in; bob's number moves. bob's token is over (the change
// was one), alice's is a session as before.
TEST_CASE("A change of one account's authority ends no other account's sign-in")
{
   SignIns f;
   auto&   t = f.t;
   const auto alices = t.login(f.alice, f.getUser);
   const auto bobs   = t.login(f.bob, f.getUser);
   REQUIRE(f.who({bearer(alices)}) == "200 \"alice\"");
   REQUIRE(f.who({bearer(bobs)}) == "200 \"bob\"");

   f.moveNumber(f.bob);

   CHECK(f.who({bearer(bobs)}) == "200 null");
   CHECK(f.who({bearer(alices)}) == "200 \"alice\"");
   CHECK(privateRead(t, {bearer(alices)}) == "200");
}

// (v) and (x) THE NUMBER IS PART OF THE TOKEN, AND "NONE" IS NOT 0. The
// test writes tokens itself, with the node's key, in the form r-transact
// writes them.
//
//  - For an account whose number is 0: the token with the number 0 is a
//    session (the form is right), and the same token WITHOUT a number is
//    not. A token with no number is not a token with the number 0.
//  - For a name that has no account: a token WITH a number (0) is no
//    session. An account that is not there has no number, and that is
//    not the number 0 either.
//
// Before the rule: every one of these was a session, the last of them as
// an account that does not exist.
TEST_CASE("A token is a session only with the number of its account's row: no number and no "
          "row are not the number 0")
{
   SignIns f;
   auto&   t = f.t;
   const auto key = tokenKey(t);
   const auto exp = tenMinutesOn();

   REQUIRE(storedAuthSequence(t, f.alice) == std::optional<std::uint64_t>{0});
   const auto numbered = encodeJWT(key, TokenWithNumber{.sub     = f.alice,
                                                        .aud     = "psibase.io",
                                                        .exp     = exp,
                                                        .jti     = "1",
                                                        .authSeq = std::uint64_t{0}});
   CHECK(f.who({bearer(numbered)}) == "200 \"alice\"");
   const auto bare = encodeJWT(
       key, TokenWithoutNumber{.sub = f.alice, .aud = "psibase.io", .exp = exp, .jti = "2"});
   CHECK(f.who({bearer(bare)}) == "200 null");
   CHECK(privateRead(t, {bearer(bare)}) == "401 Not authorized");
   // (the same token in the cookie)
   CHECK(f.who({sessionCookie(bare)}) == "200 null");

   // Another number than the row's: no session either way round
   const auto ahead = encodeJWT(key, TokenWithNumber{.sub     = f.alice,
                                                     .aud     = "psibase.io",
                                                     .exp     = exp,
                                                     .jti     = "3",
                                                     .authSeq = std::uint64_t{1}});
   CHECK(f.who({bearer(ahead)}) == "200 null");
   f.moveNumber(f.alice);
   f.moveNumber(f.alice);
   // (the row says 2: the token that says 1 is behind it now, and the
   // one that says 0 too)
   CHECK(f.who({bearer(ahead)}) == "200 null");
   CHECK(f.who({bearer(numbered)}) == "200 null");

   // A name with no account
   const AccountNumber absent{"nobodyhere"};
   REQUIRE(!storedAuthSequence(t, absent).has_value());
   const auto ghost = encodeJWT(key, TokenWithNumber{.sub     = absent,
                                                     .aud     = "psibase.io",
                                                     .exp     = exp,
                                                     .jti     = "4",
                                                     .authSeq = std::uint64_t{0}});
   CHECK(whom(lookup(t, {bearer(ghost)})) == "nobody");
   CHECK(f.who({bearer(ghost)}) == "200 null");
}

// (vii) A READ ANYBODY MAY MAKE IS ANSWERED THE SAME WITH AN ENDED TOKEN
// AS WITH NONE. A token that has ended is passed over: never a refusal
// for having brought it. In the cookie a browser sends and in the header
// a caller attaches; and a good token beside it still answers.
//
// Before the rule: the ended token was alice.
TEST_CASE("A read anybody may make is answered with an ended token as it is with no token")
{
   SignIns f;
   auto&   t = f.t;
   const auto alices = t.login(f.alice, f.getUser);
   const auto bobs   = t.login(f.bob, f.getUser);
   const auto none   = f.who();
   CHECK(none == "200 null");
   // (the cookie is read, and the header: with a good token each is alice)
   CHECK(f.who({sessionCookie(alices)}) == "200 \"alice\"");
   CHECK(f.who({bearer(alices)}) == "200 \"alice\"");

   f.moveNumber(f.alice);

   CHECK(f.who({sessionCookie(alices)}) == none);
   CHECK(f.who({bearer(alices)}) == none);
   // The ended token in the header, and bob's good one in the cookie:
   // the first is passed over and the request is bob's
   CHECK(f.who({bearer(alices), sessionCookie(bobs)}) == "200 \"bob\"");
}

// (viii) A SERVICE OF THE NODE ITSELF HAS NO ACCOUNT, AND ITS TOKEN IS A
// SESSION. x-admin signs the node's admin in with a token it has
// r-transact make for it (`login`). x-admin has no row in the accounts
// service (a name that begins `x-` is given none), so its token carries
// no number, and no row with no number is a session.
//
// This case passes before the rule and after it. It fails where the rule
// is written as "a token must carry a number".
TEST_CASE("A service of the node, which has no account, is a session by the token made for it")
{
   SignIns f;
   auto&   t = f.t;
   const AccountNumber admin{"x-admin"};
   REQUIRE(!storedAuthSequence(t, admin).has_value());
   const auto token = tokenMadeFor(t, admin);
   CHECK(whom(lookup(t, {bearer(token)})) == "x-admin");

   // What the token is for: the chain's admin routes take it from a
   // caller that is no admin by its connection
   const HttpHeader remote{"X-Forwarded-For", "203.0.113.9"};
   auto             stats = [&](std::vector<HttpHeader> headers)
   {
      return static_cast<int>(t.http(HttpRequest{.host    = "transact.psibase.io",
                                                 .method  = "GET",
                                                 .target  = "/stats",
                                                 .headers = std::move(headers)})
                                  .status);
   };
   CHECK(stats({remote}) == 401);
   CHECK(stats({remote, bearer(token)}) == 200);

   // Other accounts' numbers move: nothing of this token's
   f.moveNumber(f.alice);
   CHECK(whom(lookup(t, {bearer(token)})) == "x-admin");
}

// THE NODE'S TOKEN KEY IS ANSWERED ON THE NODE'S OWN ADMIN CONNECTION AND
// TO NOBODY ELSE. `GET /jwt_key` answers the key that signs every sign-in
// token of the node, and a session never gets the key that makes
// sessions. So the route asks one thing, whether the request came on the
// node's own admin connection, and never who is signed in: the token of
// an account that is appointed an administrator of the node is refused,
// and so is the token of the admin service itself, though each is an
// admin's where a route goes by who is signed in (`/stats`).
//
// No answer of the route names an origin that may read it: no page is
// meant to.
//
// WRITTEN, NOT BUILT OR RUN.
TEST_CASE("The node's token key is answered on the node's own admin connection only, never to a "
          "session")
{
   SignIns f;
   auto&   t = f.t;
   // A caller that is no admin by its connection
   const HttpHeader remote{"X-Forwarded-For", "203.0.113.9"};
   const HttpHeader fromSupervisor{"Origin", "https://supervisor.psibase.io"};
   const HttpHeader fromAdminPage{"Origin", "https://x-admin.psibase.io"};
   auto             ask = [&](std::string target, std::vector<HttpHeader> headers)
   {
      return t.http(HttpRequest{.host    = "transact.psibase.io",
                                .method  = "GET",
                                .target  = std::move(target),
                                .headers = std::move(headers)});
   };
   auto status = [](const HttpReply& reply) { return static_cast<int>(reply.status); };
   // The origins an answer says may read it, each followed by a space
   auto readers = [](const HttpReply& reply)
   {
      std::string result;
      for (const auto& header : reply.headers)
         if (header.matches("Access-Control-Allow-Origin"))
            result += header.value + " ";
      return result;
   };

   // (c) THE NODE'S OWN ADMIN CONNECTION, which the tester's is: the key,
   // for no origin to read
   const auto own = ask("/jwt_key", {});
   REQUIRE(status(own) == 200);
   const auto key = own.body;
   REQUIRE(key.size() == 16);
   const auto ownForPage = ask("/jwt_key", {fromSupervisor});
   CHECK(status(ownForPage) == 200);
   CHECK(readers(ownForPage) == "");

   // (a) AN ACCOUNT THAT IS APPOINTED AN ADMINISTRATOR OF THE NODE
   const std::string appoint = R"({"account":"alice","admin":true})";
   REQUIRE(status(t.http(HttpRequest{.host        = "x-admin.psibase.io",
                                     .method      = "POST",
                                     .target      = "/admin_accounts",
                                     .contentType = "application/json",
                                     .body = std::vector<char>(appoint.begin(), appoint.end())})) ==
           200);
   const auto alices = t.login(f.alice, f.getUser);
   // (her session is an admin's where a route goes by who is signed in)
   REQUIRE(status(ask("/stats", {remote, bearer(alices)})) == 200);
   const auto toAlice = ask("/jwt_key", {remote, bearer(alices)});
   CHECK(status(toAlice) == 403);
   CHECK(replyText(toAlice) == "Not authorized");
   CHECK(toAlice.body != key);
   CHECK(readers(ask("/jwt_key", {remote, bearer(alices), fromSupervisor})) == "");

   // (b) THE ADMIN SERVICE ITSELF, by the token made for it
   const auto admins = tokenMadeFor(t, AccountNumber{"x-admin"});
   REQUIRE(status(ask("/stats", {remote, bearer(admins)})) == 200);
   const auto toAdmin = ask("/jwt_key", {remote, bearer(admins)});
   CHECK(status(toAdmin) == 403);
   CHECK(replyText(toAdmin) == "Not authorized");
   CHECK(toAdmin.body != key);

   // ONE REFUSAL, WHOEVER ASKS: nobody, and an account that is no
   // administrator, are answered as the two above, for no origin to read
   const auto bobs     = t.login(f.bob, f.getUser);
   const auto toNobody = ask("/jwt_key", {remote, fromAdminPage});
   CHECK(status(toNobody) == 403);
   CHECK(replyText(toNobody) == "Not authorized");
   CHECK(readers(toNobody) == "");
   const auto toBob = ask("/jwt_key", {remote, bearer(bobs)});
   CHECK(status(toBob) == 403);
   CHECK(replyText(toBob) == "Not authorized");

   // THE CONNECTION IS WHAT IS ASKED: on the node's own, a token that the
   // request carries changes nothing
   CHECK(ask("/jwt_key", {bearer(bobs)}).body == key);
}

// (ix) A SERVICE THAT HAS AN ACCOUNT. The token `login` makes for it
// carries the number of the service's own row, read when the token is
// made: it is a session at once, ends when that number moves, and one
// made after is a session again.
//
// Before the rule: the token went on being the service after the move.
TEST_CASE("A token a service with an account had made for itself ends when its account's "
          "number moves")
{
   SignIns f;
   auto&   t     = f.t;
   const auto maker = f.getUser;
   REQUIRE(storedAuthSequence(t, maker).has_value());

   const auto token = tokenMadeFor(t, maker);
   CHECK(whom(lookup(t, {bearer(token)})) == "get-user");

   f.moveNumber(maker);
   CHECK(whom(lookup(t, {bearer(token)})) == "nobody");
   CHECK(whom(lookup(t, {bearer(tokenMadeFor(t, maker))})) == "get-user");
}

// (xi) THE VISITOR COOKIE IS HELD TO THE SAME RULE. `__Secure-VISITOR`
// says who is signed in on a browser, for the record of what was used.
// With a token that has ended it says nobody.
//
// Before the rule: it went on saying alice.
TEST_CASE("The visitor cookie with a token that has ended names nobody")
{
   SignIns f;
   auto&   t = f.t;
   const auto alices = t.login(f.alice, f.getUser);
   const auto bobs   = t.login(f.bob, f.getUser);
   CHECK(lookup(t, {visitorCookie(alices)}).visitor == "alice");

   f.moveNumber(f.alice);

   CHECK(lookup(t, {visitorCookie(alices)}).visitor == "");
   // (bob's number did not move)
   CHECK(lookup(t, {visitorCookie(bobs)}).visitor == "bob");
}

// (xii) A FREEZE. Whatever makes a NEW sign-in refused ends the old ones.
// A frozen account signs nobody in (auth-sig answers no to a sign-in
// under any of its keys), so the freeze ends the sign-ins made before
// it: the kept token is nobody DURING the freeze, and AFTER it, when the
// recovery partner has given the account new keys.
//
// Before auth-sig counted a freeze: the kept token went on being the
// account all through the freeze, while the account could not sign in.
TEST_CASE("A sign-in ends when the account is frozen, and is not back when the account has new "
          "keys")
{
   PartneredHolder f;
   auto&           t = f.t;

   const auto kept = tokenOfSignIn(f.signIn(aliceKeys));
   REQUIRE(f.who({bearer(kept)}) == "200 \"keyholder\"");
   REQUIRE(privateRead(t, {bearer(kept)}) == "200");

   // The owner key freezes the account
   REQUIRE(f.push(f.sig.freeze(), f.ownerKeys));

   // DURING THE FREEZE: no new sign-in, and the kept token is nobody
   f.checkNoSignIn(aliceKeys);
   CHECK(f.who({bearer(kept)}) == "200 null");
   CHECK(privateRead(t, {bearer(kept)}) == "401 Not authorized");

   // AFTER IT: the partner gives the account new keys (the same owner
   // key, and `bobKeys` as the active key)
   REQUIRE(t.from(f.partner)
               .to<AuthSig::AuthSig>()
               .unfreezeWith(f.holder, AuthSig::KeySpec::of(f.ownerKeys.first),
                             AuthSig::KeySpec::of(bobKeys.first))
               .succeeded());
   CHECK(f.who({bearer(kept)}) == "200 null");
   CHECK(privateRead(t, {bearer(kept)}) == "401 Not authorized");
   // A sign-in under the new active key is the account
   const auto fresh = tokenOfSignIn(f.signIn(bobKeys));
   CHECK(f.who({bearer(fresh)}) == "200 \"keyholder\"");
}

// (xiii) A PAUSE. The same rule of thumb: a paused account signs nobody
// in (auth-sig takes one thing while a pause lasts, `freeze` from an
// owner key), so the pause ends the sign-ins made before it, however it
// began: by `pause`, or by the request of a change that replaces no key.
// When the pause is over the same keys sign in again: that is a new
// sign-in, and a token kept from before the pause is not back.
//
// Before auth-sig counted a pause: the kept token went on being the
// account all through the pause, while the account could not sign in.
TEST_CASE("A sign-in ends when the account is paused, and is not back when the pause is over")
{
   PartneredHolder f;
   auto&           t = f.t;

   const auto kept = tokenOfSignIn(f.signIn(aliceKeys));
   REQUIRE(f.who({bearer(kept)}) == "200 \"keyholder\"");
   REQUIRE(privateRead(t, {bearer(kept)}) == "200");

   // BY `pause`, with the owner key
   REQUIRE(f.push(f.sig.pause(), f.ownerKeys));
   f.checkNoSignIn(aliceKeys);
   CHECK(f.who({bearer(kept)}) == "200 null");
   CHECK(privateRead(t, {bearer(kept)}) == "401 Not authorized");

   // The partner ends the pause: the same key signs in again, and the
   // token kept from before the pause is still nobody
   REQUIRE(t.from(f.partner).to<AuthSig::AuthSig>().endPause(f.holder).succeeded());
   const auto second = tokenOfSignIn(f.signIn(aliceKeys));
   CHECK(f.who({bearer(second)}) == "200 \"keyholder\"");
   CHECK(f.who({bearer(kept)}) == "200 null");

   // BY THE REQUEST OF A CHANGE THAT REPLACES NO KEY (here: no recovery
   // partner any more): the account is paused, and the second sign-in
   // ends as the first did
   REQUIRE(f.push(f.sig.requestPartnerChange(std::optional<AccountNumber>{}), f.ownerKeys));
   f.checkNoSignIn(aliceKeys);
   CHECK(f.who({bearer(second)}) == "200 null");
   CHECK(privateRead(t, {bearer(second)}) == "401 Not authorized");
}

// ---------------------------------------------------------------------
// A TOKEN THAT IS PASSED OVER IS SAID SO ON THE ANSWER
// (gofractally/psibase#2817)
// ---------------------------------------------------------------------
//
// A token that is no session is passed over, and the request is answered
// as one that came without it. On a node that serves everybody such an
// answer reads like any other, and whoever holds the token is not told
// that it has ended. So the node says it. A request that CARRIED, as its
// bearer or in the session cookie, a value of the form of this service's
// sign-in token that was not taken as a session is answered with one more
// header, on whatever answer it gets:
//
//    WWW-Authenticate: Bearer error="invalid_token"
//
// No other status, nothing a service is shown or can set, and nothing on
// the answer to a request that carries no token, or a good one. The
// node's own HTTP service (x-http) adds it, last, from what the lookup
// said, and to no answer that a cache may keep.
//
// WRITTEN, NOT BUILT OR RUN. For both testers: the accounts sign in
// without a key, and a token in a state that no sign-in gives is written
// with the node's key, as above.
namespace
{
   // The sign: the header's value
   const std::string passedOver = "Bearer error=\"invalid_token\"";

   HttpHeader anonCookie(const std::string& token)
   {
      return HttpHeader{"Cookie", "__Secure-ANON=" + token};
   }

   // Every value a reply has for a header, in the reply's order
   std::vector<std::string> valuesOf(const HttpReply& reply, std::string_view name)
   {
      std::vector<std::string> result;
      for (const auto& header : reply.headers)
         if (header.matches(name))
            result.push_back(header.value);
      return result;
   }
   // One value and no other: what a header's values are compared with
   std::vector<std::string> only(std::string value)
   {
      return {std::move(value)};
   }
   // What a reply says of a token that was passed over: every
   // `WWW-Authenticate` it carries, and nothing where it carries none
   std::string signOf(const HttpReply& reply)
   {
      std::string result;
      for (const auto& value : valuesOf(reply, "WWW-Authenticate"))
         result += (result.empty() ? "" : " | ") + value;
      return result;
   }
   // All of a reply's headers, in order: for "the answer a request with
   // no token gets, header for header"
   std::string headersOf(const HttpReply& reply)
   {
      std::string result;
      for (const auto& header : reply.headers)
         result += header.name + ": " + header.value + "\n";
      return result;
   }
   std::string statusAndText(const HttpReply& reply)
   {
      return std::to_string(static_cast<int>(reply.status)) + " " + replyText(reply);
   }

   // A GET of `target` on `host` with these headers
   HttpReply fetch(TestChain&              t,
                   const std::string&      host,
                   std::string             target,
                   std::vector<HttpHeader> headers = {})
   {
      return t.http(HttpRequest{.host    = host,
                                .method  = "GET",
                                .target  = std::move(target),
                                .headers = std::move(headers)});
   }
   // The host of the service that says whom a request is for
   const std::string whoHost = "get-user.psibase.io";
}  // namespace

// (a) THE SIGN ITSELF. alice's token ends (her number moves). Carried as
// the bearer, and carried in the session cookie, it is passed over as
// before: the read anybody may make is answered `null`, with 200. And the
// answer says that a token was passed over, is never kept by a cache, and
// lets a page of another origin that the answer admits read the header.
//
// Before the sign: the answer carried none of the three headers.
TEST_CASE("An answer says that the sign-in token the request carried was passed over")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);

   // While the token is a session nothing is said
   for (const auto& carried : {bearer(kept), sessionCookie(kept)})
   {
      INFO("a session, carried as " << carried.name);
      const auto reply = fetch(t, whoHost, "/", {carried});
      REQUIRE(statusAndText(reply) == "200 \"alice\"");
      CHECK(signOf(reply) == "");
      CHECK(valuesOf(reply, "Cache-Control").empty());
      CHECK(valuesOf(reply, "Access-Control-Expose-Headers").empty());
   }

   f.moveNumber(f.alice);

   for (const auto& carried : {bearer(kept), sessionCookie(kept)})
   {
      INFO("ended, carried as " << carried.name);
      const auto reply = fetch(t, whoHost, "/", {carried});
      // Answered as a request with no token is
      CHECK(statusAndText(reply) == "200 null");
      // ... and told
      CHECK(signOf(reply) == passedOver);
      CHECK(valuesOf(reply, "Cache-Control") == only("no-store"));
      CHECK(valuesOf(reply, "Access-Control-Expose-Headers") == only("WWW-Authenticate"));
   }
}

// THE SAME AT A CHANGE OF THE CODE THE ACCOUNT RUNS. alice is signed in
// and is given code, her first: `setcode` tells the accounts service of every
// change of an account's code, and the number of her row moves by one. Her
// token from before is no session: the read only a signed-in account may
// make is refused, and the answer to the read anybody may make says that
// a token was passed over. bob's sign-in goes on. A sign-in made now is a
// session, and stays one when alice sends the code she runs already,
// which is no change. Other code ends that one, and the removal of her
// code ends the one made after it.
//
// Fails where a change of code does not move the number (a form of the
// accounts service or of `setcode` that does not have the rule): the
// token from before is a session after it.
//
// WRITTEN, NOT BUILT OR RUN. For both testers: the accounts sign in
// without a key.
TEST_CASE("A sign-in ends when the code the account runs is changed, and the answer says so")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   const auto bobs = t.login(f.bob, f.getUser);
   REQUIRE(f.who({bearer(kept)}) == "200 \"alice\"");
   REQUIRE(privateRead(t, {bearer(kept)}) == "200");
   REQUIRE(f.who({bearer(bobs)}) == "200 \"bob\"");

   // (two modules of the tests: other bytes, and so other code)
   const auto first = notCompressed(readWholeFile("GetUser.wasm"));
   const auto other = notCompressed(readWholeFile("CheckerStub.wasm"));
   REQUIRE(first.code != other.code);
   auto setCode = [&](std::uint32_t inflatedSize, const std::vector<char>& code)
   {
      return t.from(f.alice)
          .to<SetCode>()
          .setCode(f.alice, 0, 0, inflatedSize, code)
          .succeeded();
   };
   const auto before = storedAuthSequence(t, f.alice);
   REQUIRE(before.has_value());

   // Her first code
   REQUIRE(setCode(first.inflatedSize, first.code));
   REQUIRE(storedAuthSequence(t, f.alice) == std::optional{*before + 1});
   // The token from before is no session ...
   CHECK(f.who({bearer(kept)}) == "200 null");
   CHECK(privateRead(t, {bearer(kept)}) == "401 Not authorized");
   // ... and whoever carries it is told, as the bearer and in the cookie
   for (const auto& carried : {bearer(kept), sessionCookie(kept)})
   {
      INFO("ended, carried as " << carried.name);
      const auto reply = fetch(t, whoHost, "/", {carried});
      CHECK(statusAndText(reply) == "200 null");
      CHECK(signOf(reply) == passedOver);
   }
   // No other account's sign-in ends
   CHECK(f.who({bearer(bobs)}) == "200 \"bob\"");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(bobs)})) == "");

   // A sign-in made now is a session. The code alice runs already, sent
   // again, is no change: the number stays, and so does the session.
   const auto fresh = t.login(f.alice, f.getUser);
   CHECK(f.who({bearer(fresh)}) == "200 \"alice\"");
   REQUIRE(setCode(first.inflatedSize, first.code));
   CHECK(storedAuthSequence(t, f.alice) == std::optional{*before + 1});
   CHECK(f.who({bearer(fresh)}) == "200 \"alice\"");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(fresh)})) == "");

   // Other code ends it
   REQUIRE(setCode(other.inflatedSize, other.code));
   CHECK(storedAuthSequence(t, f.alice) == std::optional{*before + 2});
   CHECK(f.who({bearer(fresh)}) == "200 null");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(fresh)})) == passedOver);

   // ... and so does the removal of her code, for the one made after
   const auto last = t.login(f.alice, f.getUser);
   REQUIRE(f.who({bearer(last)}) == "200 \"alice\"");
   REQUIRE(setCode(0, std::vector<char>{}));
   CHECK(storedAuthSequence(t, f.alice) == std::optional{*before + 3});
   CHECK(f.who({bearer(last)}) == "200 null");
   CHECK(privateRead(t, {bearer(last)}) == "401 Not authorized");
}

// (b) NOTHING IS SAID WHERE NOTHING WAS PASSED OVER: to a request with no
// token; to one with a good token, an account's or a guest's; to a
// browser nobody is signed in on, whose cookie (`__Secure-ANON`) is no
// sign-in and is never spoken of, in time or expired.
//
// This case passes before the sign and after it. It fails where the sign
// is given to every request that carries a credential.
TEST_CASE("Nothing is said to a request that carries no token, a good token, or the id of a "
          "browser nobody is signed in on")
{
   SignIns f;
   auto&   t   = f.t;
   const auto key = tokenKey(t);
   const auto exp = tenMinutesOn();

   CHECK(signOf(fetch(t, whoHost, "/")) == "");

   const auto alices = t.login(f.alice, f.getUser);
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(alices)})) == "");
   CHECK(signOf(fetch(t, whoHost, "/", {sessionCookie(alices)})) == "");

   // A guest's token, as r-transact writes one: no account, the guest's id
   const auto guests = encodeJWT(
       key, TokenWithNumber{.aud = "psibase.io", .exp = exp, .gst = "guest-1", .jti = "1"});
   REQUIRE(lookup(t, {bearer(guests)}).guest == "guest-1");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(guests)})) == "");
   CHECK(signOf(fetch(t, whoHost, "/", {sessionCookie(guests)})) == "");

   // The id of a browser nobody is signed in on: in time, and expired
   const std::string id(32, 'a');
   const auto anon = encodeJWT(key, TokenWithNumber{.aud = "psibase.io", .exp = exp, .anon = id});
   REQUIRE(lookup(t, {anonCookie(anon)}).anon == id);
   CHECK(signOf(fetch(t, whoHost, "/", {anonCookie(anon)})) == "");
   const auto oldAnon =
       encodeJWT(key, TokenWithNumber{.aud = "psibase.io", .exp = exp - 1200, .anon = id});
   REQUIRE(lookup(t, {anonCookie(oldAnon)}).anon == "");
   CHECK(signOf(fetch(t, whoHost, "/", {anonCookie(oldAnon)})) == "");
}

// (c) EXPIRED, GIVEN UP, MADE FOR ANOTHER NAME. A token of this node's
// that is no session for any other reason is said in the same way: one
// whose time has run out, one its holder gave up (`POST /logout`), one
// made for another host name than the one asked. To the holder each of
// them means one thing: sign in again.
//
// Before the sign: none of them was said.
TEST_CASE("An expired token, a token given up and a token for another name are said to have "
          "been passed over")
{
   SignIns f;
   auto&   t   = f.t;
   const auto key = tokenKey(t);
   const auto exp = tenMinutesOn();
   REQUIRE(storedAuthSequence(t, f.alice) == std::optional<std::uint64_t>{0});
   auto written = [&](std::string aud, std::int64_t until, std::string id)
   {
      return encodeJWT(key, TokenWithNumber{.sub     = f.alice,
                                            .aud     = std::move(aud),
                                            .exp     = until,
                                            .jti     = std::move(id),
                                            .authSeq = std::uint64_t{0}});
   };
   auto saidOf = [&](const std::string& token)
   {
      const auto reply = fetch(t, whoHost, "/", {bearer(token)});
      CHECK(statusAndText(reply) == "200 null");
      return signOf(reply);
   };

   // (for this name and in time, such a token is alice, and nothing is
   // said: what ends each one below is the one thing that differs)
   {
      const auto reply = fetch(t, whoHost, "/", {bearer(written("psibase.io", exp, "1"))});
      REQUIRE(statusAndText(reply) == "200 \"alice\"");
      CHECK(signOf(reply) == "");
   }
   CHECK(saidOf(written("psibase.io", exp - 1200, "2")) == passedOver);
   CHECK(saidOf(written("elsewhere.example", exp, "3")) == passedOver);

   // Given up
   const auto kept = t.login(f.alice, f.getUser);
   REQUIRE(f.who({bearer(kept)}) == "200 \"alice\"");
   const auto givingUp = t.http(HttpRequest{.host    = "transact.psibase.io",
                                            .method  = "POST",
                                            .target  = "/logout",
                                            .headers = {bearer(kept)}});
   REQUIRE(static_cast<int>(givingUp.status) == 200);
   // (the answer to the request that gave it up says nothing: the token
   // was a session when the request came)
   CHECK(signOf(givingUp) == "");
   CHECK(saidOf(kept) == passedOver);
}

// (d) WHAT IS NO TOKEN OF THIS SERVICE IS NOT SPOKEN OF, AND A TOKEN MADE
// UNDER ANOTHER KEY IS. Other services of the node take a bearer of
// their own (the file store's is hex, the admin's begins `padm.`), and a
// request may carry anything at all. The sign is for a value that has
// the FORM of this service's token: three parts, this service's header,
// and a payload that reads as this service's token data. Such a value
// that this node's key did not sign is passed over and said. Each node
// signs with a key of its own, so where several nodes answer for one
// network name a token that one of them made is no session at the next
// (gofractally/psibase#3382), and its holder has to sign in again too.
//
// The first half passes before the sign and after it; it fails where the
// sign is given to every bearer that is no session. The second half:
// before the sign, nothing was said.
TEST_CASE("Only a value of the form of a sign-in token is said to have been passed over, "
          "whichever key signed it")
{
   SignIns f;
   auto&   t   = f.t;
   const auto key = tokenKey(t);
   const std::vector<char> another(key.size(), 'k');
   REQUIRE(another != key);

   // NOT OF THE FORM: nobody, and nothing said
   const std::string notTokens[] = {
       "abc.def.ghi",
       // (what the file store takes: hex)
       std::string(64, 'a'),
       // (what the admin's sign-in gives begins so)
       "padm.0123456789abcdef",
       // Three parts and this service's header, signed by this node: the
       // payload is not token data
       encodeJWT(key, R"({"sub":"alice"})"),
       // ... and signed by another key
       encodeJWT(another, R"({"hello":"world"})"),
   };
   for (const auto& value : notTokens)
   {
      for (const auto& carried : {bearer(value), sessionCookie(value)})
      {
         INFO(carried.name << ": " << carried.value);
         const auto reply = fetch(t, whoHost, "/", {carried});
         CHECK(statusAndText(reply) == "200 null");
         CHECK(signOf(reply) == "");
      }
   }

   // OF THE FORM, UNDER ANOTHER KEY: nobody, and said
   REQUIRE(storedAuthSequence(t, f.alice) == std::optional<std::uint64_t>{0});
   const TokenWithNumber alices{.sub     = f.alice,
                                .aud     = "psibase.io",
                                .exp     = tenMinutesOn(),
                                .jti     = "1",
                                .authSeq = std::uint64_t{0}};
   // (under this node's key it is alice: the key is all that differs)
   REQUIRE(f.who({bearer(encodeJWT(key, alices))}) == "200 \"alice\"");
   const auto foreign = encodeJWT(another, alices);
   for (const auto& carried : {bearer(foreign), sessionCookie(foreign)})
   {
      INFO(carried.name);
      const auto reply = fetch(t, whoHost, "/", {carried});
      CHECK(statusAndText(reply) == "200 null");
      CHECK(signOf(reply) == passedOver);
   }
   // (a read that needs a sign-in is refused it, as before)
   CHECK(privateRead(t, {bearer(foreign)}) == "401 Not authorized");
   // The form without the number, which older tokens have, is the form too
   const auto older = encodeJWT(another, TokenWithoutNumber{.sub = f.alice,
                                                            .aud = "psibase.io",
                                                            .exp = tenMinutesOn(),
                                                            .jti = "2"});
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(older)})) == passedOver);
}

// (e) THE VISITOR COOKIE IS NOT SPOKEN OF. `__Secure-VISITOR` says whom
// to bill; nothing renews it, and the next sign-in replaces it. A token
// that has ended there is passed over and nothing is said, alone and
// beside a good session.
//
// Passes before the sign and after it; fails where the sign is given for
// the visitor cookie.
TEST_CASE("Nothing is said of a visitor cookie whose token has ended")
{
   SignIns f;
   auto&   t      = f.t;
   const auto alices = t.login(f.alice, f.getUser);
   const auto bobs   = t.login(f.bob, f.getUser);
   f.moveNumber(f.alice);
   REQUIRE(lookup(t, {visitorCookie(alices)}).visitor == "");

   CHECK(signOf(fetch(t, whoHost, "/", {visitorCookie(alices)})) == "");
   // Beside bob's good session: bob, and nothing said
   const auto reply = fetch(t, whoHost, "/", {bearer(bobs), visitorCookie(alices)});
   CHECK(statusAndText(reply) == "200 \"bob\"");
   CHECK(signOf(reply) == "");
}

// (f) AN ENDED TOKEN BESIDE A GOOD ONE. The bearer is looked at first. An
// ended bearer is passed over, the good cookie answers, and the bearer's
// holder is told. A good bearer answers at once and the cookie is not
// looked at: nothing is said of a cookie that nobody read.
//
// Before the sign: the first answer said nothing. The second passes
// before and after; it fails where the cookie is read behind a good
// bearer.
TEST_CASE("An ended bearer beside a good cookie is said; a cookie behind a good bearer is not "
          "looked at")
{
   SignIns f;
   auto&   t      = f.t;
   const auto alices = t.login(f.alice, f.getUser);
   const auto bobs   = t.login(f.bob, f.getUser);
   f.moveNumber(f.alice);
   {
      const auto reply = fetch(t, whoHost, "/", {bearer(alices), sessionCookie(bobs)});
      CHECK(statusAndText(reply) == "200 \"bob\"");
      CHECK(signOf(reply) == passedOver);
   }
   {
      const auto reply = fetch(t, whoHost, "/", {bearer(bobs), sessionCookie(alices)});
      CHECK(statusAndText(reply) == "200 \"bob\"");
      CHECK(signOf(reply) == "");
   }
}

// (g) A COOKIE ON A REQUEST THAT NAMES ANOTHER ORIGIN IS NOT THE VISITOR
// SPEAKING, AND NOTHING IS SAID OF IT. A browser sends a host's cookie
// with what a page of another origin asks of that host. A good cookie
// there names nobody (HttpServerRequest.hpp, `sessionUser`), and an ended
// one is not spoken of: the answer would tell the asking page that this
// browser was signed in here. A bearer was attached by the caller itself
// and is said wherever the request comes from; so is a cookie on a
// request of the host's own page.
//
// The line for the cookie from another origin passes before the sign and
// after it; it fails where the sign is given for a cookie whatever
// origin the request names. The other two: before the sign, nothing was
// said.
TEST_CASE("Nothing is said of an ended cookie on a request that names another origin")
{
   SignIns f;
   auto&   t = f.t;
   const HttpHeader fromSupervisor{"Origin", "https://supervisor.psibase.io"};
   const HttpHeader fromOwnPage{"Origin", "https://" + whoHost};
   const auto       alices = t.login(f.alice, f.getUser);
   // (a good cookie there is nobody; a good bearer is alice)
   REQUIRE(statusAndText(fetch(t, whoHost, "/", {sessionCookie(alices), fromSupervisor})) ==
           "200 null");
   REQUIRE(statusAndText(fetch(t, whoHost, "/", {bearer(alices), fromSupervisor})) ==
           "200 \"alice\"");
   REQUIRE(statusAndText(fetch(t, whoHost, "/", {sessionCookie(alices), fromOwnPage})) ==
           "200 \"alice\"");

   f.moveNumber(f.alice);

   CHECK(signOf(fetch(t, whoHost, "/", {sessionCookie(alices), fromSupervisor})) == "");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(alices), fromSupervisor})) == passedOver);
   CHECK(signOf(fetch(t, whoHost, "/", {sessionCookie(alices), fromOwnPage})) == passedOver);
}

// (h) A PUSHED TRANSACTION. A push needs no sign-in, and one that carries
// an ended token is taken as before. Its answer says that the token was
// passed over: the answer that comes at once (`wait_for=none`), and the
// answer that is kept back until the block has ended (`wait_for=block`),
// which is sent by another run than the one that read the token.
//
// Before the sign: neither said anything.
TEST_CASE("The answer to a pushed transaction says that the token it carried was passed over, "
          "at once and when it is kept back")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   f.moveNumber(f.alice);

   auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto creating = [&](AccountNumber name)
   {
      return t.signTransaction(t.makeTransaction(
          {accounts.newAccount(name, AuthAny::service, NewAccountMode::requireNew)}, 10));
   };
   auto push = [&](std::string_view level, AccountNumber name, std::vector<HttpHeader> headers)
   {
      return t.asyncHttp(
          HttpRequest{.host        = "transact.psibase.io",
                      .method      = "POST",
                      .target      = "/push_transaction?wait_for=" + std::string{level},
                      .contentType = "application/octet-stream",
                      .headers     = std::move(headers),
                      .body        = psio::to_pssz(creating(name))});
   };
   // The answer of a push that waits for its block
   auto keptBack = [&](AccountNumber name, std::vector<HttpHeader> headers)
   {
      auto waiting = push("block", name, std::move(headers));
      REQUIRE(!waiting.poll());
      t.finishBlock();
      auto reply = waiting.poll();
      REQUIRE(reply.has_value());
      REQUIRE(reply->status == HttpStatus::ok);
      return std::move(*reply);
   };

   // AT ONCE
   {
      auto reply = push("none", "carol"_a, {bearer(kept)}).get();
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(signOf(reply) == passedOver);
   }
   // KEPT BACK
   CHECK(signOf(keptBack("dave"_a, {bearer(kept)})) == passedOver);

   // (a push with no token is answered without the sign, both ways)
   CHECK(signOf(push("none", "erin"_a, {}).get()) == "");
   CHECK(signOf(keptBack("frank"_a, {})) == "");
}

// (i) THE SIGN IS ON NO ANSWER A CACHE MAY KEEP. An answer that says a
// token was passed over is this request's alone. So the sign is left off
// an answer that is not new (304), an answer that carries what a kept
// copy is checked by (`ETag`), and an answer whose `Cache-Control` does
// not forbid keeping it. Where an answer says nothing about keeping
// (case (a)), the sign comes with `Cache-Control: no-store`; an answer
// that forbids keeping already gets the sign and no second
// `Cache-Control`.
//
// An answer that gets no sign is the answer a request with no token
// gets, header for header. Each line of the rule has a path of its own
// at the service that answers here (GetUser.cpp), and a file of a site
// is asked for as any page asks for one.
//
// The three paths and the file pass before the sign and after it: each
// path fails where its line of the rule is missing. The last answer:
// before the sign, nothing was said.
//
// SEVERAL `Cache-Control` HEADERS ON ONE ANSWER. A client is sent one
// value of a header's name, the last the answer has (both node programs
// write an answer's headers one name at a time and keep the last). So the
// rule goes by the last: an answer whose first says `no-store` and whose
// last says `max-age=60` reaches the client as one a cache may keep, and
// gets no sign; the other way round it gets the sign. Before the rule
// went by the last, `no-store` in any of them was enough: the first of
// the two answers got the sign. The second passes before and after, and
// fails where the rule goes by the first.
//
// A WORD INSIDE A QUOTED STRING IS NO DIRECTIVE. `Cache-Control` is a list
// whose members are parted by commas, and a member may carry a quoted
// string with commas of its own. `public, max-age=60, ext="a, no-store,
// b"` has three members and none of them is `no-store`: a cache may keep
// that answer, so it gets no sign. Before the list was read with its
// quoted strings stepped over, it was cut at every comma, the piece
// ` no-store` counted, and the answer got the sign.
TEST_CASE("No answer that a cache may keep says that a token was passed over")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   f.moveNumber(f.alice);

   // The answer with the ended token is the answer with no token
   auto leftAlone = [&](const std::string& host, const std::string& target)
   {
      INFO(host << target);
      const auto without = fetch(t, host, target);
      const auto with    = fetch(t, host, target, {bearer(kept)});
      CHECK(signOf(with) == "");
      CHECK(headersOf(with) == headersOf(without));
      CHECK(static_cast<int>(with.status) == static_cast<int>(without.status));
      return without;
   };
   // (each path answers with what its line of the rule goes by)
   CHECK(valuesOf(leftAlone(whoHost, "/kept"), "Cache-Control") == only("max-age=60"));
   CHECK(valuesOf(leftAlone(whoHost, "/tagged"), "ETag") == only("\"1\""));
   CHECK(static_cast<int>(leftAlone(whoHost, "/unchanged").status) == 304);

   // A file of alice's site
   REQUIRE(t.from(f.alice)
               .to<Sites>()
               .storeSys("/hello.txt", "text/plain", std::nullopt, std::vector<char>{'h', 'i'})
               .succeeded());
   {
      const auto file = leftAlone("alice.psibase.io", "/hello.txt");
      REQUIRE(static_cast<int>(file.status) == 200);
      CHECK(replyText(file) == "hi");
      CHECK(valuesOf(file, "ETag").size() == 1);
   }

   // An answer that forbids keeping: the sign, and the one `Cache-Control`
   // it had
   {
      REQUIRE(valuesOf(fetch(t, whoHost, "/not-kept"), "Cache-Control") == only("no-store"));
      const auto reply = fetch(t, whoHost, "/not-kept", {bearer(kept)});
      CHECK(signOf(reply) == passedOver);
      CHECK(valuesOf(reply, "Cache-Control") == only("no-store"));
   }

   // Two `Cache-Control` headers: the last is the one a client is sent,
   // and the one the rule goes by. Kept by the last: no sign.
   CHECK(valuesOf(leftAlone(whoHost, "/kept-by-the-last"), "Cache-Control") ==
         std::vector<std::string>{"no-store", "max-age=60"});
   // `no-store` only inside a quoted string: kept, so no sign
   CHECK(valuesOf(leftAlone(whoHost, "/kept-with-a-quoted-word"), "Cache-Control") ==
         only("public, max-age=60, ext=\"a, no-store, b\""));
   // Not kept by the last: the sign, and the two headers as they were
   {
      const auto reply = fetch(t, whoHost, "/not-kept-by-the-last", {bearer(kept)});
      CHECK(signOf(reply) == passedOver);
      CHECK(valuesOf(reply, "Cache-Control") == std::vector<std::string>{"max-age=60", "no-store"});
   }
}

// (j) THE HEADER'S NAME JOINS WHAT AN ANSWER ALREADY LETS ANOTHER ORIGIN
// READ. A page of another origin reads only the headers an answer names
// in `Access-Control-Expose-Headers`. Where an answer names some, the
// sign's name is added to them; an answer with no sign is left as it is.
//
// Before the sign: the answer named its own header only.
TEST_CASE("The sign's name is added to the headers an answer lets another origin read")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   f.moveNumber(f.alice);

   CHECK(valuesOf(fetch(t, whoHost, "/exposes"), "Access-Control-Expose-Headers") ==
         only("Psibase-Site-Version"));
   const auto reply = fetch(t, whoHost, "/exposes", {bearer(kept)});
   CHECK(signOf(reply) == passedOver);
   CHECK(valuesOf(reply, "Access-Control-Expose-Headers") ==
         only("Psibase-Site-Version, WWW-Authenticate"));
}

// (k) NO SERVICE CAN SAY IT. A service of the chain that sets the header
// itself is refused by the chain's HTTP service, which lets a service set
// the headers of a list and no other: the request fails, and no answer
// of the service's is sent.
//
// Passes before the sign and after it; fails where `WWW-Authenticate` is
// put on that list.
TEST_CASE("A service that sets the sign itself is refused")
{
   SignIns f;
   auto&   t     = f.t;
   const auto reply = fetch(t, whoHost, "/sets-the-sign");
   INFO(replyText(reply));
   CHECK(static_cast<int>(reply.status) == 500);
   CHECK(replyText(reply).find("attempted to set http header WWW-Authenticate") !=
         std::string::npos);
   CHECK(signOf(reply) == "");
}

// (l) A READ THAT NEEDS A SIGN-IN. With an ended token it is refused as
// it is with no token, 401 in the same words. The refusal of the ended
// token says that a token was passed over: "sign in again", where the
// other says "this needs a sign-in".
//
// Before the sign: the two refusals were the same, header for header.
TEST_CASE("A read that needs a sign-in is refused an ended token as it is refused no token, "
          "and says that the token was passed over")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   auto       ask  = [&](std::vector<HttpHeader> headers)
   {
      headers.push_back(HttpHeader{"Accept", "application/octet-stream"});
      return t.http(HttpRequest{.host        = "transact.psibase.io",
                                .method      = "POST",
                                .target      = "/tx_proof",
                                .contentType = "application/octet-stream",
                                .headers     = std::move(headers),
                                .body        = psio::to_pssz(TxProofQuery{})});
   };
   REQUIRE(static_cast<int>(ask({bearer(kept)}).status) == 200);
   const auto none = ask({});
   REQUIRE(statusAndText(none) == "401 Not authorized");
   CHECK(signOf(none) == "");

   f.moveNumber(f.alice);

   const auto ended = ask({bearer(kept)});
   CHECK(statusAndText(ended) == "401 Not authorized");
   CHECK(signOf(ended) == passedOver);
}

// (m) ON A HOST THAT A SERVICE OF THE NODE ITSELF ANSWERS, AND ON AN
// ANSWER OF THE NODE'S HTTP SERVICE'S OWN. The chain's HTTP service sees
// neither request. Both answers leave through the service that adds the
// sign: a node-local service's reply (here x-http's own route that says
// whether visitors must sign in, asked over the tester's connection,
// which is an admin's), and the 404 x-http gives for a path under
// `/native/` that is none of the node's.
//
// Before the sign: neither said anything.
TEST_CASE("The answers of the node's own services say that a token was passed over, too")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   f.moveNumber(f.alice);
   {
      const auto without = fetch(t, "x-http.psibase.io", "/identity_gate");
      INFO(replyText(without));
      REQUIRE(static_cast<int>(without.status) == 200);
      CHECK(signOf(without) == "");
      const auto with = fetch(t, "x-http.psibase.io", "/identity_gate", {bearer(kept)});
      CHECK(statusAndText(with) == statusAndText(without));
      CHECK(signOf(with) == passedOver);
   }
   {
      const auto without = fetch(t, "psibase.io", "/native/nothing-of-the-nodes");
      REQUIRE(static_cast<int>(without.status) == 404);
      CHECK(signOf(without) == "");
      const auto with = fetch(t, "psibase.io", "/native/nothing-of-the-nodes", {bearer(kept)});
      CHECK(static_cast<int>(with.status) == 404);
      CHECK(signOf(with) == passedOver);
   }
}

// (n) WHERE VISITORS MUST SIGN IN. On a node that answers only whom it
// can bill, a request with an ended token is refused as one with no
// token is: 401, "sign-in required". The refusal of the ended token says
// that a token was passed over, and that header is all that tells the
// holder of an ended sign-in from a visitor who never signed in.
//
// Before the sign: the two refusals were the same, header for header.
TEST_CASE("Where visitors must sign in, the refusal of an ended token says that it was passed "
          "over")
{
   SignIns f;
   auto&   t    = f.t;
   const auto kept = t.login(f.alice, f.getUser);
   const auto bobs = t.login(f.bob, f.getUser);
   f.moveNumber(f.alice);

   // An admin has every visitor sign in (x-http's route; the tester's own
   // connection is an admin's)
   const std::string on = R"({"required":true})";
   REQUIRE(static_cast<int>(t.http(HttpRequest{.host        = "x-http.psibase.io",
                                               .method      = "PUT",
                                               .target      = "/identity_gate",
                                               .contentType = "application/json",
                                               .body = std::vector<char>(on.begin(), on.end())})
                                .status) == 200);

   const std::string refusal = R"(401 {"error":"sign-in required"})";
   const auto        none    = fetch(t, whoHost, "/");
   REQUIRE(statusAndText(none) == refusal);
   CHECK(signOf(none) == "");

   const auto ended = fetch(t, whoHost, "/", {bearer(kept)});
   CHECK(statusAndText(ended) == refusal);
   CHECK(signOf(ended) == passedOver);
   // (the refusal already forbids keeping it: one `Cache-Control`)
   CHECK(valuesOf(ended, "Cache-Control") == only("no-store"));

   // A good token is served, and nothing is said
   const auto good = fetch(t, whoHost, "/", {bearer(bobs)});
   CHECK(statusAndText(good) == "200 \"bob\"");
   CHECK(signOf(good) == "");
}

// (o) A GUEST'S TOKEN AND A CHANGE OF AN ACCOUNT'S KEYS. A guest's token
// names no account: no account's number is compared for it, and a change
// of any account's keys leaves it what it was. A guest signs in
// (`POST /guest-login`), then alice's active key is replaced, which ends
// alice's own sign-in. The guest's token, made before, is taken after
// that at each of the three doors that set a host's session from a token
// given as a VALUE, all from the sign-in page's origin: the entering
// page's post (`/common/enter`), `/common/accept-session` and
// `/common/set-host-cookie`. Each answers 200 and sets the host's session
// cookie to the token. The lookup still names the guest, and nothing is
// said of a token that was passed over, because none was.
//
// Passes before the rule and after it. It fails where a token is a
// session only with the number of an account's row (the third door then
// answers 403, "Not a session of this network", and the lookup names no
// guest), and where the entering page's post or `/common/accept-session`
// takes an account's session only.
//
// WRITTEN, NOT BUILT OR RUN. It passes only on the Rust tester: the
// guest and alice sign in by key (gofractally/psibase#3275).
namespace
{
   // What POST /guest-login answers
   struct GuestSignedIn
   {
      std::string  access_token;
      std::string  token_type;
      std::string  guest;
      std::int64_t exp;
   };
   PSIO_REFLECT(GuestSignedIn,
                attr(access_token, utf8),
                attr(token_type, utf8),
                attr(guest, utf8),
                exp)

   // A POST to one of the doors of `host` that set its session, as the
   // sign-in page's origin sends it
   HttpReply postFromSignInPage(TestChain&         t,
                                const std::string& host,
                                std::string        target,
                                std::string        contentType,
                                const std::string& body)
   {
      return t.http(HttpRequest{.host        = host,
                                .method      = "POST",
                                .target      = std::move(target),
                                .contentType = std::move(contentType),
                                .headers     = {{"Origin", "https://supervisor.psibase.io"}},
                                .body        = std::vector<char>(body.begin(), body.end())});
   }
   // Whether a reply sets the host's session cookie to `token`
   bool setsSessionTo(const HttpReply& reply, const std::string& token)
   {
      const auto cookies = valuesOf(reply, "Set-Cookie");
      return std::ranges::any_of(cookies, [&](const std::string& cookie)
                                 { return cookie.starts_with("__Host-SESSION=" + token + ";"); });
   }
}  // namespace

TEST_CASE("A guest's token made before an account's key is replaced is taken at the three doors "
          "that set a host's session")
{
   KeyHolder f;
   auto&     t = f.t;

   // A guest signs in, under a key no account has
   const auto              guestKeys = newKeys();
   const auto&             spki      = guestKeys.first.data;
   const std::vector<char> key(spki.begin(), spki.end());
   const auto              until   = tenMinutesOn() - 540;
   const auto              message = "psibase guest login\npsibase.io\n" + std::to_string(until);
   const auto              proof   = sign(guestKeys.second, sha256(message.data(), message.size()));
   const auto              signedIn =
       t.post(Transact::service, "/guest-login",
              JsonBody{GuestSignIn{key, until, std::vector<char>(proof.begin(), proof.end())}});
   INFO(replyText(signedIn));
   REQUIRE(static_cast<int>(signedIn.status) == 200);
   const auto guest = psio::from_json<GuestSignedIn>(replyText(signedIn));
   REQUIRE(!guest.guest.empty());
   REQUIRE(lookup(t, {bearer(guest.access_token)}).guest == guest.guest);

   // alice signs in, and her owner key replaces her active key: her own
   // sign-in ends
   const auto alices = f.tokenOf(f.signIn(aliceKeys));
   REQUIRE(f.who({bearer(alices)}) == "200 \"alice\"");
   transactor<AuthSig::AuthSig> sig{f.alice, AuthSig::AuthSig::service};
   REQUIRE(f.push(sig.setActive(AuthSig::KeySpec::of(bobKeys.first)), f.ownerKeys));
   REQUIRE(f.who({bearer(alices)}) == "200 null");

   // The guest's token is what it was: the guest, and nothing said
   CHECK(lookup(t, {bearer(guest.access_token)}).guest == guest.guest);
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(guest.access_token)})) == "");

   // ... and each of the three doors takes it
   const std::string form = "token=" + guest.access_token + "&maxAge=3600&path=%2F";
   {
      const auto reply = postFromSignInPage(t, whoHost, "/common/enter",
                                            "application/x-www-form-urlencoded", form);
      INFO("the entering page's post: " << replyText(reply));
      CHECK(static_cast<int>(reply.status) == 200);
      CHECK(setsSessionTo(reply, guest.access_token));
   }
   {
      const auto reply = postFromSignInPage(t, whoHost, "/common/accept-session",
                                            "application/x-www-form-urlencoded", form);
      INFO("/common/accept-session: " << replyText(reply));
      CHECK(static_cast<int>(reply.status) == 200);
      CHECK(setsSessionTo(reply, guest.access_token));
   }
   {
      const auto reply =
          postFromSignInPage(t, whoHost, "/common/set-host-cookie", "application/json",
                             R"({"name":"SESSION","value":")" + guest.access_token +
                                 R"(","maxAge":3600,"httpOnly":true})");
      INFO("/common/set-host-cookie: " << replyText(reply));
      CHECK(static_cast<int>(reply.status) == 200);
      CHECK(setsSessionTo(reply, guest.access_token));
   }
   // (the third door does judge the token: alice's, which has ended, is
   // refused there in the door's own words)
   {
      const auto reply = postFromSignInPage(
          t, whoHost, "/common/set-host-cookie", "application/json",
          R"({"name":"SESSION","value":")" + alices + R"(","maxAge":3600,"httpOnly":true})");
      CHECK(statusAndText(reply) == "403 Not a session of this network");
      CHECK(!setsSessionTo(reply, alices));
   }
}

// (p) A GUEST'S TOKEN THAT IS NOT TAKEN IS SAID LIKE AN ACCOUNT'S. The
// sign is for any value of the form of this service's token that is no
// session, whomever it names. A guest's token whose time has run out, and
// a guest's token that another key than this node's signed, each carried
// as the bearer on a read anybody may make: the lookup names no guest, the
// request is answered as one with no token is, and the answer says that a
// token was passed over.
//
// A good guest's token is the guest and nothing is said: case (b) holds
// that, and the first lines here say it of this guest, so that what ends
// each token below is the one thing that differs.
//
// Before the sign: nothing was said. It fails where only a token that
// names an account is said to have been passed over.
TEST_CASE("A guest's token that is not taken is said to have been passed over, like an account's")
{
   SignIns                 f;
   auto&                   t   = f.t;
   const auto              key = tokenKey(t);
   const auto              exp = tenMinutesOn();
   const std::vector<char> another(key.size(), 'k');
   REQUIRE(another != key);
   // A guest's token, as r-transact writes one: no account, the guest's id
   auto guests = [&](std::int64_t until, std::string id)
   {
      return TokenWithNumber{
          .aud = "psibase.io", .exp = until, .gst = "guest-1", .jti = std::move(id)};
   };

   // What a request with no token is answered
   const auto nobodys = fetch(t, whoHost, "/");
   REQUIRE(statusAndText(nobodys) == "200 null");
   REQUIRE(signOf(nobodys) == "");

   // In time and under this node's key it is the guest, and nothing is said
   const auto good = encodeJWT(key, guests(exp, "1"));
   REQUIRE(lookup(t, {bearer(good)}).guest == "guest-1");
   CHECK(signOf(fetch(t, whoHost, "/", {bearer(good)})) == "");

   const std::pair<const char*, std::string> ended[] = {
       {"expired", encodeJWT(key, guests(exp - 1200, "2"))},
       {"signed by another key than this node's", encodeJWT(another, guests(exp, "3"))},
   };
   for (const auto& [why, token] : ended)
   {
      INFO(why);
      // No guest any more
      CHECK(lookup(t, {bearer(token)}).guest == "");
      const auto reply = fetch(t, whoHost, "/", {bearer(token)});
      // Answered as a request with no token is
      CHECK(statusAndText(reply) == statusAndText(nobodys));
      // ... and told, as the holder of an account's token is
      CHECK(signOf(reply) == passedOver);
      CHECK(valuesOf(reply, "Cache-Control") == only("no-store"));
   }
}

// THE LAST STEP OF A SIGN-IN LEAVES A VISITOR'S COOKIE THAT STANDS
// (gofractally/psibase#3532).
// `POST /common/accept-session` with `visitorOnly=1` sets the network-wide
// cookie alone, and so replaces the one a browser has. With `ifNoVisitor=1`
// beside it the cookie is set only if the browser has none that stands:
// where one stands the answer is the same, without the cookie. The route
// is not shown the cookie. The chain's HTTP service tells it whether one
// stands, by the lookup its own gate goes by, under a header's name that
// it removes from every request first.
//
// Fails if the cookie is set beside one that stands; if what a request
// says under the header's name reaches the route; or if a cookie that is
// there and names nobody (its sign-in has ended) is taken to stand. The
// first answer is a guard: the route answers so without the field.
//
// A 200 TO THAT FORM MEANS THAT THE BROWSER HAS A VISITOR'S COOKIE THAT
// STANDS once the answer is taken: one stood, or the one just set stands.
// The sign-in page goes on only on a 200. So a form with the field and a
// max age of 0 is refused (it asks for nothing); and where no cookie
// stands the route asks this service, before it sets anything, whether the
// form's token would stand as a visitor's cookie at this host: the lookup
// the gate goes by, of a request that carries that cookie and nothing
// else. A token that names nobody is refused, 401, and nothing is set.
// Where a cookie stands the form's token is not asked about.
//
// 401, and not the 403 that a form from another origin than the sign-in
// page's is answered. That one is as it was, whatever the form's token is:
// where the form came from is asked before its token is.
//
// THE SIGN FOR A TOKEN THAT WAS PASSED OVER (`passedOver`, above) is the
// node's to write and no service's (case (k)). The node writes it for the
// token a request carries as its own session, on whatever answer the
// request gets: so it is on this refusal where the request's own bearer is
// the form's token, which is passed over by the same reading that refuses
// the form; and it is on a 200 of this route as on any other answer. (A
// bearer here, and not the session cookie: this form goes to an app's host
// from the sign-in page's origin, and a cookie that comes with a request
// naming another origin is not spoken of.)
//
// That half fails if a token is set that has a token's form and names
// nobody (its time has run out, its account's number moved, it was given
// up, another key signed it); if a form with a max age of 0 is answered
// 200; if the refusal has the status of the other origin's, or the form's
// token is asked about for a form from another origin; or if the form's
// token is judged where a cookie stands.
//
// WRITTEN, NOT BUILT OR RUN. For both testers: the accounts sign in
// without a key.
namespace
{
   // The origin of the sign-in page, and that of a page of an app
   const std::string signInPage = "https://supervisor.psibase.io";
   const std::string appsPage   = "https://get-user.psibase.io";

   // The form with both fields, from the sign-in page's origin unless
   // another is named, with these headers beside it
   HttpReply visitorIfNone(TestChain&              t,
                           const std::string&      token,
                           std::vector<HttpHeader> headers = {},
                           const std::string&      maxAge  = "600",
                           const std::string&      origin  = signInPage)
   {
      const std::string form =
          "token=" + token + "&maxAge=" + maxAge + "&path=%2F&visitorOnly=1&ifNoVisitor=1";
      headers.push_back({"Origin", origin});
      return t.http(HttpRequest{.host        = whoHost,
                                .method      = "POST",
                                .target      = "/common/accept-session",
                                .contentType = "application/x-www-form-urlencoded",
                                .headers     = std::move(headers),
                                .body        = std::vector<char>(form.begin(), form.end())});
   }
}  // namespace

TEST_CASE("The last step of a sign-in leaves a visitor's cookie that stands, by the node's "
          "own reading of it")
{
   SignIns          f;
   auto&            t      = f.t;
   const auto       alices = t.login(f.alice, f.getUser);
   const auto       bobs   = t.login(f.bob, f.getUser);
   const HttpHeader stands = visitorCookie(bobs);
   REQUIRE(lookup(t, {stands}).visitor == "bob");
   // Whether a reply sets the visitor's cookie, and no other, to this
   // token (the form's) with the form's max age
   auto setsVisitor = [&](const HttpReply& reply, const std::string& token)
   {
      const auto cookies = valuesOf(reply, "Set-Cookie");
      return cookies.size() == 1 && cookies[0].starts_with("__Secure-VISITOR=" + token + ";") &&
             cookies[0].ends_with("; Max-Age=600");
   };

   // No visitor's cookie: it is set
   const auto none = visitorIfNone(t, alices);
   INFO(replyText(none));
   REQUIRE(static_cast<int>(none.status) == 200);
   CHECK(setsVisitor(none, alices));

   // One that stands: the same answer, and nothing is set
   {
      const auto reply = visitorIfNone(t, alices, {stands});
      CHECK(statusAndText(reply) == statusAndText(none));
      CHECK(valuesOf(reply, "Set-Cookie").empty());
   }
   // What a request says under the header's name is not the node's word:
   // "one stands" where there is none, "none stands" beside one that does
   {
      const auto reply = visitorIfNone(t, alices, {{"X-Psibase-Visitor-Stands", "1"}});
      CHECK(statusAndText(reply) == statusAndText(none));
      CHECK(setsVisitor(reply, alices));
   }
   {
      const auto reply = visitorIfNone(t, alices, {stands, {"X-Psibase-Visitor-Stands", "0"}});
      CHECK(statusAndText(reply) == statusAndText(none));
      CHECK(valuesOf(reply, "Set-Cookie").empty());
   }
   // A token that is given up further down: set here, while it stands
   const auto kept = t.login(f.alice, f.getUser);
   CHECK(setsVisitor(visitorIfNone(t, kept), kept));
   CHECK(setsVisitor(visitorIfNone(t, bobs), bobs));

   // A cookie whose sign-in has ended names nobody, and is replaced
   f.moveNumber(f.bob);
   REQUIRE(lookup(t, {stands}).visitor == "");
   {
      const auto reply = visitorIfNone(t, alices, {stands});
      CHECK(statusAndText(reply) == statusAndText(none));
      CHECK(setsVisitor(reply, alices));
   }

   // From here on alice's sign-in is the cookie that stands
   const HttpHeader alicesStands = visitorCookie(alices);
   REQUIRE(lookup(t, {alicesStands}).visitor == "alice");

   // With the field, a max age of 0 asks for nothing: refused, whether or
   // not a cookie stands
   for (const char* maxAge : {"0", "000", ""})
   {
      for (bool standing : {false, true})
      {
         INFO("max age \"" << maxAge << "\"" << (standing ? ", beside a cookie that stands" : ""));
         std::vector<HttpHeader> headers;
         if (standing)
            headers.push_back(alicesStands);
         const auto reply = visitorIfNone(t, alices, headers, maxAge);
         CHECK(statusAndText(reply) == "400 Bad sign-in request");
         CHECK(valuesOf(reply, "Set-Cookie").empty());
      }
   }

   // TOKENS OF A TOKEN'S FORM THAT NAME NOBODY. Written under the node's
   // key, as r-transact writes alice's: in time such a token is set, so
   // what ends each one below is the one thing that differs.
   const auto              key = tokenKey(t);
   const auto              exp = tenMinutesOn();
   const std::vector<char> another(key.size(), 'k');
   REQUIRE(another != key);
   REQUIRE(storedAuthSequence(t, f.alice) == std::optional<std::uint64_t>{0});
   auto written = [&](const std::vector<char>& under, std::int64_t until, std::string id)
   {
      return encodeJWT(under, TokenWithNumber{.sub     = f.alice,
                                              .aud     = "psibase.io",
                                              .exp     = until,
                                              .jti     = std::move(id),
                                              .authSeq = std::uint64_t{0}});
   };
   {
      const auto inTime = written(key, exp, "1");
      CHECK(setsVisitor(visitorIfNone(t, inTime), inTime));
   }
   const auto givingUp = t.http(HttpRequest{.host    = "transact.psibase.io",
                                            .method  = "POST",
                                            .target  = "/logout",
                                            .headers = {bearer(kept)}});
   REQUIRE(static_cast<int>(givingUp.status) == 200);
   const std::pair<const char*, std::string> nobodys[] = {
       {"its time has run out", written(key, exp - 1200, "2")},
       {"its account's number moved", bobs},
       {"given up", kept},
       {"signed by another key than this node's", written(another, exp, "3")},
   };
   // The sign is no part of the refusal: a request whose own bearer was
   // passed over, with a form whose token stands, has the cookie set and
   // is told of its bearer all the same
   {
      const auto reply = visitorIfNone(t, alices, {bearer(bobs)});
      CHECK(statusAndText(reply) == statusAndText(none));
      CHECK(setsVisitor(reply, alices));
      CHECK(signOf(reply) == passedOver);
   }

   // What a form from another origin is answered: 403, and no sign. (No
   // request below this line carries a session of its own unless it says
   // so: a sign on one that carries none could only be the route's.)
   const auto elsewhere = visitorIfNone(t, alices, {}, "600", appsPage);
   REQUIRE(static_cast<int>(elsewhere.status) == 403);
   CHECK(valuesOf(elsewhere, "Set-Cookie").empty());
   CHECK(signOf(elsewhere) == "");
   for (const auto& [why, token] : nobodys)
   {
      INFO(why);
      REQUIRE(lookup(t, {visitorCookie(token)}).visitor == "");
      // No cookie stands: refused, and nothing is set
      {
         const auto reply = visitorIfNone(t, token);
         CHECK(statusAndText(reply) == "401 Not a session of this network");
         CHECK(valuesOf(reply, "Set-Cookie").empty());
         CHECK(valuesOf(reply, "Cache-Control") == only("no-store"));
      }
      // ... and where the request carries the token as its bearer too,
      // the node says on the refusal that it passed the token over
      {
         const auto reply = visitorIfNone(t, token, {bearer(token)});
         CHECK(statusAndText(reply) == "401 Not a session of this network");
         CHECK(signOf(reply) == passedOver);
      }
      // One stands: the form's token is not asked about
      {
         const auto reply = visitorIfNone(t, token, {alicesStands});
         CHECK(statusAndText(reply) == statusAndText(none));
         CHECK(valuesOf(reply, "Set-Cookie").empty());
      }
      // From another origin: as with a good token, and no sign
      {
         const auto reply = visitorIfNone(t, token, {}, "600", appsPage);
         CHECK(statusAndText(reply) == statusAndText(elsewhere));
         CHECK(valuesOf(reply, "Set-Cookie").empty());
         CHECK(signOf(reply) == "");
      }
   }
}

// What a signer reads before it signs (doc/consensus/claims.md, section
// 8): GET /common/tapos/head, one packed record of 67 bytes. The block it
// names is the newest final block, with the id the chain's record of
// recent blocks holds for it; and a transaction built from the answer
// alone, signed over the hash with that id, is applied.
TEST_CASE("The head a signer reads names a block of the record, and what is signed for it is taken")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice", aliceKeys.first);
   for (int i = 0; i < 3; ++i)
      t.startBlock();
   auto reply = t.asyncGet(Transact::service, "/common/tapos/head").get();
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(reply.contentType == "application/octet-stream");
   CHECK(reply.body.size() == 67);
   // A head is never taken from a cache: an old one names a block the
   // chain's record no longer holds
   CHECK(HttpHeader::get(reply.headers, "Cache-Control") ==
         std::optional<std::string_view>{"no-store"});
   REQUIRE(psio::validate_pssz<SigningHead>(reply.body).ok());
   const auto head = psio::from_pssz<SigningHead>(reply.body);

   // The chain as its rows say it
   const auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey()).value();
   REQUIRE(status.head.has_value());
   CHECK(head.headNum == status.head->header.blockNum);
   CHECK(head.headTime == std::chrono::floor<Seconds>(status.head->header.time));
   // The newest final block: the head's commitNum, on this chain at most
   // a block or two behind the head
   const BlockNum finalNum = status.head->header.commitNum;
   REQUIRE(finalNum >= 2);
   REQUIRE(head.headNum - finalNum < 128);
   CHECK(head.isFinal);
   CHECK(head.refBlockNum == finalNum);
   CHECK(head.refBlockIndex == finalNum % 128);
   const auto row = t.kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(finalNum % 128));
   REQUIRE(row.has_value());
   CHECK(head.refBlockId == row->blockId);
   // (an id begins with its block's number, and the block log has the
   // same id for that block)
   for (int i = 0; i < 4; ++i)
      CHECK(head.refBlockId[i] == static_cast<std::uint8_t>(finalNum >> (24 - 8 * i)));
   if (finalNum == head.headNum)
      CHECK(head.refBlockId == status.head->blockId);
   // The default pair, which is the rule's (doc/consensus/claims.md,
   // section 7; gofractally/psibase#3416 for the setup of 100,000 that
   // was answered here)
   CHECK(head.claimGasLimit == 4'294'967'296);
   CHECK(head.claimGasSetup == 1'000'000);

   // A signer that has the answer and nothing else
   auto        accounts = transactor<Accounts>{alice, Accounts::service};
   Transaction trx;
   trx.tapos.expiration    = head.headTime + Seconds{5};
   trx.tapos.refBlockIndex = head.refBlockIndex;
   // (the smallest pattern whose gas covers one setup and one check of a
   // signature: 51,000,000 of 4,294,967,296)
   const auto budget = claim_gas::smallest(head.claimGasLimit, head.claimGasSetup + 50'000'000);
   REQUIRE(budget.has_value());
   trx.tapos.claimBudget = *budget;
   trx.actions           = {accounts.setAuthServ(AuthAny::service)};
   // (the claim names the checker's code by its hash, read from the chain)
   trx.claims = {t.keyClaim(aliceKeys.first.data)};
   SignedTransaction signedTrx;
   signedTrx.transaction = psio::shared_pssz<Transaction>{trx};
   const auto  id        = sha256(signedTrx.transaction.data(), signedTrx.transaction.size());
   std::string bytes     = "psibase:transaction:v1";
   bytes.append(reinterpret_cast<const char*>(head.refBlockId.data()), 32);
   bytes.append(reinterpret_cast<const char*>(id.data()), id.size());
   const auto proof = sign(aliceKeys.second, sha256(bytes.data(), bytes.size()));
   signedTrx.proofs = {{proof.begin(), proof.end()}};
   auto trace       = awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                                PsszBody{std::move(signedTrx)}));
   INFO(trace.error.value_or(""));
   CHECK(!trace.error);
   CHECK(t.from("alice"_a).to<Accounts>().getAuthOf(alice).returnVal() == AuthAny::service);
}

// The deepest path through this service that a node takes: a transaction
// that arrives over HTTP is first run through execTrx, an action, behind the
// dispatcher (a block applies it through the processTransaction export,
// which is shallower), and the sender here is `root`, whose authority is
// delegated: to the producers, whose service is asked.
//
// The service's stack is first in its memory, so running out of it is a trap
// ("out of bounds memory access"). With the default 8 KiB of a service it
// ran out exactly here on a node once Producer and Consensus had each
// gained a member (gofractally/psibase#2399); see CMakeLists.txt of this
// service for its stack.
TEST_CASE("push_transaction: a sender whose authority is delegated to the producers")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{"root"_a, Accounts::service};
   auto             trx =
       t.signTransaction(t.makeTransaction({accounts.setAuthServ(AuthAny::service)}));
   auto trace = awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{std::move(trx)}));
   INFO(trace.error.value_or(""));
   CHECK(!trace.error);
   CHECK(t.from("root"_a).to<Accounts>().getAuthOf("root"_a).returnVal() == AuthAny::service);
}

namespace
{
   // The node's words for a claim whose 32 bytes name nothing the chain
   // holds: the hash of nothing stored, or of what the chain has let go
   // of (doc/consensus/claims-build.md, 3.2, V2 and V3)
   constexpr std::string_view codeNotHeld = "the claim names code this chain does not hold";

   // A key, and the code its claim names
   struct KeyWithCode
   {
      Checksum256 code;
      KeyPair     key;
   };

   // `trx` with one claim for each key that names the code given with it,
   // by its hash; the budget for its proofs as the tester states it; and
   // each key's signature (a key signs what a key signs on the chain:
   // TestChain::hashToSign)
   SignedTransaction signNaming(TestChain& t, Transaction trx, const std::vector<KeyWithCode>& keys)
   {
      for (auto& [code, key] : keys)
         trx.claims.push_back(
             claimBy(code, std::vector<char>(key.first.data.begin(), key.first.data.end())));
      // (handed no key, the tester adds no claim: it states the budget for
      // the claims that are there)
      auto signedTrx = t.signTransaction(std::move(trx));
      auto hash      = t.hashToSign(signedTrx);
      for (auto& [code, key] : keys)
      {
         auto proof = sign(key.second, hash);
         signedTrx.proofs.push_back({proof.begin(), proof.end()});
      }
      return signedTrx;
   }
}  // namespace

// WHAT A NODE DOES WITH A PUSHED TRANSACTION'S CLAIMS. A claim names CODE,
// by its hash (doc/consensus/claims-build.md, 3.2 and H.2): every claim
// below is formed from the hash the chain holds, by the tester
// (`signTransaction` with keys) or by `claimBy`. None names an account.
TEST_CASE("Test push_transaction")
{
   DefaultTestChain t;

   auto httpPush = [&](const SignedTransaction& trx)
   {
      return Result<void>(awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{std::move(trx)})));
   };

   SECTION("No signature")
   {
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto act      = accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew);
      auto trx      = t.signTransaction(t.makeTransaction({std::move(act)}));
      CHECK(httpPush(trx).succeeded());
      CHECK(t.from("alice"_a).to<Accounts>().exists("alice"_a).returnVal() == true);
   }

   SECTION("With signature")
   {
      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto act      = accounts.setAuthServ(AuthAny::service);
      auto trx      = t.signTransaction(t.makeTransaction({std::move(act)}), {aliceKeys});
      SECTION("Valid")
      {
         CHECK(httpPush(trx).succeeded());
         CHECK(t.from("alice"_a).to<Accounts>().getAuthOf(alice).returnVal() == AuthAny::service);
      }
      SECTION("Invalid")
      {
         trx.proofs[0].clear();
         CHECK(httpPush(trx).failed("signature invalid"));
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Invalid final")
      {
         trx.proofs[0].clear();
         auto expiration = trx.transaction->tapos().expiration().unpack();
         auto reply      = t.asyncPost(Transact::service, "/push_transaction?wait_for=final",
                                       PsszBody{std::move(trx)});
         // skip to the transaction expiration
         t.startBlock(expiration);
         t.finishBlock();
         CHECK(Result<void>(awaitTrace(t, reply)).failed("signature invalid"));
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Missing")
      {
         trx.proofs.pop_back();
         auto reply = t.post(Transact::service, "/push_transaction?wait_for=block",
                             PsszBody{std::move(trx)});
         CHECK(reply.status == HttpStatus::internalServerError);
         ownRefusalOf(reply, "proofs and claims must have same size");
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Extra")
      {
         trx.proofs.push_back({});
         auto reply = t.post(Transact::service, "/push_transaction?wait_for=block",
                             PsszBody{std::move(trx)});
         CHECK(reply.status == HttpStatus::internalServerError);
         ownRefusalOf(reply, "proofs and claims must have same size");
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      // WHAT THE KEY SIGNS IS THE HASH WITH THE WHOLE ID OF THE BLOCK THE
      // TRANSACTION NAMES (doc/consensus/claims.md; "Valid" above is the
      // transaction signed so). The same key over anything else is no
      // signature.
      SECTION("Signed over the transaction's id alone")
      {
         const auto id    = sha256(trx.transaction.data(), trx.transaction.size());
         const auto proof = sign(aliceKeys.second, id);
         trx.proofs[0]    = {proof.begin(), proof.end()};
         CHECK(httpPush(trx).failed("signature invalid"));
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Signed for another block whose id ends with the same 4 bytes")
      {
         // (all a transaction said of its block before was those 4 bytes:
         // this signature was taken)
         const std::uint8_t slot  = trx.transaction->tapos().refBlockIndex();
         const auto         named = t.kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(slot));
         REQUIRE(named.has_value());
         auto other = named->blockId;
         other[4] ^= 1;
         REQUIRE(std::equal(other.end() - 4, other.end(), named->blockId.end() - 4));
         const auto id = sha256(trx.transaction.data(), trx.transaction.size());
         std::string bytes = "psibase:transaction:v1";
         bytes.append(reinterpret_cast<const char*>(other.data()), other.size());
         bytes.append(reinterpret_cast<const char*>(id.data()), id.size());
         const auto proof = sign(aliceKeys.second, sha256(bytes.data(), bytes.size()));
         trx.proofs[0]    = {proof.begin(), proof.end()};
         CHECK(httpPush(trx).failed("signature invalid"));
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Signed for the block it names, the hash written out byte by byte")
      {
         const std::uint8_t slot  = trx.transaction->tapos().refBlockIndex();
         const auto         named = t.kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(slot));
         REQUIRE(named.has_value());
         const auto  id    = sha256(trx.transaction.data(), trx.transaction.size());
         std::string bytes = "psibase:transaction:v1";
         bytes.append(reinterpret_cast<const char*>(named->blockId.data()), 32);
         bytes.append(reinterpret_cast<const char*>(id.data()), id.size());
         REQUIRE(bytes.size() == 86);
         const auto proof = sign(aliceKeys.second, sha256(bytes.data(), bytes.size()));
         trx.proofs[0]    = {proof.begin(), proof.end()};
         CHECK(httpPush(trx).succeeded());
         CHECK(t.from("alice"_a).to<Accounts>().getAuthOf(alice).returnVal() == AuthAny::service);
      }
      SECTION("Names a slot that was never written")
      {
         // (index 129 is block 8,192's)
         auto naming                = t.makeTransaction({accounts.setAuthServ(AuthAny::service)});
         naming.tapos.refBlockIndex = 0x81;
         auto signedNaming          = t.signTransaction(naming, {aliceKeys});
         // The chain's own check of its proofs
         CHECK(Result<void>{t.pushTransaction(signedNaming)}.failed(
             "the transaction names a block this chain does not hold"));
         // Pushed to a node: refused before any run is started for it.
         // The first check a push meets is Transact's own of the header
         // (checkFirstAuth), which says it in the node's words.
         auto reply = t.post(Transact::service, "/push_transaction?wait_for=block",
                             PsszBody{std::move(signedNaming)});
         CHECK(reply.status == HttpStatus::internalServerError);
         const std::string body{reply.body.begin(), reply.body.end()};
         INFO(body);
         CHECK(body.find(namesNoBlock) != std::string::npos);
         CHECK(body.find("non-existing") == std::string::npos);
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
   }

   // A CLAIM NAMES STORED CODE, AND THE NODE ASKS NOTHING ELSE OF IT. The
   // rule this replaced: a claim named an ACCOUNT, and an account without
   // the flag `isVerify` was refused (`service account ... cannot be used
   // in verify mode`). No claim is refused so now: no flag of whoever
   // holds the code is read, the code is run, and its answer is the
   // claim's. What is refused is a hash of nothing the chain holds.
   SECTION("A claim names stored code by its hash, whoever holds it")
   {
      // Stored under an account that is no verifier of the chain (no flag,
      // no place in the table of verifiers): code anybody could have
      // uploaded. It answers what a proof of one byte asks for.
      t.addService(CheckerStub::service, "CheckerStub.wasm");
      {
         auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(CheckerStub::service));
         REQUIRE(row.has_value());
         REQUIRE((row->flags & CodeRow::isVerify) == 0);
      }
      const Checksum256       stub = hashOfCode(t, CheckerStub::service);
      const std::vector<char> key(aliceKeys.first.data.begin(), aliceKeys.first.data.end());
      // A transaction that makes alice, with one claim nobody needs: every
      // proof is checked whether or not it is needed.
      auto pushed = [&](Claim claim, std::vector<char> proof)
      {
         auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
         auto trx      = t.makeTransaction(
             {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 5);
         trx.claims.push_back(std::move(claim));
         auto strx = t.signTransaction(std::move(trx));
         strx.proofs.push_back(std::move(proof));
         return httpPush(strx);
      };
      auto made = [&]
      { return t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal(); };

      SECTION("it answers true: the claim is taken")
      {
         CHECK(pushed(claimBy(stub, key), asking(CheckerStub::answersTrue)).succeeded());
         CHECK(made() == true);
      }
      SECTION("it answers false: refused, in the node's words")
      {
         CHECK(pushed(claimBy(stub, key), asking(CheckerStub::answersFalse)).failed(notAccepted));
         CHECK(made() == false);
      }
      SECTION("it aborts: refused, in its own words")
      {
         CHECK(pushed(claimBy(stub, key), asking(CheckerStub::abortsWithText))
                   .failed(CheckerStub::refusal));
         CHECK(made() == false);
      }
      SECTION("a hash that names no code of the chain: refused")
      {
         CHECK(pushed(claimBy(sevens(), key), asking(CheckerStub::answersTrue))
                   .failed(codeNotHeld));
         CHECK(made() == false);
      }
      // (all 32 bytes name it: the stored code's first bytes, with zeros
      // after them, are the hash of nothing)
      SECTION("a hash that only begins like the stored code's: refused")
      {
         Checksum256 lookAlike{};
         for (std::size_t i = 0; i < 8; ++i)
            lookAlike[i] = stub[i];
         REQUIRE(lookAlike != stub);
         CHECK(pushed(claimBy(lookAlike, key), asking(CheckerStub::answersTrue))
                   .failed(codeNotHeld));
         CHECK(made() == false);
      }
   }

   // WHO HOLDS THE CODE A CLAIM NAMES. Stored code is the chain's while
   // anybody holds it: an account that runs it, or a service that holds it
   // without running it (`setcode.holdCode`). Whether a hash names code the
   // chain holds is asked in every check, whatever a node kept of an
   // earlier one (3.2, V1 to V3). Two rules follow, and each section below
   // says which of the two it holds:
   //
   // (a) 3.3: a key service holds the code of the checker it stored a key
   //     with, and never lets go. So a STORED key goes on signing after
   //     the checker's account has removed that code or been given other
   //     code: the transaction SUCCEEDS.
   // (b) Once the LAST holder has let go, the chain has the code no more,
   //     and a claim that names it is REFUSED in the node's words, also
   //     where the node's pre-check of the pushed transaction took it
   //     before. While a claim named an account the words were `service
   //     account has no code` (the account's code removed) and `service
   //     code record is missing` (the stored code removed under it).
   //
   // Whether the chain still has the stored code that a code row names
   auto storedStill = [&](const CodeRow& row)
   {
      return t
          .kvGet<CodeByHashRow>(CodeByHashRow::db,
                                codeByHashKey(row.codeHash, row.vmType, row.vmVersion))
          .has_value();
   };

   // RULE (a). alice's key is stored with auth-sig, which holds the code
   // its record names. After the node's pre-check the checker's account
   // removes its code, or is given other code: the account has let go,
   // the code is stored still, auth-sig takes the claim as before (the hash
   // and the key of its record), and the transaction SUCCEEDS. (The
   // fault: a key service that holds nothing. An install of a checker's
   // package then leaves every stored key unable to sign, also to replace
   // itself; here the transaction would be refused with the node's words
   // for code the chain does not hold.)
   SECTION("A stored key goes on signing after its checker's account lets go of the code (3.3)")
   {
      auto       alice    = t.addAccount("alice", aliceKeys.first);
      auto       accounts = transactor<Accounts>{alice, Accounts::service};
      auto       act      = accounts.setAuthServ(AuthAny::service);
      auto       trx  = t.signTransaction(t.makeTransaction({std::move(act)}, 5), {aliceKeys});
      const auto held = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifysig)).value();

      t.setAutoRun(false);
      auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                               PsszBody{std::move(trx)});
      // The node's pre-check
      while (t.runQueueItem())
      {
      }

      SECTION("the account's code is removed")
      {
         REQUIRE(t.from(verifysig)
                     .to<SetCode>()
                     .setCode(verifysig, 0, 0, 0, std::vector<char>())
                     .succeeded());
      }
      // (The file is another build of the same checker than the one the
      // chain's package carries: other bytes, and so another hash.)
      SECTION("the account is given other code")
      {
         const auto other = notCompressed(readWholeFile(verifierWasm));
         REQUIRE(t.from(verifysig)
                     .to<SetCode>()
                     .setCode(verifysig, 0, 0, other.inflatedSize, other.code)
                     .succeeded());
      }
      t.startBlock();
      // The account holds that code no more, and the chain has it still
      {
         const auto now = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifysig));
         REQUIRE((!now || now->codeHash != held.codeHash));
      }
      REQUIRE(storedStill(held));

      // Now push the transaction
      t.runAll();

      CHECK(Result<void>(awaitTrace(t, reply)).succeeded());
   }
   // RULE (b). The sender's key is stored by no service (her auth service
   // asks for none), so nothing holds the code her claim names but the
   // checker's account; the claim is one nobody needs, and every proof is
   // checked all the same. After the node's pre-check that account
   // removes its code, or is given other code, or the stored code is
   // removed under it: the chain has the code no more, and the
   // transaction is REFUSED, in the same words whichever way the code
   // went. (The fault: a node that goes by what its pre-check found, and
   // takes the transaction.)
   SECTION("The code a claim names is let go of by its last holder after the pre-check: refused")
   {
      auto   alice = t.addAccount("alice");
      Action nop{.sender = alice, .service = AccountNumber{"nop"}};
      auto   trx = t.signTransaction(t.makeTransaction({nop}, 5), {aliceKeys});
      const auto        held  = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifysig)).value();
      const Checksum256 named = hashOfCode(t, verifysig);
      // (the one claim is the tester's for the key: it names that code)
      REQUIRE(trx.transaction->claims().size() == 1);
      REQUIRE(trx.transaction->claims()[0].unpack().verifier == named);

      t.setAutoRun(false);
      auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                               PsszBody{std::move(trx)});
      // The node's pre-check
      while (t.runQueueItem())
      {
      }

      SECTION("its account's code is removed")
      {
         REQUIRE(t.from(verifysig)
                     .to<SetCode>()
                     .setCode(verifysig, 0, 0, 0, std::vector<char>())
                     .succeeded());
         t.startBlock();
      }
      // REPLACED CODE IS OTHER CODE: the account has another hash, and the
      // one the claim names is no longer held. (The file is another build
      // of the same checker than the one the chain's package carries.)
      SECTION("its account's code is replaced: the account has another hash")
      {
         const auto other = notCompressed(readWholeFile(verifierWasm));
         REQUIRE(t.from(verifysig)
                     .to<SetCode>()
                     .setCode(verifysig, 0, 0, other.inflatedSize, other.code)
                     .succeeded());
         t.startBlock();
         REQUIRE(hashOfCode(t, verifysig) != named);
      }
      // (This one whoever holds the code: the row is taken from the chain
      // and no holder is asked.)
      SECTION("the stored code is removed under its account")
      {
         auto removeCode = t.addService("rm-code", "RemoveCode.wasm");
         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(removeCode, RemoveCode::serviceFlags)
                     .succeeded());
         REQUIRE(t.from(removeCode)
                     .to<RemoveCode>()
                     .removeCode(held.codeHash, held.vmType, held.vmVersion)
                     .succeeded());
         t.startBlock();
      }
      // Nothing holds it: the chain has the code no more
      REQUIRE(!storedStill(held));

      // Now push the transaction
      t.runAll();

      CHECK(Result<void>(awaitTrace(t, reply)).failed(codeNotHeld));
   }
   // TWO CLAIMS THAT NAME TWO CODES, AND BOTH RULES IN ONE TRANSACTION.
   // alice's key is stored with auth-sig and names the chain's checker
   // code, which auth-sig therefore holds. bob's key is stored by no
   // service; it is checked by a second code that takes the same
   // signatures: another build of the checker (the chain's own is the
   // build its package carries, the file is the build from the C++
   // source), stored under an account that is no verifier and held by
   // that account alone. One of the two accounts lets go of its code, at
   // any point of the node's pre-check:
   //
   // - the checker's account, RULE (a): the code stays stored for alice's
   //   key, and the transaction SUCCEEDS;
   // - the second account, RULE (b): it was the last holder, and the
   //   transaction is REFUSED in the node's words.
   //
   // (While a claim named an account this was two verify services, and
   // either one removed refused the transaction: `service account has no
   // code`.)
   SECTION("Two claims that name two codes: the code a key service holds stays, the other goes")
   {
      auto         verify2   = t.addService("verify2", verifierWasm);
      const auto   firstRow  = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifysig)).value();
      const auto   secondRow = t.kvGet<CodeRow>(CodeRow::db, codeKey(verify2)).value();
      const Checksum256 first  = hashOfCode(t, verifysig);
      const Checksum256 second = hashOfCode(t, verify2);
      // One code under two accounts would be one hash (the section after
      // the next): this section needs two.
      REQUIRE(first != second);

      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto act      = accounts.setAuthServ(AuthAny::service);
      auto trx      = signNaming(t, t.makeTransaction({std::move(act)}, 5),
                                 {{first, aliceKeys}, {second, bobKeys}});

      t.startBlock();

      t.setAutoRun(false);
      auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                               PsszBody{std::move(trx)});

      // Count items in queue
      std::size_t                       queueSize = 0;
      TableIndex<RunRow, std::uint64_t> runIndex{RunRow::db, psio::encode(psio::key{}, runPrefix()),
                                                 false};
      for (auto _ : runIndex)
      {
         ++queueSize;
      }

      auto n = GENERATE_COPY(range(std::size_t{0}, queueSize + 1));
      // We expect queueSize to be the same every time
      REQUIRE(n <= queueSize);

      INFO(std::format("queue processed: {}/{}", n, queueSize));

      // Verify some signatures
      for (std::size_t i = 0; i < n; ++i)
         t.runQueueItem();

      // If there were more items pushed onto the queue,
      // we need to rethink how to test this.
      if (n == queueSize)
         CHECK(runIndex.empty());

      auto removedService = GENERATE_COPY(verifysig, verify2);
      INFO("removed: " << removedService.str());
      // Its account lets go of one of the two codes
      REQUIRE(t.from(removedService)
                  .to<SetCode>()
                  .setCode(removedService, 0, 0, 0, std::vector<char>())
                  .succeeded());
      t.startBlock();

      // Which rule this pass holds: (a) where the account that let go is
      // the checker's, whose code auth-sig holds for alice's stored key;
      // (b) where it is the second account, the only holder of its code.
      const bool ruleA = removedService == verifysig;
      if (ruleA)
      {
         REQUIRE(storedStill(firstRow));
      }
      else
      {
         REQUIRE(!storedStill(secondRow));
      }

      // Now push the transaction
      t.runAll();

      auto trace = awaitTrace(t, reply);
      if (ruleA)
      {
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      else
      {
         CHECK(Result<void>(std::move(trace)).failed(codeNotHeld));
      }
   }

   // TWO KEYS, ONE CODE: both claims name the checker's code by its hash, as
   // both named its account before. The same transaction pushed again and
   // again while its proofs are being checked: each push is told that it
   // failed.
   SECTION("Duplicate push 2 keys error")
   {
      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto act      = accounts.setAuthServ(AuthAny::service);
      auto trx = t.signTransaction(t.makeTransaction({std::move(act)}, 5), {aliceKeys, bobKeys});
      REQUIRE(trx.transaction->claims().size() == 2);

      // make the signatures invalid
      for (auto& proof : trx.proofs)
         proof.clear();

      t.setAutoRun(false);

      std::vector<AsyncHttpReply> replies;
      std::size_t                 remaining = 8;
      do
      {
         replies.push_back(t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                       PsszBody{trx}));
      } while (t.runQueueItem() && --remaining != 0);

      t.runAll();

      for (auto& reply : replies)
      {
         auto answer = reply.poll<PushReply>();
         REQUIRE(answer.has_value());
         CHECK(answer->outcome == "trial_failed");
         CHECK(answer->error.has_value());
      }
   }
   // ONE CODE UNDER TWO ACCOUNTS IS ONE ID. A second account that holds a
   // checker's code is no second checker: a claim cannot tell the two
   // apart, and it names code the chain holds for as long as either
   // account holds it. (While a claim named an account, each account was a
   // verify service of its own, and removing one refused the claims that
   // named it.)
   SECTION("One code under two accounts is one hash: held until the last lets go of it")
   {
      auto              one  = t.addService("stub-one", "CheckerStub.wasm");
      auto              two  = t.addService("stub-two", "CheckerStub.wasm");
      const Checksum256 stub = hashOfCode(t, one);
      REQUIRE(hashOfCode(t, two) == stub);

      auto   alice = t.addAccount("alice");
      Action nop{.sender = alice, .service = AccountNumber{"nop"}};
      auto   trx = t.makeTransaction({nop}, 5);
      trx.claims.push_back(claimBy(
          stub, std::vector<char>(aliceKeys.first.data.begin(), aliceKeys.first.data.end())));
      auto strx = t.signTransaction(std::move(trx));
      strx.proofs.push_back(asking(CheckerStub::answersTrue));

      t.setAutoRun(false);
      auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                               PsszBody{std::move(strx)});
      // The node's pre-check
      while (t.runQueueItem())
      {
      }
      auto letsGo = [&](AccountNumber account)
      {
         REQUIRE(t.from(account)
                     .to<SetCode>()
                     .setCode(account, 0, 0, 0, std::vector<char>())
                     .succeeded());
      };

      SECTION("one account lets go of it: the claim is taken")
      {
         letsGo(one);
         t.startBlock();
         t.runAll();
         CHECK(Result<void>(awaitTrace(t, reply)).succeeded());
      }
      SECTION("both let go of it: refused")
      {
         letsGo(one);
         letsGo(two);
         t.startBlock();
         t.runAll();
         CHECK(Result<void>(awaitTrace(t, reply)).failed(codeNotHeld));
      }
   }
   // THE CODE A CLAIM NAMES RUNS WITH NO FLAG OF WHOEVER HOLDS IT (3.2,
   // "No account"): it is never privileged, and the flag `isVerify` is not
   // asked. The rule this replaced: a claim named a verify service's
   // account, whose other flags were masked for the run, and a change of
   // its flags after the pre-check was looked for. There is no flag to
   // keep or to cancel now.
   SECTION("The code a claim names runs with no flag of its account")
   {
      auto alice = t.addAccount("alice");
      t.startBlock();
      // Privileged as a service, and no verify service
      const std::uint64_t flags = CodeRow::isPrivileged;
      auto verifyFlags =
          t.addService(AccountNumber{"verify-flg"}, "VerifyFlagsService.wasm", flags);
      t.startBlock();
      const Checksum256 code = hashOfCode(t, verifyFlags);

      Action nop{.sender = alice, .service = AccountNumber{"nop"}};
      // A transaction with one claim that names the service's code. The
      // proof says what the code is to try: with `isPrivileged` in it, a
      // write that only a privileged service may make.
      auto claimed = [&](std::uint64_t asked)
      {
         auto trx = t.makeTransaction({nop}, 5);
         trx.claims.push_back(claimBy(code, {}));
         auto strx = t.signTransaction(std::move(trx));
         strx.proofs.push_back(psio::to_pssz(asked));
         return strx;
      };

      SECTION("the account itself, in a transaction, may make the write")
      {
         // Sanity check to ensure that the claim below fails because
         // the write is forbidden to a claim's code, not because of
         // other errors.
         auto strx = claimed(flags);
         // The claim's entry names the code by its hash, which stands
         // before the arguments. An action of a transaction names the
         // ACCOUNT and needs a valid sender: it carries the same method
         // and the arguments without the hash. The sender is irrelevant
         // for this particular test, so just pick alice.
         const auto entry = makeVerifyByHash(strx, t.hashToSign(strx), 0);
         const auto named = codeNamed(entry);
         REQUIRE(named);
         Action act{.sender  = alice,
                    .service = verifyFlags,
                    .method  = entry.method,
                    .rawData = {named.arguments.begin(), named.arguments.end()}};
         CHECK(Result<void>{t.pushTransaction(t.makeTransaction({act}))}.succeeded());
      }
      // The code opens the database ITSELF (the node's `kvOpen`,
      // VerifyFlagsService.cpp), which the node allows privileged code
      // alone. Opened through the `db` service it would be refused for
      // the CALL, in other words, and show nothing of the privilege.
      SECTION("as a claim's code it has no privilege: the node's words")
      {
         CHECK(httpPush(claimed(flags)).failed("service may not open databases"));
      }
      SECTION("asked for nothing privileged, it is run and its answer taken: no verify flag")
      {
         CHECK(httpPush(claimed(0)).succeeded());
      }
      SECTION("its account's flags taken away after the pre-check change nothing")
      {
         auto strx = claimed(0);
         t.setAutoRun(false);
         auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                  PsszBody{strx});
         while (t.runQueueItem())
         {
         }

         REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(verifyFlags, 0).succeeded());
         t.startBlock();

         t.runAll();

         CHECK(Result<void>(awaitTrace(t, reply)).succeeded());
      }
   }
}

// The project owner's rule (gofractally/psibase#2256): "the speculative run must
// pass... dependent transactions cannot pre-validate unless separated by a
// block boundary... it rate limits the user to 1 per second dependent... or
// forces them to group it into one transaction."
TEST_CASE("A pushed transaction is included only after its speculative run has passed")
{
   DefaultTestChain t;
   auto             newAccount = [&](AccountNumber name)
   {
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      return accounts.newAccount(name, AuthAny::service, NewAccountMode::requireNew);
   };
   auto push = [&](SignedTransaction trx)
   {
      return t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                         PsszBody{std::move(trx)});
   };
   auto exists = [&](AccountNumber name)
   { return t.from(Accounts::service).to<Accounts>().exists(name).returnVal(); };
   t.setAutoRun(false);

   SECTION("not offered while the run is in flight, offered once it has passed")
   {
      // No signatures to check: only the speculative run stands between the
      // transaction and a block.
      auto reply = push(t.signTransaction(t.makeTransaction({newAccount("alice"_a)})));
      CHECK_FALSE(t.pushNextTransaction().has_value());
      CHECK_FALSE(exists("alice"_a));
      // The speculative run, and its continuation.
      REQUIRE(t.runQueueItem());
      CHECK_FALSE(t.runQueueItem());
      auto trace = t.pushNextTransaction();
      REQUIRE(trace.has_value());
      CHECK_FALSE(trace->error.has_value());
      CHECK(exists("alice"_a));
      CHECK(Result<void>(awaitTrace(t, reply)).succeeded());
   }
   SECTION("with signatures, both the run and the checks must have finished")
   {
      t.setAutoRun(true);
      auto alice = t.addAccount("alice", aliceKeys.first);
      t.setAutoRun(false);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto reply    = push(t.signTransaction(
          t.makeTransaction({accounts.setAuthServ(AuthAny::service)}), {aliceKeys}));
      // Two items are queued, the run and one signature check. After
      // either alone the transaction is not offered.
      CHECK_FALSE(t.pushNextTransaction().has_value());
      REQUIRE(t.runQueueItem());
      CHECK_FALSE(t.pushNextTransaction().has_value());
      REQUIRE(t.runQueueItem());
      CHECK_FALSE(t.runQueueItem());
      auto trace = t.pushNextTransaction();
      REQUIRE(trace.has_value());
      CHECK_FALSE(trace->error.has_value());
      CHECK(Result<void>(awaitTrace(t, reply)).succeeded());
   }
   SECTION("dropped, with the failure reported, when the run fails")
   {
      t.setAutoRun(true);
      t.addAccount("alice");
      t.setAutoRun(false);
      auto reply = push(t.signTransaction(t.makeTransaction({newAccount("alice"_a)})));
      REQUIRE(t.runQueueItem());
      // Never offered to a block; the submitter is told.
      CHECK_FALSE(t.pushNextTransaction().has_value());
      CHECK(awaitTrace(t, reply).error.has_value());
      t.startBlock();
      CHECK_FALSE(t.pushNextTransaction().has_value());
   }
   SECTION("of two dependent transactions sent together the second fails")
   {
      // The first creates an account, the second needs it. Intended: the
      // second is judged against the chain as it is, where the first is not
      // in a block yet. Whoever sends them waits for the first to be
      // applied, or puts both actions in one transaction.
      const auto bob      = "bob"_a;
      auto       system   = transactor<Accounts>{Accounts::service, Accounts::service};
      auto       accounts = transactor<Accounts>{bob, Accounts::service};
      auto firstReply = push(t.signTransaction(t.makeTransaction({newAccount(bob)})));
      // Sent by the new account: refused where it is submitted, before any
      // speculative run, because its sender does not exist.
      auto refused =
          t.post(Transact::service, "/push_transaction?wait_for=block",
                 PsszBody{t.signTransaction(
                     t.makeTransaction({accounts.setAuthServ(AuthAny::service)}))});
      CHECK(refused.status == HttpStatus::internalServerError);
      // (Transact's refusal, its abort inside the request: the answer is
      // the node's for a failed run of serve, the same object as a push
      // this service refuses itself, with no id and no action
      // (doc/consensus/host-api.md, section 16).)
      {
         const std::string body{refused.body.begin(), refused.body.end()};
         INFO(body);
         REQUIRE(refused.contentType == "application/json");
         auto refusal = psio::from_json<PushRefusal>(body);
         CHECK(refusal.cause == "service");
         CHECK(refusal.error.trxId.empty());
         CHECK(!refusal.error.actionIndex);
         CHECK(!refusal.error.service);
         CHECK(!refusal.error.method);
         CHECK(!refusal.text.empty());
         CHECK(refusal.error.bytes == hexOfBytes(refusal.text));
      }
      // Sent by an existing account and reading the new one: accepted, and
      // dropped when its speculative run fails.
      auto secondReply = push(t.signTransaction(t.makeTransaction({system.getAuthOf(bob)})));
      while (t.runQueueItem())
      {
      }
      CHECK(awaitTrace(t, secondReply).error.has_value());
      auto trace = t.pushNextTransaction();
      REQUIRE(trace.has_value());
      CHECK_FALSE(trace->error.has_value());
      CHECK_FALSE(t.pushNextTransaction().has_value());
      CHECK(Result<void>(awaitTrace(t, firstReply)).succeeded());
      CHECK(exists(bob));

      // Sent again once the first is in a block, both pass and are included.
      t.startBlock();
      auto again = push(t.signTransaction(t.makeTransaction({system.getAuthOf(bob)}, 6)));
      auto byBob = push(t.signTransaction(
          t.makeTransaction({accounts.setAuthServ(AuthAny::service)}, 6)));
      while (t.runQueueItem())
      {
      }
      for (int i = 0; i < 2; ++i)
      {
         trace = t.pushNextTransaction();
         REQUIRE(trace.has_value());
         CHECK_FALSE(trace->error.has_value());
      }
      CHECK(Result<void>(awaitTrace(t, again)).succeeded());
      CHECK(Result<void>(awaitTrace(t, byBob)).succeeded());

      // Or both in one transaction, with no block between.
      const auto carol   = "carol"_a;
      auto       grouped = push(t.signTransaction(
          t.makeTransaction({newAccount(carol), system.getAuthOf(carol)}, 7)));
      while (t.runQueueItem())
      {
      }
      trace = t.pushNextTransaction();
      REQUIRE(trace.has_value());
      CHECK_FALSE(trace->error.has_value());
      CHECK(Result<void>(awaitTrace(t, grouped)).succeeded());
   }
}

TEST_CASE("Test firstAuth")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   auto trx   = t.signTransaction(
       t.makeTransaction({Action{.sender = alice, .service = AccountNumber{"nop"}}}));
   auto reply = awaitReply(
       t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{trx}));
   if (static_cast<int>(reply.status) < 400)
   {
      CHECK(TraceResult{traceOf(unpackReply<PushReply>(std::move(reply)))}.failed(""));
   }
}

TEST_CASE("Test stats")
{
   DefaultTestChain t;

   auto alice = t.addAccount("alice");
   auto trx   = t.signTransaction(
       t.makeTransaction({Action{.sender = alice, .service = AccountNumber{"nop"}}}));
   CHECK(
       Result<void>(awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{trx})))
           .succeeded());

   t.startBlock();

   auto stats = t.get<TxStatsRecord>(Transact::service, "/stats");
   CHECK(stats.unprocessed == 0);
   CHECK(stats.total == 1);
   CHECK(stats.failed == 0);
   CHECK(stats.succeeded == 1);
   CHECK(stats.expired == 0);
}

// HttpServer answers a service's /graphql by asking its /pql, and asks
// with no socket: the reply is HttpServer's to send. A query reads no
// socket, so it is answered. Only a push that waits needs one. (The
// service asked for a socket before every route, and each such query was
// answered 500 "Missing socket".)
TEST_CASE("A query is answered when it comes with no socket")
{
   DefaultTestChain t;
   for (std::string_view query :
        {"query { __typename }", "query { snapshotInfo { snapshotInterval } }"})
   {
      auto reply = t.post(Transact::service, "/graphql", GraphQLBody{query});
      std::string body{reply.body.begin(), reply.body.end()};
      INFO(query << ": " << body);
      CHECK(reply.status == HttpStatus::ok);
      CHECK(body.find("\"data\"") != std::string::npos);
      CHECK(body.find("Missing socket") == std::string::npos);
   }
}

// A REFUSAL IN PLAIN WORDS IS PLAIN TEXT. What the HTTP service and this
// service answer in words made in code (no such resource, a method a
// route does not take, a sign-in that is spent) is `text/plain` and
// carries `X-Content-Type-Options: nosniff`: the type the answer names is
// the type it is taken as. The status and the words are as they were, and
// so are the other headers (the methods a route takes, here). A page is
// no refusal: a file of a site is answered as the type it was stored
// with, and the HTTP service puts no such header on it.
//
// Fails where one of these refusals names another type or is without the
// header, where its status or its words are others, and where the header
// is put on an answer that is no refusal.
//
// WRITTEN, NOT BUILT OR RUN.
TEST_CASE("A refusal in plain words is text/plain and forbids type guessing; a page is left as "
          "it is")
{
   SignIns f;
   auto&   t            = f.t;
   auto    plainRefusal = [&](const HttpReply& reply, int status, std::string_view words)
   {
      INFO(statusAndText(reply));
      CHECK(static_cast<int>(reply.status) == status);
      CHECK(reply.contentType == "text/plain");
      CHECK(valuesOf(reply, "X-Content-Type-Options") == only("nosniff"));
      CHECK(replyText(reply) == words);
   };

   // THE HTTP SERVICE: a host that no server answers and that has no
   // site, at any path
   plainRefusal(fetch(t, "bob.psibase.io", "/nope.txt"), 404,
                "The resource '/nope.txt' was not found");

   // THIS SERVICE: a method the route does not take (405, with the
   // methods it does take) ...
   {
      const auto reply = fetch(t, "transact.psibase.io", "/push_transaction");
      plainRefusal(reply, 405, "The resouce '/push_transaction' does not accept the method GET.");
      CHECK(valuesOf(reply, "Allow") == only("POST, OPTIONS"));
   }
   // ... and a sign-in that was exchanged before (400)
   {
      transactor<LoginInterface> login{f.alice, f.getUser};
      Tapos       tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                    std::chrono::system_clock::now()) +
                                std::chrono::seconds(10),
                        .flags = Tapos::do_not_broadcast_flag};
      Transaction trx{.tapos = tapos, .actions = {login.loginSys("psibase.io", 1)}};
      auto        signIn = [&]
      {
         SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
         return t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      };
      REQUIRE(static_cast<int>(signIn().status) == 200);
      plainRefusal(signIn(), 400, "Login already used");
   }

   // A PAGE: a file of alice's site, of the type it was stored with
   REQUIRE(t.from(f.alice)
               .to<Sites>()
               .storeSys("/page.html", "text/html", std::nullopt, std::vector<char>{'<', 'p', '>'})
               .succeeded());
   {
      const auto page = fetch(t, "alice.psibase.io", "/page.html");
      REQUIRE(static_cast<int>(page.status) == 200);
      CHECK(page.contentType == "text/html");
      CHECK(replyText(page) == "<p>");
      CHECK(valuesOf(page, "X-Content-Type-Options").empty());
   }
}

TEST_CASE("Test runAs")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   // define some accounts.
   auto bob   = AccountNumber{"bob45678"};
   auto carol = AccountNumber{"carol678"};
   auto dave  = AccountNumber{"dave5678"};
   auto eliza = AccountNumber{"eliza678"};
   auto frank = AccountNumber{"frank678"};
   auto grace = AccountNumber{"grace678"};
   auto henry = AccountNumber{"henry678"};
   t.addService<AuthTest>("AuthTest.wasm");
   SECTION("subaccount can be authorized by base account")
   {
      auto alice1 = AccountNumber("alice+1");
      REQUIRE(t.from(alice)
                  .to<Accounts>()
                  .newAccount(alice1, AuthNone::service, NewAccountMode::requireNew)
                  .succeeded());
      auto act = transactor<Accounts>().from(alice1).setAuthServ(AuthAny::service);
      REQUIRE(t.from(alice)
                  .to<Transact>()
                  .runAs(std::move(act), std::vector<ServiceMethod>{})
                  .succeeded());
      CHECK(t.from(alice1).to<Nop>().nop().succeeded());
   }
   SECTION("multisig pass")
   {
      // dave is always the authorized account
      SECTION("and 2")
      {
         REQUIRE(t.to<AuthTest>().newAccount(bob, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{bob, carol}, 2).succeeded());
      }
      SECTION("or 2")
      {
         REQUIRE(t.to<AuthTest>().newAccount(bob, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{bob, carol}, 1).succeeded());
      }
      SECTION("or left")
      {
         REQUIRE(t.to<AuthTest>().newAccount(bob, std::vector{alice}, 1).succeeded());
         t.addAccount(carol, AuthNone::service);
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{bob, carol}, 1).succeeded());
      }
      SECTION("or right")
      {
         t.addAccount(bob, AuthNone::service);
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{bob, carol}, 1).succeeded());
      }
      SECTION("or loop right")
      {
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{carol, dave}, 1).succeeded());
      }
      SECTION("or loop left")
      {
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{dave, carol}, 1).succeeded());
      }
      SECTION("regression: refcount management")
      {
         REQUIRE(t.to<AuthTest>().newAccount(eliza, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(bob, std::vector{eliza, alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{eliza, bob}, 2).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{carol, bob}, 2).succeeded());
      }
      SECTION("regression: refcount tree")
      {
         REQUIRE(t.to<AuthTest>().newAccount(henry, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(grace, std::vector{alice}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(eliza, std::vector{alice, grace}, 2).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(frank, std::vector{eliza}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(bob, std::vector{henry, frank}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{frank}, 1).succeeded());
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{grace, carol, bob}, 3).succeeded());
      }

      auto act = transactor<Accounts>().from(dave).setAuthServ(AuthAny::service);
      REQUIRE(t.from(alice)
                  .to<Transact>()
                  .runAs(std::move(act), std::vector<ServiceMethod>{})
                  .succeeded());
      CHECK(t.from(dave).to<Nop>().nop().succeeded());
   }

   SECTION("multisig fail")
   {
      SECTION("simple loop")
      {
         REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{dave}, 1).succeeded());
      }

      auto act = transactor<Accounts>().from(dave).setAuthServ(AuthAny::service);
      REQUIRE(t.from(alice)
                  .to<Transact>()
                  .runAs(std::move(act), std::vector<ServiceMethod>{})
                  .failed("caller is not authorized"));
   }
}

TEST_CASE("Test isAuth")
{
   auto t     = DefaultTestChain{};
   auto alice = t.addAccount("alice");
   auto bob   = t.addAccount("bob");
   auto carol = AccountNumber{"carol678"};
   auto dave  = AccountNumber{"dave5678"};
   t.addService<AuthTest>("AuthTest.wasm");
   auto nop  = ServiceMethod{Nop::service, MethodNumber{"nop"}};
   auto nop2 = ServiceMethod{Nop::service, MethodNumber{"nop2"}};
   SECTION("simple method")
   {
      REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{bob}, 1).succeeded());
      REQUIRE(t.to<AuthTest>().setAuth(carol, std::vector{alice}, 1, nop).succeeded());
      CHECK(t.to<Transact>()
                .isAuth(std::vector<AuthTarget>{{carol, nop}}, std::vector{alice})
                .returnVal() == true);
      CHECK(t.to<Transact>()
                .isAuth(std::vector<AuthTarget>{{carol, nop}}, std::vector{bob})
                .returnVal() == false);
   }
   SECTION("multiple")
   {
      REQUIRE(t.to<AuthTest>().newAccount(carol, std::vector{bob}, 1).succeeded());
      REQUIRE(t.to<AuthTest>().setAuth(carol, std::vector{alice}, 1, nop).succeeded());
      REQUIRE(t.to<AuthTest>().newAccount(dave, std::vector{bob}, 1).succeeded());
      REQUIRE(t.to<AuthTest>().setAuth(dave, std::vector{alice}, 1, nop2).succeeded());
      CHECK(t.to<Transact>()
                .isAuth(std::vector<AuthTarget>{{carol, nop}, {dave, nop2}}, std::vector{alice})
                .returnVal() == true);
      CHECK(t.to<Transact>()
                .isAuth(std::vector<AuthTarget>{{carol, nop}, {dave, nop}}, std::vector{alice})
                .returnVal() == false);
      CHECK(t.to<Transact>()
                .isAuth(std::vector<AuthTarget>{{carol, nop2}, {dave, nop2}}, std::vector{alice})
                .returnVal() == false);
   }
}

TEST_CASE("Test work")
{
   DefaultTestChain t;

   auto alice = t.addAccount("alice");
   auto bob   = t.addAccount("bob");

   SECTION("incomplete")
   {
      CHECK(t.to<Transact>().setWork(true).failed("Work not completed: transact"));
   }

   auto transact = transactor<Transact>();

   SECTION("complete")
   {
      expect(t.pushTransaction(t.makeTransaction(
          {transact.from(alice).setWork(true), transact.from(alice).setWork(false)})));
   }
   SECTION("double work")
   {
      expect(t.pushTransaction(
          t.makeTransaction({transact.from(alice).setWork(true), transact.from(alice).setWork(true),
                             transact.from(alice).setWork(false)})));
   }
   SECTION("wrong complete")
   {
      expect(t.pushTransaction(t.makeTransaction(
                 {transact.from(alice).setWork(true), transact.from(bob).setWork(false)})),
             "Work not completed: alice");
   }
   SECTION("complete + incomplete")
   {
      expect(t.pushTransaction(t.makeTransaction({transact.from(alice).setWork(true),
                                                  transact.from(bob).setWork(true),
                                                  transact.from(alice).setWork(false)})),
             "Work not completed: bob");
   }
   SECTION("complete overlapping")
   {
      expect(t.pushTransaction(t.makeTransaction(
          {transact.from(alice).setWork(true), transact.from(bob).setWork(true),
           transact.from(alice).setWork(false), transact.from(bob).setWork(false)})));
   }
}

namespace
{
   // A transaction of one action for `nop` (a service that reads nothing)
   // whose argument bytes are `size` bytes. `salt` makes transactions of
   // one size differ.
   SignedTransaction makeLargeTransaction(DefaultTestChain& t,
                                          AccountNumber     sender,
                                          std::size_t       size,
                                          std::uint32_t     salt = 0)
   {
      std::vector<char> data(size, 'x');
      for (std::size_t i = 0; i < sizeof(salt) && i < size; ++i)
         data[i] = static_cast<char>(salt >> (8 * i));
      return t.signTransaction(t.makeTransaction({Action{.sender  = sender,
                                                         .service = Nop::service,
                                                         .method  = MethodNumber{"nop"},
                                                         .rawData = std::move(data)}}));
   }

   // A transaction of `count` actions for `nop`, each with `argSize` bytes
   // of arguments: the shape whose trace is mostly member names as JSON.
   SignedTransaction makeManyActionsTransaction(DefaultTestChain& t,
                                                AccountNumber     sender,
                                                std::size_t       count,
                                                std::size_t       argSize,
                                                std::uint32_t     salt = 0)
   {
      std::vector<Action> actions;
      actions.reserve(count);
      for (std::size_t i = 0; i < count; ++i)
      {
         std::vector<char> data(argSize, 'x');
         auto              n = static_cast<std::uint32_t>(i) ^ (salt << 24);
         for (std::size_t b = 0; b < sizeof(n) && b < argSize; ++b)
            data[b] = static_cast<char>(n >> (8 * b));
         actions.push_back(Action{.sender  = sender,
                                  .service = Nop::service,
                                  .method  = MethodNumber{"nop"},
                                  .rawData = std::move(data)});
      }
      return t.signTransaction(t.makeTransaction(std::move(actions)));
   }
}  // namespace

// Transact checks a transaction where it lies (psio::validate_strict walks
// the packed bytes) and reads it through views: the service holds the
// transaction once, so what it can process is bounded by its memory
// (WasmConfigRow: 512 pages, 32 MiB). r-transact, which takes a transaction
// from a client, hands it on and answers it, has two limits of its own: a
// body of push_transaction is at most 5 MiB, and a trace of more than
// 3.25 MiB is answered by its outcome alone. See
// doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md 7.9.
TEST_CASE("Test transaction size")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");

   constexpr std::size_t MiB = 1024 * 1024;

   SECTION("pushed to the block")
   {
      // 4.5 MiB is above what Transact could process while the check
      // made a second copy of the transaction; 16 MiB is half its memory.
      for (std::size_t size : {MiB, 9 * MiB / 2, 8 * MiB, 16 * MiB})
      {
         INFO("size: " << size);
         auto trx = makeLargeTransaction(t, alice, size);
         REQUIRE(trx.transaction.size() > size);
         CHECK(TraceResult{t.pushTransaction(trx)}.succeeded());
         t.startBlock();
      }
   }

   SECTION("posted to push_transaction")
   {
      auto post = [&](std::size_t size, std::string_view waitFor = "block")
      {
         return t.asyncPost(Transact::service, "/push_transaction?wait_for=" + std::string{waitFor},
                            PsszBody{makeLargeTransaction(t, alice, size)});
      };
      // The arguments of the actions in a trace
      auto argumentBytes = [](const TransactionTrace& trace)
      {
         std::size_t result = 0;
         auto        add    = [&](this auto&& self, const ActionTrace& at) -> void
         {
            result += at.action.rawData.size();
            for (const auto& inner : at.innerTraces)
               if (auto* nested = std::get_if<ActionTrace>(&inner.inner))
                  self(*nested);
         };
         for (const auto& at : trace.actionTraces)
            add(at);
         return result;
      };
      // What r-transact sends in place of a trace it does not keep: the
      // outcome, and one action trace of its own that says so.
      auto isReduced = [](const TransactionTrace& trace)
      {
         if (trace.actionTraces.size() != 1)
            return false;
         const auto& note = trace.actionTraces[0];
         if (note.action.service != RTransact::service || note.innerTraces.size() != 1)
            return false;
         auto* console = std::get_if<ConsoleTrace>(&note.innerTraces[0].inner);
         return console && console->console.contains("its action traces are omitted");
      };

      // A transaction over the chain's block size limit (4 MiB unless the
      // chain changes it) can enter no block and is refused when pushed
      // (gofractally/psibase#2319). The sections above 4 MiB raise the limit.
      auto raiseBlockLimit = [&]
      {
         REQUIRE(t.from(Transact::service).to<Transact>().setMaxBlockSize(8 * MiB).succeeded());
         t.finishBlock();
      };
      SECTION("4.5 MiB under the default block size limit: refused, with the limit")
      {
         auto reply = post(9 * MiB / 2).poll();
         REQUIRE(!!reply);
         CHECK(reply->status == HttpStatus::contentTooLarge);
         CHECK(std::string_view{reply->body.data(), reply->body.size()}.contains(
             "A block on this chain holds at most 4194304 bytes"));
         // The next one is not held up.
         CHECK(Result<void>(awaitTrace(t, post(MiB))).succeeded());
      }
      SECTION("1 MiB: the client gets the trace")
      {
         auto trace = awaitTrace(t, post(MiB));
         CHECK(!isReduced(trace));
         CHECK(argumentBytes(trace) >= 2 * MiB);
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("1.6 MiB: the client gets the trace")
      {
         // A trace of 3.2 MiB, 6.4 MiB as JSON: about the largest that is
         // sent whole.
         auto size  = 16 * MiB / 10;
         auto trace = awaitTrace(t, post(size));
         CHECK(!isReduced(trace));
         CHECK(argumentBytes(trace) >= 2 * size);
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      // THE SIZE OF A TRACE OF SMALL ACTIONS IS MEASURED HERE, each time,
      // and the counts of the two sections below come from it. They were
      // written here once (7300 and 7800, for a trace of 2,450 bytes and
      // 446 more for each root action), and a change to what a trace
      // holds for an action left them standing: since a service's own
      // tables are opened from the two handles it starts with
      // (gofractally/psibase#3406), the accounts service no longer calls
      // `db` when `transact` asks it for a sender's auth service, which
      // it does for every root action. One inner action less for each:
      // 7300 actions then made 2,555,968 bytes, far under 3 MiB, and 7800
      // a trace that is sent whole.
      //
      // What a root action is in the packed trace (`psio::to_pssz`), with
      // `nop` actions of 8 bytes of arguments: its own trace, and what
      // `transact` records for each action it runs. (Where a chain names
      // a billing service there is its entry in the argument of that
      // service's `endTransaction` too, one `StorageUsage` for every root
      // action: gofractally/psibase#2445. This chain names none.)
      //
      // WHAT IS SENT WHOLE: a trace of at most 3,407,872 bytes (3.25 MiB),
      // packed. The limit is r-transact's (RTransact.cpp: maxFullTraceSize,
      // asked by isFullSize); the service keeps it to itself, so it is
      // written again here, and the second section below reads it back
      // from what r-transact says of a trace it did not send.
      constexpr std::size_t sentWhole = 13 * MiB / 4;
      // How near the limit the two sections go: a hundredth of it, under
      // and over. A count is worked out from two small traces as if every
      // action added the same bytes; the hundredth is the room for that
      // (a whole number of bytes for an action is at most one byte wrong).
      constexpr std::size_t nearTheLimit     = sentWhole / 100;
      auto                  postSmallActions = [&](std::size_t count)
      {
         return t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                            PsszBody{makeManyActionsTransaction(t, alice, count, 8)});
      };
      // The packed trace of `count` small actions is `fixed` bytes and
      // `anAction` more for each.
      struct SmallActions
      {
         std::size_t fixed;
         std::size_t anAction;
      };
      // Three transactions on this chain, sent and answered as the large
      // one is. The first is not measured: anything the first transaction
      // of an account alone adds to a trace would be read as bytes of an
      // action. Then 500 actions and 1500, a thousand apart: bytes by
      // which the two traces differ that are not the actions' count once
      // for every thousand actions of the large one, as does the part of
      // a byte that the whole number for an action leaves out. With some
      // 10,000 actions the hundredth, 34,078 bytes, has room for both.
      auto measureSmallActions = [&]() -> SmallActions
      {
         constexpr std::size_t few  = 500;
         constexpr std::size_t more = 1500;
         REQUIRE(Result<void>(awaitTrace(t, postSmallActions(1))).succeeded());
         auto fewTrace  = awaitTrace(t, postSmallActions(few));
         auto moreTrace = awaitTrace(t, postSmallActions(more));
         REQUIRE(!isReduced(fewTrace));
         REQUIRE(!isReduced(moreTrace));
         std::size_t fewSize  = psio::to_pssz(fewTrace).size();
         std::size_t moreSize = psio::to_pssz(moreTrace).size();
         REQUIRE(Result<void>(std::move(fewTrace)).succeeded());
         REQUIRE(Result<void>(std::move(moreTrace)).succeeded());
         REQUIRE(moreSize >= fewSize + (more - few));
         std::size_t anAction = (moreSize - fewSize) / (more - few);
         REQUIRE(fewSize > few * anAction);
         return SmallActions{fewSize - few * anAction, anAction};
      };
      SECTION("small actions, a trace just under what is sent whole: the client gets the trace")
      {
         // A trace of 3.2 MiB whose JSON text is more than twice its
         // bytes (2.3 times when it was measured): member names, not hex.
         // The most actions whose trace is a hundredth of the limit under
         // it.
         auto        measured = measureSmallActions();
         std::size_t count    = (sentWhole - nearTheLimit - measured.fixed) / measured.anAction;
         auto        trace    = awaitTrace(t, postSmallActions(count));
         CHECK(!isReduced(trace));
         std::size_t called = 0;
         auto        visit  = [&](this auto&& self, const ActionTrace& at) -> void
         {
            if (at.action.service == Nop::service)
               ++called;
            for (const auto& inner : at.innerTraces)
               if (auto* nested = std::get_if<ActionTrace>(&inner.inner))
                  self(*nested);
         };
         for (const auto& at : trace.actionTraces)
            visit(at);
         CHECK(called == count);
         std::size_t size = psio::to_pssz(trace).size();
         WARN("a trace of small actions: " << measured.fixed << " bytes and " << measured.anAction
                                           << " for each action; " << count << " actions make "
                                           << size << "; sent whole: at most " << sentWhole);
         // Big, and as near the limit as it was worked out to be
         CHECK(size > sentWhole - 2 * nearTheLimit);
         CHECK(size <= sentWhole);
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("small actions, a trace just over what is sent whole: the client gets the outcome")
      {
         // The fewest actions whose trace is a hundredth of the limit over
         // it.
         auto        measured = measureSmallActions();
         std::size_t over     = sentWhole + nearTheLimit - measured.fixed;
         std::size_t count    = (over + measured.anAction - 1) / measured.anAction;
         auto        reply    = awaitReply(t, postSmallActions(count));
         CHECK(reply.status == HttpStatus::ok);
         auto trace = traceOf(unpackReply<PushReply>(std::move(reply)));
         CHECK(isReduced(trace));
         // What r-transact says in the trace's place: the bytes it had,
         // and the limit, which is the one written above.
         std::string said;
         if (isReduced(trace))
            if (auto* console =
                    std::get_if<ConsoleTrace>(&trace.actionTraces[0].innerTraces[0].inner))
               said = console->console;
         WARN("a trace of small actions: " << measured.fixed << " bytes and " << measured.anAction
                                           << " for each action; of " << count
                                           << " actions r-transact says: " << said);
         CHECK(said.contains(std::format("bytes packed, more than the {} that", sentWhole)));
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("12000 small actions: the client gets the outcome")
      {
         auto reply = awaitReply(
             t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                            PsszBody{makeManyActionsTransaction(t, alice, 12000, 8)}));
         CHECK(reply.status == HttpStatus::ok);
         auto trace = traceOf(unpackReply<PushReply>(std::move(reply)));
         CHECK(isReduced(trace));
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("2 MiB: the client gets the outcome")
      {
         auto reply = awaitReply(t, post(2 * MiB));
         CHECK(reply.status == HttpStatus::ok);
         auto trace = traceOf(unpackReply<PushReply>(std::move(reply)));
         CHECK(isReduced(trace));
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("4.5 MiB: accepted, queued, applied and answered")
      {
         raiseBlockLimit();
         // The trace, 9 MiB, is more than a row holds (ConfigRow's
         // maxValueSize, 8 MiB): r-transact keeps and sends the outcome.
         t.setAutoRun(false);
         auto reply = post(9 * MiB / 2);
         CHECK(!reply.poll());
         while (t.runQueueItem())
         {
         }
         auto trace = t.pushNextTransaction();
         REQUIRE(!!trace);
         CHECK(TraceResult{std::move(*trace)}.succeeded());
         // Not before the block it is in has ended
         CHECK(!reply.poll());
         auto answer = awaitTrace(t, reply);
         CHECK(isReduced(answer));
         CHECK(Result<void>(std::move(answer)).succeeded());
      }
      SECTION("4.5 MiB: a client that waits for finality gets the outcome")
      {
         raiseBlockLimit();
         auto                            reply = post(9 * MiB / 2, "final");
         std::optional<TransactionTrace> answer;
         for (int i = 0; i < 8 && !answer; ++i)
         {
            t.startBlock();
            t.finishBlock();
            if (auto got = reply.poll<PushReply>())
            {
               CHECK(got->level == "final");
               answer = traceOf(std::move(*got));
            }
         }
         REQUIRE(!!answer);
         CHECK(isReduced(*answer));
         CHECK(Result<void>(std::move(*answer)).succeeded());
      }
      SECTION("4.5 MiB that fails: the client gets the error")
      {
         raiseBlockLimit();
         auto trx = t.signTransaction(
             t.makeTransaction({Action{.sender  = alice,
                                       .service = AccountNumber{"no-such-svc"},
                                       .rawData = std::vector<char>(9 * MiB / 2, 'x')}}));
         auto trace = awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{std::move(trx)}));
         CHECK(isReduced(trace));
         CHECK(trace.error.value_or("") != "");
      }
      SECTION("5 MiB less 1 KiB: the largest body")
      {
         raiseBlockLimit();
         auto trace = awaitTrace(t, post(5 * MiB - 1024));
         CHECK(isReduced(trace));
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("above 5 MiB: refused, with the limit")
      {
         // (8 and 10 MiB reach r-transact since a call is packed into
         // one buffer: http-server held 8 MiB four times before.)
         for (std::size_t size : {5 * MiB, 6 * MiB, 15 * MiB / 2, 8 * MiB, 10 * MiB})
         {
            INFO("size: " << size);
            auto reply = post(size).poll();
            REQUIRE(!!reply);
            INFO(std::string_view(reply->body.data(), std::min<std::size_t>(reply->body.size(), 300)));
            CHECK(reply->status == HttpStatus::contentTooLarge);
            CHECK(std::string_view{reply->body.data(), reply->body.size()}.contains(
                "push_transaction accepts at most 5242880 bytes"));
         }
      }
   }

   SECTION("the service's memory is the limit")
   {
      // A transaction that cannot fit in the service's memory is refused
      // by the service's allocator, with its message.
      auto trx = makeLargeTransaction(t, alice, 32 * MiB);
      CHECK(TraceResult{t.pushTransaction(trx)}.failed("service exceeded its memory limit"));
   }
}

// Measurements behind doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md 7.9,
// 7.11 and 7.12. Not part of the suite:
// psitest Transact-test.wasm "[.measure]"
TEST_CASE("Measure transaction size", "[.measure]")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");

   constexpr std::size_t MiB  = 1024 * 1024;
   std::uint32_t         salt = 1;
   auto                  ms   = [](auto d)
   { return std::chrono::duration_cast<std::chrono::milliseconds>(d).count(); };

   auto push = [&](std::size_t size)
   {
      auto trx   = makeLargeTransaction(t, alice, size, salt++);
      auto start = std::chrono::steady_clock::now();
      auto trace = t.pushTransaction(trx);
      auto time  = std::chrono::steady_clock::now() - start;
      return std::pair{std::move(trace.error), ms(time)};
   };

   SECTION("pushed to the block")
   {
      for (std::size_t size : {MiB, 9 * MiB / 2, 8 * MiB, 16 * MiB, 24 * MiB, 30 * MiB, 31 * MiB,
                               63 * MiB / 2, 32 * MiB})
      {
         auto [error, time] = push(size);
         t.startBlock();
         std::printf("push %zu bytes: %s, %lld ms\n", size, error ? error->c_str() : "ok",
                     static_cast<long long>(time));
      }
   }

   SECTION("memory beside the transaction")
   {
      // The service never frees: the largest payload it processes in its
      // 512 pages tells how much it allocates beside the transaction.
      for (std::size_t pages = 1; pages <= 8; ++pages)
      {
         auto size          = 32 * MiB - pages * 65536;
         auto [error, time] = push(size);
         t.startBlock();
         std::printf("32 MiB less %zu pages (%zu bytes): %s\n", pages, size,
                     error ? error->c_str() : "ok");
      }
   }

   // The rest of a post that was accepted: the queue, the block, the reply.
   // Prints the outcome, the packed size of the trace, the reply and the time.
   auto finish = [&](auto& reply, std::chrono::steady_clock::time_point start)
   {
      std::fflush(stdout);
      while (t.runQueueItem())
      {
      }
      auto trace = t.pushNextTransaction();
      auto time  = std::chrono::steady_clock::now() - start;
      std::printf("%s, ", !trace ? "not pushed" : trace->error ? trace->error->c_str() : "ok");
      if (trace)
         std::printf("trace %zu bytes packed, ", psio::to_pssz(*trace).size());
      if (auto answer = reply.poll())
      {
         std::printf("reply HTTP %d %s (%zu bytes)", static_cast<int>(answer->status),
                     answer->contentType.c_str(), answer->body.size());
         if (answer->status != HttpStatus::ok)
            std::printf(" %.*s", static_cast<int>(std::min<std::size_t>(answer->body.size(), 200)),
                        answer->body.data());
      }
      else
         std::printf("no reply");
      std::printf(", %lld ms\n", static_cast<long long>(ms(time)));
      t.startBlock();
   };

   SECTION("posted to push_transaction")
   {
      // Step by step, as psinode does: the request (r-transact), the
      // queued verification and speculative run, the transaction pushed
      // to the block (transact), the reply (r-transact's onTransaction).
      // A failed continuation ends the run (the tester aborts).
      t.setAutoRun(false);
      for (std::size_t size : {MiB, 3 * MiB / 2, 16 * MiB / 10, 7 * MiB / 4, 2 * MiB, 4 * MiB - 200,
                               9 * MiB / 2, 5 * MiB - 1024, 5 * MiB, 6 * MiB, 13 * MiB / 2, 7 * MiB,
                               15 * MiB / 2, 8 * MiB, 9 * MiB, 10 * MiB, 21 * MiB / 2, 11 * MiB,
                               12 * MiB, 14 * MiB, 15 * MiB, 31 * MiB / 2, 16 * MiB, 20 * MiB})
      {
         auto trx   = makeLargeTransaction(t, alice, size, salt++);
         auto start = std::chrono::steady_clock::now();
         auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                  PsszBody{std::move(trx)});
         std::printf("post %zu bytes: ", size);
         if (auto refused = reply.poll())
         {
            std::printf("refused, HTTP %d %.*s\n", static_cast<int>(refused->status),
                        static_cast<int>(std::min<std::size_t>(refused->body.size(), 700)),
                        refused->body.data());
            t.startBlock();
            continue;
         }
         finish(reply, start);
      }
   }

   SECTION("posted to push_transaction: many small actions")
   {
      // The trace of an action with few arguments is mostly member names
      // as JSON: the text is several times the packed bytes.
      t.setAutoRun(false);
      for (std::size_t argSize : {std::size_t{8}, std::size_t{64}})
         for (std::size_t count : {1000, 4000, 8000, 12000, 16000, 20000, 24000, 32000})
         {
            auto trx   = makeManyActionsTransaction(t, alice, count, argSize, salt++);
            auto start = std::chrono::steady_clock::now();
            std::printf("post %zu actions of %zu bytes (%zu bytes): ", count, argSize,
                        psio::to_pssz(trx).size());
            auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                     PsszBody{std::move(trx)});
            if (auto refused = reply.poll())
            {
               std::printf("refused, HTTP %d %.*s\n", static_cast<int>(refused->status),
                           static_cast<int>(std::min<std::size_t>(refused->body.size(), 700)),
                           refused->body.data());
               t.startBlock();
               continue;
            }
            finish(reply, start);
         }
   }
}

// gofractally/psibase#2419: push_transaction answers at one of four levels.
// The wire is PUSH-LEVELS.md beside this service.
namespace
{
   std::string hexOf(const Checksum256& id)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           result;
      for (auto byte : id)
      {
         auto b = static_cast<unsigned char>(byte);
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }

   PushBlock headOf(TestChain& t)
   {
      auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
      return PushBlock{status->head->header.blockNum, hexOf(status->head->blockId)};
   }

   std::string idOf(const SignedTransaction& trx)
   {
      return hexOf(sha256(trx.transaction.data(), trx.transaction.size()));
   }

   std::string textOf(const HttpReply& reply)
   {
      return std::string{reply.body.begin(), reply.body.end()};
   }
}  // namespace

TEST_CASE("push_transaction: the level asked for is one of four, and `applied` is none of them")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto             trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 10));
   auto exists = [&]
   { return t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal(); };

   for (std::string_view level : {"applied", "Final", "block,final", "0"})
   {
      INFO("wait_for=" << level);
      auto reply = pushAt(t, level, PsszBody{trx}).get();
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(reply.contentType == "text/plain");
      CHECK(textOf(reply) == "wait_for is one of none, speculative, block, final");
   }
   CHECK_FALSE(exists());

   SECTION("`none` with `after` is refused: nobody waits")
   {
      auto reply =
          t.asyncPost(Transact::service, "/push_transaction?wait_for=none&after=1", PsszBody{trx})
              .get();
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(textOf(reply).contains("after needs a wait_for that waits"));
      CHECK_FALSE(exists());
   }
   SECTION("no level named is `final`")
   {
      auto reply = t.asyncPost(Transact::service, "/push_transaction", PsszBody{trx});
      std::optional<PushReply> answer;
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->level == "final");
      CHECK(answer->outcome == "ok");
   }
}

TEST_CASE("push_transaction at `none`: answered when accepted, with the id and nothing else")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto             trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}));
   auto exists = [&]
   { return t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal(); };
   // Nothing runs but the request itself
   t.setAutoRun(false);
   auto binary = GENERATE(false, true);
   HttpRequestBuilder request;
   if (binary)
      request.header(HttpHeader{"Accept", "application/octet-stream"});
   auto reply = t.asyncHttp(std::move(request).post(
                                Transact::service, "/push_transaction?wait_for=none", PsszBody{trx}))
                    .get();
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(reply.contentType == (binary ? "application/octet-stream" : "application/json"));
   auto answer = binary ? psio::from_pssz<PushReply>(reply.body)
                        : unpackReply<PushReply>(std::move(reply));
   CHECK(answer.level == "none");
   CHECK(answer.outcome == "ok");
   CHECK(answer.id == idOf(trx));
   CHECK(!answer.head);
   CHECK(!answer.block);
   CHECK(!answer.trace);
   CHECK(!answer.error);
   // Not tried yet; it goes the way of any push afterwards
   CHECK_FALSE(exists());
   t.runAll();
   CHECK(exists());
}

TEST_CASE("push_transaction at `speculative`: the trial's result and the head it ran against")
{
   DefaultTestChain t;
   auto             exists = [&](AccountNumber name)
   { return t.from(Accounts::service).to<Accounts>().exists(name).returnVal(); };

   SECTION("passed: marked speculative, names no block, and nothing is applied")
   {
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto trx      = t.signTransaction(t.makeTransaction(
          {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}));
      t.setAutoRun(false);
      auto reply = pushAt(t, "speculative", PsszBody{trx});
      CHECK(!reply.poll());
      auto head = headOf(t);
      // The trial and its continuation
      REQUIRE(t.runQueueItem());
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "speculative");
      CHECK(answer.outcome == "ok");
      CHECK(answer.id == idOf(trx));
      REQUIRE(!!answer.head);
      CHECK(*answer.head == head);
      CHECK(!answer.block);
      REQUIRE(!!answer.trace);
      CHECK(!answer.trace->error);
      CHECK(!answer.error);
      CHECK_FALSE(exists("alice"_a));
      // It is queued like any other
      auto trace = t.pushNextTransaction();
      REQUIRE(!!trace);
      CHECK(!trace->error);
      CHECK(exists("alice"_a));
   }
   SECTION("the signature is checked on a later head: `head` is still the trial's")
   {
      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto trx      = t.signTransaction(
          t.makeTransaction({accounts.setAuthServ(AuthAny::service)}, 10), {aliceKeys});
      t.setAutoRun(false);
      auto reply = pushAt(t, "speculative", PsszBody{trx});
      auto trialHead = headOf(t);
      // The trial; the signature check is still queued
      REQUIRE(t.runQueueItem());
      CHECK(!reply.poll());
      t.startBlock();
      t.finishBlock();
      t.startBlock();
      t.finishBlock();
      auto laterHead = headOf(t);
      REQUIRE(laterHead.number > trialHead.number);
      REQUIRE(t.runQueueItem());
      CHECK_FALSE(t.runQueueItem());
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "speculative");
      CHECK(answer.outcome == "ok");
      REQUIRE(!!answer.head);
      CHECK(*answer.head == trialHead);
      // The trace is the trial's, kept until the signature was checked
      REQUIRE(!!answer.trace);
      CHECK(!answer.trace->error);
      CHECK(!answer.trace->actionTraces.empty());
      CHECK(!answer.block);
   }
   SECTION("failed: `trial_failed`, with the trace and the head")
   {
      t.addAccount("alice");
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto trx      = t.signTransaction(t.makeTransaction(
          {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}));
      t.setAutoRun(false);
      auto reply = pushAt(t, "speculative", PsszBody{trx});
      auto head  = headOf(t);
      REQUIRE(t.runQueueItem());
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "speculative");
      CHECK(answer.outcome == "trial_failed");
      REQUIRE(!!answer.head);
      CHECK(*answer.head == head);
      REQUIRE(!!answer.error);
      CHECK(*answer.error != "");
      REQUIRE(!!answer.trace);
      CHECK(answer.trace->error == answer.error);
      CHECK(!answer.block);
      CHECK_FALSE(t.pushNextTransaction().has_value());
   }
}

TEST_CASE("push_transaction at `block`: answered when the block has ended, naming it")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto             trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 10));
   auto exists = [&]
   { return t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal(); };

   // Tried, queued and applied in the block being built
   auto reply = pushAt(t, "block", PsszBody{trx});
   // Applied, and nobody is told: nothing can read the block yet
   CHECK(!reply.poll());
   t.finishBlock();
   auto head   = headOf(t);
   auto answer = reply.get<PushReply>();
   CHECK(answer.level == "block");
   CHECK(answer.outcome == "ok");
   CHECK(answer.id == idOf(trx));
   REQUIRE(!!answer.block);
   // The block it is in is the head, by number and id: a read made now is
   // at that block or later
   CHECK(*answer.block == head);
   CHECK(!answer.head);
   REQUIRE(!!answer.trace);
   CHECK(!answer.trace->error);
   CHECK(!answer.error);

   SECTION("it is applied")
   {
      CHECK(exists());
   }
   SECTION("pushed again while it is not final: answered at once from the record, same block")
   {
      auto again = pushAt(t, "block", PsszBody{trx}).get<PushReply>();
      INFO(again.error.value_or(""));
      CHECK(again.level == "block");
      CHECK(again.outcome == "ok");
      REQUIRE(!!again.block);
      CHECK(*again.block == *answer.block);
   }
   SECTION("pushed again once it is final and forgotten: the trial refuses the duplicate")
   {
      for (int i = 0; i < 3; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      auto again = pushAt(t, "block", PsszBody{trx}).get<PushReply>();
      CHECK(again.level == "speculative");
      CHECK(again.outcome == "trial_failed");
      CHECK(!again.block);
      REQUIRE(!!again.error);
      INFO(*again.error);
      CHECK(again.error->contains("duplicate"));
   }
}

TEST_CASE("push_transaction at `final`: names the block the transaction is in")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto             trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 10));
   auto finalReply = pushAt(t, "final", PsszBody{trx});
   // The same transaction, by someone who waits for less
   auto blockReply = pushAt(t, "block", PsszBody{trx});
   t.finishBlock();
   auto in = headOf(t);
   // `block` is answered now; `final` is not
   auto atBlock = blockReply.get<PushReply>();
   CHECK(atBlock.level == "block");
   REQUIRE(!!atBlock.block);
   CHECK(*atBlock.block == in);
   CHECK(!finalReply.poll());

   std::optional<PushReply> answer;
   for (int i = 0; i < 8 && !answer; ++i)
   {
      t.startBlock();
      t.finishBlock();
      answer = finalReply.poll<PushReply>();
   }
   REQUIRE(!!answer);
   CHECK(answer->level == "final");
   CHECK(answer->outcome == "ok");
   CHECK(answer->id == idOf(trx));
   REQUIRE(!!answer->block);
   // The containing block, not the block at which it became final
   CHECK(*answer->block == in);
   CHECK(headOf(t).number > in.number);
   REQUIRE(!!answer->trace);
   CHECK(!answer->trace->error);
}

// ---------------------------------------------------------------------
// The proof that a transaction is in its block (gofractally/psibase#3278;
// PUSH-LEVELS.md, "The proof"). What a reply's proof is held to here is
// not the service's own word: the block's id and its header come from
// the chain's block log, the transaction's place and what it was billed
// from the block read out of that row, and the check is the one a reader
// makes (checkInclusionProof, which libraries/psibase/common/tests/
// inclusion_proof.cpp holds to values made by hand).
// ---------------------------------------------------------------------
namespace
{
   std::vector<char> blockLogKey(BlockNum num)
   {
      return psio::encode(psio::key{}, num);
   }

   // The row of block `num` in the chain's block log
   std::vector<char> loggedRow(TestChain& t, BlockNum num)
   {
      auto row = t.kvGetRaw(DbId::blockLog, blockLogKey(num));
      REQUIRE(row.has_value());
      return std::move(*row);
   }

   // The header of block `num`, from the chain's block log
   BlockHeader headerOf(TestChain& t, BlockNum num)
   {
      return fromStored(loggedRow(t, num)).header;
   }

   Checksum256 idBytesOf(const SignedTransaction& trx)
   {
      return sha256(trx.transaction.data(), trx.transaction.size());
   }

   // `proof` is the proof that `trx` is in the block the reply names, as
   // the chain's block log has that block
   void requireProves(TestChain&               t,
                      const SignedTransaction& trx,
                      const PushBlock&         named,
                      const InclusionProof&    proof)
   {
      const auto row     = loggedRow(t, named.number);
      const auto blockId = storedBlockId(row);
      // The block the reply names is the one the log has there
      CHECK(named.id == hexOf(blockId));
      CHECK(checkInclusionProof(idBytesOf(trx), proof, blockId));
      // Its place, and what it was billed, are the block's own
      const auto block = fromStored(row);
      REQUIRE(proof.place < block.transactions.size());
      const auto& at = block.transactions[proof.place];
      CHECK(std::ranges::equal(std::span{at.data(), at.size()},
                               std::span{trx.transaction.data(), trx.transaction.size()}));
      CHECK(proof.subjective == block.subjectiveData[proof.place]);
      CHECK(proof.leaves == block.transactions.size() + (block.failedEvents ? 1 : 0) +
                                (block.deltaCommits ? 1 : 0));
      CHECK(proof.proofHash == block.proofHash);
      // The header is the block's, as it is hashed: a reader unpacks it
      auto bare = block.header;
      bare.authCode.reset();
      CHECK(proof.header == psio::to_pssz(bare));
      CHECK(psio::from_pssz<BlockHeader>(proof.header).blockNum == named.number);
   }

   // `count` transactions, each of which makes an account
   std::vector<SignedTransaction> accountMakers(TestChain& t, int count)
   {
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      std::vector<SignedTransaction> result;
      for (int i = 0; i < count; ++i)
      {
         const AccountNumber name{"proven" + std::string(1, static_cast<char>('a' + i))};
         result.push_back(t.signTransaction(t.makeTransaction(
             {accounts.newAccount(name, AuthAny::service, NewAccountMode::requireNew)}, 10)));
      }
      return result;
   }
}  // namespace

namespace
{
   // The billing stand-in of the cases further down (it is defined there,
   // with its text): a new account, `biller`, with its code
   AccountNumber addStandIn(DefaultTestChain& t);
}  // namespace

TEST_CASE("push_transaction at `block`: the reply carries the proof that the transaction is in "
          "that block")
{
   // One, two, three, five and nine transactions somebody waits for in
   // one block: a lone leaf, a pair, an odd one out, and paths of
   // different lengths in one tree
   const int        count = GENERATE(1, 2, 3, 5, 9);
   DefaultTestChain t;
   // A BILLING SERVICE IS NAMED HERE, the stand-in. A transaction has
   // subjective data only where a billing service started it (the answer
   // of the clock that its end is told of, as the block records it), and
   // the default chain names none: without this the proof below would
   // hold no subjective bytes to change. The stand-in says yes to the
   // queue, so what is pushed below is handed to the block.
   const auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   const auto trxs = accountMakers(t, count);
   // One block for all of them: left to itself the tester ends the open
   // block at every request, which would give each transaction its own
   t.setAutoBlockStart(false);
   t.startBlock();
   std::vector<AsyncHttpReply> replies;
   for (const auto& trx : trxs)
      replies.push_back(pushAt(t, "block", PsszBody{trx}));
   // The first is waited for until it is final too
   auto finalReply = pushAt(t, "final", PsszBody{trxs[0]});
   t.finishBlock();
   const auto in = headOf(t);

   std::vector<InclusionProof> proofs;
   for (int i = 0; i < count; ++i)
   {
      INFO("transaction " << i << " of " << count);
      auto answer = replies[i].get<PushReply>();
      CHECK(answer.level == "block");
      CHECK(answer.outcome == "ok");
      REQUIRE(!!answer.block);
      CHECK(*answer.block == in);
      REQUIRE(!!answer.proof);
      requireProves(t, trxs[i], *answer.block, *answer.proof);
      proofs.push_back(*answer.proof);
   }
   // They are in one block, each at its own place
   for (int i = 0; i < count; ++i)
      for (int j = i + 1; j < count; ++j)
         CHECK(proofs[i].place != proofs[j].place);

   // A proof that is changed anywhere proves nothing, and neither does
   // one transaction's proof for another transaction
   {
      const auto blockId = storedBlockId(loggedRow(t, in.number));
      const auto id      = idBytesOf(trxs[0]);
      const auto& proof  = proofs[0];
      REQUIRE(checkInclusionProof(id, proof, blockId));
      auto changed = [&](auto change)
      {
         auto other = proof;
         change(other);
         return checkInclusionProof(id, other, blockId);
      };
      CHECK(!changed([](InclusionProof& p) { p.place ^= 1; }));
      // (The number of leaves is proven only where it changes the form
      // of the path, PUSH-LEVELS.md: with 6 leaves or 7 the path from
      // place 1 is the same. The place is proven under any number.)
      for (std::uint32_t leaves = 0; leaves < 2 * proof.leaves + 3; ++leaves)
         CHECK(!changed(
             [leaves](InclusionProof& p)
             {
                p.leaves = leaves;
                p.place ^= 1;
             }));
      CHECK(!changed([](InclusionProof& p) { p.proofHash[7] ^= 1; }));
      CHECK(!changed([](InclusionProof& p) { p.header[p.header.size() / 2] ^= 1; }));
      if (!proof.siblings.empty())
         CHECK(!changed([](InclusionProof& p) { p.siblings[p.siblings.size() / 2] ^= 1; }));
      // THE SUBJECTIVE DATA IS UNDER THE PROOF. There is some, because a
      // billing service is named (the top of the case); a proof with none
      // would leave the next line nothing to change.
      REQUIRE(!proof.subjective.empty());
      REQUIRE(!proof.subjective[0].empty());
      CHECK(!changed([](InclusionProof& p) { p.subjective[0][0] ^= 1; }));
      CHECK(!changed([](InclusionProof& p) { p.subjective.push_back({}); }));
      auto otherId = id;
      otherId[0] ^= 1;
      CHECK(!checkInclusionProof(otherId, proof, blockId));
      if (count > 1)
         CHECK(!checkInclusionProof(idBytesOf(trxs[1]), proof, blockId));
      auto otherBlock = blockId;
      otherBlock[31] ^= 1;
      CHECK(!checkInclusionProof(id, proof, otherBlock));
   }

   SECTION("pushed again while it is not final: the same proof, from the record")
   {
      auto again = pushAt(t, "block", PsszBody{trxs[count - 1]}).get<PushReply>();
      CHECK(again.outcome == "ok");
      REQUIRE(!!again.block);
      CHECK(*again.block == in);
      REQUIRE(!!again.proof);
      CHECK(*again.proof == proofs[count - 1]);
   }
   SECTION("`final` carries the same proof of the same block")
   {
      std::optional<PushReply> answer;
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = finalReply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->level == "final");
      CHECK(answer->outcome == "ok");
      REQUIRE(!!answer->block);
      CHECK(*answer->block == in);
      REQUIRE(!!answer->proof);
      CHECK(*answer->proof == proofs[0]);
      requireProves(t, trxs[0], *answer->block, *answer->proof);
   }
   SECTION("the packed reply has it too, the same")
   {
      HttpRequestBuilder request;
      request.header(HttpHeader{"Accept", "application/octet-stream"});
      auto reply = t.asyncHttp(std::move(request).post(Transact::service,
                                                       "/push_transaction?wait_for=block",
                                                       PsszBody{trxs[0]}))
                       .get();
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/octet-stream");
      auto again = psio::from_pssz<PushReply>(reply.body);
      REQUIRE(!!again.proof);
      CHECK(*again.proof == proofs[0]);
   }
}

TEST_CASE("push_transaction: no proof where there is none to give")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   SECTION("none, speculative, and a failed trial carry none")
   {
      auto trx = accountMakers(t, 1)[0];
      CHECK(!pushAt(t, "speculative", PsszBody{trx}).get<PushReply>().proof);
      t.finishBlock();
      t.startBlock();
      // (in the chain now: the trial refuses the duplicate)
      auto again = pushAt(t, "block", PsszBody{trx});
      t.finishBlock();
      for (int i = 0; i < 4; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      auto answer = again.get<PushReply>();
      CHECK(answer.outcome != "ok");
      CHECK(!answer.proof);
   }
   SECTION("a block's row that is not a stored block: the answer without the proof, and no trap")
   {
      const auto trxs       = accountMakers(t, 2);
      auto       blockReply = pushAt(t, "block", PsszBody{trxs[0]});
      auto       finalReply = pushAt(t, "final", PsszBody{trxs[0]});
      t.finishBlock();
      const auto in = headOf(t);
      REQUIRE(!!blockReply.get<PushReply>().proof);
      // A row the test writes is in the test's own session until it is
      // committed: without that the service's next request reads the row
      // as the node wrote it (and this section passed nothing spoiled)
      auto put = [&](const std::vector<char>& row)
      {
         t.kvPutRaw(DbId::blockLog, blockLogKey(in.number), row);
         tester::raw::commitState(t.nativeHandle());
         REQUIRE(loggedRow(t, in.number) == row);
      };
      // The row is spoiled where its parts lie (after the header): the
      // tree made from it is not the header's
      auto row = loggedRow(t, in.number);
      row[row.size() - 40] ^= 0x55;
      put(row);
      // Answered from the record: the block, the trace, no proof
      auto again = pushAt(t, "block", PsszBody{trxs[0]}).get<PushReply>();
      CHECK(again.outcome == "ok");
      REQUIRE(!!again.block);
      CHECK(*again.block == in);
      CHECK(!!again.trace);
      CHECK(!again.proof);
      // Cut short: the same
      row.resize(row.size() / 2);
      put(row);
      CHECK(!pushAt(t, "block", PsszBody{trxs[0]}).get<PushReply>().proof);
      // The blocks after it end as blocks do (onBlock reads the row for
      // the answer at `final`), and that answer comes, without a proof
      std::optional<PushReply> answer;
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = finalReply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->level == "final");
      CHECK(answer->outcome == "ok");
      CHECK(!answer->proof);
      // And the chain goes on: another transaction is applied and proven
      auto later = pushAt(t, "block", PsszBody{trxs[1]});
      t.finishBlock();
      auto laterAnswer = later.get<PushReply>();
      CHECK(laterAnswer.outcome == "ok");
      REQUIRE(!!laterAnswer.block);
      REQUIRE(!!laterAnswer.proof);
      requireProves(t, trxs[1], *laterAnswer.block, *laterAnswer.proof);
   }
}

// ---------------------------------------------------------------------
// /tx_proof (PUSH-LEVELS.md, "Asking for the proof")
// ---------------------------------------------------------------------
namespace
{
   // A session of `account`: the token of a login
   std::string sessionOf(TestChain& t, AccountNumber account, AccountNumber anyService)
   {
      transactor<LoginInterface> login{account, anyService};
      Tapos       tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                    std::chrono::system_clock::now()) +
                                std::chrono::seconds(10),
                        .flags = Tapos::do_not_broadcast_flag};
      // (the number tells this sign-in from every other of its second)
      static std::uint32_t nonce = 0;
      Transaction trx{.tapos = tapos, .actions = {login.loginSys("psibase.io", ++nonce)}};
      SignedTransaction strx{psio::shared_pssz<Transaction>{trx}};
      return t.post<LoginReply>(Transact::service, "/login", PsszBody{std::move(strx)})
          .access_token;
   }

   HttpReply askProofRaw(TestChain&                        t,
                         const std::optional<std::string>& token,
                         const TxProofQuery&               query,
                         bool                              packed = true)
   {
      HttpRequestBuilder request;
      if (packed)
         request.header(HttpHeader{"Accept", "application/octet-stream"});
      if (token)
         request.auth_bearer(*token);
      return t.asyncHttp(std::move(request).post(Transact::service, "/tx_proof", PsszBody{query}))
          .get();
   }

   TxProofAnswer askProof(TestChain& t, const std::string& token, const TxProofQuery& query)
   {
      auto reply = askProofRaw(t, token, query);
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/octet-stream");
      return psio::from_pssz<TxProofAnswer>(reply.body);
   }

   Checksum256 idFromHex(const std::string& hex)
   {
      Checksum256 result{};
      REQUIRE(hex.size() == 64);
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      for (std::size_t i = 0; i < 32; ++i)
         result[i] = static_cast<std::uint8_t>(digit(hex[2 * i]) * 16 + digit(hex[2 * i + 1]));
      return result;
   }
}  // namespace

TEST_CASE("/tx_proof: a sender is given the proof; anyone else learns nothing")
{
   DefaultTestChain t;
   auto             getUser = t.addService("get-user", "GetUser.wasm");
   t.from(getUser).to<HttpServer>().registerServer(getUser);
   auto alice = t.addAccount("alice"_a);
   auto bob   = t.addAccount("bob"_a);
   const auto aliceSession = sessionOf(t, alice, getUser);
   const auto bobSession   = sessionOf(t, bob, getUser);

   // alice's transaction, which she waits for; and one nobody sent
   auto nop = transactor<Nop>{alice, Nop::service};
   auto trx = t.signTransaction(t.makeTransaction({nop.nop()}, 10));
   const auto id = idBytesOf(trx);
   auto absent   = id;
   absent[5] ^= 0xff;

   auto pushed = pushAt(t, "block", PsszBody{trx});
   t.finishBlock();
   auto answer = pushed.get<PushReply>();
   REQUIRE(answer.outcome == "ok");
   REQUIRE(!!answer.block);
   REQUIRE(!!answer.proof);
   const BlockNum    in      = answer.block->number;
   const Checksum256 blockId = idFromHex(answer.block->id);
   const TxProofBlock block{in, blockId};

   // What a non-sender, and a sender who asks of an id that does not
   // exist, are held to: the same bytes, in each way of asking
   auto sameAsAbsent = [&](std::optional<BlockNum> named, std::optional<Checksum256> have)
   {
      auto stranger = askProofRaw(t, bobSession, TxProofQuery{id, named, have});
      auto nothing  = askProofRaw(t, bobSession, TxProofQuery{absent, named, have});
      auto ownNone  = askProofRaw(t, aliceSession, TxProofQuery{absent, named, have});
      REQUIRE(stranger.status == HttpStatus::ok);
      CHECK(stranger.body == nothing.body);
      CHECK(stranger.body == ownNone.body);
      CHECK(stranger.contentType == nothing.contentType);
      return psio::from_pssz<TxProofAnswer>(stranger.body);
   };

   SECTION("not final yet: by the id alone, from the record")
   {
      auto got = askProof(t, aliceSession, TxProofQuery{.id = id});
      CHECK(got.outcome == "proof");
      CHECK(got.block == std::optional{block});
      // (The record is still there: it is dropped a block after the
      // block is final. And the block IS final by the chain's rule, its
      // number is not above the head's commitNum: the tester's chain has
      // one producer and every block commits itself, as its header says.
      // The answer `final: false` is not shown by this test.)
      REQUIRE(headerOf(t, in).commitNum == in);
      CHECK(got.final == std::optional{true});
      REQUIRE(!!got.proof);
      CHECK(*got.proof == *answer.proof);
      requireProves(t, trx, *answer.block, *got.proof);

      // With the id of the block her proof is of: nothing new
      auto same = askProof(t, aliceSession, TxProofQuery{.id = id, .have = blockId});
      CHECK(same.outcome == "unchanged");
      CHECK(same.block == std::optional{block});
      CHECK(same.final == std::optional{true});
      CHECK(!same.proof);
      // With the id of another block (hers was undone): the proof
      auto other = blockId;
      other[9] ^= 1;
      auto moved = askProof(t, aliceSession, TxProofQuery{.id = id, .have = other});
      CHECK(moved.outcome == "proof");
      CHECK(moved.block == std::optional{block});
      REQUIRE(!!moved.proof);

      // Naming the block: the same proof
      auto named = askProof(t, aliceSession, TxProofQuery{.id = id, .block = in});
      CHECK(named.outcome == "proof");
      CHECK(named.proof == got.proof);

      // bob is not a sender. By the id alone he is told what anyone is
      // told of an id that does not exist; and naming the block, what
      // anyone is told of that block: its id, which a header says
      auto byId = sameAsAbsent(std::nullopt, std::nullopt);
      CHECK(byId.outcome == "unknown");
      CHECK(!byId.block);
      CHECK(!byId.final);
      CHECK(!byId.proof);
      auto byBlock = sameAsAbsent(in, std::nullopt);
      CHECK(byBlock.outcome == "no_proof");
      CHECK(byBlock.block == std::optional{block});
      CHECK(!byBlock.final);
      CHECK(!byBlock.proof);
      // (`have` of the right block tells him nothing either)
      CHECK(sameAsAbsent(std::nullopt, blockId).outcome == "unknown");
      CHECK(sameAsAbsent(in, blockId).outcome == "no_proof");

      // A block this node does not hold
      auto ahead = askProof(t, aliceSession, TxProofQuery{.id = absent, .block = in + 1000});
      CHECK(ahead.outcome == "not_held");
      CHECK(!ahead.block);
      // The same id with a block named that is not the record's. alice
      // is a sender: the record knows where it is, and she is given the
      // proof of that block. bob is not: he is told of the block HE
      // named, as of an id that does not exist.
      auto elsewhere = askProof(t, aliceSession, TxProofQuery{.id = id, .block = in - 1});
      CHECK(elsewhere.outcome == "proof");
      CHECK(elsewhere.block == std::optional{block});
      auto strangerElsewhere = sameAsAbsent(in - 1, std::nullopt);
      CHECK(strangerElsewhere.outcome == "no_proof");
      CHECK(strangerElsewhere.block ==
            std::optional{TxProofBlock{in - 1, storedBlockId(loggedRow(t, in - 1))}});
   }
   SECTION("final: the record is kept for a time, then the block must be named")
   {
      // Final and the record of the application forgotten (a push of the
      // same bytes is refused as a duplicate by now)
      for (int i = 0; i < 3; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      REQUIRE(pushAt(t, "block", PsszBody{trx}).get<PushReply>().outcome == "trial_failed");
      auto got = askProof(t, aliceSession, TxProofQuery{.id = id});
      CHECK(got.outcome == "proof");
      CHECK(got.block == std::optional{block});
      CHECK(got.final == std::optional{true});
      REQUIRE(!!got.proof);
      CHECK(*got.proof == *answer.proof);
      auto same = askProof(t, aliceSession, TxProofQuery{.id = id, .have = blockId});
      CHECK(same.outcome == "unchanged");
      CHECK(same.final == std::optional{true});
      CHECK(sameAsAbsent(std::nullopt, std::nullopt).outcome == "unknown");
      CHECK(sameAsAbsent(in, std::nullopt).outcome == "no_proof");

      // The transaction had at most 10 seconds to live when it was
      // applied: 20 seconds after that the record is gone
      for (int i = 0; i < 24; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      auto late = askProof(t, aliceSession, TxProofQuery{.id = id});
      CHECK(late.outcome == "unknown");
      CHECK(!late.block);
      CHECK(!late.proof);
      // (the same bytes as for an id that never was)
      CHECK(askProofRaw(t, aliceSession, TxProofQuery{.id = id}).body ==
            askProofRaw(t, aliceSession, TxProofQuery{.id = absent}).body);
      // Naming the block she is still given it: it is recomputed
      auto named = askProof(t, aliceSession, TxProofQuery{.id = id, .block = in});
      CHECK(named.outcome == "proof");
      CHECK(named.block == std::optional{block});
      CHECK(named.final == std::optional{true});
      REQUIRE(!!named.proof);
      CHECK(*named.proof == *answer.proof);
      auto unchanged = askProof(t, aliceSession, TxProofQuery{.id = id, .block = in, .have = blockId});
      CHECK(unchanged.outcome == "unchanged");
      CHECK(sameAsAbsent(in, std::nullopt).outcome == "no_proof");
   }
   SECTION("no session is refused, and is none of the answers")
   {
      auto reply = askProofRaw(t, std::nullopt, TxProofQuery{.id = id, .block = in});
      CHECK(reply.status == HttpStatus::unauthorized);
      CHECK(!textOf(reply).contains("outcome"));
      // A token that is no session's
      auto forged = askProofRaw(t, std::string{"not.a.token"}, TxProofQuery{.id = id});
      CHECK(forged.status == HttpStatus::unauthorized);
   }
   SECTION("the answer as JSON, and what is not a query")
   {
      auto reply = askProofRaw(t, aliceSession, TxProofQuery{.id = id}, false);
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/json");
      INFO(textOf(reply));
      // (the form the node writes is psio::ijson: a hash is a hex string,
      // which the plain reader does not take)
      const auto    json = textOf(reply);
      TxProofAnswer got;
      REQUIRE(psio::decode_json_checked(psio::ijson{}, std::span<const char>{json}, got).ok());
      CHECK(got.outcome == "proof");
      CHECK(got.block == std::optional{block});
      REQUIRE(!!got.proof);
      CHECK(*got.proof == *answer.proof);

      HttpRequestBuilder request;
      request.auth_bearer(aliceSession);
      auto bad = t.asyncHttp(std::move(request).post(Transact::service, "/tx_proof",
                                                     RawBody{"application/octet-stream", {1, 2, 3}}))
                     .get();
      CHECK(bad.status == HttpStatus::badRequest);
   }
}

TEST_CASE("push_transaction: a failed trial ends a wait for `block` or `final` at once")
{
   DefaultTestChain t;
   t.addAccount("alice");
   auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}));
   std::string_view level = GENERATE("block", "final");
   INFO("wait_for=" << level);
   // No block ends between the push and the reply
   t.setAutoRun(false);
   auto reply = pushAt(t, level, PsszBody{trx});
   REQUIRE(t.runQueueItem());
   auto answer = reply.get<PushReply>();
   CHECK(answer.level == "speculative");
   CHECK(answer.outcome == "trial_failed");
   CHECK(!answer.block);
   REQUIRE(!!answer.error);
   CHECK(*answer.error != "");
}

// THE REFUSAL (doc/consensus/host-api.md, section 16): the reply of a failed
// trial says who refused the transaction and with what, in one object that
// is the same in the JSON reply and in the packed one.
TEST_CASE("push_transaction: a failed trial's reply says who refused it and with what")
{
   DefaultTestChain t;
   t.addAccount("alice");
   auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto binary   = GENERATE(false, true);
   INFO((binary ? "the packed reply" : "the JSON reply"));
   // The JSON text of the reply, where that is what was asked for
   std::string json;
   auto        push = [&](const SignedTransaction& trx)
   {
      HttpRequestBuilder request;
      if (binary)
         request.header(HttpHeader{"Accept", "application/octet-stream"});
      t.setAutoRun(false);
      auto reply = t.asyncHttp(std::move(request).post(
          Transact::service, "/push_transaction?wait_for=speculative", PsszBody{trx}));
      REQUIRE(t.runQueueItem());
      auto got = reply.get();
      REQUIRE(got.status == HttpStatus::ok);
      if (binary)
         return psio::from_pssz<PushReply>(got.body);
      json = textOf(got);
      return unpackReply<PushReply>(std::move(got));
   };
   SECTION("a service's abort: the action of the transaction that failed")
   {
      // The second action creates an account that exists
      auto trx = t.signTransaction(t.makeTransaction(
          {accounts.newAccount("bob"_a, AuthAny::service, NewAccountMode::requireNew),
           accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}));
      auto answer = push(trx);
      CHECK(answer.level == "speculative");
      CHECK(answer.outcome == "trial_failed");
      REQUIRE(!!answer.error);
      REQUIRE(!!answer.trace);
      // The trace keeps the cause as the number: 0, a service's abort
      CHECK(answer.trace->cause == std::optional<std::uint8_t>{0});
      CHECK(answer.trace->error == answer.error);
      REQUIRE(!!answer.refusal);
      CHECK(*answer.refusal ==
            PushRefusal{.cause = "service",
                        .error = {.trxId       = idOf(trx),
                                  .actionIndex = 1,
                                  .service     = "accounts",
                                  .method      = "newaccount",
                                  .bytes       = hexOfBytes(*answer.error)},
                        .text  = *answer.error});
      if (!binary)
      {
         INFO(json);
         CHECK(json.ends_with(
             ",\"refusal\":{\"cause\":\"service\",\"error\":{\"trxId\":\"" + idOf(trx) +
             "\",\"actionIndex\":1,\"service\":\"accounts\",\"method\":\"newaccount\",\"bytes\":\"" +
             hexOfBytes(*answer.error) + "\"},\"text\":\"" + *answer.error + "\"},\"proof\":null}"));
      }
   }
   SECTION("the node's cause: the code, and the node's text")
   {
      // The second action is for an account that has no service: it is
      // the node that refuses the call
      auto trx = t.signTransaction(t.makeTransaction(
          {accounts.newAccount("bob"_a, AuthAny::service, NewAccountMode::requireNew),
           Action{.sender  = Accounts::service,
                  .service = "alice"_a,
                  .method  = MethodNumber{"nop"}}}));
      auto answer = push(trx);
      CHECK(answer.outcome == "trial_failed");
      REQUIRE(!!answer.error);
      REQUIRE(!!answer.trace);
      REQUIRE(!!answer.trace->cause);
      const auto code = *answer.trace->cause;
      CHECK(code != 0);
      // The code as a u32, low byte first; the number is nowhere else
      const char packed[4] = {static_cast<char>(code), 0, 0, 0};
      REQUIRE(!!answer.refusal);
      CHECK(*answer.error != "");
      CHECK(*answer.refusal ==
            PushRefusal{.cause = "node",
                        .error = {.trxId       = idOf(trx),
                                  .actionIndex = 1,
                                  .service     = "alice",
                                  .method      = "nop",
                                  .bytes       = hexOfBytes({packed, 4})},
                        .text  = *answer.error});
      if (!binary)
      {
         INFO(json);
         CHECK(json.ends_with(
             ",\"refusal\":{\"cause\":\"node\",\"error\":{\"trxId\":\"" + idOf(trx) +
             "\",\"actionIndex\":1,\"service\":\"alice\",\"method\":\"nop\",\"bytes\":\"" +
             hexOfBytes({packed, 4}) + "\"},\"text\":\"" + *answer.error + "\"},\"proof\":null}"));
      }
   }
   SECTION("a trial that passed has none")
   {
      auto trx = t.signTransaction(t.makeTransaction(
          {accounts.newAccount("bob"_a, AuthAny::service, NewAccountMode::requireNew)}));
      auto answer = push(trx);
      CHECK(answer.outcome == "ok");
      CHECK(!answer.error);
      CHECK(!answer.refusal);
      if (!binary)
      {
         INFO(json);
         CHECK(json.ends_with(",\"error\":null,\"refusal\":null,\"proof\":null}"));
      }
   }
}

TEST_CASE("push_transaction: the trial passed and the block refused it: `failed`, never the trial")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   // Two transactions that each create the same account. Each passes its
   // trial (neither is in a block); the block applies one.
   auto first = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 5));
   auto second = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 6));
   std::string_view level = GENERATE("block", "final");
   INFO("wait_for=" << level);
   t.setAutoRun(false);
   auto firstReply  = pushAt(t, "block", PsszBody{first});
   auto secondReply = pushAt(t, level, PsszBody{second});
   while (t.runQueueItem())
   {
   }
   auto trace = t.pushNextTransaction();
   REQUIRE(!!trace);
   CHECK(!trace->error);
   trace = t.pushNextTransaction();
   REQUIRE(!!trace);
   REQUIRE(!!trace->error);
   // Told at once, in the block's words
   auto answer = secondReply.get<PushReply>();
   CHECK(answer.level == "block");
   CHECK(answer.outcome == "failed");
   CHECK(answer.id == idOf(second));
   CHECK(!answer.block);
   CHECK(!answer.head);
   REQUIRE(!!answer.error);
   CHECK(*answer.error == *trace->error);
   REQUIRE(!!answer.trace);
   CHECK(answer.trace->error == trace->error);
   // The block's trace has the cause, a service's abort (Accounts refused
   // the second): the same number in the reply as in the trace the push
   // into the block returned. A `failed` reply carries no refusal
   REQUIRE(!!trace->cause);
   REQUIRE(!!answer.trace->cause);
   CHECK(int{*answer.trace->cause} == int{*trace->cause});
   CHECK(int{*answer.trace->cause} == 0);
   CHECK(!answer.refusal);
   // The first is answered when its block ends
   CHECK(!firstReply.poll());
   // PUSHED AGAIN, it is answered at once from the record of that failure:
   // the node still has the transaction and will not try it again, so
   // nothing would ever answer somebody who waited for it.
   auto again = pushAt(t, level, PsszBody{second}).poll();
   REQUIRE(!!again);
   auto repeated = unpackReply<PushReply>(std::move(*again));
   CHECK(repeated.level == "block");
   CHECK(repeated.outcome == "failed");
   CHECK(repeated.id == idOf(second));
   REQUIRE(!!repeated.error);
   CHECK(*repeated.error == *trace->error);
   // (No block has ended and nothing was run since: the answer did not
   // wait for anything.) The same whatever the push waits for.
   for (std::string_view other : {"speculative", "block", "final"})
   {
      INFO("again, wait_for=" << other);
      auto more = pushAt(t, other, PsszBody{second}).poll();
      REQUIRE(!!more);
      CHECK(unpackReply<PushReply>(std::move(*more)).outcome == "failed");
   }
   t.finishBlock();
   CHECK(firstReply.get<PushReply>().outcome == "ok");
}

TEST_CASE("push_transaction: `expired` when its time passes and it is in no block")
{
   DefaultTestChain t;
   auto             accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto             trx      = t.signTransaction(t.makeTransaction(
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 5));
   std::string_view level = GENERATE("block", "final");
   INFO("wait_for=" << level);
   t.setAutoRun(false);
   auto reply = pushAt(t, level, PsszBody{trx});
   // Tried and queued, and no block takes it
   while (t.runQueueItem())
   {
   }
   CHECK(!reply.poll());
   auto expiration = trx.transaction->tapos().expiration().unpack();
   t.startBlock(expiration);
   t.finishBlock();
   std::optional<PushReply> answer;
   for (int i = 0; i < 8 && !answer; ++i)
   {
      t.startBlock();
      t.finishBlock();
      answer = reply.poll<PushReply>();
   }
   REQUIRE(!!answer);
   CHECK(answer->level == "block");
   CHECK(answer->outcome == "expired");
   CHECK(answer->id == idOf(trx));
   CHECK(!answer->block);
   CHECK(!answer->trace);
   REQUIRE(!!answer->error);
   CHECK(*answer->error == "The transaction expired before it was in a block.");
   CHECK_FALSE(t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal());
}

// What the tester cannot show: it has one thread, publishes a block when it
// ends, and never gives one up. Each of these is the node's to test
// (PUSH-LEVELS.md, "What the service needs from the node"). They are hidden
// and fail with the name of what they wait for when asked for by name:
//   psitest Transact-test.wasm "[needs-node]"
TEST_CASE("needs the node: push_transaction at `block`: a query sent on receipt reads that block or later",
          "[.][needs-node]")
{
   FAIL("needs the node's hold (N1): a reply sent from the acceptBlock callback of block N is "
        "held until N is published as the node's head");
}
TEST_CASE("needs the node: push_transaction: the block is never published: 503 {\"outcome\":\"lost\"}",
          "[.][needs-node]")
{
   FAIL("needs the node's hold (N1): another block published at N answers each held socket "
        "once with 503 and outcome `lost`");
}
TEST_CASE("needs the node: push_transaction: the node stops with a request held: 503 {\"outcome\":\"wait_ended\"}",
          "[.][needs-node]")
{
   FAIL("needs the node's stop (N5): held requests are answered `wait_ended` after the last "
        "block is published");
}
TEST_CASE("needs the node: push_transaction: the reply carries the UI events of the run", "[.][needs-node]")
{
   FAIL("needs the events of a run handed to onSpecTrx / onTrx beside the trace "
        "(gofractally/psibase#2408)");
}

// A chain's block holds at most 8 MiB (the ceiling of maxBlockSize; 4 MiB
// unless the chain raises it), so that is the largest transaction r-transact's
// callbacks are ever run for, whether it was pushed here (at most 5 MiB) or
// came in another producer's block. Its trace is about twice its size. The
// callbacks must hold that and answer: a trap in one leaves whoever waits
// without an answer until the transaction expires. The node logs a callback
// that fails ("onTransaction failed", "onBlock failed"); the ctest
// t-Transact-push-callbacks runs this case and the push-level cases and fails
// on either line.
TEST_CASE("push_transaction: the largest transactions a chain accepts")
{
   DefaultTestChain      t;
   auto                  alice = t.addAccount("alice");
   constexpr std::size_t MiB   = 1024 * 1024;
   REQUIRE(t.from(Transact::service).to<Transact>().setMaxBlockSize(8 * MiB).succeeded());
   t.finishBlock();

   SECTION("8 MiB in a block, nobody waiting here")
   {
      auto trx = makeLargeTransaction(t, alice, 8 * MiB - 4096);
      CHECK(TraceResult{t.pushTransaction(trx)}.succeeded());
      t.finishBlock();
   }
   SECTION("8 MiB that fails in a block, nobody waiting here")
   {
      auto trx = t.signTransaction(
          t.makeTransaction({Action{.sender  = alice,
                                    .service = AccountNumber{"no-such-svc"},
                                    .rawData = std::vector<char>(8 * MiB - 4096, 'x')}}));
      CHECK(TraceResult{t.pushTransaction(trx)}.failed(""));
      t.finishBlock();
   }
   SECTION("the largest that can be pushed, waiting for `block`: outcome, id and block")
   {
      auto trx   = makeLargeTransaction(t, alice, 5 * MiB - 1024);
      auto reply = pushAt(t, "block", PsszBody{trx});
      CHECK(!reply.poll());
      t.finishBlock();
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "block");
      CHECK(answer.outcome == "ok");
      CHECK(answer.id == idOf(trx));
      REQUIRE(!!answer.block);
      CHECK(*answer.block == headOf(t));
      // The trace is too large to keep and send: a marker stands for it
      REQUIRE(!!answer.trace);
      REQUIRE(answer.trace->actionTraces.size() == 1);
      CHECK(answer.trace->actionTraces[0].action.service == RTransact::service);
      CHECK(!answer.trace->error);
   }
   SECTION("a body of exactly the most that can be pushed, waiting for `block`: its proof")
   {
      // The proofs of a block are made in the service's 32 MiB, from the
      // block's row; the limits of BlockProofRow.hpp cover a block of one
      // transaction as long as can be pushed. This is that block: the
      // service makes the proof and does not run out.
      auto       trx  = makeLargeTransaction(t, alice, 5 * MiB - 1024);
      const auto rest = psio::to_pssz(trx).size() - (5 * MiB - 1024);  // all that is not the data
      trx             = makeLargeTransaction(t, alice, 5 * MiB - rest);
      REQUIRE(psio::to_pssz(trx).size() == SystemService::maxProofRowPushed);
      auto reply = pushAt(t, "block", PsszBody{trx});
      CHECK(!reply.poll());
      t.finishBlock();
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "block");
      CHECK(answer.outcome == "ok");
      REQUIRE(!!answer.block);
      CHECK(*answer.block == headOf(t));
      REQUIRE(!!answer.proof);
      requireProves(t, trx, *answer.block, *answer.proof);
      // The block holds the node's own first transaction before it, and
      // its transactions are longer than the most that can be pushed
      const auto block = fromStored(loggedRow(t, answer.block->number));
      CHECK(block.transactions.size() == 2);
      CHECK(psio::to_pssz(block.transactions).size() > SystemService::maxProofRowPushed);
   }
   SECTION("large, passes its trial and fails in the block: `failed` at once, with the error")
   {
      // A small transaction creates an account; a large one runs 2 MiB
      // of arguments and then creates the same account. Each passes its
      // trial; the block applies the small one, and the large one fails
      // with a trace of more than 4 MiB, which is more than is sent.
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto create = accounts.newAccount("bob"_a, AuthAny::service, NewAccountMode::requireNew);
      auto first  = t.signTransaction(t.makeTransaction({create}, 9));
      auto second = t.signTransaction(
          t.makeTransaction({Action{.sender  = alice,
                                    .service = Nop::service,
                                    .method  = MethodNumber{"nop"},
                                    .rawData = std::vector<char>(2 * MiB, 'x')},
                             create},
                            10));
      t.setAutoRun(false);
      auto firstReply  = pushAt(t, "block", PsszBody{first});
      auto secondReply = pushAt(t, "block", PsszBody{second});
      while (t.runQueueItem())
      {
      }
      // Both passed their trials: nobody is told anything yet
      CHECK(!firstReply.poll());
      CHECK(!secondReply.poll());
      auto trace = t.pushNextTransaction();
      REQUIRE(!!trace);
      CHECK(!trace->error);
      trace = t.pushNextTransaction();
      REQUIRE(!!trace);
      REQUIRE(!!trace->error);
      auto answer = secondReply.get<PushReply>();
      CHECK(answer.level == "block");
      CHECK(answer.outcome == "failed");
      CHECK(answer.id == idOf(second));
      CHECK(!answer.block);
      REQUIRE(!!answer.error);
      CHECK(*answer.error == *trace->error);
      REQUIRE(!!answer.trace);
      REQUIRE(answer.trace->actionTraces.size() == 1);
      CHECK(answer.trace->actionTraces[0].action.service == RTransact::service);
      t.finishBlock();
      CHECK(firstReply.get<PushReply>().outcome == "ok");
   }
}

// A TRANSACTION THAT COMES FROM ANOTHER PRODUCER (gofractally/psibase#2478).
// On seven producers every transaction arrived six more times at every
// node, and each copy was validated in wasm (transact, accounts and the
// auth service) before the node noticed that it had it.
namespace
{
   bool callsIn(const ActionTrace& at, AccountNumber service, MethodNumber method)
   {
      if (at.action.service == service && at.action.method == method)
         return true;
      for (const auto& inner : at.innerTraces)
         if (auto* action = std::get_if<ActionTrace>(&inner.inner))
            if (callsIn(*action, service, method))
               return true;
      return false;
   }
   bool calls(const TransactionTrace& trace, AccountNumber service, std::string_view method)
   {
      for (const auto& at : trace.actionTraces)
         if (callsIn(at, service, MethodNumber{method}))
            return true;
      return false;
   }
   // As the node hands a producer's message to the service: `recv`, sent
   // by the HTTP service, outside any block.
   TransactionTrace recvFromProducer(TestChain& t, const SignedTransaction& trx)
   {
      auto                    packed = psio::to_pssz(trx);
      transactor<RTransact>   rtransact{HttpServer::service, RTransact::service};
      Action act = rtransact.recv(psio::pssz_view<SignedTransaction>{packed});
      return psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, act);
   }
}  // namespace

TEST_CASE("RTransact: a producer's transaction that is known already is not validated again")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   // (A producer's message is looked at in the state of the head block.)
   t.startBlock();
   Action nop{.sender = alice, .service = AccountNumber{"nop"}};
   auto   trx = t.signTransaction(t.makeTransaction({nop}, 10));

   // The first time it is validated, as any transaction is.
   auto first = recvFromProducer(t, trx);
   INFO(first.error.value_or(""));
   REQUIRE(!first.error);
   CHECK(calls(first, Transact::service, "checkFirstAuth"));

   // The same one again, from another producer: known, and nothing is run for it.
   auto again = recvFromProducer(t, trx);
   REQUIRE(!again.error);
   CHECK(!calls(again, Transact::service, "checkFirstAuth"));

   // A NODE THAT WAS SENT A TRANSACTION BY A PRODUCER DOES NOT SEND IT TO
   // THE PRODUCERS: whoever a client gave it to has sent it to all of them.
   CHECK(!calls(first, HttpServer::service, "sendProds"));
   CHECK(!calls(again, HttpServer::service, "sendProds"));
}

// A PUSH OF A TRANSACTION THIS NODE KNOWS TO BE IN A BLOCK IS ANSWERED AT
// ONCE (gofractally/psibase#2511). Found on a network of two producers: the
// same bytes pushed again through the producer that had the transaction
// from the other one were held until the transaction expired and then
// answered "The transaction expired before it was in a block", although it
// was in one. The node keeps such a transaction queued (it came by `recv`,
// or its only client asked for `speculative` and was answered) and nobody
// waited when it was applied, so there is no record of the application: a
// later push joined a wait that nothing ends but the expiration.
namespace
{
   void runQueue(TestChain& t)
   {
      while (t.runQueueItem())
      {
      }
   }

   // Applies the next queued transaction in the block being built
   void applyNext(TestChain& t)
   {
      auto trace = t.pushNextTransaction();
      REQUIRE(!!trace);
      INFO(trace->error.value_or(""));
      REQUIRE(!trace->error);
   }

   // What the push is told now: everything queued for it has run and no
   // block has ended since. A push that is held instead is followed to its
   // end, past the expiration, so that the failure says what it was told.
   std::optional<PushReply> answeredNow(TestChain&               t,
                                        AsyncHttpReply&          reply,
                                        const SignedTransaction& trx)
   {
      runQueue(t);
      if (auto got = reply.poll<PushReply>())
         return got;
      t.startBlock(trx.transaction->tapos().expiration().unpack());
      t.finishBlock();
      std::optional<PushReply> late;
      for (int i = 0; i < 8 && !late; ++i)
      {
         t.startBlock();
         t.finishBlock();
         late = reply.poll<PushReply>();
      }
      if (late)
         UNSCOPED_INFO("HELD until the transaction expired, then answered: level "
                       << late->level << ", outcome " << late->outcome << ", error \""
                       << late->error.value_or("") << "\"");
      else
         UNSCOPED_INFO("HELD, and not answered after the transaction expired");
      return {};
   }

   // The answer to a push of a transaction that is in the chain and of
   // whose application this node has no record: what the trial of a
   // duplicate says (PUSH-LEVELS.md, "pushes the same bytes again").
   void checkDuplicate(const std::optional<PushReply>& answer, const SignedTransaction& trx)
   {
      REQUIRE(!!answer);
      CHECK(answer->level == "speculative");
      CHECK(answer->outcome == "trial_failed");
      CHECK(answer->id == idOf(trx));
      CHECK(!answer->block);
      REQUIRE(!!answer->error);
      INFO(*answer->error);
      CHECK(answer->error->contains("duplicate transaction"));
      // The words alone, and the refusal with the id and no action
      CHECK(*answer->error == "duplicate transaction");
      REQUIRE(!!answer->refusal);
      CHECK(*answer->refusal == PushRefusal{.cause = "service",
                                            .error = {.trxId = idOf(trx),
                                                      .bytes = hexOfBytes(*answer->error)},
                                            .text  = *answer->error});
   }
}  // namespace

TEST_CASE("push_transaction: a transaction this node knows to be in a block is answered at once")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   t.startBlock();
   Action nop{.sender = alice, .service = AccountNumber{"nop"}};
   auto   trx = t.signTransaction(t.makeTransaction({nop}, 10));
   std::string_view level = GENERATE("block", "final");
   INFO("wait_for=" << level);
   t.setAutoRun(false);

   // The transaction arrives from the producer a client gave it to, is
   // tried and queued here, and nobody waits for it on this node.
   auto handedOver = [&]
   {
      auto trace = recvFromProducer(t, trx);
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      runQueue(t);
   };

   SECTION("handed over by a producer, in an irreversible block: refused as a duplicate")
   {
      handedOver();
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      for (int i = 0; i < 3; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      auto reply = pushAt(t, level, PsszBody{trx});
      checkDuplicate(answeredNow(t, reply, trx), trx);
   }
   SECTION("handed over by a producer, in the block that has just ended: refused as a duplicate")
   {
      handedOver();
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto reply = pushAt(t, level, PsszBody{trx});
      checkDuplicate(answeredNow(t, reply, trx), trx);
   }
   SECTION("handed over by a producer, applied in the block being built: answered when it ends")
   {
      // The push arrives after the transaction was applied and before its
      // block has ended: what the push reads is the block before.
      t.setAutoBlockStart(false);
      handedOver();
      t.startBlock();
      applyNext(t);
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      // Not known to the push: it joined the wait
      CHECK(!reply.poll());
      t.finishBlock();
      checkDuplicate(answeredNow(t, reply, trx), trx);
   }
   SECTION("first pushed here at `speculative`, then applied: refused as a duplicate")
   {
      auto first = pushAt(t, "speculative", PsszBody{trx});
      runQueue(t);
      REQUIRE(first.get<PushReply>().outcome == "ok");
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto reply = pushAt(t, level, PsszBody{trx});
      checkDuplicate(answeredNow(t, reply, trx), trx);
   }

   // The states beside those: none of them is answered as a duplicate.
   SECTION("handed over by a producer and in no block yet: waits, and is told of the block")
   {
      handedOver();
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      CHECK(!reply.poll());
      // A block ends without it: still waiting
      t.startBlock();
      t.finishBlock();
      runQueue(t);
      CHECK(!reply.poll());
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto                     in = headOf(t);
      std::optional<PushReply> answer = reply.poll<PushReply>();
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      INFO(answer->error.value_or(""));
      CHECK(answer->level == level);
      CHECK(answer->outcome == "ok");
      REQUIRE(!!answer->block);
      CHECK(*answer->block == in);
      REQUIRE(!!answer->trace);
      CHECK(!answer->trace->error);
   }
   SECTION("in a block of which this node has the record: answered from the record")
   {
      auto first = pushAt(t, "block", PsszBody{trx});
      runQueue(t);
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto in = headOf(t);
      REQUIRE(first.get<PushReply>().outcome == "ok");
      auto                     reply  = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      std::optional<PushReply> answer = reply.poll<PushReply>();
      if (level == "block")
         REQUIRE(!!answer);
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      INFO(answer->error.value_or(""));
      CHECK(answer->level == level);
      CHECK(answer->outcome == "ok");
      REQUIRE(!!answer->block);
      CHECK(*answer->block == in);
   }
   SECTION("handed over by a producer and never in a block: `expired`")
   {
      handedOver();
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      CHECK(!reply.poll());
      t.startBlock(trx.transaction->tapos().expiration().unpack());
      t.finishBlock();
      std::optional<PushReply> answer;
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->level == "block");
      CHECK(answer->outcome == "expired");
      REQUIRE(!!answer->error);
      CHECK(*answer->error == "The transaction expired before it was in a block.");
   }
}

// NO TRANSACTION IS APPLIED TWICE (gofractally/psibase#2512), by one of two
// rules its signer chooses: the account's sequence (`Tapos::sequenced_flag`)
// or, without the flag, a row for the transaction's id until its expiration,
// which is at most `hashWindow` ahead.
namespace
{
   // The rows of transact's table of applied transactions (table 3, its
   // primary index), read by their keys: a key is the table's prefix, the
   // index (0), then the expiration (4 bytes, in the order of time) and the
   // first 64 bits of the id.
   struct AppliedRows
   {
      std::uint32_t rows     = 0;
      std::uint32_t passed   = 0;  // rows whose expiration is not after `now`
      std::size_t   bytes    = 0;  // keys and values together
      std::size_t   maxValue = 0;  // the largest value
      std::size_t   minKey   = ~std::size_t{0};
   };
   AppliedRows appliedRows(TestChain& t, TimePointSec now)
   {
      auto prefix = psibase::tablePrefix(Transact::service, 3);
      prefix.push_back(0);
      auto bound = prefix;
      psio::to_key(std::tuple{static_cast<std::uint32_t>(now.time_since_epoch().count())}, bound);
      auto        key = prefix;
      AppliedRows result;
      while (auto value = t.kvGreaterEqualRaw(DbId::service, key, prefix.size()))
      {
         key.resize(psibase::tester::raw::getKey(nullptr, 0));
         psibase::tester::raw::getKey(key.data(), key.size());
         REQUIRE(key.size() == prefix.size() + 12);
         ++result.rows;
         result.bytes += key.size() + value->size();
         result.maxValue = std::max(result.maxValue, value->size());
         result.minKey   = std::min(result.minKey, key.size());
         if (std::memcmp(key.data(), bound.data(), bound.size()) <= 0)
            ++result.passed;
         // The value is the key's two members and nothing else.
         auto row = psio::from_pssz<AppliedTrx>(*value);
         auto expected = prefix;
         psio::to_key(std::tuple{row.expiration, row.id}, expected);
         // (Compared as a whole: the bytes of a key are not text to print.)
         REQUIRE((expected == key));
         key.push_back(0);
      }
      return result;
   }
   TimePointSec nowOf(TestChain& t)
   {
      return std::chrono::time_point_cast<Seconds>(
          t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().current.time);
   }
   std::uint32_t secondsOf(TestChain& t)
   {
      return static_cast<std::uint32_t>(nowOf(t).time_since_epoch().count());
   }
   BlockNum headNumOf(TestChain& t)
   {
      return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head->header.blockNum;
   }
   Checksum256 trxIdOf(const SignedTransaction& trx)
   {
      return sha256(trx.transaction.data(), trx.transaction.size());
   }
   bool hasAppliedRow(TestChain& t, const SignedTransaction& trx)
   {
      auto key = psibase::tablePrefix(Transact::service, 3);
      key.push_back(0);
      TimePointSec expiration = trx.transaction->tapos().expiration().unpack();
      psio::to_key(std::tuple{static_cast<std::uint32_t>(expiration.time_since_epoch().count()),
                              AppliedTrx::id64(trxIdOf(trx))},
                   key);
      return t.kvGetRaw(DbId::service, key).has_value();
   }

   // An account's row in the accounts service (table 1), as it is stored
   std::vector<char> accountRaw(TestChain& t, AccountNumber account)
   {
      auto key = psibase::tablePrefix(Accounts::service, 1);
      key.push_back(0);
      psio::to_key(std::tuple{account}, key);
      return t.kvGetRaw(DbId::service, key).value();
   }
   Account accountRow(TestChain& t, AccountNumber account)
   {
      return psio::from_pssz<Account>(accountRaw(t, account));
   }

   Action nopOf(AccountNumber sender, std::uint32_t tag)
   {
      return Action{.sender = sender, .service = AccountNumber{"nop"}, .rawData = psio::to_pssz(tag)};
   }
   // A sequenced transaction that names the head
   SignedTransaction sequencedTrx(TestChain& t, std::vector<Action> actions, std::uint32_t sequence)
   {
      Transaction trx;
      t.fillTaposSequenced(trx, sequence);
      trx.actions = std::move(actions);
      return t.signTransaction(std::move(trx));
   }
   SignedTransaction sequencedTrxWhole(TestChain&          t,
                                       std::vector<Action> actions,
                                       std::uint64_t       sequence)
   {
      Transaction trx;
      t.fillTaposSequenced(trx, 0);
      trx.tapos.expiration = TimePointSec{Seconds{static_cast<std::int64_t>(sequence)}};
      trx.actions          = std::move(actions);
      return t.signTransaction(std::move(trx));
   }
   // A chain with alice and bob, in a block of its own that tests fill
   struct ReplayChain
   {
      DefaultTestChain t;
      AccountNumber    alice;
      AccountNumber    bob;
      ReplayChain()
      {
         t.setAutoBlockStart(false);
         t.startBlock();
         alice = t.addAccount("alice");
         bob   = t.addAccount("bob");
         t.startBlock();
      }
      Result<void> push(const SignedTransaction& trx) { return Result<void>{t.pushTransaction(trx)}; }
   };
}  // namespace

TEST_CASE("Transact sequenced: increasing accepted; equal and lower refused; a gap accepted")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   CHECK(accountRow(t, c.alice).txSequence == 0);

   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 2)}, now + 1)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 1);

   // Equal: another transaction with the sequence just used
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 3)}, now + 1))
             .failed("transaction sequence " + std::to_string(now + 1) + " is not above the last of alice"));
   // Lower, and the very first one again
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 4)}, now - 5)).failed("is not above the last of alice"));
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now)).failed("is not above the last of alice"));
   CHECK(accountRow(t, c.alice).txSequence == now + 1);

   // A gap
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 5)}, now + 500)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 500);
   // and what the gap passed over is dead, in a later block too
   t.startBlock();
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 6)}, now + 499)).failed("is not above the last of alice"));
}

TEST_CASE("Transact sequenced: at most an hour above the block's time")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   REQUIRE(maxSequenceAhead == 3600);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now + 3601))
             .failed("transaction sequence is more than 3600 above the block's time in seconds"));
   CHECK(accountRow(t, c.alice).txSequence == 0);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 2)}, now + 3600)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 3600);
   // A faulty wallet cannot put the account out of use: the next second
   // has the next sequence.
   t.startBlock();
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 3)}, secondsOf(t) + 3600)).succeeded());
   // (0 is no sequence.)
   CHECK(c.push(sequencedTrx(t, {nopOf(c.bob, 4)}, 0)).failed("transaction sequence must be above 0"));
}

TEST_CASE("Transact sequenced: a sequence above 32 bits is stored whole, and read whole")
{
   ReplayChain c;
   auto&       t = c.t;
   t.startBlock(TimePointSec{Seconds{std::int64_t{0xffff'ffff} - 1000}});
   const std::uint64_t whole = (std::uint64_t{1} << 32) + 5;
   CHECK(c.push(sequencedTrxWhole(t, {nopOf(c.alice, 1)}, whole)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == whole);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 2)}, 6))
             .failed("transaction sequence 6 is not above the last of alice, 4294967301"));
   CHECK(c.push(sequencedTrxWhole(t, {nopOf(c.alice, 3)}, whole))
             .failed("transaction sequence 4294967301 is not above the last of alice, 4294967301"));
   CHECK(c.push(sequencedTrxWhole(t, {nopOf(c.alice, 4)}, whole + 1)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == whole + 1);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.bob, 5)}, 0xffff'ffffu)).succeeded());
   t.finishBlock();

   auto asked = [&](std::string_view name, std::string_view member)
   {
      const std::string query = "query { getAccount(accountName: \"" + std::string{name} +
                                "\") { " + std::string{member} + " } }";
      auto reply = t.post(Accounts::service, "/graphql", GraphQLBody{query});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   auto refusalFor = [](std::string_view name)
   {
      return "the last transaction sequence of " + std::string{name} +
             " is above the 32 bits it is answered in";
   };
   for (std::string_view member : {"txSequence", "authService", "hasCode"})
   {
      const auto alices = asked("alice", member);
      INFO(member << ": " << alices.second);
      CHECK(alices.first == HttpStatus::internalServerError);
      CHECK(alices.second.find(refusalFor("alice")) != std::string::npos);
   }
   const auto bobs = asked("bob", "txSequence");
   INFO(bobs.second);
   REQUIRE(bobs.first == HttpStatus::ok);
   const auto answer = psio::from_ijson<psio::json_value>(
       std::span<const char>{bobs.second.data(), bobs.second.size()});
   const auto* data = answer.find("data");
   REQUIRE(data != nullptr);
   const auto* row = data->find("getAccount");
   REQUIRE(row != nullptr);
   const auto* sequence = row->find("txSequence");
   REQUIRE(sequence != nullptr);
   CHECK(psio::to_ijson(*sequence) == "4294967295");

   const auto atTheDoor =
       pushAt(t, "block", PsszBody{sequencedTrx(t, {nopOf(c.alice, 6)}, 7)}).get();
   ownRefusalOf(atTheDoor, "transaction sequence 7 is not above the last of alice, 4294967302: "
                           "this or a later transaction of the account was applied");

   t.startBlock();
   CHECK(c.push(sequencedTrxWhole(t, {nopOf(c.bob, 7)}, std::uint64_t{1} << 32)).succeeded());
   CHECK(accountRow(t, c.bob).txSequence == std::uint64_t{1} << 32);
   t.finishBlock();
   const auto bobsAbove = asked("bob", "txSequence");
   INFO(bobsAbove.second);
   CHECK(bobsAbove.first == HttpStatus::internalServerError);
   CHECK(bobsAbove.second.find(refusalFor("bob")) != std::string::npos);
}

TEST_CASE("Transact sequenced: each account its own; the first action's sender's")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now + 100)).succeeded());
   // Bob's sequences are his own: lower than alice's last is fine.
   CHECK(c.push(sequencedTrx(t, {nopOf(c.bob, 2)}, now + 1)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 100);
   CHECK(accountRow(t, c.bob).txSequence == now + 1);

   // Actions of two senders: the sequence is the first one's.
   CHECK(c.push(sequencedTrx(t, {nopOf(c.bob, 3), nopOf(c.alice, 3)}, now + 50)).succeeded());
   CHECK(accountRow(t, c.bob).txSequence == now + 50);
   CHECK(accountRow(t, c.alice).txSequence == now + 100);
   // (now + 60 is below alice's last, and she is not the first sender.)
   CHECK(c.push(sequencedTrx(t, {nopOf(c.bob, 4), nopOf(c.alice, 4)}, now + 60)).succeeded());
   // With alice first it is hers, and too low.
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 5), nopOf(c.bob, 5)}, now + 70))
             .failed("is not above the last of alice"));
   CHECK(accountRow(t, c.bob).txSequence == now + 60);
}

TEST_CASE("Transact sequenced: a transaction that fails uses no sequence")
{
   ReplayChain c;
   auto&       t        = c.t;
   const auto  now      = secondsOf(t);
   auto        accounts = transactor<Accounts>{c.alice, Accounts::service};
   // (An action that is refused: it is transact's alone.)
   auto failing = sequencedTrx(t, {nopOf(c.alice, 0), accounts.useTxSeq(c.alice, now + 99)}, now + 10);
   CHECK(c.push(failing).failed("only transact may use a transaction sequence"));
   CHECK(accountRow(t, c.alice).txSequence == 0);
   // The same sequence is still to be had, by this one again or another.
   CHECK(c.push(failing).failed("only transact may use a transaction sequence"));
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now + 10)).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 10);
}

TEST_CASE("Transact: a trial run uses no sequence and leaves no row")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   // (A trial runs in the state of the head block.)
   t.startBlock();
   auto trial = [&](const SignedTransaction& trx)
   {
      transactor<Transact> transact{RTransact::service, Transact::service};
      Action               act = transact.execTrx(trx.transaction, true, std::nullopt);
      return psibase::tester::runAction(t.nativeHandle(), RunMode::speculative, true, act);
   };
   auto sequenced = sequencedTrx(t, {nopOf(c.alice, 1)}, now + 5);
   auto first     = trial(sequenced);
   INFO(first.error.value_or(""));
   REQUIRE(!first.error);
   // The trial ran the storing call,
   CHECK(calls(first, Accounts::service, "useTxSeq"));
   // and the account's row is as it was: the trial can be run again, and
   // the transaction is applied afterwards.
   CHECK(accountRow(t, c.alice).txSequence == 0);
   CHECK(!trial(sequenced).error);
   CHECK(c.push(sequenced).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 5);

   // Not sequenced: the trial leaves no row.
   auto plain  = t.signTransaction(t.makeTransaction({nopOf(c.alice, 2)}, 5));
   auto before = appliedRows(t, nowOf(t)).rows;
   CHECK(!trial(plain).error);
   CHECK(!hasAppliedRow(t, plain));
   CHECK(appliedRows(t, nowOf(t)).rows == before);
   CHECK(!trial(plain).error);
   CHECK(c.push(plain).succeeded());
   CHECK(hasAppliedRow(t, plain));
}

TEST_CASE("Transact sequenced: it names a block the chain holds, in either form")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   auto        trx = [&](auto&& change)
   {
      Transaction result;
      t.fillTaposSequenced(result, now + 1);
      result.actions = {nopOf(c.alice, 1)};
      change(result.tapos);
      return t.signTransaction(std::move(result));
   };
   // (a young chain: no block has the number 128 yet, and the head is
   // not the last block before one)
   const auto head = headNumOf(t);
   REQUIRE(head >= 2);
   REQUIRE(head < 126);
   // Index 0 is block 128's, the index after the head's is the next
   // block's, and 129 is block 8,192's: no such block yet
   CHECK(c.push(trx([](Tapos& tapos) { tapos.refBlockIndex = 0; }))
             .failed(namesNoBlock));
   CHECK(c.push(trx([&](Tapos& tapos) { tapos.refBlockIndex = (head + 1) & 0x7f; }))
             .failed(namesNoBlock));
   CHECK(c.push(trx([](Tapos& tapos) { tapos.refBlockIndex = 0x81; }))
             .failed(namesNoBlock));
   CHECK(accountRow(t, c.alice).txSequence == 0);
   // The head's index is as fillTaposSequenced gives it
   CHECK(c.push(trx([](Tapos&) {})).succeeded());
   // The long form: index 128 on a young chain names the chain's first
   // block, and a sequenced transaction may name it
   {
      Transaction old;
      t.fillTaposSequenced(old, now + 2);
      old.tapos.refBlockIndex = 0x80;
      old.actions             = {nopOf(c.alice, 3)};
      CHECK(c.push(t.signTransaction(std::move(old))).succeeded());
      CHECK(accountRow(t, c.alice).txSequence == now + 2);
   }
   // A flag this build does not know is refused, as before.
   Transaction unknown;
   t.fillTapos(unknown);
   unknown.tapos.flags = 0x0004;
   unknown.actions     = {nopOf(c.alice, 2)};
   CHECK(c.push(t.signTransaction(std::move(unknown))).failed("unsupported flags on transaction"));
   REQUIRE(Tapos::valid_flags == 0x0003);
}

TEST_CASE("Transact sequenced: valid while the head is at most 120 blocks after its reference block")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   REQUIRE(sequencedLifetimeBlocks == 120);
   const auto reference = headNumOf(t);
   // Three transactions that name the head as it is now
   auto early = sequencedTrx(t, {nopOf(c.alice, 1)}, now + 1);
   auto last  = sequencedTrx(t, {nopOf(c.alice, 2)}, now + 2);
   auto late  = sequencedTrx(t, {nopOf(c.alice, 3)}, now + 3);
   CHECK(referenceBlockAge(reference, early.transaction->tapos().refBlockIndex()) == 0);
   CHECK(c.push(early).succeeded());
   for (int i = 0; i < 120; ++i)
      t.startBlock();
   // The head is 120 blocks after it: accepted.
   REQUIRE(headNumOf(t) == reference + 120);
   CHECK(c.push(last).succeeded());
   CHECK(accountRow(t, c.alice).txSequence == now + 2);
   // 121: refused, and for that alone (its sequence is above the last).
   t.startBlock();
   REQUIRE(headNumOf(t) == reference + 121);
   CHECK(c.push(late).failed("transaction's reference block is more than 120 blocks old"));
   CHECK(accountRow(t, c.alice).txSequence == now + 2);
   // Signed again over a recent block, with the same sequence, it is applied.
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 3)}, now + 3)).succeeded());
   // The 120 blocks are asked of the short form only: the chain's first
   // block, named in the long form (index 128), is more than 120 blocks
   // back and a sequenced transaction that names it is applied.
   {
      REQUIRE(headNumOf(t) > 2 + 120);
      Transaction old;
      t.fillTaposSequenced(old, now + 4);
      old.tapos.refBlockIndex = 0x80;
      old.actions             = {nopOf(c.alice, 4)};
      CHECK(c.push(t.signTransaction(std::move(old))).succeeded());
      CHECK(accountRow(t, c.alice).txSequence == now + 4);
   }

   // The arithmetic: the block an index names is the latest one at or
   // below the head with that number modulo 128.
   CHECK(referenceBlockAge(130, 130 & 0x7f) == 0);
   CHECK(referenceBlockAge(130, 2) == 0);
   CHECK(referenceBlockAge(130, 10) == 120);
   CHECK(referenceBlockAge(130, 9) == 121);
   CHECK(referenceBlockAge(130, 3) == 127);
   CHECK(referenceBlockAge(5, 127) == 6);
}

TEST_CASE("Accounts: a sequence is a field of the account's row, stored for transact alone")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   // An account that changed its authority: authSequence is not 0.
   REQUIRE(t.from(c.alice).to<Accounts>().setAuthServ(AuthAny::service).succeeded());
   const auto rawBefore = accountRaw(t, c.alice);
   const auto before    = accountRow(t, c.alice);
   CHECK(before.authSequence == 1);
   CHECK(before.txSequence == 0);
   // The row: two names, authSequence, the eight bytes of the sequence, the
   // sixteen bytes of the packed full name, the one byte of its state, and
   // the one byte a packed record of this shape begins with.
   CHECK(rawBefore.size() == 1 + 8 + 8 + 8 + 8 + 16 + 1);

   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now + 7)).succeeded());
   const auto rawAfter = accountRaw(t, c.alice);
   const auto after    = accountRow(t, c.alice);
   // The same size, and nothing changed but the sequence.
   CHECK(rawAfter.size() == rawBefore.size());
   CHECK(after.txSequence == now + 7);
   CHECK(after.authSequence == before.authSequence);
   CHECK(after.authService == before.authService);
   CHECK(after.accountNum == before.accountNum);
   // A change of authority does not touch the sequence.
   t.startBlock();
   REQUIRE(t.from(c.alice).to<Accounts>().setAuthServ(AuthAny::service).succeeded());
   CHECK(accountRow(t, c.alice).authSequence == before.authSequence + 1);
   CHECK(accountRow(t, c.alice).txSequence == now + 7);

   // Nobody but transact stores one: not the account, not accounts itself.
   CHECK(t.from(c.alice).to<Accounts>().useTxSeq(c.alice, now + 100).failed(
       "only transact may use a transaction sequence"));
   CHECK(t.from(Accounts::service).to<Accounts>().useTxSeq(c.alice, now + 100).failed(
       "only transact may use a transaction sequence"));
   CHECK(accountRow(t, c.alice).txSequence == now + 7);

   // A sequenced transaction leaves no row in transact's table.
   const auto rows = appliedRows(t, nowOf(t)).rows;
   CHECK(c.push(sequencedTrx(t, {nopOf(c.alice, 2)}, now + 8)).succeeded());
   CHECK(appliedRows(t, nowOf(t)).rows == rows);
}

TEST_CASE("Transact hash: expires after the block's time and at most 10 seconds after it")
{
   ReplayChain c;
   auto&       t = c.t;
   REQUIRE(hashWindow == Seconds{10});
   CHECK(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, 1)}, 10))).succeeded());
   CHECK(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, 2)}, 11)))
             .failed("transaction was submitted too early: it may expire at most 10 seconds"));
   CHECK(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, 3)}, 1))).succeeded());
   // At the block's own time it has expired.
   CHECK(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, 4)}, 0)))
             .failed("transaction has expired"));

   // One that was too early is applied once the block's time has come near.
   auto ahead = t.signTransaction(t.makeTransaction({nopOf(c.alice, 5)}, 12));
   CHECK(c.push(ahead).failed("transaction was submitted too early"));
   t.startBlock();
   t.startBlock();
   CHECK(c.push(ahead).succeeded());
}

TEST_CASE("Transact hash: an expiration 2^58 seconds from a good one is refused")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  far = [&](std::uint32_t tag, std::int64_t turns)
   {
      auto trx = t.makeTransaction({nopOf(c.alice, tag)}, 5);
      trx.tapos.expiration += Seconds{turns * (std::int64_t{1} << 58)};
      return t.signTransaction(std::move(trx));
   };
   CHECK(c.push(far(1, -1)).failed("transaction has expired"));
   CHECK(c.push(far(2, 1))
             .failed("transaction was submitted too early: it may expire at most 10 seconds"));
   CHECK(c.push(far(1, 0)).succeeded());
}

namespace
{
   struct TransactionAndMore
   {
      Tapos                        tapos;
      std::vector<Action>          actions;
      std::vector<Claim>           claims;
      std::optional<std::uint32_t> more;
      PSIO_REFLECT(TransactionAndMore, tapos, actions, claims, more)
   };
}  // namespace

TEST_CASE("Transact: a transaction with a member this build does not know is refused")
{
   ReplayChain c;
   auto&       t        = c.t;
   const auto  packedAs = [&](std::optional<std::uint32_t> more)
   {
      auto trx = t.makeTransaction({nopOf(c.alice, 1)}, 5);
      return SignedTransaction{psio::shared_pssz<Transaction>::unchecked(
          psio::to_pssz(TransactionAndMore{trx.tapos, trx.actions, trx.claims, more}))};
   };
   CHECK(c.push(packedAs(7)).failed("transaction has invalid format"));
   CHECK(c.push(packedAs(std::nullopt)).succeeded());
}

TEST_CASE("push_transaction: the largest transactions a chain accepts, signed by a key")
{
   DefaultTestChain      t;
   auto                  alice = t.addAccount("alice");
   constexpr std::size_t MiB   = 1024 * 1024;
   REQUIRE(t.from(Transact::service).to<Transact>().setMaxBlockSize(8 * MiB).succeeded());
   t.setAuth<AuthSig::AuthSig>(alice, aliceKeys.first);
   t.finishBlock();
   const auto signedOf = [&](std::size_t size)
   {
      return t.signTransaction(
          t.makeTransaction({Action{.sender  = alice,
                                    .service = Nop::service,
                                    .method  = MethodNumber{"nop"},
                                    .rawData = std::vector<char>(size, 'x')}}),
          {aliceKeys});
   };

   SECTION("8 MiB in a block")
   {
      CHECK(TraceResult{t.pushTransaction(signedOf(8 * MiB - 4096))}.succeeded());
      t.finishBlock();
   }
   SECTION("the largest that can be pushed, waiting for `block`")
   {
      auto reply = pushAt(t, "block", PsszBody{signedOf(5 * MiB - 2048)});
      CHECK(!reply.poll());
      t.finishBlock();
      auto answer = reply.get<PushReply>();
      CHECK(answer.level == "block");
      CHECK(answer.outcome == "ok");
   }
}

TEST_CASE("Transact hash: a transaction is applied once, and after its window it has expired")
{
   ReplayChain c;
   auto&       t      = c.t;
   auto        first  = t.signTransaction(t.makeTransaction({nopOf(c.alice, 1)}, 3));
   auto        second = t.signTransaction(t.makeTransaction({nopOf(c.alice, 2)}, 3));
   REQUIRE(first.transaction->tapos().expiration().unpack() ==
           second.transaction->tapos().expiration().unpack());
   REQUIRE(trxIdOf(first) != trxIdOf(second));
   // Two different transactions with the same expiration are both applied,
   CHECK(c.push(first).succeeded());
   CHECK(c.push(second).succeeded());
   CHECK(hasAppliedRow(t, first));
   CHECK(hasAppliedRow(t, second));
   // and each of them only once: in the same block, and in a later one.
   CHECK(c.push(first).failed("duplicate transaction"));
   t.startBlock();
   CHECK(c.push(first).failed("duplicate transaction"));
   CHECK(c.push(second).failed("duplicate transaction"));
   // When its expiration has passed it is refused as expired, whether or
   // not its row is still there.
   t.startBlock();
   t.startBlock();
   CHECK(c.push(first).failed("transaction has expired"));
   CHECK(c.push(second).failed("transaction has expired"));
}

// THE TABLE STAYS NEAR THE TRANSACTIONS OF ONE WINDOW: each transaction
// removes up to two rows whose expiration has passed before it adds its own,
// and never more; the start of a block removes none and adds none.
TEST_CASE("Transact hash: each transaction removes up to two expired rows; a block's start none")
{
   ReplayChain c;
   auto&       t     = c.t;
   auto        count = [&] { return appliedRows(t, nowOf(t)); };
   std::uint32_t tag = 0;
   auto          one = [&](std::uint32_t lifetime)
   { REQUIRE(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, ++tag)}, lifetime))).succeeded()); };
   // Past the chain's own first transactions (the boot's expire a minute
   // and more ahead), and what they left is removed, two for each
   // transaction, until nothing expired stands.
   for (int i = 0; i < 90; ++i)
      t.startBlock();
   for (int round = 0; round < 12 && count().rows > 2; ++round)
   {
      while (count().passed > 0)
         one(1);
      t.startBlock();
      t.startBlock();
   }
   while (count().passed > 0)
      one(10);
   REQUIRE(count().passed == 0);
   REQUIRE(count().rows <= 3);

   // A BURST: 40 transactions in one block, none of them expired yet.
   const auto base = count().rows;
   for (int i = 0; i < 40; ++i)
      one(2);
   CHECK(count().rows == base + 40);
   CHECK(count().passed == 0);
   // Their time passes. The blocks' starts remove nothing and add nothing.
   for (int i = 0; i < 3; ++i)
      t.startBlock();
   auto standing = count();
   CHECK(standing.rows == base + 40);
   CHECK(standing.passed == 40);
   t.startBlock();
   CHECK(count().rows == standing.rows);

   // A TRICKLE: each transaction removes two and adds one, no more.
   auto rows = standing.rows;
   while (count().passed >= 2)
   {
      one(10);
      CHECK(count().rows == rows - 1);
      rows -= 1;
   }
   // One expired row left, or none: the next removes what there is.
   auto left = count().passed;
   one(10);
   CHECK(count().rows == rows + 1 - left);
   CHECK(count().passed == 0);
   // With nothing expired a transaction only adds its row.
   rows = count().rows;
   one(10);
   CHECK(count().rows == rows + 1);
}

TEST_CASE("Transact hash: a row is its key and 12 bytes; what a transaction costs the state")
{
   ReplayChain c;
   auto&       t = c.t;
   for (int i = 0; i < 20; ++i)
      REQUIRE(c.push(t.signTransaction(t.makeTransaction({nopOf(c.alice, 100 + i)}, 5))).succeeded());
   auto found = appliedRows(t, nowOf(t));
   REQUIRE(found.rows >= 20);
   // No row is larger than its key: the value is the expiration and the
   // 64 bits of the id, which the key holds too after the table's prefix.
   CHECK(found.maxValue == 12);
   CHECK(found.minKey == 23);
   CHECK(found.minKey > found.maxValue);
   CHECK(found.bytes == found.rows * (found.minKey + 12));

   // A sequenced transaction: the account's row before and after.
   const auto now    = secondsOf(t);
   const auto rowLen = accountRaw(t, c.alice).size();
   const auto rows   = found.rows;
   REQUIRE(c.push(sequencedTrx(t, {nopOf(c.alice, 1)}, now + 1)).succeeded());
   CHECK(accountRaw(t, c.alice).size() == rowLen);
   CHECK(appliedRows(t, nowOf(t)).rows == rows);
   WARN("replay protection, state per transaction: hash mode one row of " << found.minKey
        << " bytes of key and 12 of value, removed by a later transaction; sequenced mode no row, the "
           "account's row of " << rowLen << " bytes rewritten at that size");
}

TEST_CASE("Transact: the start of a block and the boot's transactions")
{
   // The node's own start-of-block transaction is accepted as before (the
   // chain below runs blocks) and writes no row: a block with nothing in
   // it leaves the table as it was.
   ReplayChain c;
   auto&       t = c.t;
   for (int i = 0; i < 4; ++i)
      t.startBlock();
   auto before = appliedRows(t, nowOf(t)).rows;
   for (int i = 0; i < 5; ++i)
      t.startBlock();
   CHECK(appliedRows(t, nowOf(t)).rows == before);

   // A start of block cannot be pushed by anyone else, with or without
   // the flag: it has been run.
   Transaction start;
   start.tapos.expiration = nowOf(t) + Seconds{1};
   start.actions = {Action{.sender  = AccountNumber{},
                           .service = Transact::service,
                           .method  = MethodNumber{"startBlock"},
                           .rawData = psio::to_pssz(std::tuple())}};
   CHECK(c.push(t.signTransaction(Transaction{start})).failed("startBlock has already been run"));
   start.tapos.flags = Tapos::sequenced_flag;
   CHECK(c.push(t.signTransaction(Transaction{start})).failed("startBlock is not a sequenced transaction"));
}

// BOOT: the transactions of a chain's boot have no block to name and are
// signed before the chain runs, so they are not held to the window (the
// tester signs them 30 seconds and more ahead: every chain in this file
// booted that way). They are protected from being applied twice like any
// transaction that is not sequenced: each has its row.
TEST_CASE("Transact: the boot's transactions are not held to the window, and have their rows")
{
   DefaultTestChain t;
   auto             now    = nowOf(t);
   auto             prefix = psibase::tablePrefix(Transact::service, 3);
   prefix.push_back(0);
   // The first row that expires later than any transaction could now
   auto key = prefix;
   psio::to_key(std::tuple{static_cast<std::uint32_t>(
                    (now + hashWindow + Seconds{1}).time_since_epoch().count())},
                key);
   auto beyond = t.kvGreaterEqualRaw(DbId::service, key, prefix.size());
   REQUIRE(beyond.has_value());
   CHECK(beyond->size() == 12);
}

// RTransact (gofractally/psibase#2512): what it asks of the chain about a
// transaction it holds, and the order it hands transactions to the node in.
TEST_CASE("RTransact: one sender's sequenced transactions are handed out in the order of their sequences")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   t.setAutoBlockStart(true);
   t.setAutoRun(false);
   // (A push is looked at in the state of the head block.)
   t.startBlock();
   t.finishBlock();
   auto third  = sequencedTrx(t, {nopOf(c.alice, 3)}, now + 30);
   auto first  = sequencedTrx(t, {nopOf(c.alice, 1)}, now + 10);
   auto second = sequencedTrx(t, {nopOf(c.alice, 2)}, now + 20);
   auto other  = sequencedTrx(t, {nopOf(c.bob, 9)}, now + 1);
   // Pushed out of order, with bob's in between
   auto thirdReply  = pushAt(t, "block", PsszBody{third});
   auto otherReply  = pushAt(t, "block", PsszBody{other});
   auto firstReply  = pushAt(t, "block", PsszBody{first});
   auto secondReply = pushAt(t, "block", PsszBody{second});
   while (t.runQueueItem())
   {
   }
   // Handed out: alice's in the order of their sequences, each applied.
   std::vector<std::uint64_t> applied;
   while (auto trace = t.pushNextTransaction())
   {
      INFO(trace->error.value_or(""));
      CHECK(!trace->error);
      applied.push_back(accountRow(t, c.alice).txSequence);
   }
   REQUIRE(applied.size() == 4);
   CHECK(std::ranges::is_sorted(applied));
   CHECK(applied.back() == now + 30);
   CHECK(accountRow(t, c.bob).txSequence == now + 1);
   t.finishBlock();
   for (auto* reply : {&firstReply, &secondReply, &thirdReply, &otherReply})
      CHECK(reply->get<PushReply>().outcome == "ok");
}

TEST_CASE("RTransact: a pending sequenced transaction that a later one passed is answered at once")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   t.setAutoBlockStart(true);
   t.setAutoRun(false);
   t.startBlock();
   t.finishBlock();
   std::string_view level = GENERATE("block", "final");
   INFO("wait_for=" << level);
   auto lower = sequencedTrx(t, {nopOf(c.alice, 1)}, now + 10);
   auto reply = pushAt(t, level, PsszBody{lower});
   // Tried and queued; no block takes it.
   while (t.runQueueItem())
   {
   }
   CHECK(!reply.poll());
   // A later transaction of the account is applied, from somewhere else.
   REQUIRE(Result<void>{t.pushTransaction(sequencedTrx(t, {nopOf(c.alice, 2)}, now + 20))}.succeeded());
   CHECK(!reply.poll());
   // The block ends: the lower one is dead, and whoever waits is told now,
   // long before its reference block is too old.
   t.finishBlock();
   auto answer = reply.get<PushReply>();
   CHECK(answer.level == "block");
   CHECK(answer.outcome == "expired");
   CHECK(answer.id == idOf(lower));
   CHECK(!answer.block);
   CHECK(!answer.trace);
   REQUIRE(!!answer.error);
   CHECK(*answer.error == "A later transaction of this account was applied; sign it again.");
   // (an `expired` reply carries no refusal)
   CHECK(!answer.refusal);
   // It is not handed to the node any more,
   t.startBlock();
   CHECK(!t.pushNextTransaction());
   // and pushed again it is refused at once.
   auto again = pushAt(t, "block", PsszBody{lower}).get();
   CHECK(again.status != HttpStatus::ok);
   CHECK(textOf(again).contains("is not above the last of alice"));
   CHECK(textOf(again).contains("this or a later transaction of the account was applied"));
   // The refusal, with the id: the words are its bytes and its text
   REQUIRE(again.contentType == "application/json");
   auto refusal = psio::from_json<PushRefusal>(textOf(again));
   CHECK(ownRefusalOf(again, refusal.text).error.trxId == idOf(lower));
}

TEST_CASE("RTransact: a pending sequenced transaction that a sequence above 32 bits passed is answered at once")
{
   ReplayChain c;
   auto&       t = c.t;
   t.startBlock(TimePointSec{Seconds{std::int64_t{0xffff'ffff} - 1000}});
   t.setAutoBlockStart(true);
   t.setAutoRun(false);
   t.startBlock();
   t.finishBlock();
   auto lower = sequencedTrx(t, {nopOf(c.alice, 1)}, 7);
   auto reply = pushAt(t, "block", PsszBody{lower});
   while (t.runQueueItem())
   {
   }
   CHECK(!reply.poll());
   const std::uint64_t whole = (std::uint64_t{1} << 32) + 5;
   REQUIRE(Result<void>{t.pushTransaction(sequencedTrxWhole(t, {nopOf(c.alice, 2)}, whole))}
               .succeeded());
   CHECK(accountRow(t, c.alice).txSequence == whole);
   CHECK(!reply.poll());
   t.finishBlock();
   auto answer = reply.get<PushReply>();
   CHECK(answer.outcome == "expired");
   CHECK(answer.id == idOf(lower));
   REQUIRE(!!answer.error);
   CHECK(*answer.error == "A later transaction of this account was applied; sign it again.");
   t.startBlock();
   CHECK(!t.pushNextTransaction());
}

TEST_CASE("RTransact: a sequenced transaction is known once its sequence is used; a pending one lives by its reference block")
{
   ReplayChain c;
   auto&       t   = c.t;
   const auto  now = secondsOf(t);
   t.setAutoBlockStart(true);
   t.startBlock();
   auto trx = sequencedTrx(t, {nopOf(c.alice, 1)}, now + 10);
   // From a producer, new: validated.
   SECTION("known")
   {
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
      t.startBlock();
      // Applied: a copy from another producer is known, and nothing is run.
      auto again = recvFromProducer(t, trx);
      REQUIRE(!again.error);
      CHECK(!calls(again, Transact::service, "checkFirstAuth"));
      // So is a lower one of the account that never was applied: it is dead.
      auto dead = recvFromProducer(t, sequencedTrx(t, {nopOf(c.alice, 2)}, now + 5));
      REQUIRE(!dead.error);
      CHECK(!calls(dead, Transact::service, "checkFirstAuth"));
      // A higher one is not.
      auto next = recvFromProducer(t, sequencedTrx(t, {nopOf(c.alice, 3)}, now + 11));
      REQUIRE(!next.error);
      CHECK(calls(next, Transact::service, "checkFirstAuth"));
   }
   SECTION("expires with its reference block, not with a time")
   {
      t.setAutoRun(false);
      t.finishBlock();
      const auto reference = headNumOf(t);
      auto       pending   = sequencedTrx(t, {nopOf(c.alice, 4)}, now + 12);
      auto       reply     = pushAt(t, "final", PsszBody{pending});
      while (t.runQueueItem())
      {
      }
      CHECK(!reply.poll());
      // While a block could still hold it, nobody is told it expired.
      std::optional<PushReply> answer;
      while (headNumOf(t) < reference + sequencedLifetimeBlocks && !answer)
      {
         t.startBlock();
         t.finishBlock();
         while (t.runQueueItem())
         {
         }
         answer = reply.poll<PushReply>();
      }
      CHECK(!answer);
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         while (t.runQueueItem())
         {
         }
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->outcome == "expired");
      REQUIRE(!!answer->error);
      CHECK(*answer->error == "The transaction expired before it was in a block.");
   }
}

// THE SAME STATES FOR A SEQUENCED TRANSACTION (gofractally/psibase#2511,
// gofractally/psibase#2512): this node knows the transaction to be in a
// block and has no record of its application. The chain keeps nothing of a
// sequenced transaction but its account's last sequence, so what the node
// knows is that the sequence is used: by this transaction, or by another of
// the account with the same sequence. It says that, at once, and holds
// nobody until the reference block is too old.
namespace
{
   // A push of a sequenced transaction whose sequence is used and of which
   // this node has no record: refused before anything is kept for it.
   void checkSequenceUsed(TestChain& t, AsyncHttpReply reply, std::uint32_t sequence)
   {
      runQueue(t);
      auto got = reply.poll();
      REQUIRE(!!got);
      CHECK(got->status == HttpStatus::internalServerError);
      INFO(textOf(*got));
      CHECK(textOf(*got).contains("transaction sequence " + std::to_string(sequence) +
                                  " is not above the last of alice, " + std::to_string(sequence)));
      CHECK(textOf(*got).contains("this or a later transaction of the account was applied"));
      ownRefusalOf(*got, txSequenceUsed("alice"_a, sequence, sequence));
      // Nothing is kept for it: no block is offered it again.
      t.startBlock();
      CHECK(!t.pushNextTransaction());
   }
}  // namespace

TEST_CASE("push_transaction: a sequenced transaction this node knows to be in a block is answered at once")
{
   ReplayChain c;
   auto&       t = c.t;
   t.setAutoBlockStart(true);
   // (A push is looked at in the state of the head block.)
   t.startBlock();
   t.finishBlock();
   const auto       sequence = secondsOf(t) + 10;
   auto             trx      = sequencedTrx(t, {nopOf(c.alice, 1)}, sequence);
   const auto       reference = headNumOf(t);
   std::string_view level    = GENERATE("block", "final");
   INFO("wait_for=" << level);
   t.setAutoRun(false);

   auto handedOver = [&]
   {
      auto trace = recvFromProducer(t, trx);
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      runQueue(t);
   };

   SECTION("handed over by a producer, in an irreversible block: its sequence is used")
   {
      handedOver();
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      for (int i = 0; i < 3; ++i)
      {
         t.startBlock();
         t.finishBlock();
      }
      CHECK(accountRow(t, c.alice).txSequence == sequence);
      checkSequenceUsed(t, pushAt(t, level, PsszBody{trx}), sequence);
   }
   SECTION("handed over by a producer, in the block that has just ended: its sequence is used")
   {
      handedOver();
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      checkSequenceUsed(t, pushAt(t, level, PsszBody{trx}), sequence);
   }
   SECTION("handed over by a producer, applied in the block being built: answered when it ends")
   {
      // The push arrives after the transaction was applied and before its
      // block has ended: what the push reads is the block before, where
      // the sequence is not used yet.
      t.setAutoBlockStart(false);
      handedOver();
      t.startBlock();
      applyNext(t);
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      CHECK(!reply.poll());
      t.finishBlock();
      runQueue(t);
      auto answer = reply.poll<PushReply>();
      REQUIRE(!!answer);
      CHECK(answer->level == "block");
      CHECK(answer->outcome == "expired");
      CHECK(answer->id == idOf(trx));
      CHECK(!answer->block);
      CHECK(!answer->trace);
      REQUIRE(!!answer->error);
      CHECK(*answer->error ==
            "This transaction, or another of its account with the same sequence, was applied.");
      // It is not handed to the node any more.
      t.startBlock();
      CHECK(!t.pushNextTransaction());
   }
   SECTION("first pushed here at `speculative`, then applied: its sequence is used")
   {
      auto first = pushAt(t, "speculative", PsszBody{trx});
      runQueue(t);
      REQUIRE(first.get<PushReply>().outcome == "ok");
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      checkSequenceUsed(t, pushAt(t, level, PsszBody{trx}), sequence);
   }

   // The states beside those.
   SECTION("handed over by a producer and in no block yet: waits, and is told of the block")
   {
      handedOver();
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      CHECK(!reply.poll());
      // A block ends without it: still waiting
      t.startBlock();
      t.finishBlock();
      runQueue(t);
      CHECK(!reply.poll());
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto                     in     = headOf(t);
      std::optional<PushReply> answer = reply.poll<PushReply>();
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      INFO(answer->error.value_or(""));
      CHECK(answer->level == level);
      CHECK(answer->outcome == "ok");
      REQUIRE(!!answer->block);
      CHECK(*answer->block == in);
      REQUIRE(!!answer->trace);
      CHECK(!answer->trace->error);
   }
   SECTION("in a block of which this node has the record: answered from the record")
   {
      auto first = pushAt(t, "block", PsszBody{trx});
      runQueue(t);
      t.startBlock();
      applyNext(t);
      t.finishBlock();
      auto in = headOf(t);
      REQUIRE(first.get<PushReply>().outcome == "ok");
      // (Its sequence is used, and the record says by which transaction.)
      CHECK(accountRow(t, c.alice).txSequence == sequence);
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      std::optional<PushReply> answer = reply.poll<PushReply>();
      if (level == "block")
         REQUIRE(!!answer);
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      INFO(answer->error.value_or(""));
      CHECK(answer->level == level);
      CHECK(answer->outcome == "ok");
      REQUIRE(!!answer->block);
      CHECK(*answer->block == in);
   }
   SECTION("handed over by a producer and never in a block: `expired` when its reference block is too old")
   {
      handedOver();
      auto reply = pushAt(t, level, PsszBody{trx});
      runQueue(t);
      CHECK(!reply.poll());
      // While a block could still hold it, nobody is told it expired.
      std::optional<PushReply> answer;
      while (headNumOf(t) < reference + sequencedLifetimeBlocks && !answer)
      {
         t.startBlock();
         t.finishBlock();
         runQueue(t);
         answer = reply.poll<PushReply>();
      }
      CHECK(!answer);
      for (int i = 0; i < 8 && !answer; ++i)
      {
         t.startBlock();
         t.finishBlock();
         runQueue(t);
         answer = reply.poll<PushReply>();
      }
      REQUIRE(!!answer);
      CHECK(answer->level == "block");
      CHECK(answer->outcome == "expired");
      REQUIRE(!!answer->error);
      CHECK(*answer->error == "The transaction expired before it was in a block.");
   }
}

// EVERY ACCOUNT A TRANSACTION IS APPLIED AS IS TOLD (gofractally/psibase#2720).
// `applied(Audience who, Checksum256 id)` names at most 64 accounts
// (maxUiEventAudience), so a transaction with more distinct top-level
// senders is announced with one event for each 64 of them, in action order
// by first occurrence: every sender is in exactly one event's audience. A
// sender left out is not told that a transaction was applied as it, which
// is what a holder of its key and of 64 other accounts would want.
namespace
{
   struct AppliedEvent
   {
      Checksum256                id;
      std::vector<AccountNumber> audience;
   };
   // The `applied` events of the blocks since the last takeEvents, in order
   std::vector<AppliedEvent> takeApplied(TestChain& t)
   {
      const auto appliedType = eventKindBit(EventKind::history) | transactionAppliedBit;
      std::vector<AppliedEvent> result;
      for (const auto& e : t.takeEvents())
      {
         if (e.service != Transact::service ||
             e.kind != static_cast<std::uint32_t>(EventKind::history))
            continue;
         auto event = psio::from_pssz<UiEvent>(e.event);
         auto body  = event.body.decode();
         if (body.type != appliedType)
            continue;
         REQUIRE(body.data.size() > eventNameSize);
         auto args = psio::from_pssz<std::tuple<Audience, Checksum256>>(
             std::span<const char>{body.data}.subspan(eventNameSize));
         // Who the node sends it to is who the event says
         auto readers = std::get<EventReaders>(event.audience).accounts;
         CHECK((readers == std::get<0>(args).readers));
         CHECK(!std::get<0>(args).everyone);
         result.push_back({std::get<1>(args), std::move(readers)});
      }
      return result;
   }
   // A chain with `count` accounts, in a block of its own that tests fill
   struct SendersChain
   {
      DefaultTestChain           t;
      std::vector<AccountNumber> senders;
      explicit SendersChain(std::size_t count)
      {
         t.setAutoBlockStart(false);
         t.startBlock();
         for (std::size_t i = 0; i < count; ++i)
         {
            std::string name = "snd";
            name += static_cast<char>('a' + i / 26);
            name += static_cast<char>('a' + i % 26);
            senders.push_back(t.addAccount(AccountNumber{name}));
         }
         t.startBlock();
         t.takeEvents();
      }
      // One action as each of the senders, in their order
      std::vector<Action> actions() const
      {
         std::vector<Action> result;
         for (std::size_t i = 0; i < senders.size(); ++i)
            result.push_back(nopOf(senders[i], static_cast<std::uint32_t>(i)));
         return result;
      }
   };
   // Applies a transaction with one action as each of `count` accounts and
   // checks who was told: every sender once, in action order, 64 to an event
   void checkEverySenderIsTold(std::size_t count)
   {
      SendersChain c{count};
      auto&        t   = c.t;
      auto         trx = t.signTransaction(t.makeTransaction(c.actions(), 5));
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
      t.startBlock();
      auto applied = takeApplied(t);
      std::vector<AccountNumber> told;
      for (const auto& event : applied)
      {
         CHECK(event.id == trxIdOf(trx));
         CHECK(!event.audience.empty());
         CHECK(event.audience.size() <= maxUiEventAudience);
         told.insert(told.end(), event.audience.begin(), event.audience.end());
      }
      // Every sender in exactly one event, none twice, none left out
      CHECK((told == c.senders));
      CHECK(applied.size() == (count + maxUiEventAudience - 1) / maxUiEventAudience);
   }
}  // namespace

TEST_CASE("Transact applied: three senders, one of them twice: one event")
{
   SendersChain c{3};
   auto&        t       = c.t;
   auto         actions = c.actions();
   actions.push_back(nopOf(c.senders[0], 99));
   auto trx = t.signTransaction(t.makeTransaction(std::move(actions), 5));
   REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   t.startBlock();
   auto applied = takeApplied(t);
   REQUIRE(applied.size() == 1);
   CHECK(applied[0].id == trxIdOf(trx));
   CHECK((applied[0].audience == c.senders));
}

TEST_CASE("Transact applied: 64 senders: one event")
{
   checkEverySenderIsTold(64);
}

TEST_CASE("Transact applied: the 65th sender is told, in a second event")
{
   checkEverySenderIsTold(65);
}

TEST_CASE("Transact applied: 130 senders: three events, every sender in exactly one")
{
   checkEverySenderIsTold(130);
}

TEST_CASE("Transact applied: a failed transaction and a trial run tell nobody")
{
   SendersChain c{65};
   auto&        t = c.t;
   // The last action fails: the transaction is in no block
   auto actions = c.actions();
   actions.push_back(Action{.sender = c.senders[0], .service = AccountNumber{"no-such-svc"}});
   auto failed = t.signTransaction(t.makeTransaction(std::move(actions), 5));
   CHECK(Result<void>{t.pushTransaction(failed)}.failed(""));
   // A trial run of one that would be applied
   auto trx = t.signTransaction(t.makeTransaction(c.actions(), 6));
   {
      transactor<Transact> transact{RTransact::service, Transact::service};
      Action               act = transact.execTrx(trx.transaction, true, std::nullopt);
      auto trial = psibase::tester::runAction(t.nativeHandle(), RunMode::speculative, true, act);
      INFO(trial.error.value_or(""));
      CHECK(!trial.error);
   }
   t.startBlock();
   CHECK(takeApplied(t).empty());
   // (and applied, it is announced: the trial above was of this one)
   REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   t.startBlock();
   CHECK(takeApplied(t).size() == 2);
}

// THE BILLING SERVICE OF THE CASES BELOW IS A STAND-IN of 212 bytes, given
// as its bytes (its text is beside them; their sha256 is
// ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561). It
// takes every call. To the queue's `canPushTransaction` it answers one
// byte, 1: yes, so while it is named the queue hands out what waits, and
// a `next` that hands out nothing says something of the queue. To every
// other call it answers one byte, 0, which for `startTransaction` is a
// record of limits that names none. Called `endTransaction` it stores one
// row of 100 bytes, the same row each time. A case gives the bytes to an
// account of its own (`addStandIn`) and has the account `transact` name
// it. (That the answer to the queue is yes is held by the case
// "push_transaction at `block`: the reply carries the proof ...", whose
// transactions wait in the queue while a stand-in is named.)
namespace
{
   // (module
   //   (import "env" "kvPut"
   //     (func $kvPut (param i32 i32 i32 i32 i32 i32) (result i64)))
   //   (import "env" "setRetval" (func $setRetval (param i32 i32)))
   //   (memory (export "memory") 1)
   //   (data (i32.const 16) "stored")
   //   (data (i32.const 32) "\01")
   //   (func (export "psibase_alloc") (param i32) (result i32)
   //     (i32.const 1024))
   //   (func (export "called")
   //     (param $sender i64) (param $service i64) (param $method i64)
   //     (param i32 i32)
   //     ;; 751193765800050688 is the method `endTransaction`
   //     (if (i64.eq (local.get $method) (i64.const 751193765800050688))
   //       (then (drop (call $kvPut (i32.const 0) (i32.const 16)
   //         (i32.const 6) (i32.const 256) (i32.const 100) (i32.const 0)))))
   //     ;; 326819000312659968 is the method `canPushTransaction`: the answer
   //     ;; to it is the byte at 32, which is 1; to any other call the byte
   //     ;; at 900, which is 0
   //     (if (i64.eq (local.get $method) (i64.const 326819000312659968))
   //       (then (call $setRetval (i32.const 32) (i32.const 1)))
   //       (else (call $setRetval (i32.const 900) (i32.const 1))))))
   // clang-format off
   const unsigned char storesInItsEnd[] = {
       0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60,
       0x06, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f,
       0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60, 0x05, 0x7e, 0x7e, 0x7e,
       0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
       0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73,
       0x65, 0x74, 0x52, 0x65, 0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03,
       0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x23, 0x03, 0x06,
       0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
       0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02,
       0x06, 0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02,
       0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00, 0x20, 0x02, 0x42, 0x80,
       0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
       0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41,
       0x00, 0x10, 0x00, 0x1a, 0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b,
       0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40, 0x41, 0x20, 0x41, 0x01,
       0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
       0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72,
       0x65, 0x64, 0x00, 0x41, 0x20, 0x0b, 0x01, 0x01};
   // clang-format on
   static_assert(sizeof(storesInItsEnd) == 212);

   // A new account, `biller`, with the stand-in's code. Nobody has named
   // it yet.
   AccountNumber addStandIn(DefaultTestChain& t)
   {
      // (the stand-in's bytes name the two methods by their numbers)
      REQUIRE(MethodNumber{"endTransaction"}.value == 751193765800050688ull);
      REQUIRE(MethodNumber{"canPushTransaction"}.value == 326819000312659968ull);
      auto       biller = t.addAccount("biller");
      const auto stated = notCompressed(storesInItsEnd);
      REQUIRE(t.from(biller)
                  .to<SetCode>()
                  .setCode(biller, 0, 0, stated.inflatedSize, stated.code)
                  .succeeded());
      return biller;
   }

   // The call of `method` at `service`, wherever it is in the trace
   const ActionTrace* callOf(const ActionTrace& action, AccountNumber service, MethodNumber method)
   {
      if (action.action.service == service && action.action.method == method)
         return &action;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            if (auto* found = callOf(*below, service, method))
               return found;
      return nullptr;
   }

   // The methods `service` was called by in a trace, in the order of the
   // calls
   void methodsAt(const ActionTrace& action, AccountNumber service, std::vector<MethodNumber>& out)
   {
      if (action.action.service == service)
         out.push_back(action.action.method);
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            methodsAt(*below, service, out);
   }
   std::vector<MethodNumber> methodsAt(const TransactionTrace& trace, AccountNumber service)
   {
      std::vector<MethodNumber> out;
      for (const auto& action : trace.actionTraces)
         methodsAt(action, service, out);
      return out;
   }
}  // namespace

// TRANSACT IS TOLD WHICH SERVICE BILLS (gofractally/psibase#3467). Its row
// names the billing service's account, and no row means that nothing
// bills. One action writes the row, `setBillingService`, with an account,
// or with THE NULL ACCOUNT, WHICH SAYS NONE and takes the row away; only
// the account `transact` sends it. `getBillingService` reads it: the
// account, and the null account where none is named. There is one form of
// "none", going in and coming out: no optional account that could also
// hold the null one. The one action Transact takes from a billing service,
// `setTransactionLimits` (another limit for the transaction being run),
// it takes from the service that transaction was started with alone, which
// is the account of the row, and answers the limits in force. No name is
// in the service's code: before this it called the account `vserver` and
// took `resMonitoring` from that name, whoever held it.
//
// WHAT THIS CASE DOES NOT HOLD of that action: that it is refused outside
// the stretch from the return of `startTransaction` to the call of
// `endTransaction` (no service of this build calls back from inside those
// two), and that a limit it names is the one the run is held to (a tester
// gives a test no way to read it). Held for the Rust build by
// `the_call_back_is_refused_outside_its_stretch`,
// `the_call_back_is_refused_every_sender_but_the_service_the_transaction_started_with`
// and
// `a_billing_service_sets_the_limits_of_a_transaction_it_was_started_with`
// of rust/node/psinode-native/tests/system_services.rs.
//
// The service named here is the stand-in above. The same rule is held for
// the Rust build of the service, with which account is called read from the
// traces, by four tests of rust/node/psinode-native/tests/system_services.rs:
// `a_chain_that_set_no_billing_service_calls_none`,
// `only_the_account_transact_sets_the_billing_service`,
// `the_two_calls_and_no_other_reach_the_billing_service` and
// `the_call_back_is_refused_every_sender_but_the_service_the_transaction_started_with`.
//
// THE FIRST CALL. A set that names a service calls it once, in the same
// action: `startBilling`. The call is read from the trace of the set: a
// transaction of that one action makes no other call of a billing service.
// The start that fails here is that of an account with no code. Which call
// is made of which account, and that what is stored up to the start's
// return is not told, is held for the Rust build by four more tests of that
// file:
// `the_set_makes_the_first_call_to_the_service_it_names`,
// `a_set_to_none_calls_nobody_and_a_set_to_another_tells_only_the_new_one`,
// `a_start_action_that_fails_fails_the_set_whole` and
// `what_is_stored_up_to_the_return_of_the_start_is_not_told`.
TEST_CASE("Transact is told which service bills, by the account transact alone")
{
   DefaultTestChain t;
   auto             alice   = t.addAccount("alice");
   const AccountNumber billing = addStandIn(t);
   // (the null account: none)
   const AccountNumber nobody{};
   auto                set = [&](AccountNumber sender, AccountNumber service)
   { return t.from(sender).to<Transact>().setBillingService(service); };
   auto told  = [&] { return t.from(alice).to<Transact>().getBillingService().returnVal(); };
   // A transaction of `sender`'s whose one action asks Transact for the
   // default limit again (no limit named)
   auto limits = [&](AccountNumber sender)
   { return t.from(sender).to<Transact>().setTransactionLimits(TransactionLimits{}); };
   // How the stand-in was called in a set of the account `transact` that
   // names it
   auto calledInItsSet = [&]
   {
      auto named = set(Transact::service, billing);
      REQUIRE(named.succeeded());
      return methodsAt(named.trace(), billing);
   };
   const std::vector<MethodNumber> oneStart{MethodNumber{"startBilling"}};

   // Named by the account `transact`, and the set started it: one call
   CHECK(calledInItsSet() == oneStart);
   CHECK(told() == billing);
   // (a transaction the billing service sends is started with it, like any
   // other: inside it, its call is taken, and answered with the limit in
   // force, which is the default's value)
   {
      auto asked = limits(billing);
      REQUIRE(asked.succeeded());
      CHECK(asked.returnVal().runNs == std::optional<std::uint64_t>{Transact::defaultRunLimitNs});
   }
   CHECK(limits(alice).failed("Wrong sender"));
   CHECK(limits(Transact::service).failed("Wrong sender"));
   // The same service named again: nothing changes and nobody is called
   CHECK(calledInItsSet().empty());
   CHECK(told() == billing);

   // Nobody but `transact` says who bills: not the billing service itself
   CHECK(set(alice, alice).failed("Wrong sender"));
   CHECK(set(billing, nobody).failed("Wrong sender"));
   CHECK(set(billing, billing).failed("Wrong sender"));
   CHECK(told() == billing);

   // The null account: no row, the null account is told, transactions
   // run, and no name is trusted any more
   REQUIRE(set(Transact::service, nobody).succeeded());
   CHECK(told() == nobody);
   CHECK(limits(billing).failed("Wrong sender"));
   CHECK(limits(Transact::service).failed("Wrong sender"));
   CHECK(t.from(alice).to<Accounts>().exists(alice).returnVal() == true);

   // A START ACTION THAT FAILS FAILS THE SET WHOLE. alice has no code, so
   // the call of her start fails: nothing is named, and transactions run.
   CHECK(set(Transact::service, alice).failed("unknown service account"));
   CHECK(told() == nobody);
   CHECK(limits(alice).failed("Wrong sender"));
   CHECK(t.from(alice).to<Accounts>().exists(alice).returnVal() == true);

   // Named again after none, the service is started again
   CHECK(calledInItsSet() == oneStart);
   CHECK(told() == billing);
}

// NO BILLING SERVICE, NO CALL (gofractally/psibase#3467). A chain needs no
// billing service: while none is named, nothing is called for billing. Not
// by Transact at a block's start, not by Transact in a transaction, not by
// the queue service before it offers a transaction (`RTransact::next`,
// which asks a billing service that is named whether the block has room),
// and nothing is asked of `cpu-limit`.
//
// HOW THIS CASE SEES A CALL THAT SHOULD NOT BE MADE. The stand-in above is
// named first. The service is set back to the null
// account, and the account that billed then lets go of its code. Whatever
// called that account after this would fail: a block's start, a
// transaction, the queue's `next`. All three go through here, and the
// traces of the two transactions hold no call of the account that billed
// and none of `cpu-limit`. (While the service was named both were called:
// shown first, so that what is looked for is seen where it is.)
//
// FAULTS this fails from: a call still made to the account that billed
// because it is there, or because it was named once; the block's start
// still told; the queue still asking; the clock still read, or a limit
// still asked for, with nobody to bill.
//
// NOT RUN where it was written: this case and the code it holds were
// written by reading; the Linux build is its first compile. The same is
// held for the Rust build of Transact, read from traces, by two tests of
// rust/node/psinode-native/tests/system_services.rs:
// `a_chain_that_set_no_billing_service_calls_none` and
// `only_the_account_transact_sets_the_billing_service`. Nothing there holds
// the queue service, which has this build only.
TEST_CASE("With no billing service named, nothing is called for billing")
{
   DefaultTestChain t;
   auto             alice  = t.addAccount("alice");
   auto             biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   // How many calls of `service` a trace holds
   std::function<std::size_t(const ActionTrace&, AccountNumber)> within =
       [&](const ActionTrace& action, AccountNumber service) -> std::size_t
   {
      std::size_t found = action.action.service == service ? 1 : 0;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            found += within(*below, service);
      return found;
   };
   auto calls = [&](const TransactionTrace& trace, AccountNumber service)
   {
      std::size_t found = 0;
      for (const auto& action : trace.actionTraces)
         found += within(action, service);
      return found;
   };
   auto asks = [&](AccountNumber of)
   { return t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(of)}); };

   // While the stand-in is named it is called, and so is `cpu-limit`
   auto billed = t.pushTransaction(asks(Accounts::service));
   REQUIRE(!billed.error);
   CHECK(calls(billed, biller) > 0);
   CHECK(calls(billed, CpuLimit::service) > 0);

   // Set back to the null account, and the account that billed lets go
   // of its code
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(AccountNumber{}).succeeded());
   CHECK(t.from(alice).to<Transact>().getBillingService().returnVal() == AccountNumber{});
   transactor<SetCode> setCode{biller, SetCode::service};

   auto noCode = t.pushTransaction(
       t.makeTransaction({setCode.setCode(biller, 0, 0, 0, std::vector<char>{})}));
   INFO("the code let go: " << noCode.error.value_or("no error"));
   REQUIRE(!noCode.error);

   // A block's start
   t.startBlock();

   // A transaction pushed as it is
   auto direct = t.pushTransaction(asks(alice));
   INFO("pushed as it is: " << direct.error.value_or("no error"));
   REQUIRE(!direct.error);
   CHECK(calls(direct, biller) == 0);
   CHECK(calls(direct, CpuLimit::service) == 0);

   // A transaction offered by the queue
   auto trx     = t.signTransaction(asks(Transact::service));
   auto offered = awaitTrace(t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                            PsszBody{std::move(trx)}));
   INFO("offered by the queue: " << offered.error.value_or("no error"));
   REQUIRE(!offered.error);
   CHECK(calls(offered, biller) == 0);
   CHECK(calls(offered, CpuLimit::service) == 0);

   // and the blocks after it start
   t.startBlock();
   CHECK(t.from(alice).to<Accounts>().exists(alice).returnVal() == true);
}

// THE GAS A TRANSACTION STATES FOR THE CHECKS OF ITS CLAIMS IS HANDED TO
// THE BILLING SERVICE (doc/consensus/claims-build.md, 4.7): the member
// `claimGas` of the record of `startTransaction`, in the units a run is
// counted in. It is the
// library's reading of the 16 bits of the transaction's header
// (claim_gas::gas) under the pair in force at the block the transaction
// names, whatever the checks used. A transaction with no claim states
// nothing: 0 is handed.
//
// The billing service is the stand-in above, and what it was handed is
// read from the trace
// of the transaction. No pair was ever set on this chain, so the pair in
// force is the default one whatever block is named.
//
// WHAT THIS CASE DOES NOT HOLD: that the gas is worked out under the pair
// of the block NAMED on a chain that changed its pair. No C++ test writes
// the claim gas record (native table 32). That is held for the Rust build
// of the service, which reads the same record with the same functions of
// its library, by two tests of
// rust/node/psinode-native/tests/system_services.rs:
// `the_gas_transact_hands_is_stated_under_the_pair_of_the_block_named` and
// `a_transaction_of_the_block_that_changes_the_pair_is_billed_under_the_pair_before`.
// What this case holds, that file's
// `transact_hands_the_billing_service_the_gas_a_transaction_states` holds
// for the Rust build.
TEST_CASE("Transact hands the billing service the gas a transaction states for its proofs")
{
   DefaultTestChain t;
   auto             alice  = t.addAccount("alice", aliceKeys.first);
   auto             bob    = t.addAccount("bob");
   auto             biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());

   // What `startTransaction` was handed in a transaction: the record, with
   // the account that pays and the gas stated for the proofs
   auto handed = [&](const TransactionTrace& trace) -> std::optional<TransactionStart>
   {
      for (const auto& action : trace.actionTraces)
         if (auto* call = callOf(action, biller, MethodNumber{"startTransaction"}))
            return std::get<0>(psio::from_pssz<std::tuple<TransactionStart>>(call->action.rawData));
      return std::nullopt;
   };

   // ONE CLAIM, alice's key: the gas of the budget her signer stated
   {
      auto signedTrx = t.signTransaction(
          t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(alice)}),
          {aliceKeys});
      REQUIRE(signedTrx.transaction->claims().size() == 1);
      const std::uint16_t stated = signedTrx.transaction->tapos().claimBudget();
      REQUIRE(stated != 0);
      const auto gas = claim_gas::gas(claim_gas::defaultLimit, stated);
      // (it covers the setup of one claim and the check of one signature)
      REQUIRE(gas >= claim_gas::defaultSetup + claim_gas::signatureCheck);

      auto trace = t.pushTransaction(signedTrx);
      INFO("the transaction: " << trace.error.value_or("no error"));
      REQUIRE(!trace.error);
      const auto call = handed(trace);
      REQUIRE(call.has_value());
      CHECK(call->payer == alice);
      CHECK(call->actor == alice);
      CHECK(call->claimGas == gas);
      // (and the size told is that of the packed transaction, its proofs
      // apart)
      CHECK(call->netBytes == signedTrx.transaction.size());
   }

   // NO CLAIM: nothing is stated, and 0 is handed
   {
      auto trace = t.pushTransaction(
          t.makeTransaction({transactor<Accounts>{bob, Accounts::service}.exists(bob)}));
      INFO("the transaction: " << trace.error.value_or("no error"));
      REQUIRE(!trace.error);
      const auto call = handed(trace);
      REQUIRE(call.has_value());
      CHECK(call->payer == bob);
      CHECK(call->claimGas == 0);
   }
}

// TRANSACT HAS A DEFAULT RUN LIMIT (gofractally/psibase#3471). For every
// transaction whose authority it checks, before that check, it arms the
// time the run is given: the value of a row of its own, 200 ms where the
// row is absent. It arms it with the host call (`setMaxCpuTime`) and asks
// no service for it, so no trace shows it and no block records it. Only
// the account `transact` sets the row (`setRunLimit`; a limit under 50 ms
// is refused), and `getRunLimit` reads it. A billing service that
// Transact's row names may set another limit after it: in its answer to
// `startTransaction`, and with `transact::setTransactionLimits` while the
// transaction's actions run. `cpu-limit` SETS NO LIMIT: the action it
// had for it, `setCpuLimit`, is gone (gofractally/psibase#3478), for the
// billing service that is named as for anybody.
//
// The chain is the default one: its `cpu-limit` is the package's own. Its
// billing service is the stand-in above, whose answer names no limit: the
// default stays. What it answered is read from a transaction's trace.
//
// WHAT THIS CASE DOES NOT HOLD: what a transaction's run was armed with (a
// tester gives a test no way to read it), that a run over the limit is cut
// where a block is produced, and that a long run of a chain's first block
// is not. Those, and each thing this case holds, are held for the Rust
// builds of the two services by tests of
// rust/node/psinode-native/tests/system_services.rs:
// `transact_arms_the_default_run_limit_and_a_billing_service_sets_another_after_it`,
// `the_default_run_limit_is_a_row_that_the_account_transact_alone_sets`,
// `nobody_moves_a_transactions_limit_through_cpu_limit`,
// `a_run_ten_times_the_default_is_not_cut_in_the_first_block_nor_under_a_longer_limit`
// and the three whose names begin
// `a_pushed_transaction_that_never_ends_is_cut`.
TEST_CASE("Transact has a default run limit, which the account transact alone sets")
{
   DefaultTestChain t;
   auto             alice  = t.addAccount("alice");
   auto             biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   auto             limit = [&] { return t.from(alice).to<Transact>().getRunLimit().returnVal(); };
   auto             set   = [&](AccountNumber sender, std::uint64_t nanoseconds)
   { return t.from(sender).to<Transact>().setRunLimit(nanoseconds); };
   // What one transaction's trace says of its limit: whether the billing
   // service was called `startTransaction`, and the limit its answer
   // named (none: the default stays)
   struct Seen
   {
      bool                         started = false;
      std::optional<std::uint64_t> answered;
   };
   auto seen = [&]
   {
      auto trace = t.pushTransaction(
          t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(alice)}));
      INFO("the transaction: " << trace.error.value_or("no error"));
      REQUIRE(!trace.error);
      Seen out;
      for (const auto& action : trace.actionTraces)
         if (auto* call = callOf(action, biller, MethodNumber{"startTransaction"}))
         {
            out.started  = true;
            out.answered = psio::from_pssz<TransactionLimits>(call->rawRetval).runNs;
         }
      return out;
   };
   const std::uint64_t longer = 350'000'000;

   // No row: the starting value of the code. The stand-in's answer to the
   // start names no limit
   CHECK(Transact::defaultRunLimitNs == std::uint64_t{200'000'000});
   CHECK(limit() == Transact::defaultRunLimitNs);
   {
      const auto first = seen();
      CHECK(first.started);
      CHECK(!first.answered.has_value());
   }

   // Nobody but `transact` sets it: not the billing service either
   CHECK(set(alice, longer).failed("Wrong sender"));
   CHECK(set(biller, longer).failed("Wrong sender"));
   // and a limit under the least is refused, whoever sends it
   CHECK(set(Transact::service, 0).failed("the default run limit is at least 50 ms"));
   CHECK(set(Transact::service, Transact::leastRunLimitNs - 1)
             .failed("the default run limit is at least 50 ms"));
   CHECK(limit() == Transact::defaultRunLimitNs);

   // Set by `transact`: answered, and transactions run as before
   REQUIRE(set(Transact::service, longer).succeeded());
   CHECK(limit() == longer);
   {
      const auto after = seen();
      CHECK(after.started);
      CHECK(!after.answered.has_value());
   }

   // `cpu-limit` SETS NO LIMIT: the action is one the service has not,
   // for the billing service that is named, for `transact` and for
   // anybody. (Three transactions of one block, each of another sender.)
   auto asks = [&](AccountNumber sender)
   {
      return t.pushTransaction(t.makeTransaction({Action{
          .sender  = sender,
          .service = CpuLimit::service,
          .method  = MethodNumber{"setCpuLimit"},
          .rawData = psio::to_pssz(std::tuple(std::optional<std::uint64_t>{1'000'000'000}))}}));
   };
   REQUIRE(t.from(alice).to<Transact>().getBillingService().returnVal() == biller);
   for (auto sender : {biller, Transact::service, alice})
   {
      const auto trace = asks(sender);
      INFO(sender.str() << ": " << trace.error.value_or("no error"));
      REQUIRE(trace.error.has_value());
      CHECK(trace.error->contains("unknown service action: setcpulimit"));
   }

   // With no billing service named a transaction is not started with any
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(AccountNumber{}).succeeded());
   {
      const auto unnamed = seen();
      CHECK(!unnamed.started);
   }
}

// THE END NAMES THE SERVICES THAT RAN (gofractally/psibase#3275;
// doc/consensus/service-count.md, "What a privileged service is told").
// Transact asks the node once, at the end of a transaction and only where
// a billing service is named, for the accounts the transaction's execution
// has called, and hands the answer on in `calledServices` of the end's
// record: each service whose code ran in the transaction, once, the
// lowest number first. Nothing is written for it and nothing is kept.
//
// The billing service is the stand-in above: the list is read from the call
// of `endTransaction` at its account in a transaction's trace. The services of
// the cases are `nest` and `nesta`, the same code at two accounts
// (services/test/Nest.hpp): with a width of 1, `nest(n)` at `nest` calls
// `nesta` where n is not 0, and `nesta` calls itself down to `nest(0)`.
//
// WHAT THESE CASES DO NOT HOLD: the whole list. A chain of the packages
// runs services a case here does not name (the first sender's auth
// service, `db`), and they are in the list too: the cases hold the order,
// that no name is there twice, and the names they know of. The node tests
// of the Rust form hold the whole list, on a chain they build:
// `the_end_names_every_service_that_ran_a_nested_call_among_them` and
// `the_end_names_a_service_called_twice_once`
// (rust/node/psinode-native/tests/system_services.rs). That the node is
// not asked where no billing service is named is shown nowhere: a host
// call leaves no trace.
namespace
{
   // The list of called services that the `endTransaction` of a
   // transaction's trace handed `billing`
   std::vector<AccountNumber> toldToHaveRun(const TransactionTrace& trace, AccountNumber billing)
   {
      for (const auto& action : trace.actionTraces)
         if (auto* call = callOf(action, billing, MethodNumber{"endTransaction"}))
            return std::get<0>(psio::from_pssz<std::tuple<TransactionUsage>>(call->action.rawData))
                .calledServices;
      FAIL("no endTransaction in the trace");
      return {};
   }

   // Each name once, the lowest number first
   bool lowestFirst(const std::vector<AccountNumber>& names)
   {
      for (std::size_t i = 1; i < names.size(); ++i)
         if (!(names[i - 1].value < names[i].value))
            return false;
      return true;
   }

   // How many calls of `service` a trace holds
   std::size_t callsOf(const ActionTrace& action, AccountNumber service)
   {
      std::size_t count = action.action.service == service ? 1 : 0;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            count += callsOf(*below, service);
      return count;
   }
   std::size_t callsOf(const TransactionTrace& trace, AccountNumber service)
   {
      std::size_t count = 0;
      for (const auto& action : trace.actionTraces)
         count += callsOf(action, service);
      return count;
   }
}  // namespace

TEST_CASE("The end names every service that ran, a nested call among them")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   t.addService(Nest::service, "Nest.wasm");
   t.addService(Nest::peer(0), "Nest.wasm");
   auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());

   // alice's action goes to `nest`, which calls `nesta`: both are named,
   // the one alice never named among them
   auto nested = t.pushTransaction(
       t.makeTransaction({transactor<Nest>{alice, Nest::service}.nest(1, false, false, 1)}));
   INFO("nested: " << nested.error.value_or("no error"));
   REQUIRE(!nested.error);
   CHECK(callsOf(nested, Nest::peer(0)) == 1);
   const auto ran = toldToHaveRun(nested, biller);
   CHECK(lowestFirst(ran));
   CHECK(ran.size() <= maxCalledServices);
   for (auto account : {Transact::service, Accounts::service, biller, Nest::service, Nest::peer(0)})
   {
      INFO(account.str());
      CHECK(std::ranges::count(ran, account) == 1);
   }

   // The next transaction of the same block calls neither: a count starts
   // with its execution
   auto plain = t.pushTransaction(
       t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(alice)}));
   INFO("plain: " << plain.error.value_or("no error"));
   REQUIRE(!plain.error);
   const auto without = toldToHaveRun(plain, biller);
   CHECK(lowestFirst(without));
   for (auto account : {Transact::service, Accounts::service, biller})
   {
      INFO(account.str());
      CHECK(std::ranges::count(without, account) == 1);
   }
   CHECK(std::ranges::count(without, Nest::service) == 0);
   CHECK(std::ranges::count(without, Nest::peer(0)) == 0);
}

TEST_CASE("The end names a service called twice once")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");
   t.addService(Nest::service, "Nest.wasm");
   t.addService(Nest::peer(0), "Nest.wasm");
   auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());

   // Two root actions go to `nest`. In each, `nest` calls `nesta`, which
   // calls itself once: `nest` ran twice and `nesta` four times, and each
   // is in the list once
   auto twice = t.pushTransaction(
       t.makeTransaction({transactor<Nest>{alice, Nest::service}.nest(2, false, false, 1),
                          transactor<Nest>{alice, Nest::service}.nest(2, false, false, 1)}));
   INFO("twice: " << twice.error.value_or("no error"));
   REQUIRE(!twice.error);
   // (what is looked for is in the trace)
   CHECK(callsOf(twice, Nest::service) == 2);
   CHECK(callsOf(twice, Nest::peer(0)) == 4);
   const auto ran = toldToHaveRun(twice, biller);
   CHECK(lowestFirst(ran));
   CHECK(std::ranges::count(ran, Nest::service) == 1);
   CHECK(std::ranges::count(ran, Nest::peer(0)) == 1);
}

// WHAT A GATEWAY TELLS TRANSACT (`checkFirstAuth`, `execTrx`). A node runs
// a transaction that came to it over HTTP twice before it is in any block:
// it asks whether the first sender's auth service lets it in, and it runs
// it on trial. Both actions take a last optional argument, `gateway`. A
// caller that names one says by that alone that a node's gateway asks:
// every question Transact asks an auth service for that transaction then
// carries `AuthInterface::gatewayFlag` and the gateway's sign-in. A caller
// that names none is answered as before, and a block names none.
// (The cases of the Rust form are in
// rust/node/psinode-native/tests/system_services.rs:
// `transact_tells_the_first_senders_auth_service_what_a_gateway_told_it`,
// `a_trial_holds_every_sender_to_what_the_gateway_told`,
// `a_block_names_no_gateway` and
// `the_new_arguments_are_refused_where_they_are_not_well_formed`.)
namespace
{
   // The arguments of `checkAuthSys` as Transact packs them for `sender`'s
   // action `accounts.exists`. (No sign-in named is no fifth argument: a
   // last member that is absent is left out.)
   std::vector<char> gatewayQuestion(std::uint32_t                flags,
                                     AccountNumber                sender,
                                     std::optional<AccountNumber> signedIn)
   {
      return psio::to_pssz(std::tuple(flags, sender,
                                      ServiceMethod{Accounts::service, MethodNumber{"exists"}},
                                      std::vector<Claim>{}, std::move(signedIn)));
   }

   // The arguments of every call of `checkAuthSys` of `service` that a
   // transaction's trace holds
   void authQuestionsBelow(const ActionTrace&              trace,
                           AccountNumber                   service,
                           std::vector<std::vector<char>>& out)
   {
      if (trace.action.service == service && trace.action.method == MethodNumber{"checkAuthSys"})
         out.push_back(trace.action.rawData);
      for (const auto& inner : trace.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            authQuestionsBelow(*below, service, out);
   }
   std::vector<std::vector<char>> authQuestionsIn(const TransactionTrace& trace,
                                                  AccountNumber           service)
   {
      std::vector<std::vector<char>> out;
      for (const auto& action : trace.actionTraces)
         authQuestionsBelow(action, service, out);
      return out;
   }

   // `sender` asks accounts whether it is an account
   Action existsAskedBy(AccountNumber sender)
   {
      return transactor<Accounts>{sender, Accounts::service}.exists(sender);
   }

   // `checkFirstAuth` of a transaction of `actions`, asked by `asker` in a
   // transaction of its own, with `gateway` packed where the last argument
   // stands (an optional gateway, or bytes): the trace of the asker's
   // transaction.
   TransactionTrace firstAuthAsked(DefaultTestChain&   t,
                                   AccountNumber       asker,
                                   std::vector<Action> actions,
                                   const auto&         gateway)
   {
      t.startBlock();
      const auto trx    = t.makeTransaction(std::move(actions), 5);
      const auto packed = psio::to_pssz(trx);
      const auto id     = sha256(packed.data(), packed.size());
      return t.pushTransaction(
          t.makeTransaction({Action{.sender  = asker,
                                    .service = Transact::service,
                                    .method  = MethodNumber{"checkFirstAuth"},
                                    .rawData = psio::to_pssz(std::tuple(id, trx, gateway))}}));
   }

   // Whether a trace ends with Transact's refusal of `sender`'s action
   // `accounts.exists` for want of authority
   bool noAuthorityFor(const TransactionTrace& trace, AccountNumber sender)
   {
      const auto words = "Authorization for " + sender.str() + " -> accounts::exists failed";
      return trace.error && trace.error->find(words) != std::string::npos;
   }

   // A gateway as a later reader may have it: one more optional member
   // after `signedIn`
   struct GatewayOfLater
   {
      std::optional<AccountNumber> signedIn;
      std::optional<std::uint32_t> more;
      PSIO_REFLECT(GatewayOfLater, signedIn, more)
   };
}  // namespace

// FAULT this keeps out: the bit is not set where a gateway is named, so an
// account that is left to its host is let in with nobody signed in.
// FAULT: the gateway's sign-in is not passed on, so the account's own
// sign-in does not let it in.
// FAULT: a trial hands the gateway to the first action alone, so a
// signed-in account carries another account's action behind its own.
// FAULT: the entry a block's transactions are applied through names a
// gateway, so a block is refused that every other node applies.
TEST_CASE("Transact: what a gateway told reaches the auth service of every sender it asks about")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   // alice is left to her host; bob is open
   REQUIRE(t.from(alice).to<AuthAny>().setHost(std::vector<char>{1, 2, 3}).succeeded());

   constexpr auto readOnly  = AuthInterface::readOnlyFlag;
   constexpr auto bit       = AuthInterface::gatewayFlag;
   const auto     nobody    = std::optional<AccountNumber>{};
   const auto     noGateway = std::optional<Gateway>{};
   auto           told      = [](std::optional<AccountNumber> signedIn)
   { return std::optional<Gateway>{Gateway{signedIn}}; };

   // THE FIRST SENDER (`checkFirstAuth`, asked by bob): the sender, what
   // the gateway told, and whether the sender is let in
   struct Case
   {
      AccountNumber          sender;
      std::optional<Gateway> gateway;
      bool                   letIn;
   };
   const std::vector<Case> cases{
       {alice, noGateway, true},  {alice, told(nobody), false}, {alice, told(alice), true},
       {alice, told(bob), false}, {bob, noGateway, true},       {bob, told(nobody), true},
       {bob, told(bob), true},    {bob, told(alice), true},
   };
   for (const auto& c : cases)
   {
      INFO("sender " << c.sender.str() << ", a gateway: " << c.gateway.has_value()
                     << ", signed in: "
                     << (c.gateway && c.gateway->signedIn ? c.gateway->signedIn->str() : "nobody"));
      auto trace = firstAuthAsked(t, bob, {existsAskedBy(c.sender)}, c.gateway);
      if (!c.letIn)
      {
         CHECK(noAuthorityFor(trace, c.sender));
         continue;
      }
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      CHECK(psio::from_pssz<bool>(actionResult(trace, 0)));
      // The question about the sender is among those of the trace (the
      // transaction that carries `checkFirstAuth` is bob's own, and
      // Transact asks about that too), with the bit and the sign-in
      const auto flags    = c.gateway ? readOnly | bit : readOnly;
      const auto signedIn = c.gateway ? c.gateway->signedIn : nobody;
      const auto asked    = authQuestionsIn(trace, AuthAny::service);
      CHECK(std::ranges::count(asked, gatewayQuestion(flags, c.sender, signedIn)) == 1);
      // ... and where no gateway is named, no question carries the bit
      if (!c.gateway)
         CHECK(std::ranges::count(asked, gatewayQuestion(flags | bit, c.sender, nobody)) == 0);
   }

   // A TRIAL (`execTrx`) HOLDS EVERY SENDER TO WHAT THE GATEWAY TOLD:
   // bob's action first, then alice's
   t.startBlock();
   const auto both =
       t.signTransaction(t.makeTransaction({existsAskedBy(bob), existsAskedBy(alice)}, 5));
   auto tried = [&](std::optional<Gateway> gateway)
   {
      transactor<Transact> transact{RTransact::service, Transact::service};
      Action               act = transact.execTrx(both.transaction, true, std::move(gateway));
      return psibase::tester::runAction(t.nativeHandle(), RunMode::speculative, true, act);
   };
   // no gateway: it runs
   {
      auto trial = tried(noGateway);
      INFO(trial.error.value_or(""));
      CHECK(!trial.error);
   }
   // a gateway and nobody signed in, or bob (whose own action is the
   // first): alice's action is not let through
   CHECK(noAuthorityFor(tried(told(nobody)), alice));
   CHECK(noAuthorityFor(tried(told(bob)), alice));
   // under alice's sign-in it runs: bob is open
   {
      auto trial = tried(told(alice));
      INFO(trial.error.value_or(""));
      CHECK(!trial.error);
   }

   // A BLOCK NAMES NO GATEWAY: the same transaction is applied
   auto applied = t.pushTransaction(both);
   INFO(applied.error.value_or(""));
   CHECK(!applied.error);
}

// A GATEWAY THAT IS NOT WELL FORMED: the same calls as for the Rust form,
// with one expectation each.
// 1. A gateway with a member after `signedIn` that no reader knows yet is
//    READ: the member a reader knows is taken and the later one is passed
//    over (a record grows by optional members at its end).
// 2. A gateway that is not in its shortest form is REFUSED. A last member
//    that is absent is left out by whoever writes the bytes: nobody signed
//    in is not an absent `signedIn` written in its place, and no gateway is
//    not an absent `gateway` written in its place.
// A refusal is the entry's, before the action runs: "invalid argument
// encoding for <method>: ", and then the codec's own words. The refusals
// are asked for about bob, who is open: whatever is read in the argument's
// place, he is let in, so only the reading of the bytes decides.
// FAULT this keeps out: `checkFirstAuth` declares no `gateway`. Whatever
// bytes stand in that place are then passed over as a later member is.
TEST_CASE("Transact: a gateway that is not well formed")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   // alice is left to her host
   REQUIRE(t.from(alice).to<AuthAny>().setHost(std::vector<char>{1, 2, 3}).succeeded());

   const auto flags  = AuthInterface::readOnlyFlag | AuthInterface::gatewayFlag;
   const auto nobody = std::optional<AccountNumber>{};
   const auto number = psio::to_pssz(alice);
   REQUIRE(number.size() == 8);
   auto then = [](std::vector<char> bytes, const std::vector<char>& more)
   {
      bytes.insert(bytes.end(), more.begin(), more.end());
      return bytes;
   };
   auto asked = [&](AccountNumber sender, const auto& gateway)
   { return firstAuthAsked(t, bob, {existsAskedBy(sender)}, gateway); };
   auto questionWith = [&](const TransactionTrace& trace, std::optional<AccountNumber> signedIn)
   {
      return std::ranges::count(authQuestionsIn(trace, AuthAny::service),
                                gatewayQuestion(flags, alice, signedIn)) == 1;
   };

   // Bytes in the place of the gateway are the gateway as written: a
   // present gateway packs as its own bytes
   REQUIRE(psio::to_pssz(Gateway{}) == std::vector<char>{0});
   REQUIRE(psio::to_pssz(Gateway{alice}) == then({1, 1}, number));
   REQUIRE(psio::to_pssz(std::tuple(Checksum256{}, Transaction{}, psio::to_pssz(Gateway{alice}))) ==
           psio::to_pssz(
               std::tuple(Checksum256{}, Transaction{}, std::optional<Gateway>{Gateway{alice}})));
   // (the bytes of a gateway as every caller writes it are taken)
   {
      auto trace = asked(alice, psio::to_pssz(Gateway{alice}));
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      CHECK(psio::from_pssz<bool>(actionResult(trace, 0)));
      CHECK(questionWith(trace, alice));
   }

   // 1. A LATER MEMBER: read, for the member that is known
   {
      // (two members written, the account, then the later member)
      const auto later = psio::to_pssz(GatewayOfLater{alice, 7});
      REQUIRE(later == then(then({2, 2, 10}, number), {7, 0, 0, 0}));
      auto trace = asked(alice, later);
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      CHECK(psio::from_pssz<bool>(actionResult(trace, 0)));
      CHECK(questionWith(trace, alice));
   }
   {
      const auto later = psio::to_pssz(GatewayOfLater{nobody, 7});
      REQUIRE(later == std::vector<char>{2, 2, 2, 7, 0, 0, 0});
      CHECK(noAuthorityFor(asked(alice, later), alice));
   }

   // 2. NOT THE SHORTEST FORM: refused by the entry
   const auto words =
       "invalid argument encoding for " + MethodNumber{"checkFirstAuth"}.str() + ": ";
   // (the shortest form of a gateway that names nobody is taken)
   {
      auto trace = asked(bob, psio::to_pssz(Gateway{}));
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
      CHECK(psio::from_pssz<bool>(actionResult(trace, 0)));
   }
   // nobody signed in, written as an absent member (one member written,
   // and it is absent)
   CHECK(TraceResult(asked(bob, std::vector<char>{1, 1})).failed(words));
   // no gateway, written as an absent argument
   CHECK(TraceResult(asked(bob, std::vector<char>{})).failed(words));
}

// THE SIGN-IN DOOR ASKS AS A GATEWAY (r-transact, POST /login). The door
// lets a request in as an account on the answer of the account's auth
// service. It is a node's gateway that asks, and nobody is signed in yet:
// the question carries `AuthInterface::gatewayFlag` and no sign-in. So an
// account that is left to its host (auth-any, with host data) is not signed
// in at this door, whoever asks and with whatever claims: its sign-in is
// its host's to give. Every other account is answered as before: an open
// account signs in with no key (below), an account with a key under its
// key (the cases further up).
namespace
{
   // A sign-in as `account` with no claim and no proof: all that an account
   // which asks for no key signs in with. `number` tells one from the next.
   HttpReply signInWithoutKey(TestChain&    t,
                              AccountNumber account,
                              AccountNumber anyService,
                              std::uint32_t number)
   {
      const Tapos tapos{.expiration = std::chrono::time_point_cast<std::chrono::seconds>(
                                          std::chrono::system_clock::now()) +
                                      std::chrono::seconds(10),
                        .flags = Tapos::do_not_broadcast_flag};
      transactor<LoginInterface> login{account, anyService};
      return t.post(
          Transact::service, "/login",
          RawBody{"application/octet-stream",
                  psio::to_pssz(signInWith(tapos, login.loginSys("psibase.io", number), {}))});
   }
}  // namespace

// FAULT this keeps out: the door asks with `firstAuthFlag` alone. auth-any
// then answers as it answers a block (yes, and nothing is read), and
// whoever names an account that is left to its host is signed in as it.
// FAULT: the door refuses every account on auth-any, so an open account,
// which asks for nothing, cannot sign in.
TEST_CASE("Nobody signs in at /login as an account that is left to its host")
{
   SignIns       f;
   auto&         t      = f.t;
   std::uint32_t number = 0;
   auto          signIn = [&](AccountNumber account)
   { return signInWithoutKey(t, account, f.getUser, ++number); };
   // Signed in, and the token is the account's
   auto taken = [&](AccountNumber account)
   {
      INFO("as " << account.str());
      const auto token = tokenOfSignIn(signIn(account));
      CHECK(f.who({bearer(token)}) == "200 \"" + account.str() + "\"");
   };
   // Refused by the account's auth service: no token
   auto refused = [&](AccountNumber account)
   {
      auto reply = signIn(account);
      INFO("as " << account.str() << ": " << replyText(reply));
      CHECK(static_cast<int>(reply.status) == 400);
      CHECK(replyText(reply).find("Login failed") != std::string::npos);
      CHECK(replyText(reply).find("access_token") == std::string::npos);
   };

   // Both are open: each signs in with no key
   taken(f.alice);
   taken(f.bob);

   // alice is left to her host. Nobody signs in as her here; bob is open
   // as before.
   REQUIRE(t.from(f.alice).to<AuthAny>().setHost(std::vector<char>{1, 2, 3}).succeeded());
   refused(f.alice);
   taken(f.bob);

   // AN OWNED ACCOUNT IS ITS OWNER'S (auth-delg): the question goes on to
   // the owner's service as it came. carol is alice's and is refused as
   // alice is; dave is bob's and signs in as bob does.
   auto carol = t.addAccount("carol"_a);
   REQUIRE(t.from(carol).to<AuthDelegate>().setOwner(f.alice).succeeded());
   REQUIRE(t.from(carol).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   auto dave = t.addAccount("dave"_a);
   REQUIRE(t.from(dave).to<AuthDelegate>().setOwner(f.bob).succeeded());
   REQUIRE(t.from(dave).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   refused(carol);
   taken(dave);

   // The host data removed: alice is open again, and carol with her
   REQUIRE(t.from(f.alice).to<AuthAny>().setHost(std::vector<char>{}).succeeded());
   taken(f.alice);
   taken(carol);
}

// A PUSH OVER HTTP IS A GATEWAY'S, WITH NOBODY SIGNED IN (r-transact, POST
// /push_transaction). The node looks at a pushed transaction twice before
// it is in any block: the first sender's auth service is asked (the first
// look), and the whole of it is run on trial. Both are a node's gateway
// asking, and no sign-in is taken from the request: `Gateway{}`. So an
// account that is left to its host (auth-any, with host data) sends no
// action of a transaction that is pushed over HTTP: as the first sender it
// is refused at the first look, as a later one in the trial. The HTTP
// service refuses proxy pushes before Transact sees them. An open
// account can still submit directly. What another node sends (`recv`)
// and what a block brings are taken as before: neither names a gateway.
//
// (A push that is held for a later block is tried by the same two steps
// when its block has come. The tester has no timers: the case of that is
// with the cases of the hold, programs/psinode/tests/test_block_stamp.py,
// `test_held_push_of_a_hosts_account`.)
namespace
{
   // `account` gives itself `data` as its host data
   Action hostSetBy(AccountNumber account, std::vector<char> data)
   {
      return transactor<AuthAny>{account, AuthAny::service}.setHost(std::move(data));
   }

   // Transact's words for an action it refuses for want of authority
   std::string noAuthorityWords(const Action& action)
   {
      return "Authorization for " + action.sender.str() + " -> " + action.service.str() +
             "::" + action.method.str() + " failed";
   }

   // A chain with alice, who is left to her host, bob, who is open, and a
   // service with a host of its own
   struct HostsAccount
   {
      SignIns                 f;
      DefaultTestChain&       t     = f.t;
      AccountNumber           alice = f.alice;
      AccountNumber           bob   = f.bob;
      const std::vector<char> hers{1, 2, 3};

      HostsAccount() { REQUIRE(t.from(alice).to<AuthAny>().setHost(hers).succeeded()); }

      // The host data of `account` as the chain has it (asked by bob, in
      // a block)
      std::optional<std::vector<char>> hostOf(AccountNumber account)
      {
         return t.from(bob).to<AuthAny>().getHost(account).returnVal();
      }
      // The reply to a push of `actions`, not signed, at `host`, that
      // waits for its block
      HttpReply pushed(AccountNumber host, std::string_view path, std::vector<Action> actions)
      {
         t.startBlock();
         return awaitReply(
             t, t.asyncPost(host, path,
                            PsszBody{t.signTransaction(t.makeTransaction(std::move(actions), 5))}));
      }
      // Refused before anything is run or kept for it: Transact's words
      void refusedAtFirstLook(const HttpReply& reply, const Action& action)
      {
         INFO(static_cast<int>(reply.status) << " " << replyText(reply));
         CHECK(static_cast<int>(reply.status) == 500);
         CHECK(replyText(reply).find(noAuthorityWords(action)) != std::string::npos);
      }
      // Applied in a block
      void applied(HttpReply reply)
      {
         INFO(static_cast<int>(reply.status) << " " << replyText(reply));
         REQUIRE(static_cast<int>(reply.status) == 200);
         auto answer = unpackReply<PushReply>(std::move(reply));
         CHECK(answer.outcome == "ok");
         CHECK(answer.block.has_value());
      }
   };

   constexpr std::string_view pushPath        = "/push_transaction?wait_for=block";
   constexpr std::string_view proxiedPushPath = "/proxy/transact/push_transaction?wait_for=block";
}  // namespace

// FAULT this keeps out: the first look names no gateway. auth-any answers
// it as it answers a block, with yes, and whoever names an account that is
// left to its host as a sender has the node take the transaction.
// FAULT: the trial names no gateway, so such an account's action is taken
// behind an open account's.
// FAULT: every push of an account on auth-any is refused.
// FAULT: a block is asked about as a gateway's push is, and a block that
// every other node applies is refused here.
TEST_CASE("A push over HTTP is let in as no account that is left to its host")
{
   HostsAccount c;
   auto&        t     = c.t;
   auto         carol = t.addAccount("carol"_a);

   // THE FIRST LOOK: alice is the first sender
   {
      const auto action = hostSetBy(c.alice, {9});
      c.refusedAtFirstLook(c.pushed(Transact::service, pushPath, {action}), action);
      CHECK(c.hostOf(c.alice) == std::optional{c.hers});
   }

   // THE TRIAL HOLDS EVERY SENDER: bob, who is open, is the first sender,
   // and alice's action is behind his. The first look lets it in; the
   // trial fails at her action, and the transaction is in no block.
   {
      const auto action = hostSetBy(c.alice, {8});
      auto       reply  = c.pushed(Transact::service, pushPath, {existsAskedBy(c.bob), action});
      INFO(static_cast<int>(reply.status) << " " << replyText(reply));
      REQUIRE(static_cast<int>(reply.status) == 200);
      auto answer = unpackReply<PushReply>(std::move(reply));
      CHECK(answer.outcome == "trial_failed");
      CHECK(!answer.block);
      const auto trace = traceOf(std::move(answer));
      REQUIRE(trace.error.has_value());
      CHECK(trace.error->find(noAuthorityWords(action)) != std::string::npos);
      CHECK(c.hostOf(c.alice) == std::optional{c.hers});
   }

   // AN OPEN ACCOUNT PUSHES AS BEFORE, also the push by which it gives
   // itself host data. From then on it is left to its host, and its next
   // push is refused as alice's is.
   {
      c.applied(c.pushed(Transact::service, pushPath, {existsAskedBy(c.bob)}));
      c.applied(c.pushed(Transact::service, pushPath, {hostSetBy(carol, {4})}));
      CHECK(c.hostOf(carol) == std::optional{std::vector<char>{4}});
      const auto action = hostSetBy(carol, {});
      c.refusedAtFirstLook(c.pushed(Transact::service, pushPath, {action}), action);
      CHECK(c.hostOf(carol) == std::optional{std::vector<char>{4}});
   }

   // WHAT A BLOCK BRINGS IS APPLIED AS BEFORE: a block names no gateway
   {
      t.startBlock();
      auto inBlock = t.pushTransaction(t.makeTransaction({hostSetBy(c.alice, {5, 6})}));
      INFO(inBlock.error.value_or(""));
      CHECK(!inBlock.error);
      CHECK(c.hostOf(c.alice) == std::optional{std::vector<char>{5, 6}});
   }
}

// The HTTP service must refuse this route even for a sender who could
// submit directly. Neither request should reach the gateway's first look.
TEST_CASE("A transaction cannot be submitted through an app's host")
{
   HostsAccount c;
   auto         viaApp = [&](const Action& action)
   {
      auto reply = c.pushed(c.f.getUser, proxiedPushPath, {action});
      INFO(static_cast<int>(reply.status) << " " << replyText(reply));
      CHECK(reply.status == HttpStatus::forbidden);
   };
   viaApp(hostSetBy(c.alice, {7}));
   CHECK(c.hostOf(c.alice) == std::optional{c.hers});
   viaApp(hostSetBy(c.bob, {8}));
   CHECK_FALSE(c.hostOf(c.bob).has_value());
   c.applied(c.pushed(Transact::service, pushPath, {existsAskedBy(c.bob)}));
}

// WHAT ANOTHER NODE SENDS IS TAKEN AS BEFORE (`recv`, which the HTTP
// service calls for a producer's message, and nobody else may call). No
// gateway is named for it: the gateway of the node it was pushed to has
// looked at it, and what this node does with it is what it will do with
// the block that carries it. It passes the first look and the trial and
// is in a block.
// FAULT this keeps out: a gateway is named for what another node sends,
// so a transaction one producer's gateway let in is dropped by every other
// producer and waits for the first one's turn.
TEST_CASE("What another node sends is taken with no gateway named")
{
   HostsAccount c;
   auto&        t = c.t;
   t.startBlock();
   const auto   trx = t.signTransaction(t.makeTransaction({hostSetBy(c.alice, {3, 3})}, 5));
   const Action recv{.sender  = HttpServer::service,
                     .service = RTransact::service,
                     .method  = MethodNumber{"recv"},
                     .rawData = psio::to_pssz(std::tuple(trx))};
   auto         trace = psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, recv);
   INFO(trace.error.value_or(""));
   REQUIRE(!trace.error);
   // (the trial, and the block)
   t.runAll();
   t.startBlock();
   CHECK(c.hostOf(c.alice) == std::optional{std::vector<char>{3, 3}});
}

// A FAULTY BILLING SERVICE CANNOT STOP THE CHAIN (gofractally/psibase#3478).
// A billing service is a network's own code, and a call that fails takes
// with it the transaction it is made in. Two transactions therefore call
// no billing service, each known by its form alone: the node's own at a
// block's start, and THE ONE TRANSACTION THAT NAMES THE BILLING SERVICE,
// of exactly one action, `transact::setBillingService`, sent by the
// account `transact` (`isSetBillingService`). In everything else that one
// is a transaction like any other: its authority is checked, it is
// recorded as applied, and the service it names is started.
//
// The billing service is the stand-in above, which does not fail. So this
// case reads the traces: the one
// transaction holds no call of the billing service and none of
// `cpu-limit`, where an ordinary transaction holds both (shown first), and
// where the same action twice in one transaction, and an action of that
// name on another service sent as `transact`, which are not of the form,
// hold both too.
//
// WHAT THIS CASE DOES NOT HOLD: that a block's start calls no billing
// service (a tester gives a test no trace of a block's start), that the
// default run limit is armed for the one transaction (a tester gives a
// test no way to read it), and that a billing service which fails in each
// of its calls in turn is taken away by the one transaction (no service
// of this build fails so; a billing service that fails in EVERY call is
// taken away in the first case of the queue, below, where the row names
// an account with no code). Those, and each thing this case holds, are
// held for the Rust build of Transact, with a stand-in that aborts in
// each call in turn, by tests of
// rust/node/psinode-native/tests/system_services.rs:
// `the_transaction_that_names_the_billing_service_makes_no_billing_call`,
// `the_transaction_that_names_the_billing_service_is_held_to_its_authority`
// and the three whose names begin `a_billing_service_faulty_in_`; for a
// block's start, `only_the_account_transact_sets_the_billing_service`,
// `nothing_of_billing_stops_a_block` and
// `the_set_makes_the_first_call_to_the_service_it_names`.
//
// NOT RUN where it was written: this case was written by reading; the
// Linux build is its first compile.
TEST_CASE("The transaction that names the billing service makes no billing call")
{
   DefaultTestChain    t;
   auto                alice   = t.addAccount("alice");
   const AccountNumber billing = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(billing).succeeded());
   // (the null account: none)
   const AccountNumber nobody{};
   // How many calls of `service` a trace holds
   std::function<std::size_t(const ActionTrace&, AccountNumber)> within =
       [&](const ActionTrace& action, AccountNumber service) -> std::size_t
   {
      std::size_t found = action.action.service == service ? 1 : 0;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            found += within(*below, service);
      return found;
   };
   auto calls = [&](const TransactionTrace& trace, AccountNumber service)
   {
      std::size_t found = 0;
      for (const auto& action : trace.actionTraces)
         found += within(action, service);
      return found;
   };
   auto told = [&] { return t.from(alice).to<Transact>().getBillingService().returnVal(); };
   transactor<Transact> transact{Transact::service, Transact::service};

   // An ordinary transaction calls the billing service, and `cpu-limit`
   auto billed = t.pushTransaction(
       t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(alice)}));
   INFO("an ordinary transaction: " << billed.error.value_or("no error"));
   REQUIRE(!billed.error);
   CHECK(calls(billed, billing) > 0);
   CHECK(calls(billed, CpuLimit::service) > 0);

   // NOT OF THE FORM: the action twice in one transaction. (It names the
   // service that is named: nothing changes and nobody is started.) An
   // ordinary transaction, with all its calls.
   auto twice = t.pushTransaction(t.makeTransaction(
       {transact.setBillingService(billing), transact.setBillingService(billing)}));
   INFO("the action twice: " << twice.error.value_or("no error"));
   REQUIRE(!twice.error);
   CHECK(calls(twice, billing) > 0);
   CHECK(calls(twice, CpuLimit::service) > 0);

   // NOT OF THE FORM: an action of that name on ANOTHER SERVICE, sent as
   // `transact` (`nop` takes whatever it is sent). The form names the
   // service as well as the sender and the method (`isSetBillingService`).
   // An ordinary transaction, with all its calls; and nothing is set.
   auto elsewhere =
       t.pushTransaction(t.makeTransaction({Action{.sender  = Transact::service,
                                                   .service = Nop::service,
                                                   .method  = MethodNumber{"setBillingService"},
                                                   .rawData = psio::to_pssz(std::uint32_t{7})}}));
   INFO("on another service: " << elsewhere.error.value_or("no error"));
   REQUIRE(!elsewhere.error);
   CHECK(calls(elsewhere, billing) > 0);
   CHECK(calls(elsewhere, CpuLimit::service) > 0);
   CHECK(told() == billing);

   // THE ONE TRANSACTION, naming the service that is named: it is
   // applied, and nothing is called for billing
   auto one  = t.makeTransaction({transact.setBillingService(billing)});
   auto same = t.pushTransaction(one);
   INFO("the one transaction: " << same.error.value_or("no error"));
   REQUIRE(!same.error);
   CHECK(calls(same, billing) == 0);
   CHECK(calls(same, CpuLimit::service) == 0);
   CHECK(told() == billing);
   // IT IS RECORDED AS APPLIED: not a second time
   CHECK(Result<void>{t.pushTransaction(one)}.failed("duplicate transaction"));

   // Naming none: the service that is named is called nowhere, and is
   // taken away
   t.startBlock();
   auto none = t.pushTransaction(t.makeTransaction({transact.setBillingService(nobody)}));
   INFO("naming none: " << none.error.value_or("no error"));
   REQUIRE(!none.error);
   CHECK(calls(none, billing) == 0);
   CHECK(calls(none, CpuLimit::service) == 0);
   CHECK(told() == nobody);

   // THE SERVICE IT NAMES IS STARTED, in the one transaction as in any
   // other: named again, the stand-in is called once, `startBilling`, and
   // it is named
   t.startBlock();
   auto again = t.pushTransaction(t.makeTransaction({transact.setBillingService(billing)}));
   INFO("named again: " << again.error.value_or("no error"));
   REQUIRE(!again.error);
   CHECK(methodsAt(again, billing) == std::vector<MethodNumber>{MethodNumber{"startBilling"}});
   CHECK(calls(again, CpuLimit::service) == 0);
   CHECK(told() == billing);
   // and a set that names an account with no code fails with that
   // account's start: the service that was named stays
   t.startBlock();
   CHECK(Result<void>{t.pushTransaction(t.makeTransaction({transact.setBillingService(alice)}))}
             .failed("unknown service account"));
   CHECK(told() == billing);

   // ITS AUTHORITY IS CHECKED AS ALWAYS. With `transact` under an auth
   // service that takes nobody, the one transaction is refused. (Last:
   // nothing is sent as `transact` after this.)
   REQUIRE(t.from(Transact::service).to<Accounts>().setAuthServ(AuthNone::service).succeeded());
   t.startBlock();
   CHECK(Result<void>{t.pushTransaction(t.makeTransaction({transact.setBillingService(nobody)}))}
             .failed("Authorization for transact -> transact::"));
}

// THE QUEUE AND THE ONE TRANSACTION THAT NAMES THE BILLING SERVICE
// (gofractally/psibase#3478). The queue (RTransact) asks the billing
// service whether the block has room before it hands a transaction to the
// node (`canPushTransaction`). A billing service that fails in that call, or
// never says yes, would so hold back the transaction that takes it away.
// The queue therefore keeps A TABLE OF ITS OWN of the transactions of that
// form that wait (`BillingSetTable`: an entry by the place in the order of
// arrival, written where the transaction is queued and nowhere else), and
// `next` reads that table first and asks nobody.
//
// The four cases below read that table as it lies (it is one of the
// queue's session tables, which a test may read), and Transact's row that
// names the billing service as it lies: a transaction that asked for it
// would itself call the billing service.
//
// NOT RUN where they were written: these cases, and the code of the queue
// they are of, were written by reading; the Linux build is their first
// compile.
namespace
{
   // The first entry of the queue's table of the transactions that name
   // the billing service, as it lies; none: the table is empty
   std::optional<BillingSetRow> billingSetEntry()
   {
      auto table = RTransact::Session{RTransact::service, KvMode::read}.open<BillingSetTable>();
      auto index = table.getIndex<0>();
      auto first = index.begin();
      if (first == index.end())
         return {};
      return *first;
   }

   // The account Transact's row names as the billing service, as the row
   // lies (table 1 of Transact, one row); none: there is no row
   std::optional<AccountNumber> billingRow(TestChain& t)
   {
      auto key = psibase::tablePrefix(Transact::service, 1);
      key.push_back(0);
      auto raw = t.kvGetRaw(DbId::service, key);
      if (!raw)
         return {};
      return psio::from_pssz<BillingService>(*raw).service;
   }
}  // namespace

// HANDED OUT FIRST, AND NOBODY IS ASKED. The billing service here FAILS IN
// EVERY CALL: Transact's row is written to name an account that has no
// code (no service of this build fails so, and none is made for it), which
// is what `canPushTransaction` then calls too. An ordinary transaction was
// queued before the row named that account. The one
// transaction, queued after it, is handed out before it, is applied, and
// takes the billing service away; the ordinary one follows.
//
// FAULTS this fails from: a `next` that asks the billing service before
// it looks for the one transaction (the call fails, and the tester ends
// the test at a `next` that fails); a `next` that hands out in the order
// of arrival (the ordinary transaction comes first, and fails in the
// billing service's call).
//
// WHAT THIS CASE DOES NOT HOLD: that the queue's own pass steps over the
// one transaction's row. Here the one transaction is applied, and the
// pass steps over an applied transaction whatever it is. The next case
// holds that, with a hand-out that fails in its block.
TEST_CASE(
    "RTransact: the transaction that names the billing service is handed out first, and no billing "
    "service is asked")
{
   ReplayChain          c;
   auto&                t = c.t;
   const AccountNumber  nobody{};
   transactor<Transact> transact{Transact::service, Transact::service};
   t.setAutoBlockStart(true);
   t.setAutoRun(false);
   // (A push is looked at in the state of the head block.)
   t.startBlock();
   t.finishBlock();
   REQUIRE(!billingSetEntry());

   // AN ORDINARY TRANSACTION IS QUEUED FIRST, before the row names an
   // account with no code. No block takes it yet.
   auto ordinary      = t.signTransaction(t.makeTransaction({nopOf(c.bob, 1)}, 6));
   auto ordinaryReply = pushAt(t, "block", PsszBody{ordinary});
   while (t.runQueueItem())
   {
   }
   CHECK(!ordinaryReply.poll());
   // (it is no transaction of the form: no entry)
   CHECK(!billingSetEntry());

   // FROM HERE THE BILLING SERVICE FAILS IN EVERY CALL: the row names
   // alice, who has no code. (The tester writes the chain's state between
   // blocks only.)
   t.startBlock();
   t.finishBlock();
   Transact::Tables{Transact::service, KvMode::readWrite}.open<BillingServiceTable>().put(
       BillingService{.service = c.alice});
   tester::raw::commitState(t.nativeHandle());
   REQUIRE(billingRow(t) == c.alice);
   // (It does fail, in the node's words for a call of an account with no
   // code row, which alice is: she never had code or flags. An ordinary
   // transaction is refused while she is named. The node's other words,
   // "service account has no code", are for a code row with no hash.)
   CHECK(Result<void>{t.pushTransaction(t.makeTransaction({nopOf(c.bob, 2)}, 6))}.failed(
       "unknown service account"));

   // THE ONE TRANSACTION, queued after the ordinary one: kept, then tried,
   // then queued, and its entry written there
   auto one      = t.signTransaction(t.makeTransaction({transact.setBillingService(nobody)}, 6));
   auto oneReply = pushAt(t, "block", PsszBody{one});
   CHECK(!billingSetEntry());
   while (t.runQueueItem())
   {
   }
   auto entry = billingSetEntry();
   REQUIRE(!!entry);
   CHECK(entry->id == trxIdOf(one));

   // HANDED OUT FIRST, with the billing service asked nothing, and
   // applied: the billing service is gone, and so is the entry
   auto first = t.pushNextTransaction();
   REQUIRE(!!first);
   INFO("the first handed out: " << first->error.value_or("no error"));
   CHECK(!first->error);
   CHECK(hasAppliedRow(t, one));
   CHECK(!hasAppliedRow(t, ordinary));
   CHECK(!billingRow(t).has_value());
   CHECK(!billingSetEntry());

   // THEN THE ORDINARY ONE, which no billing service stands before now
   auto second = t.pushNextTransaction();
   REQUIRE(!!second);
   INFO("the second handed out: " << second->error.value_or("no error"));
   CHECK(!second->error);
   CHECK(hasAppliedRow(t, ordinary));

   // AND NOTHING MORE: the one transaction is handed out once
   CHECK(!t.pushNextTransaction());
   t.finishBlock();
   CHECK(oneReply.get<PushReply>().outcome == "ok");
   CHECK(ordinaryReply.get<PushReply>().outcome == "ok");
}

// HANDED OUT ONCE, ALSO WHERE THE HAND-OUT FAILS IN ITS BLOCK. The one
// transaction's row stays in the queue after it was handed out (for
// `preverify` and for whoever waits), and where the transaction was not
// applied nothing but the queue's own two tests of `namesBilling` keeps
// the queue's pass from handing it out again: the one in the pass
// itself, and the one where a sender's sequenced transactions change
// places.
//
// The one transaction here names the stand-in above while it is named, so
// its trial changes nothing and passes. Then the billing service is taken
// away and its account lets go of its code (by transactions pushed straight
// into the block), and the hand-out of the one transaction fails in its
// block: named again, the account has no code to start. An ordinary
// transaction was queued before it.
//
// * NOT SEQUENCED: the one transaction is handed out first and fails; the
//   ordinary one follows and is applied; and nothing more is handed out.
// * SEQUENCED, both of the account `transact`, the ordinary one with the
//   higher sequence and queued first: the one transaction is handed out
//   first and fails, so its sequence is not used; the ordinary one
//   follows and is applied, in its own place.
//
// FAULTS this fails from: the pass handing out the one transaction's row
// (not sequenced: it is handed out a second time, after the ordinary one,
// where nothing more is expected); the change of places taking the one
// transaction's row for the lower sequence whose turn is still to come
// (sequenced: it is handed out a second time in the place of the ordinary
// one, and fails again).
//
// NOT RUN where it was written, like the cases beside it.
TEST_CASE(
    "RTransact: the transaction that names the billing service is handed out once, also where it "
    "fails in its block")
{
   ReplayChain          c;
   auto&                t = c.t;
   const AccountNumber  nobody{};
   transactor<Transact> transact{Transact::service, Transact::service};
   const bool           sequenced = GENERATE(false, true);
   INFO("sequenced=" << sequenced);
   const auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   const auto now = secondsOf(t);
   t.setAutoBlockStart(true);
   t.setAutoRun(false);
   // (A push is looked at in the state of the head block.)
   t.startBlock();
   t.finishBlock();
   REQUIRE(billingRow(t) == biller);
   REQUIRE(!billingSetEntry());

   // THE ORDINARY ONE FIRST, THEN THE ONE TRANSACTION, which names the
   // service that is named: both pass their trials and are queued
   auto ordinary = sequenced ? sequencedTrx(t, {nopOf(Transact::service, 1)}, now + 20)
                             : t.signTransaction(t.makeTransaction({nopOf(c.bob, 1)}, 6));
   auto one = sequenced
                  ? sequencedTrx(t, {transact.setBillingService(biller)}, now + 10)
                  : t.signTransaction(t.makeTransaction({transact.setBillingService(biller)}, 6));
   auto ordinaryReply = pushAt(t, "block", PsszBody{ordinary});
   auto oneReply      = pushAt(t, "block", PsszBody{one});
   while (t.runQueueItem())
   {
   }
   CHECK(!ordinaryReply.poll());
   auto entry = billingSetEntry();
   REQUIRE(!!entry);
   CHECK(entry->id == trxIdOf(one));

   // THE BILLING SERVICE IS TAKEN AWAY, AND ITS ACCOUNT LETS GO OF ITS
   // CODE, by two transactions pushed straight into the block
   auto away = t.pushTransaction(t.makeTransaction({transact.setBillingService(nobody)}, 6));
   INFO("taken away: " << away.error.value_or("no error"));
   REQUIRE(!away.error);
   REQUIRE(!billingRow(t).has_value());
   auto noCode =
       t.pushTransaction(t.makeTransaction({transactor<SetCode>{biller, SetCode::service}.setCode(
                                               biller, 0, 0, 0, std::vector<char>{})},
                                           6));
   INFO("the code let go: " << noCode.error.value_or("no error"));
   REQUIRE(!noCode.error);

   // HANDED OUT FIRST, AND IT FAILS IN ITS BLOCK: the account it names has
   // no code to start. Its entry is gone; nothing is named.
   auto first = t.pushNextTransaction();
   REQUIRE(!!first);
   REQUIRE(!!first->error);
   INFO("the first handed out: " << *first->error);
   CHECK(first->error->find("unknown service account: biller") != std::string::npos);
   CHECK(!billingSetEntry());
   CHECK(!billingRow(t).has_value());
   if (!sequenced)
   {
      CHECK(!hasAppliedRow(t, one));
      // (Whoever waits is told at once, in the block's words.)
      CHECK(oneReply.get<PushReply>().outcome == "failed");
   }

   // THEN THE ORDINARY ONE, and not the one transaction a second time
   auto second = t.pushNextTransaction();
   REQUIRE(!!second);
   INFO("the second handed out: " << second->error.value_or("no error"));
   CHECK(!second->error);
   if (sequenced)
   {
      CHECK(accountRow(t, Transact::service).txSequence == now + 20);
   }
   else
   {
      CHECK(hasAppliedRow(t, ordinary));
   }

   // AND NOTHING MORE: its row is still in the queue, and is stepped over
   CHECK(!t.pushNextTransaction());
   CHECK(!billingRow(t).has_value());
   t.finishBlock();
   CHECK(ordinaryReply.get<PushReply>().outcome == "ok");
}

// AN ENTRY IS WRITTEN ONLY WHERE THE TRANSACTION IS QUEUED: after the
// queue's own checks of the push (as many proofs as claims), the check of
// the first action's authority, every check of a signature, and the trial
// run. A transaction of the form that fails one of them is never queued,
// has no entry at any time, and is never handed out; the billing service
// stays the one that was named. The transaction carries a claim (of a key
// its sender's authority does not ask for): every claim's proof is
// checked, whoever asks for it.
//
// FAULTS this fails from: an entry written where the transaction is
// kept, before its checks (the first read of the table in each section);
// a transaction of the form queued without its checks (it is handed
// out); an entry left behind by a transaction that was handed out.
TEST_CASE(
    "RTransact: a transaction that names the billing service has its entry only once the push's "
    "checks have passed")
{
   DefaultTestChain     t;
   const AccountNumber  nobody{};
   transactor<Transact> transact{Transact::service, Transact::service};
   // (as in "Test push_transaction": an account under the key the claims
   // below are of)
   t.addAccount("alice", aliceKeys.first);
   const auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   t.setAutoRun(false);
   auto signedSetter = [&]
   {
      return t.signTransaction(t.makeTransaction({transact.setBillingService(nobody)}, 6),
                               {aliceKeys});
   };
   REQUIRE(billingRow(t) == biller);
   REQUIRE(!billingSetEntry());

   SECTION("a wrong signature: not queued, no entry, nothing handed out")
   {
      auto trx = signedSetter();
      trx.proofs[0].clear();
      auto reply = pushAt(t, "block", PsszBody{trx});
      // Kept, with its signature still to check
      CHECK(!billingSetEntry());
      while (t.runQueueItem())
      {
      }
      CHECK(!billingSetEntry());
      // (The stand-in says yes to the queue: nothing is handed out because
      // nothing waits, by the table above or as an ordinary row.)
      CHECK(!t.pushNextTransaction());
      CHECK(Result<void>(awaitTrace(t, reply)).failed("signature invalid"));
      CHECK(!billingSetEntry());
      CHECK(billingRow(t) == biller);
   }
   SECTION("a signature that is missing: refused at once, no entry, nothing handed out")
   {
      auto trx = signedSetter();
      trx.proofs.pop_back();
      auto reply = pushAt(t, "block", PsszBody{trx}).get();
      CHECK(reply.status == HttpStatus::internalServerError);
      ownRefusalOf(reply, "proofs and claims must have same size");
      CHECK(!billingSetEntry());
      while (t.runQueueItem())
      {
      }
      CHECK(!billingSetEntry());
      // (As above: the stand-in says yes, and nothing waits.)
      CHECK(!t.pushNextTransaction());
      CHECK(billingRow(t) == biller);
   }
   SECTION("signed rightly: an entry once it is queued, none once it is handed out")
   {
      auto trx   = signedSetter();
      auto reply = pushAt(t, "block", PsszBody{trx});
      // Kept, with its signature still to check: no entry yet
      CHECK(!billingSetEntry());
      while (t.runQueueItem())
      {
      }
      // QUEUED: its entry is there
      auto entry = billingSetEntry();
      REQUIRE(!!entry);
      CHECK(entry->id == trxIdOf(trx));
      // HANDED OUT, and applied: no entry, and no billing service
      auto trace = t.pushNextTransaction();
      REQUIRE(!!trace);
      INFO("handed out: " << trace->error.value_or("no error"));
      CHECK(!trace->error);
      CHECK(!billingSetEntry());
      CHECK(!billingRow(t).has_value());
      // and it is not handed out a second time
      CHECK(!t.pushNextTransaction());
      t.finishBlock();
      CHECK(reply.get<PushReply>().outcome == "ok");
   }
}

// AN ENTRY GOES WITH ITS TRANSACTION'S ROW IN THE QUEUE. Here the
// transaction is queued and no block takes it; when its time has passed
// the queue answers `expired` and drops its row, and the entry with it.
// (The flow is that of "push_transaction: `expired` when its time passes
// and it is in no block".) The table is read BEFORE `next` is called
// again: `next` drops an entry whose transaction is gone when it meets
// one, so a read after it would show nothing either way.
//
// FAULT this fails from: a row of the queue dropped without its entry.
TEST_CASE(
    "RTransact: a transaction that names the billing service and expires in the queue leaves no "
    "entry")
{
   DefaultTestChain     t;
   const AccountNumber  nobody{};
   transactor<Transact> transact{Transact::service, Transact::service};
   const auto           biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   auto trx = t.signTransaction(t.makeTransaction({transact.setBillingService(nobody)}, 5));
   t.setAutoRun(false);
   auto reply = pushAt(t, "block", PsszBody{trx});
   // Tried and queued, and no block takes it
   while (t.runQueueItem())
   {
   }
   CHECK(!reply.poll());
   auto entry = billingSetEntry();
   REQUIRE(!!entry);
   CHECK(entry->id == trxIdOf(trx));

   auto expiration = trx.transaction->tapos().expiration().unpack();
   t.startBlock(expiration);
   t.finishBlock();
   std::optional<PushReply> answer;
   for (int i = 0; i < 8 && !answer; ++i)
   {
      t.startBlock();
      t.finishBlock();
      answer = reply.poll<PushReply>();
   }
   REQUIRE(!!answer);
   CHECK(answer->outcome == "expired");
   // ITS ROW IN THE QUEUE IS GONE, AND ITS ENTRY WITH IT
   CHECK(!billingSetEntry());
   // Nothing is handed out, and the billing service is the one that was
   // named. (It says yes to the queue: nothing is handed out because the
   // row is gone, not because the queue was told to wait.)
   CHECK(!t.pushNextTransaction());
   CHECK(billingRow(t) == biller);
}

// WHAT A BLOCK'S START STORED IS KEPT FOR THE NEXT SETTLEMENT
// (gofractally/psibase#3478). No billing service is called in the node's
// own transaction at a block's start, so what that transaction stored is
// told to nobody when it ends. So that a billing service's measure of what
// the chain holds does not drift, Transact keeps it, added and removed, in
// ONE ROW OF ITS OWN (`StartBytesTable`, its table 8), and the next
// transaction that is settled hands it on with its settlement
// (`endTransaction`, in the system's bytes) and takes the row away. What a
// transaction stores after the last reading its billing service was told
// (the save of the event tree's root) is kept in the same row, for the
// same end. The row is there only
// while a billing service is named and only where a start stored
// something net; it goes, told to nobody, when another service is named
// or none is.
//
// This case holds THE LIFE OF THE ROW, with the stand-in above named. A
// start that stores is made by a snapshot scheduled at every block's start
// (`setSnapTime`, 1 second: one row of the node's each time).
//
// WHAT THIS CASE DOES NOT HOLD: the numbers. That the row holds what the
// starts stored and its own bytes, that a second start's bytes join the
// first's, and that the settlement is told exactly what the starts stored.
// Those are held for
// the Rust build of Transact, with a stand-in that stores nothing, by two
// tests of rust/node/psinode-native/tests/system_services.rs:
// `what_blocks_starts_stored_is_handed_on_with_the_next_settlement` and
// `a_chain_with_no_billing_service_keeps_nothing_of_its_blocks_starts`.
//
// NOT RUN where it was written: this case was written by reading; the
// Linux build is its first compile. No case of this file scheduled a
// snapshot before this one.
TEST_CASE("Transact keeps what a block's start stored for the next settlement")
{
   DefaultTestChain    t;
   auto                alice = t.addAccount("alice");
   const AccountNumber nobody{};
   // The row as it lies, if it is there: the one row of Transact's table 8
   auto kept = [&]
   {
      auto key = psibase::tablePrefix(Transact::service, 8);
      key.push_back(0);
      return t.kvGetRaw(DbId::service, key);
   };
   // A transaction of alice's, which is settled (she asks about `of`: two
   // of them in one block are two transactions)
   auto settle = [&](AccountNumber of)
   {
      auto trace = t.pushTransaction(
          t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(of)}));
      INFO("the transaction: " << trace.error.value_or("no error"));
      REQUIRE(!trace.error);
   };
   const auto biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   // (The stand-in makes its row in the first end it is called for, and
   // that row waits for the end after it: both are behind this case once
   // two transactions are settled.)
   settle(alice);
   REQUIRE(kept().has_value());
   settle(biller);
   REQUIRE(!kept().has_value());

   // Every block's start stores a row from here on
   REQUIRE(t.from(Transact::service).to<Transact>().setSnapTime(1).succeeded());
   // (settled after whatever start came before: no row is left)
   CHECK(!kept().has_value());

   // A START THAT STORED: the row is there, a record of two counts
   t.startBlock();
   auto row = kept();
   REQUIRE(row.has_value());
   CHECK(row->size() == 17);
   const auto held = psio::from_pssz<StartBytes>(*row);
   CHECK(held.added > held.removed);
   // A second start: the row stays, and holds more
   t.startBlock();
   row = kept();
   REQUIRE(row.has_value());
   CHECK(psio::from_pssz<StartBytes>(*row).added > held.added);

   // THE NEXT SETTLEMENT TAKES IT AWAY
   t.startBlock();
   settle(alice);
   CHECK(!kept().has_value());
   // and a second transaction of the block finds none
   settle(Transact::service);
   CHECK(!kept().has_value());

   // NO SERVICE NAMED ANY MORE: the row goes with the service
   t.startBlock();
   REQUIRE(kept().has_value());
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(nobody).succeeded());
   CHECK(!kept().has_value());

   // A CHAIN THAT NAMES NO BILLING SERVICE WRITES NO ROW, whatever its
   // blocks' starts store
   for (int i = 0; i < 2; ++i)
   {
      t.startBlock();
      CHECK(!kept().has_value());
   }
   settle(alice);
   CHECK(!kept().has_value());
}

// WHAT AN END STORES IS HANDED TO THE NEXT END, AND TO NOBODY TWICE
// (gofractally/psibase#3478). A transaction has exactly two calls of its
// billing service: `endTransaction` is the last, and Transact reads
// nothing and calls nobody when it has returned. What the end stored
// waits in Transact's row (`StartBytesTable`, its table 8) with the row's
// own bytes; the next transaction's end is told of it in `systemStored`
// and takes the row away; the end after that is told nothing of it.
//
// The billing service here is the stand-in above: called `endTransaction`
// it stores one
// row of its own, 100 bytes under the key "stored", always the same row,
// so only the first end stores something net; and it answers every call
// with the one byte `00` (no limit named).
//
// The three transactions are in one block: no start of a block comes
// between them. What the second end is told is measured against the
// third's, a transaction of the same shape in the same block. (Not
// against the first's: that end is also told what the starts of the
// blocks before it left in the row, which this case does not know.)
//
// WHAT THIS CASE HOLDS LOOSELY: what a transaction removed on its own
// account. A transaction removes up to `maxExpiredRemoved` expired
// records before it writes its own, so that side is held to a whole
// number of records, at most that many. The Rust build of Transact is
// held to the byte on both sides, on a chain its test builds:
// `what_an_end_stores_is_handed_to_the_next_end_and_to_nobody_twice`
// (rust/node/psinode-native/tests/system_services.rs).
//
// NOT RUN where it was written: this case was written by reading; the
// Linux build is its first compile.
//
// FAULTS this fails from: a call made after the end; the last reading
// taken after the end, so that what a settlement stores is told to
// nobody; the row handed on and left where it lies, so that the end
// after the next is told of it again; a row written for an end that
// stored nothing net.
namespace
{
   // What the end of a transaction handed `service` as the system's
   StorageUsage systemStoredAt(const TransactionTrace& trace, AccountNumber service)
   {
      for (const auto& action : trace.actionTraces)
         if (auto* call = callOf(action, service, MethodNumber{"endTransaction"}))
            return std::get<0>(psio::from_pssz<std::tuple<TransactionUsage>>(call->action.rawData))
                .systemStored;
      FAIL("no endTransaction in the trace");
      return {};
   }
}  // namespace

TEST_CASE("What an end stores is handed to the next end, and to nobody twice")
{
   DefaultTestChain t;
   auto             alice  = t.addAccount("alice");
   auto             biller = addStandIn(t);
   // Named by the account transact, in a transaction of that one action,
   // which makes neither of a transaction's two calls: the stand-in is
   // started, and has ended nothing yet
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());

   // The row of Transact's table 8 as it lies, if it is there
   auto keptKey = psibase::tablePrefix(Transact::service, 8);
   keptKey.push_back(0);
   auto kept = [&]() -> std::optional<StartBytes>
   {
      auto row = t.kvGetRaw(DbId::service, keptKey);
      if (!row)
         return std::nullopt;
      CHECK(row->size() == 17);
      return psio::from_pssz<StartBytes>(*row);
   };
   // The stand-in's own row, if it is there: under its account, "stored"
   std::vector<char> storedKey;
   psio::to_key(std::tuple{biller}, storedKey);
   for (char c : std::string_view{"stored"})
      storedKey.push_back(c);
   auto storedRow = [&] { return t.kvGetRaw(DbId::service, storedKey); };
   // What the two rows are counted as, and a record of a transaction
   // that was applied (`AppliedTrx`: 12 bytes under a key of 23)
   const std::uint64_t ownRow = storageCost(keptKey.size(), 17);
   const std::uint64_t counts = storageCost(storedKey.size(), 100);
   const std::uint64_t record = storageCost(23, 12);
   const std::uint64_t most   = maxExpiredRemoved * record;
   REQUIRE(storedKey.size() == 8 + 6);
   // A transaction of alice's (she asks about `of`: three of them in one
   // block are three transactions), which the stand-in is called in
   // twice, at its start and at its end; and what that end was told
   const std::vector<MethodNumber> twoCalls{MethodNumber{"startTransaction"},
                                            MethodNumber{"endTransaction"}};
   auto                            settle = [&](AccountNumber of)
   {
      auto trace = t.pushTransaction(
          t.makeTransaction({transactor<Accounts>{alice, Accounts::service}.exists(of)}));
      INFO("the transaction: " << trace.error.value_or("no error"));
      REQUIRE(!trace.error);
      CHECK(methodsAt(trace, biller) == twoCalls);
      return systemStoredAt(trace, biller);
   };

   t.startBlock();
   CHECK(!storedRow().has_value());

   // THE TRANSACTION IN WHOSE END THE SERVICE MAKES ITS ROW. The row is
   // stored after the reading that end was given: it waits in Transact's
   // row, with that row's own bytes, and nothing else does (a row the
   // starts of blocks left was taken away before that reading).
   settle(alice);
   {
      const auto made = storedRow();
      REQUIRE(made.has_value());
      CHECK(made->size() == 100);
   }
   const auto held = kept();
   REQUIRE(held.has_value());
   CHECK(held->added == counts + ownRow);
   CHECK(held->removed == 0);

   // THE NEXT END IS TOLD OF IT, as the system's, and takes the row away.
   // Its own end stores nothing net (the service's row is written again
   // as it lies): nothing waits.
   const auto next = settle(biller);
   CHECK(!kept().has_value());
   // AND NOBODY IS TOLD TWICE: the end after it is told a transaction's
   // own, and nothing waits
   const auto again = settle(Transact::service);
   CHECK(!kept().has_value());

   // Each of the two wrote its own record: what the first of them was
   // told over that, as added, is what waited, to the byte.
   REQUIRE(next.objectiveAdded >= again.objectiveAdded);
   CHECK(next.objectiveAdded - again.objectiveAdded == held->added);
   // As removed it was told the kept row, which its end took away, and
   // beside it the expired records it removed itself.
   REQUIRE(next.objectiveRemoved >= held->removed + ownRow);
   const auto ownRemoved = next.objectiveRemoved - held->removed - ownRow;
   INFO("removed on their own account: " << ownRemoved << " and " << again.objectiveRemoved);
   CHECK(ownRemoved % record == 0);
   CHECK(ownRemoved <= most);
   CHECK(again.objectiveRemoved % record == 0);
   CHECK(again.objectiveRemoved <= most);
}

// THE RECORDS OF THE BILLING INTERFACE, AS BYTES
// (services/system/BillingInterface.hpp). Transact calls the service that
// bills with a record for each call, and the records are the same bytes in
// both languages: doc/consensus/vectors/billing-interface.json holds what
// the format's packer writes for values of each, as the record and as the
// argument list of its action. The Rust reader, which also writes the
// file, is rust/psibase/tests/billing_interface_cases.rs
// (`the_seam_vectors_read_the_same_in_both_languages`).
//
// The widths and caps of the first day, and that each record is a later
// form of its frozen first shape, are `static_assert`s of the header: a
// build that moved one does not compile. This case states the widths the
// file gives beside them.
//
// FAULTS this fails from: a member moved, retyped or left out in this
// language alone; a cap or a bound that changes a width; a reader that
// refuses a record with members it does not know.
//
// NOT RUN where it was written: this case was written by reading; the
// Linux build is its first run.
namespace billing_vectors
{
   struct Record
   {
      std::string   record;
      std::string   action;
      std::uint32_t width          = 0;
      std::uint32_t argumentsWidth = 0;
      bool          capped         = false;
   };
   PSIO_REFLECT(Record, record, action, width, argumentsWidth, capped)

   // Every number is decimal text; an account is its number and a time its
   // seconds; what was stored is four numbers.
   struct Case
   {
      std::string                                          record;
      std::string                                          name;
      std::string                                          packed;
      std::string                                          arguments;
      std::optional<std::string>                           payer;
      std::optional<std::string>                           actor;
      std::optional<std::string>                           netBytes;
      std::optional<std::string>                           claimGas;
      std::optional<std::string>                           blockNum;
      std::optional<std::string>                           blockTime;
      std::optional<std::string>                           runNs;
      std::optional<std::string>                           cpuNs;
      std::optional<std::vector<std::string>>              systemStored;
      std::optional<std::vector<std::vector<std::string>>> storedByAction;
      std::optional<std::vector<std::string>>              calledServices;
   };
   PSIO_REFLECT(Case,
                record,
                name,
                packed,
                arguments,
                payer,
                actor,
                netBytes,
                claimGas,
                blockNum,
                blockTime,
                runNs,
                cpuNs,
                systemStored,
                storedByAction,
                calledServices)

   struct Grown
   {
      std::string record;
      std::string reads;
      std::string packed;
   };
   PSIO_REFLECT(Grown, record, reads, packed)

   struct Vectors
   {
      std::uint32_t       recordCap         = 0;
      std::uint32_t       maxCalledServices = 0;
      std::vector<Record> records;
      std::vector<Case>   cases;
      std::vector<Grown>  grown;
   };
   PSIO_REFLECT(Vectors, recordCap, maxCalledServices, records, cases, grown)

   std::vector<char> unhex(std::string_view text)
   {
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         return -1;
      };
      REQUIRE(text.size() % 2 == 0);
      std::vector<char> out;
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         REQUIRE(digit(text[i]) >= 0);
         REQUIRE(digit(text[i + 1]) >= 0);
         out.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      }
      return out;
   }

   std::uint64_t number(const std::string& text)
   {
      std::uint64_t value = 0;
      REQUIRE(!text.empty());
      for (char c : text)
      {
         REQUIRE((c >= '0' && c <= '9'));
         value = value * 10 + static_cast<std::uint64_t>(c - '0');
      }
      return value;
   }

   std::uint64_t number(const std::optional<std::string>& text)
   {
      REQUIRE(text.has_value());
      return number(*text);
   }

   StorageUsage usage(const std::vector<std::string>& numbers)
   {
      REQUIRE(numbers.size() == 4);
      return StorageUsage{.objectiveAdded   = number(numbers[0]),
                          .objectiveRemoved = number(numbers[1]),
                          .writeOnlyAdded   = number(numbers[2]),
                          .writeOnlyRemoved = number(numbers[3])};
   }

   BlockTime time(const std::optional<std::string>& seconds)
   {
      return blockTimeFromSeconds(static_cast<std::int64_t>(number(seconds)));
   }
}  // namespace billing_vectors

TEST_CASE("The records of the billing interface are the bytes of the vectors")
{
   using namespace billing_vectors;
   auto vectors = psio::from_ijson<Vectors>(readWholeFile("billing-interface.json"));
   CHECK(vectors.recordCap == billingRecordCap);
   CHECK(vectors.maxCalledServices == maxCalledServices);

   // The widths of the first day, as the file states them
   using Methods           = psio::reflect<BillingInterface>;
   std::size_t recordsSeen = 0;
   for (const auto& record : vectors.records)
   {
      INFO(record.record);
      ++recordsSeen;
      if (record.record == "BillingInit")
      {
         CHECK(record.width == psio::auto_pssz_width_v<BillingInit>);
         CHECK(record.argumentsWidth == psio::auto_pssz_width_v<Methods::method_arg_tuple<0>>);
         CHECK(record.capped == psio::max_dynamic_data_v<BillingInit>.has_value());
      }
      else if (record.record == "TransactionStart")
      {
         CHECK(record.width == psio::auto_pssz_width_v<TransactionStart>);
         CHECK(record.argumentsWidth == psio::auto_pssz_width_v<Methods::method_arg_tuple<1>>);
         CHECK(record.capped == psio::max_dynamic_data_v<TransactionStart>.has_value());
      }
      else if (record.record == "TransactionLimits")
      {
         CHECK(record.width == psio::auto_pssz_width_v<TransactionLimits>);
         CHECK(record.argumentsWidth == psio::auto_pssz_width_v<std::tuple<TransactionLimits>>);
         CHECK(record.capped == psio::max_dynamic_data_v<TransactionLimits>.has_value());
      }
      else if (record.record == "TransactionUsage")
      {
         CHECK(record.width == psio::auto_pssz_width_v<TransactionUsage>);
         CHECK(record.argumentsWidth == psio::auto_pssz_width_v<Methods::method_arg_tuple<2>>);
         CHECK(record.capped == psio::max_dynamic_data_v<TransactionUsage>.has_value());
      }
      else if (record.record == "QueueQuestion")
      {
         CHECK(record.width == psio::auto_pssz_width_v<QueueQuestion>);
         CHECK(record.argumentsWidth == psio::auto_pssz_width_v<Methods::method_arg_tuple<3>>);
         CHECK(record.capped == psio::max_dynamic_data_v<QueueQuestion>.has_value());
      }
      else
         FAIL("no such record");
   }
   CHECK(recordsSeen == 5);

   // EACH CASE: the stated members pack to the file's bytes, as the record
   // and as the argument list, and the file's bytes read as those members
   std::size_t casesSeen = 0;
   for (const auto& c : vectors.cases)
   {
      INFO(c.record << ": " << c.name);
      ++casesSeen;
      const auto packed    = unhex(c.packed);
      const auto arguments = unhex(c.arguments);
      if (c.record == "BillingInit")
      {
         BillingInit stated{.blockNum  = static_cast<BlockNum>(number(c.blockNum)),
                            .blockTime = time(c.blockTime)};
         CHECK(psio::to_pssz(stated) == packed);
         CHECK(psio::method_args_to_pssz<BillingInterface, 0>(stated) == arguments);
         CHECK(psio::from_pssz<BillingInit>(packed) == stated);
      }
      else if (c.record == "TransactionStart")
      {
         TransactionStart stated{.payer     = AccountNumber{number(c.payer)},
                                 .actor     = AccountNumber{number(c.actor)},
                                 .netBytes  = static_cast<std::uint32_t>(number(c.netBytes)),
                                 .claimGas  = number(c.claimGas),
                                 .blockNum  = static_cast<BlockNum>(number(c.blockNum)),
                                 .blockTime = time(c.blockTime)};
         CHECK(psio::to_pssz(stated) == packed);
         CHECK(psio::method_args_to_pssz<BillingInterface, 1>(stated) == arguments);
         CHECK(psio::from_pssz<TransactionStart>(packed) == stated);
      }
      else if (c.record == "TransactionLimits")
      {
         TransactionLimits stated;
         if (c.runNs)
            stated.runNs = number(c.runNs);
         CHECK(psio::to_pssz(stated) == packed);
         CHECK(psio::to_pssz(std::tuple<TransactionLimits>{stated}) == arguments);
         CHECK(psio::from_pssz<TransactionLimits>(packed) == stated);
      }
      else if (c.record == "TransactionUsage")
      {
         REQUIRE(c.systemStored.has_value());
         REQUIRE(c.storedByAction.has_value());
         REQUIRE(c.calledServices.has_value());
         TransactionUsage stated{.cpuNs = number(c.cpuNs), .systemStored = usage(*c.systemStored)};
         for (const auto& action : *c.storedByAction)
            stated.storedByAction.push_back(usage(action));
         for (const auto& service : *c.calledServices)
            stated.calledServices.push_back(AccountNumber{number(service)});
         CHECK(psio::to_pssz(stated) == packed);
         CHECK(psio::method_args_to_pssz<BillingInterface, 2>(stated) == arguments);
         CHECK(psio::from_pssz<TransactionUsage>(packed) == stated);
      }
      else if (c.record == "QueueQuestion")
      {
         QueueQuestion stated{.blockNum  = static_cast<BlockNum>(number(c.blockNum)),
                              .blockTime = time(c.blockTime)};
         CHECK(psio::to_pssz(stated) == packed);
         CHECK(psio::method_args_to_pssz<BillingInterface, 3>(stated) == arguments);
         CHECK(psio::from_pssz<QueueQuestion>(packed) == stated);
      }
      else
         FAIL("no such record");
   }
   CHECK(casesSeen >= 5);

   // A PACKING OF A LATER FORM, with members after those of today, reads as
   // the case it names: the members this build knows, and nothing of the
   // rest
   std::size_t grownSeen = 0;
   for (const auto& grown : vectors.grown)
   {
      INFO("grown " << grown.record << ": " << grown.reads);
      ++grownSeen;
      auto named =
          std::ranges::find_if(vectors.cases, [&](const Case& c)
                               { return c.record == grown.record && c.name == grown.reads; });
      REQUIRE(named != vectors.cases.end());
      const auto later = unhex(grown.packed);
      const auto today = unhex(named->packed);
      CHECK(later != today);
      if (grown.record == "TransactionStart")
         CHECK(psio::from_pssz<TransactionStart>(later) ==
               psio::from_pssz<TransactionStart>(today));
      else if (grown.record == "TransactionLimits")
         CHECK(psio::from_pssz<TransactionLimits>(later) ==
               psio::from_pssz<TransactionLimits>(today));
      else if (grown.record == "TransactionUsage")
         CHECK(psio::from_pssz<TransactionUsage>(later) ==
               psio::from_pssz<TransactionUsage>(today));
      else
         FAIL("no grown form of that record");
   }
   CHECK(grownSeen == 3);
}

// WHICH SERVICE BILLS, AS A QUERY ANSWERS IT (gofractally/psibase#3553).
// `getBillingService` is an action, and a page or a terminal client calls
// no action to read. The query service (`r-transact`, which answers at
// `transact`'s host) has the field `billingService` in its query root: the
// account Transact's row names, and nothing where there is no row. It
// answers the field compiled (pql: `POST /pql`, against the schema of
// `GET /pql-schema`) and as GraphQL text, from one root.
//
// The cases ask as a client does, over HTTP, and the service's own text
// door besides: over HTTP the node itself answers `/graphql` of a service
// that publishes a pql schema (it compiles the text and asks `/pql`), so
// that answer is not the text engine's.
//
// FAULTS these fail from: a field that answers none while a service is
// named, or a service that is named no more; a field the schema does not
// publish; a door that is given no body; a field that one door has and
// another has not.
//
// NOT RUN where they were written.
namespace who_bills
{
   namespace pql = psio::graphql::pql;

   // The field, selected alone: the text a client compiles, or posts
   constexpr std::string_view billingQuery = "query { billingService }";

   // `name(arg,arg)` of each field of an object type, in slot order; a
   // slot with no field is `<hidden>`
   std::string fieldsOf(const pql::object_type& type)
   {
      std::string out;
      for (const auto& slot : type.slots)
      {
         if (!out.empty())
            out += ' ';
         if (!slot)
         {
            out += "<hidden>";
            continue;
         }
         out += slot->name;
         if (!slot->args.empty())
         {
            out += '(';
            for (std::size_t i = 0; i < slot->args.size(); ++i)
               out += (i ? "," : "") + slot->args[i].name;
            out += ')';
         }
      }
      return out;
   }

   // What a GraphQL response says of the field: `null`, or the account's
   // name in quotes. The case ends where the response has no such member.
   std::string billingIn(const std::string& response)
   {
      INFO(response);
      const auto parsed = psio::from_ijson<psio::json_value>(
          std::span<const char>{response.data(), response.size()});
      CHECK(parsed.find("errors") == nullptr);
      const auto* data = parsed.find("data");
      REQUIRE(data != nullptr);
      const auto* field = data->find("billingService");
      REQUIRE(field != nullptr);
      return psio::to_ijson(*field);
   }

   // The query service of `transact`, asked at each of its doors
   struct Doors
   {
      TestChain& t;

      // The schema `GET /pql-schema` publishes
      pql::published_schema published()
      {
         auto reply = t.get(Transact::service, "/pql-schema");
         INFO("GET /pql-schema: " << static_cast<int>(reply.status) << " " << reply.contentType);
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         auto schema = pql::read_schema(reply.body);
         INFO((schema ? std::string{} : schema.error()));
         REQUIRE(schema.has_value());
         return std::move(*schema);
      }

      // What `text` compiles to against `schema`: the body a client POSTs
      // to `/pql`
      std::vector<char> compile(const pql::published_schema& schema,
                                std::string_view             text,
                                pql::compiled_query&         compiled)
      {
         const auto handlers = psibase::psibase_types();
         auto       made = pql::compile(schema, text, pql::compile_options{.handlers = &handlers});
         INFO(text << ": " << (made ? std::string{} : made.error().to_string()));
         REQUIRE(made.has_value());
         compiled  = std::move(*made);
         auto body = compiled.request();
         REQUIRE(body.has_value());
         return std::move(*body);
      }

      // What `POST /pql` answers those bytes, as bytes
      std::vector<char> post(std::vector<char> body)
      {
         auto reply = t.post(Transact::service, "/pql",
                             RawBody{"application/octet-stream", std::move(body)});
         INFO("POST /pql: " << static_cast<int>(reply.status) << " " << reply.contentType);
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         return std::move(reply.body);
      }

      // ... and those bytes read as the JSON of a GraphQL response
      std::string read(const pql::published_schema& schema,
                       const pql::compiled_query&   compiled,
                       const std::vector<char>&     bytes)
      {
         const auto handlers = psibase::psibase_types();
         auto json = pql::read_answer(schema, compiled, bytes,
                                      pql::read_options{.handlers = &handlers, .plain = true});
         INFO((json ? std::string{} : json.error()));
         REQUIRE(json.has_value());
         return std::move(*json);
      }

      // The answer to `text` at `/graphql`, as a page posts it
      std::string nodeText(std::string_view text)
      {
         auto reply = t.post(Transact::service, "/graphql", GraphQLBody{text});
         INFO("POST /graphql: " << statusAndText(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         return replyText(reply);
      }

      // The answer to `text` at the service's OWN text door: `serveSys` as
      // the HTTP service sends it (no socket, nobody signed in), run as a
      // query is, on the state of the head block.
      std::string ownText(std::string_view text)
      {
         // (what was pushed before this is in a finished block now)
         t.startBlock();
         auto packed = psio::to_pssz(HttpRequest{.host        = "transact.psibase.io",
                                                 .method      = "POST",
                                                 .target      = "/graphql",
                                                 .contentType = "application/graphql",
                                                 .body        = {text.begin(), text.end()}});
         transactor<RTransact> asked{HttpServer::service, RTransact::service};
         Action act = asked.serveSys(psio::pssz_view<HttpRequest>{packed},
                                     std::optional<std::int32_t>{}, std::optional<AccountNumber>{});
         auto   trace = psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, act);
         INFO(trace.error.value_or(""));
         REQUIRE(!trace.error);
         REQUIRE(!trace.actionTraces.empty());
         auto reply =
             psio::from_pssz<std::optional<HttpReply>>(trace.actionTraces.front().rawRetval);
         REQUIRE(reply.has_value());
         INFO("serveSys /graphql: " << statusAndText(*reply));
         REQUIRE(reply->status == HttpStatus::ok);
         return replyText(*reply);
      }
   };
}  // namespace who_bills

// THE FIELD IS PUBLISHED, AND EVERY DOOR ANSWERS IT THE SAME. The stand-in
// above is named: that account is answered, and none after the account
// `transact` set the null account.
TEST_CASE("r-transact publishes billingService in its pql schema and answers it at each door")
{
   namespace pql = psio::graphql::pql;
   DefaultTestChain t;
   auto             alice  = t.addAccount("alice");
   auto             biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   who_bills::Doors doors{t};

   // IN THE SCHEMA, after the field the root had. (The engine leaves a
   // field whose type it cannot write out of the schema it publishes, with
   // no compile error: so the list is held here.)
   const auto schema = doors.published();
   REQUIRE(schema.query < schema.objects.size());
   CHECK(who_bills::fieldsOf(schema.objects[schema.query]) == "snapshotInfo billingService");

   // The compiled query at `/pql`, the text at `/graphql` as a page posts
   // it, and the text at the service's own door, in that order
   auto atEachDoor = [&]
   {
      pql::compiled_query compiled;
      const auto answer = doors.post(doors.compile(schema, who_bills::billingQuery, compiled));
      return std::vector<std::string>{who_bills::billingIn(doors.read(schema, compiled, answer)),
                                      who_bills::billingIn(doors.nodeText(who_bills::billingQuery)),
                                      who_bills::billingIn(doors.ownText(who_bills::billingQuery))};
   };

   // What the action answers is what the query answers
   const AccountNumber told = t.from(alice).to<Transact>().getBillingService().returnVal();
   REQUIRE(told == biller);
   CHECK(atEachDoor() == std::vector<std::string>(3, "\"" + told.str() + "\""));

   // NONE, where the row is taken away: null at each door
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(AccountNumber{}).succeeded());
   CHECK(atEachDoor() == std::vector<std::string>(3, "null"));
}

// NONE, THE SERVICE THAT IS NAMED, NONE AGAIN. The chain is one of the
// smallest package set (`Minimal`), which installs no billing package: a
// fresh chain names nobody. The service named here is the stand-in above
// (it answers the start action a set calls, as a billing service must).
//
// The query's text, what it compiles to, and the answer's bytes with
// nobody named and with the stand-in named are printed: a client is
// written against them.
TEST_CASE("r-transact answers which service bills: none, the one transact named, none again")
{
   namespace pql = psio::graphql::pql;
   const std::vector<std::string> smallest{"Minimal"};
   DefaultTestChain               t{smallest};
   who_bills::Doors               doors{t};
   // (the null account: none)
   const AccountNumber nobody{};
   auto                set = [&](AccountNumber service)
   { return t.from(Transact::service).to<Transact>().setBillingService(service); };

   // The one request of this case: the query, compiled once
   const auto          schema = doors.published();
   pql::compiled_query compiled;
   const auto          request = doors.compile(schema, who_bills::billingQuery, compiled);
   std::printf("billingService, the query: %.*s\n",
               static_cast<int>(who_bills::billingQuery.size()), who_bills::billingQuery.data());
   std::printf("billingService, POST /pql, the request: %s\n",
               hexOfBytes({request.data(), request.size()}).c_str());
   // What an answer's bytes say of the field
   auto billing = [&](const std::vector<char>& answer)
   {
      REQUIRE(!answer.empty());
      // 0: data and field errors (1: refused, 2: compiled for other fields)
      CHECK(answer[0] == 0);
      return who_bills::billingIn(doors.read(schema, compiled, answer));
   };

   // A FRESH CHAIN: no row, and the answer is none
   REQUIRE(!billingRow(t));
   const auto none = doors.post(request);
   std::printf("billingService, nobody named, the answer: %s\n",
               hexOfBytes({none.data(), none.size()}).c_str());
   CHECK(billing(none) == "null");

   // THE SERVICE THE ACCOUNT `transact` NAMED
   auto biller = addStandIn(t);
   REQUIRE(set(biller).succeeded());
   REQUIRE(billingRow(t) == biller);
   const auto named = doors.post(request);
   std::printf("billingService, `biller` named, the answer: %s\n",
               hexOfBytes({named.data(), named.size()}).c_str());
   CHECK(billing(named) == "\"biller\"");
   // (in the answer the account is the bytes of its number, not its name)
   const auto number = psio::to_pssz(biller);
   CHECK(std::search(named.begin(), named.end(), number.begin(), number.end()) != named.end());

   // SET BACK TO THE NULL ACCOUNT: none again, in the bytes of the first
   REQUIRE(set(nobody).succeeded());
   REQUIRE(!billingRow(t));
   const auto again = doors.post(request);
   CHECK(billing(again) == "null");
   CHECK(again == none);
}

// WHAT A PAGE THAT ASKS `snapshotInfo` IS ANSWERED NOW. This service
// publishes a pql schema since it has the field above, so over HTTP it is
// the node that answers `/graphql` at `transact`'s host: it compiles the
// text, asks `/pql`, and writes the JSON itself. Until then the service's
// own text door wrote it. Two pages ask: one reads `lastSnapshot` as text
// and `snapshotInterval` as a number, the other the number alone.
//
// The row is the one every chain has: the first start of a block wrote it,
// with the time of the block before it and no interval. `setSnapTime` sets
// the interval alone, here to a day. A block is started before the row is
// read: a start that finds the row a day old moves its time, and that is
// then done there, not between two asks.
//
// What is compared is the parsed value of each member, written again by
// one writer: neither spacing nor the order of the members tells two
// answers apart. Both bodies are printed, and the one that says who bills.
//
// FAULTS this fails from: a time the node writes as a number, or in
// another form than the service's own door does; an interval that is no
// number, or another number; a member only one of the two answers; a
// billing service the node's answer does not name.
//
// NOT RUN where it was written.
TEST_CASE("r-transact's snapshotInfo is the same JSON over HTTP as at its own text door")
{
   namespace pql = psio::graphql::pql;
   DefaultTestChain t;
   auto             biller = addStandIn(t);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(biller).succeeded());
   who_bills::Doors doors{t};
   // (as the page that shows the time and the interval writes it)
   constexpr std::string_view snapshotQuery = "{ snapshotInfo { lastSnapshot snapshotInterval } }";
   constexpr std::uint32_t    aDay          = 86400;

   // The row as it lies (table 6 of Transact, one row); none: no row
   auto snapshotRow = [&]() -> std::optional<SnapshotInfo>
   {
      auto key = psibase::tablePrefix(Transact::service, 6);
      key.push_back(0);
      auto raw = t.kvGetRaw(DbId::service, key);
      if (!raw)
         return {};
      return psio::from_pssz<SnapshotInfo>(*raw);
   };
   // `data.snapshotInfo` of a response that has no errors, parsed
   auto snapshotIn = [](const std::string& response)
   {
      INFO(response);
      const auto parsed = psio::from_ijson<psio::json_value>(
          std::span<const char>{response.data(), response.size()});
      CHECK(parsed.find("errors") == nullptr);
      const auto* data = parsed.find("data");
      REQUIRE(data != nullptr);
      const auto* info = data->find("snapshotInfo");
      REQUIRE(info != nullptr);
      return *info;
   };
   // One member of it, written again from the parsed value
   auto member = [](const psio::json_value& info, std::string_view name)
   {
      const auto* found = info.find(name);
      return found ? psio::to_ijson(*found) : std::string{"<no such member>"};
   };

   REQUIRE(t.from(Transact::service).to<Transact>().setSnapTime(aDay).succeeded());
   t.startBlock();
   const auto row = snapshotRow();
   REQUIRE(row.has_value());
   REQUIRE(row->snapshotInterval.count() == std::int64_t{aDay});

   // OVER HTTP, as a page's request comes in, and AT THE SERVICE'S OWN DOOR
   const auto overHttp = doors.nodeText(snapshotQuery);
   std::printf("snapshotInfo, POST /graphql over HTTP, the body: %s\n", overHttp.c_str());
   const auto atOwnDoor = doors.ownText(snapshotQuery);
   std::printf("snapshotInfo, POST /graphql at the service's own door, the body: %s\n",
               atOwnDoor.c_str());
   const auto http = snapshotIn(overHttp);
   const auto own  = snapshotIn(atOwnDoor);
   // (no start of a block between the two asks moved the row's time)
   const auto after = snapshotRow();
   REQUIRE(after.has_value());
   REQUIRE(psibase::secondsOf(after->lastSnapshot) == psibase::secondsOf(row->lastSnapshot));

   // EACH: the two members and no other; the time is a string, and the
   // row's time as text; the interval is the number that was set
   const auto rowTime = psio::to_ijson(row->lastSnapshot);
   const std::pair<std::string_view, const psio::json_value*> answers[] = {{"over HTTP", &http},
                                                                           {"its own door", &own}};
   for (const auto& [door, info] : answers)
   {
      INFO(door);
      REQUIRE(info->is_object());
      CHECK(info->as_object()->size() == 2);
      const auto* last = info->find("lastSnapshot");
      REQUIRE(last != nullptr);
      CHECK(last->is_string());
      CHECK(member(*info, "lastSnapshot") == rowTime);
      const auto* interval = info->find("snapshotInterval");
      REQUIRE(interval != nullptr);
      REQUIRE(interval->is_number());
      CHECK(interval->as_number()->text == std::to_string(aDay));
   }
   // THE SAME VALUE at both
   for (std::string_view name : {"lastSnapshot", "snapshotInterval"})
      CHECK(member(http, name) == member(own, name));

   // IT IS THE NODE THAT ANSWERED OVER HTTP: the text compiles against the
   // schema this service publishes. (Where a field is not in that schema,
   // the node hands the text on to the service's own door, and the two
   // bodies above are that one door's: this is then the only red line of
   // the case.)
   {
      const auto schema   = doors.published();
      const auto handlers = psibase::psibase_types();
      auto made = pql::compile(schema, snapshotQuery, pql::compile_options{.handlers = &handlers});
      INFO((made ? std::string{} : made.error().to_string()));
      CHECK(made.has_value());
   }

   // AND WHO BILLS, by the same way in: the account the row names, a string
   REQUIRE(billingRow(t) == biller);
   const auto billing = doors.nodeText("{ billingService }");
   std::printf("billingService, POST /graphql over HTTP, the body: %s\n", billing.c_str());
   CHECK(who_bills::billingIn(billing) == "\"" + biller.str() + "\"");
}

// TWO FILES HELD TO WHAT THE RUNNING QUERY SERVICE ANSWERS
// (gofractally/psibase#3695), so that every reader is held to one file and
// not to its own reading:
//   ../schema.bin                  the schema a reader's queries are
//                                  prepared against at build time
//   vectors/transact-pql.json      the packed request and answer of the
//                                  read of who bills, in the two texts it
//                                  is sent in, with nobody named and with
//                                  a service named
// A run with PSIO_WRITE_FIXTURES=1 in its environment writes from the
// service and FAILS (a run that writes compares nothing); every other run
// compares and writes nothing. Nobody computes these bytes by hand.
//
// WRITE CASE BY CASE. A case that writes ends in FAIL, and a FAIL ends the
// whole run here, not its case alone. Name each of the two cases that
// write alone, one after the other, with the variable: the schema file's,
// then the vector's. Then run the whole test without the variable: that
// run is the judge.
#ifndef TRANSACT_TEST_DIR
#error "TRANSACT_TEST_DIR: the directory of this test's CMakeLists.txt, in the source tree"
#endif

namespace who_bills_files
{
   // One read of vectors/transact-pql.json.
   struct FileCase
   {
      std::string name;
      std::string query;
      // The service Transact names when the text is asked; nothing: it
      // names none, and the answer is null
      std::optional<AccountNumber> billing;
      // The compiled query as it is POSTed to `/pql`, and the whole body of
      // the reply: lower-case hex. Written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand. Nothing: the case has not
      // been written yet, and the test fails for it.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FileCase, name, query, billing, request, answer)

   struct File
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<FileCase>    cases;
   };
   PSIO_REFLECT(File, about, rule, cases)

   const std::string vectorPath = std::string{TRANSACT_TEST_DIR} + "/vectors/transact-pql.json";
   const std::string schemaPath = std::string{TRANSACT_TEST_DIR} + "/../schema.bin";

   bool writing()
   {
      const char* asked = std::getenv("PSIO_WRITE_FIXTURES");
      return asked && std::string_view{asked} == "1";
   }

   std::optional<std::vector<char>> readFile(const std::string& path)
   {
      int fd = ::open(path.c_str(), O_RDONLY);
      if (fd < 0)
         return std::nullopt;
      std::vector<char> out;
      char              buffer[4096];
      for (;;)
      {
         auto count = ::read(fd, buffer, sizeof(buffer));
         REQUIRE(count >= 0);
         if (count == 0)
            break;
         out.insert(out.end(), buffer, buffer + count);
      }
      ::close(fd);
      return out;
   }

   void writeFile(const std::string& path, std::span<const char> bytes)
   {
      int fd = ::open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
      INFO("cannot write " << path);
      REQUIRE(fd >= 0);
      while (!bytes.empty())
      {
         auto count = ::write(fd, bytes.data(), bytes.size());
         REQUIRE(count > 0);
         bytes = bytes.subspan(static_cast<std::size_t>(count));
      }
      ::close(fd);
   }

   std::string hex(std::span<const char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out;
      for (auto c : bytes)
      {
         auto byte = static_cast<unsigned char>(c);
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   // `data` of a GraphQL response, written again by one writer
   std::string dataOf(const std::string& response)
   {
      INFO(response);
      const auto parsed = psio::from_ijson<psio::json_value>(
          std::span<const char>{response.data(), response.size()});
      CHECK(parsed.find("errors") == nullptr);
      const auto* data = parsed.find("data");
      REQUIRE(data != nullptr);
      return psio::to_ijson(*data);
   }
}  // namespace who_bills_files

// THE SCHEMA FILE. A reader's queries are prepared against it at build
// time. Fails when the file is not, byte for byte, what the service
// publishes at `GET /pql-schema`: a member added, renamed or retyped in the
// query object without the file. A run with PSIO_WRITE_FIXTURES=1 writes
// the file and fails.
TEST_CASE("r-transact's schema file is the schema the query service publishes")
{
   using namespace who_bills_files;
   namespace pql = psio::graphql::pql;
   DefaultTestChain t;
   auto             reply = t.get(Transact::service, "/pql-schema");
   REQUIRE(reply.status == HttpStatus::ok);
   REQUIRE(pql::read_schema(reply.body).has_value());

   if (writing())
   {
      writeFile(schemaPath, reply.body);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << schemaPath << "; run again without it to compare");
   }
   auto file = readFile(schemaPath);
   INFO(schemaPath << " is made by a run of this test with PSIO_WRITE_FIXTURES=1");
   REQUIRE(file.has_value());
   CHECK(hex(*file) == hex(reply.body));
}

// THE VECTOR FILE. Its four cases are the read of who bills in the two
// texts it is sent in, each asked while Transact names no billing service
// and while it names one. The chain is one of the smallest package set
// (`Minimal`), which installs no billing package; the service named is the
// account `biller`, the stand-in of the case "r-transact answers which
// service bills: none, the one transact named, none again", named by the
// account `transact` with `setBillingService`.
//
// Each text is compiled against the published schema, exactly as it stands
// in the file, and POSTed; the request's and the answer's bytes are the
// file's. The same text is sent to `/graphql` as a page posts it, where the
// node compiles it and asks `/pql`: its `data` is the JSON the pql answer
// stands for. Fails when a compiled query or an answer changes by one byte
// (the field moved in the root, an account written in another form, none
// answered otherwise than by null), when an answer does not say what
// Transact's row says, when the text at `/graphql` is answered with other
// data than the compiled query, when a text or the service of a case is
// not the one written here, or when the file has no bytes for a case. A
// run with PSIO_WRITE_FIXTURES=1 writes the bytes into the file and fails.
TEST_CASE("r-transact answers the reads of transact-pql.json byte for byte")
{
   using namespace who_bills_files;
   namespace pql = psio::graphql::pql;

   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);

   const std::vector<std::string> smallest{"Minimal"};
   DefaultTestChain               t{smallest};
   who_bills::Doors               doors{t};
   const AccountNumber            nobody{};
   auto                           biller = t.addAccount("biller");
   const auto                     stated = notCompressed(storesInItsEnd);
   REQUIRE(t.from(biller)
               .to<SetCode>()
               .setCode(biller, 0, 0, stated.inflatedSize, stated.code)
               .succeeded());
   auto set = [&](AccountNumber service)
   { return t.from(Transact::service).to<Transact>().setBillingService(service); };

   // The texts and the service of each case are written by hand, here and
   // in the file: the two texts with nobody named, then with `biller`.
   const std::string_view texts[] = {"query { billingService }", "{ billingService }"};
   REQUIRE(file.cases.size() == 4);
   for (std::size_t i = 0; i < 4; ++i)
   {
      INFO(file.cases[i].name);
      REQUIRE(file.cases[i].query == texts[i % 2]);
      REQUIRE(file.cases[i].billing == (i < 2 ? std::optional<AccountNumber>{} : std::optional{biller}));
   }

   const auto schema = doors.published();
   for (auto& c : file.cases)
   {
      INFO(c.name);
      // Transact's row is as the case says, read from the chain itself
      if (billingRow(t) != c.billing)
         REQUIRE(set(c.billing.value_or(nobody)).succeeded());
      REQUIRE(billingRow(t) == c.billing);
      const std::string said = c.billing ? "\"" + c.billing->str() + "\"" : std::string{"null"};

      pql::compiled_query compiled;
      const auto          request = doors.compile(schema, c.query, compiled);
      const auto          answer  = doors.post(request);
      // 0: data and field errors (1: refused, 2: compiled for other fields)
      REQUIRE(!answer.empty());
      REQUIRE(answer[0] == 0);

      // The answer says what the row says (whatever the bytes of the file
      // are, and before any are written into it) ...
      const auto json = doors.read(schema, compiled, answer);
      CHECK(who_bills::billingIn(json) == said);
      // ... and the same text at `/graphql` is answered with that JSON
      const auto text = doors.nodeText(c.query);
      CHECK(who_bills::billingIn(text) == said);
      CHECK(dataOf(text) == dataOf(json));

      if (writing())
      {
         c.request = hex(request);
         c.answer  = hex(answer);
      }
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.request.has_value());
         REQUIRE(c.answer.has_value());
         CHECK(hex(request) == *c.request);
         CHECK(hex(answer) == *c.answer);
      }
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
}

// TEXT SENT TO A SERVICE THAT ANSWERS PREPARED QUERIES ONLY (`PqlOnly`: a
// schema, `/pql`, and no reader of text). The node compiles the text
// against the schema the service publishes, which it reads once for each
// version of the service's code and keeps.
namespace text_of_a_pql_only_service
{
   struct Chain
   {
      DefaultTestChain    t{std::vector<std::string>{"Minimal"}};
      const AccountNumber service = t.addService(PqlOnly::service, "PqlOnly.wasm");

      Chain() { REQUIRE(t.from(service).to<HttpServer>().registerServer(service).succeeded()); }

      // The status and the body of what is answered to `body` POSTed to
      // the service's `/graphql`
      std::string posted(std::string             contentType,
                         std::string_view        body,
                         std::vector<HttpHeader> headers = {})
      {
         auto reply = t.http(HttpRequest{.host        = "pql-only.psibase.io",
                                         .method      = "POST",
                                         .target      = "/graphql",
                                         .contentType = std::move(contentType),
                                         .headers     = std::move(headers),
                                         .body        = {body.begin(), body.end()}});
         return std::to_string(static_cast<int>(reply.status)) + " " + replyText(reply);
      }
      std::string text(std::vector<HttpHeader> headers = {})
      {
         return posted("application/graphql", "{ word }", std::move(headers));
      }
      bool schemaReadFails(bool fails)
      {
         return t.from(service).to<PqlOnly>().failSchemaRead(fails).succeeded();
      }
   };
   // The one field of the service, as the node writes a pql answer
   const std::string answered = R"(200 {"data":{"word":"answered"}})";
}  // namespace text_of_a_pql_only_service

// Fails when the schema is read with the headers of the request that
// happens to come first: a conditional one is then answered without a
// schema, "no schema" is kept for the code, and every text after it is
// passed to a door the service does not have (404, all three).
TEST_CASE("Text sent first with If-None-Match is answered from the schema and so is the next")
{
   using namespace text_of_a_pql_only_service;
   Chain c;
   CHECK(c.text({HttpHeader{"If-None-Match", "*"}}) == answered);
   CHECK(c.text() == answered);
   c.t.finishBlock();
   CHECK(c.text() == answered);
}

// Fails when a read of the schema that failed is kept as "no schema": the
// text after it is then 404 although the service answers its schema again.
TEST_CASE("A schema read that fails is not kept: the next text is asked of the schema again")
{
   using namespace text_of_a_pql_only_service;
   Chain c;
   REQUIRE(c.schemaReadFails(true));
   // Nothing to compile against: the text goes to the service's own
   // door, which it does not have.
   CHECK(c.text().starts_with("404 "));
   CHECK(c.text().starts_with("404 "));
   REQUIRE(c.schemaReadFails(false));
   CHECK(c.text() == answered);
   // Once read, the schema is kept for this code: it is not read again.
   REQUIRE(c.schemaReadFails(true));
   CHECK(c.text() == answered);
}

// Fails when the content type is compared with its parameters: such a
// body is then "not a query" and passed to the service's own door (404).
TEST_CASE("A query posted with a charset parameter is compiled as a query")
{
   using namespace text_of_a_pql_only_service;
   Chain                  c;
   const std::string_view json = R"({"query":"{ word }"})";
   CHECK(c.posted("application/json", json) == answered);
   CHECK(c.posted("application/json; charset=utf-8", json) == answered);
   CHECK(c.posted("application/json ;charset=utf-8", json) == answered);
   CHECK(c.posted("application/graphql; charset=utf-8", "{ word }") == answered);
   // What is no query stays the service's own
   CHECK(c.posted("application/jsonl", json).starts_with("404 "));
   CHECK(c.posted("text/plain; charset=utf-8", "{ word }").starts_with("404 "));
}
