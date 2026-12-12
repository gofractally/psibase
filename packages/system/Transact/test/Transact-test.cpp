#include <catch2/catch_all.hpp>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <set>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>
#include <services/test/AuthTest.hpp>
#include <services/test/RemoveCode.hpp>
#include <services/user/Nop.hpp>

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

   struct KeyWithAccount
   {
      AccountNumber service;
      KeyPair       key;
   };

   SignedTransaction signTransaction(Transaction trx, const std::vector<KeyWithAccount>& keys)
   {
      for (auto& [account, key] : keys)
         trx.claims.push_back({
             .service = account,
             .rawData = {key.first.data.begin(), key.first.data.end()},
         });
      SignedTransaction signedTrx;
      signedTrx.transaction = psio::shared_pssz<Transaction>{trx};
      auto hash             = sha256(signedTrx.transaction.data(), signedTrx.transaction.size());
      for (auto& [account, key] : keys)
      {
         auto proof = sign(key.second, hash);
         signedTrx.proofs.push_back({proof.begin(), proof.end()});
      }
      return signedTrx;
   }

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
}  // namespace

struct LoginInterface
{
   void loginSys(std::string rootHost);
};
PSIO_REFLECT(LoginInterface, method(loginSys, rootHost))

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
   Transaction trx{.tapos = tapos, .actions = {login.loginSys("psibase.io")}};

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
      SignedTransaction strx{t.signTransaction(trx, {aliceKeys})};
      strx.proofs.clear();
      auto reply = t.post(Transact::service, "/login", PsszBody{std::move(strx)});
      CHECK(static_cast<int>(reply.status) >= 400);
   }
   // Correct signature
   {
      SignedTransaction strx{t.signTransaction(trx, {aliceKeys})};

      auto token = t.post<LoginReply>(Transact::service, "/login", PsszBody{std::move(strx)})
                       .access_token;
      auto client = t.http(getUser).auth_bearer(token);
      auto user   = client.get<std::optional<AccountNumber>>("/");
      CHECK(user == std::optional{alice});
   }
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
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
      SECTION("Extra")
      {
         trx.proofs.push_back({});
         auto reply = t.post(Transact::service, "/push_transaction?wait_for=block",
                             PsszBody{std::move(trx)});
         CHECK(reply.status == HttpStatus::internalServerError);
         CHECK(t.from(Accounts::service).to<Accounts>().getAuthOf(alice).returnVal() ==
               AuthSig::AuthSig::service);
      }
   }

   SECTION("Not verify service")
   {
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto act      = accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew);
      auto trx      = signTransaction(t.makeTransaction({std::move(act)}, 5),
                                      {{AccountNumber{"nop"}, aliceKeys}});

      CHECK(httpPush(trx).failed("cannot be used in verify"));
      CHECK(t.from(Accounts::service).to<Accounts>().exists("alice"_a).returnVal() == false);
   }

   SECTION("Change verify service")
   {
      auto           alice    = t.addAccount("alice", aliceKeys.first);
      auto           accounts = transactor<Accounts>{alice, Accounts::service};
      auto           act      = accounts.setAuthServ(AuthAny::service);
      auto           trx = t.signTransaction(t.makeTransaction({std::move(act)}, 5), {aliceKeys});

      t.setAutoRun(false);
      auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                               PsszBody{std::move(trx)});
      // Verify signatures
      while (t.runQueueItem())
      {
      }

      const char* expectMsg = "";
      SECTION("Remove service")
      {
         REQUIRE(t.from(verifysig)
                     .to<SetCode>()
                     .setCode(verifysig, 0, 0, std::vector<char>())
                     .succeeded());
         t.startBlock();
         expectMsg = "service account has no code";
      }
      SECTION("Remove code")
      {
         auto row        = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifysig)).value();
         auto removeCode = t.addService("rm-code", "RemoveCode.wasm");
         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(removeCode, RemoveCode::serviceFlags)
                     .succeeded());
         REQUIRE(t.from(removeCode)
                     .to<RemoveCode>()
                     .removeCode(row.codeHash, row.vmType, row.vmVersion)
                     .succeeded());
         t.startBlock();
         expectMsg = "service code record is missing";
      }

      // Now push the transaction
      t.runAll();

      auto trace = awaitTrace(t, reply);
      CHECK(Result<void>(std::move(trace)).failed(expectMsg));
   }
   SECTION("Change verify service 2 keys")
   {
      // make a second verify service
      auto verify2 = t.addService("verify2", verifierWasm);
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(verify2, CodeRow::isVerify)
                  .succeeded());

      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto act      = accounts.setAuthServ(AuthAny::service);
      auto trx      = signTransaction(t.makeTransaction({std::move(act)}, 5),
                                      {{verifysig, aliceKeys}, {verify2, bobKeys}});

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
      // Remove the verify service
      REQUIRE(t.from(removedService)
                  .to<SetCode>()
                  .setCode(removedService, 0, 0, std::vector<char>())
                  .succeeded());
      t.startBlock();

      // Now push the transaction
      t.runAll();

      auto trace = awaitTrace(t, reply);
      CHECK(Result<void>(std::move(trace)).failed("service account has no code"));
   }
   SECTION("Duplicate push 2 keys error")
   {
      auto alice    = t.addAccount("alice", aliceKeys.first);
      auto accounts = transactor<Accounts>{alice, Accounts::service};
      auto act      = accounts.setAuthServ(AuthAny::service);
      auto trx      = signTransaction(t.makeTransaction({std::move(act)}, 5),
                                      {{verifysig, aliceKeys}, {verifysig, bobKeys}});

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
   SECTION("verify flags")
   {
      // TODO: Should we allow any flags in verify mode? A few
      // would make sense, but we would need to add a flags
      // field to BlockHeaderAuthAccount.
      //
      // - allowSudo
      // - canSetTimeLimit
      auto alice = t.addAccount("alice");
      auto flags = GENERATE(values({CodeRow::isPrivileged}));
      INFO("flags: " << std::hex << flags);
      t.startBlock();
      auto verifyFlags = t.addService(AccountNumber{"verify-flg"}, "VerifyFlagsService.wasm",
                                      flags | CodeRow::isVerify);
      t.startBlock();
      static_assert(std::same_as<decltype(flags), std::uint64_t>);

      Action nop{.sender = alice, .service = AccountNumber{"nop"}};
      auto   trx = t.makeTransaction({nop}, 5);
      trx.claims.push_back({.service = verifyFlags});
      auto strx =
          SignedTransaction{psio::shared_pssz<Transaction>{trx}, {psio::to_pssz(flags)}};

      SECTION("run in transact mode")
      {
         // Sanity check to ensure that the action fails because
         // it's forbidden in verify, not because of other errors.
         auto act = makeVerify(strx, sha256(strx.transaction.data(), strx.transaction.size()), 0);
         // We need a valid sender when running in a transaction.
         // The sender is irrelevant for this particular test, so
         // just pick alice.
         act.sender = alice;
         CHECK(Result<void>{t.pushTransaction(t.makeTransaction({act}))}.succeeded());
      }
      SECTION("keep flags")
      {
         CHECK(httpPush(strx).failed(""));
      }
      SECTION("cancel flags")
      {
         t.setAutoRun(false);
         auto reply = t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                                  PsszBody{strx});
         while (t.runQueueItem())
         {
         }

         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(verifyFlags, CodeRow::isVerify)
                     .succeeded());
         t.startBlock();

         t.runAll();

         auto trace = awaitTrace(t, reply);
         CHECK(trace.error.value_or("") != "");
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
      // THE SIZE OF A TRACE OF SMALL ACTIONS, measured here with `nop`
      // actions of 8 bytes of arguments (the packed trace, as
      // `psio::to_pssz` gives it): 2,450 bytes, and 446 for each root
      // action. Of the 446: 64 are the action's own trace; 32 are its
      // entry in the argument of the resource service's `finishTx` (one
      // `StorageUsage`, four counts of 8 bytes, for every root action,
      // whether or not it stored anything: gofractally/psibase#2445; that
      // argument was one entry for the whole transaction before: 8000
      // actions then made 3,314,354 bytes and now make 3,570,450, which is
      // why the count here was 8000 and no longer is); the rest is what
      // `transact` records for each action it runs. r-transact sends a trace of up to 3,407,872 bytes (3.25 MiB)
      // whole. So 7300 actions make 3,258,250 bytes: above 3 MiB and under
      // that limit; 7800 make 3,481,250: just over it. A CHANGE TO WHAT A
      // TRACE HOLDS FOR EACH ACTION MOVES THESE: when one of the two
      // sections below fails, measure the trace again (its size for two
      // counts gives the bytes an action), choose the counts anew and
      // correct the figures here. The limit is not what changes.
      SECTION("7300 small actions: the client gets the trace")
      {
         // A trace of 3.1 MiB whose JSON text is 2.3 times its bytes:
         // member names, not hex.
         std::size_t count = 7300;
         auto        trace = awaitTrace(
             t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                            PsszBody{makeManyActionsTransaction(t, alice, count, 8)}));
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
         auto size = psio::to_pssz(trace).size();
         CHECK(size > 3 * MiB);
         CHECK(size < 13 * MiB / 4);
         CHECK(Result<void>(std::move(trace)).succeeded());
      }
      SECTION("7800 small actions, just over what is sent whole: the client gets the outcome")
      {
         auto reply = awaitReply(
             t, t.asyncPost(Transact::service, "/push_transaction?wait_for=block",
                            PsszBody{makeManyActionsTransaction(t, alice, 7800, 8)}));
         CHECK(reply.status == HttpStatus::ok);
         auto trace = traceOf(unpackReply<PushReply>(std::move(reply)));
         CHECK(isReduced(trace));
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
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 30));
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
          t.makeTransaction({accounts.setAuthServ(AuthAny::service)}, 30), {aliceKeys});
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
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 30));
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
       {accounts.newAccount("alice"_a, AuthAny::service, NewAccountMode::requireNew)}, 30));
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
   // The first is answered when its block ends
   CHECK(!firstReply.poll());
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
   SECTION("large, passes its trial and fails in the block: `failed` at once, with the error")
   {
      // A small transaction creates an account; a large one runs 2 MiB
      // of arguments and then creates the same account. Each passes its
      // trial; the block applies the small one, and the large one fails
      // with a trace of more than 4 MiB, which is more than is sent.
      auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
      auto create = accounts.newAccount("bob"_a, AuthAny::service, NewAccountMode::requireNew);
      auto first  = t.signTransaction(t.makeTransaction({create}, 20));
      auto second = t.signTransaction(
          t.makeTransaction({Action{.sender  = alice,
                                    .service = Nop::service,
                                    .method  = MethodNumber{"nop"},
                                    .rawData = std::vector<char>(2 * MiB, 'x')},
                             create},
                            21));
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
   auto   trx = t.signTransaction(t.makeTransaction({nop}, 30));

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

// THE RECORDS OF APPLIED TRANSACTIONS DO NOT PILE UP (gofractally/psibase#2475).
// A transaction's id is kept until the transaction has expired, so that it
// cannot be applied twice; after that the record is of no use. A chain that
// applies well over 20 transactions a block, for longer than they live, must
// hold no row for a second that has passed, and no more rows than there are
// seconds of expiration still to come.
namespace
{
   // The rows of transact's table of included transactions (table 3, its
   // primary index), read by their keys: a key is the table's prefix, the
   // index (0), then the expiration (8 bytes, in the order of time).
   struct IncludedRows
   {
      std::uint32_t                    rows    = 0;
      std::uint32_t                    passed  = 0;  // rows whose second is not after `now`
      std::set<std::vector<char>>      seconds;      // the expirations there are rows for
      std::size_t                      bytes = 0;    // keys and values together
   };
   IncludedRows includedRows(TestChain& t, TimePointSec now)
   {
      auto prefix = psibase::tablePrefix(Transact::service, 3);
      prefix.push_back(0);
      auto bound = prefix;
      psio::to_key(std::tuple{now}, bound);
      auto         key = prefix;
      IncludedRows result;
      while (auto value = t.kvGreaterEqualRaw(DbId::service, key, prefix.size()))
      {
         key.resize(psibase::tester::raw::getKey(nullptr, 0));
         psibase::tester::raw::getKey(key.data(), key.size());
         REQUIRE(key.size() >= bound.size());
         ++result.rows;
         result.bytes += key.size() + value->size();
         if (std::memcmp(key.data(), bound.data(), bound.size()) <= 0)
            ++result.passed;
         result.seconds.insert(std::vector<char>(key.begin() + prefix.size(), key.begin() + bound.size()));
         key.push_back(0);
      }
      return result;
   }
   TimePointSec nowOf(TestChain& t)
   {
      return std::chrono::time_point_cast<Seconds>(
          t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().current.time);
   }
}  // namespace

TEST_CASE("Transact: the records of applied transactions keep pace with the load")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");

   constexpr int           perBlock = 60;
   constexpr int           blocks   = 12;
   constexpr std::uint32_t lifetime = 2;  // seconds; a block is one second
   for (int block = 0; block < blocks; ++block)
   {
      t.startBlock();
      for (int i = 0; i < perBlock; ++i)
      {
         // (Each its own transaction: the number makes the id.)
         Action nop{.sender  = alice,
                    .service = AccountNumber{"nop"},
                    .rawData = psio::to_pssz(std::uint32_t(block * 1000 + i))};
         REQUIRE(Result<void>{t.pushTransaction(t.makeTransaction({nop}, lifetime))}.succeeded());
      }
   }
   auto found = includedRows(t, nowOf(t));
   INFO("rows: " << found.rows << ", for seconds that have passed: " << found.passed
                 << ", seconds of expiration there are rows for: " << found.seconds.size());
   // No row is left for a second that has passed,
   CHECK(found.passed == 0);
   // and what stands is no more than the seconds still to come.
   CHECK(found.rows <= found.seconds.size());
   CHECK(found.rows >= 1);
}

// THE FORM OF THE RECORD (gofractally/psibase#2475): for each second of
// expiration a first row, holding the first 48 bits of the id of the first
// `IncludedTrx::firstRowIds` transactions applied with that expiration, in
// order, and after that one overflow row for each first byte of an id.
namespace
{
   // The 18 bytes of a packed row before its list: the length of the fixed
   // part, 4; the expiration, 8; the row's number, 2; the place of the list, 4.
   constexpr std::size_t includedHeader = 18;

   std::vector<char> includedKey(TimePointSec expiration, IncludedTrx::Row row = IncludedTrx::firstRow)
   {
      auto key = psibase::tablePrefix(Transact::service, 3);
      key.push_back(0);
      psio::to_key(std::tuple{expiration, row}, key);
      return key;
   }
   // A row of a second, as it is stored
   std::optional<std::vector<char>> includedRaw(TestChain&       t,
                                                TimePointSec     expiration,
                                                IncludedTrx::Row row = IncludedTrx::firstRow)
   {
      return t.kvGetRaw(DbId::service, includedKey(expiration, row));
   }
   // The bytes of a stored row's list
   std::span<const char> includedList(const std::vector<char>& raw)
   {
      return std::span<const char>(raw).subspan(includedHeader);
   }
   Checksum256 includedIdOf(const SignedTransaction& trx)
   {
      return sha256(trx.transaction.data(), trx.transaction.size());
   }
   // What a lookup reads and answers (`isIncluded`, on the rows as stored)
   struct IncludedLookup
   {
      bool        found     = false;
      std::size_t rowsRead  = 0;
      std::size_t bytesRead = 0;
   };
   IncludedLookup lookUpIncluded(TestChain& t, TimePointSec expiration, const Checksum256& id)
   {
      IncludedLookup result;
      auto           first = includedRaw(t, expiration);
      if (!first)
         return result;
      ++result.rowsRead;
      result.bytesRead += first->size();
      auto place = IncludedTrx::find(includedList(*first), IncludedTrx::entry(id));
      if (place.found)
      {
         result.found = true;
         return result;
      }
      if (place.count < IncludedTrx::firstRowIds)
         return result;
      auto overflow = includedRaw(t, expiration, IncludedTrx::overflowRow(id));
      if (!overflow)
         return result;
      ++result.rowsRead;
      result.bytesRead += overflow->size();
      result.found = IncludedTrx::find(includedList(*overflow), IncludedTrx::entry(id)).found;
      return result;
   }
   // The rows of a second: how many, how many entries, and whether each is
   // a sorted list without repeats of entries that belong in it.
   struct IncludedSecond
   {
      std::size_t rows        = 0;
      std::size_t overflows   = 0;
      std::size_t entries     = 0;
      std::size_t largest     = 0;  // the most bytes of a value
      bool        wellFormed  = true;
   };
   IncludedSecond includedSecond(TestChain& t, TimePointSec expiration)
   {
      IncludedSecond result;
      for (unsigned row = 0; row <= 256; ++row)
      {
         auto raw = includedRaw(t, expiration, static_cast<IncludedTrx::Row>(row));
         if (!raw)
            continue;
         ++result.rows;
         if (row != 0)
            ++result.overflows;
         result.largest = std::max(result.largest, raw->size());
         auto unpacked  = psio::from_pssz<IncludedTrx>(*raw);
         result.entries += unpacked.ids.size();
         // The bytes are the record as it packs: nothing else is in a row.
         if (psio::to_pssz(unpacked) != *raw || unpacked.expiration != expiration ||
             unpacked.row != row || raw->size() != includedHeader + 6 * unpacked.ids.size())
            result.wellFormed = false;
         if (!std::ranges::is_sorted(unpacked.ids) ||
             std::ranges::adjacent_find(unpacked.ids) != unpacked.ids.end())
            result.wellFormed = false;
         if (unpacked.ids.empty() || unpacked.ids.size() > IncludedTrx::maxIds(unpacked.row))
            result.wellFormed = false;
         if (row != 0)
            for (const auto& entry : unpacked.ids)
               if (entry[0] != row - 1)
                  result.wellFormed = false;
      }
      return result;
   }
   // test/IncludedSeed.cpp: writes what a test cannot arrange otherwise
   // (`setMaxValue(size)`, `putRow(row)`)
   AccountNumber addIncludedSeed(DefaultTestChain& t)
   {
      auto seed = t.addService("incl-seed", "IncludedSeed.wasm");
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(seed, CodeRow::isPrivileged)
                  .succeeded());
      return seed;
   }
   Action nopAction(AccountNumber sender, std::uint32_t n)
   {
      return Action{.sender = sender, .service = AccountNumber{"nop"}, .rawData = psio::to_pssz(n)};
   }
   // Transactions of one expiration whose ids all begin with `lead`: found
   // by trying numbers (one in 256 fits). `make(n)` is the n-th candidate.
   template <typename F>
   std::vector<SignedTransaction> withLeadingByte(std::uint8_t lead, std::size_t count, F&& make)
   {
      std::vector<SignedTransaction> result;
      for (std::uint32_t n = 0; result.size() < count; ++n)
      {
         auto trx = make(n);
         if (includedIdOf(trx)[0] == lead)
            result.push_back(std::move(trx));
      }
      return result;
   }
}  // namespace

TEST_CASE("Transact: a transaction is applied once; others of its second are applied too")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   t.startBlock();
   auto first  = t.signTransaction(t.makeTransaction({nopAction(alice, 1)}, 30));
   auto second = t.signTransaction(t.makeTransaction({nopAction(alice, 2)}, 30));
   REQUIRE(first.transaction->tapos().expiration().unpack() ==
           second.transaction->tapos().expiration().unpack());
   REQUIRE(includedIdOf(first) != includedIdOf(second));
   // Two different transactions with the same expiration are both applied,
   CHECK(Result<void>{t.pushTransaction(first)}.succeeded());
   CHECK(Result<void>{t.pushTransaction(second)}.succeeded());
   // and each of them only once: in the same block, and in a later one.
   // (THE FIRST ROW refuses it, in the service's words.)
   CHECK(Result<void>{t.pushTransaction(first)}.failed(IncludedTrx::duplicateText));
   CHECK(Result<void>{t.pushTransaction(first)}.failed("duplicate transaction"));
   t.startBlock();
   CHECK(Result<void>{t.pushTransaction(first)}.failed(IncludedTrx::duplicateText));
   CHECK(Result<void>{t.pushTransaction(second)}.failed(IncludedTrx::duplicateText));
   // (A refused one left no entry: the second's one row lists the two.)
   auto expiration = first.transaction->tapos().expiration().unpack();
   auto rows       = includedSecond(t, expiration);
   CHECK(rows.rows == 1);
   CHECK(rows.entries == 2);
   CHECK(rows.wellFormed);
}

TEST_CASE("Transact: a second's first row is the sorted list of its transactions' first 48 bits")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   t.startBlock();
   constexpr int            count = 100;
   std::vector<Checksum256> ids;
   TimePointSec             expiration;
   for (int i = 0; i < count; ++i)
   {
      auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, i)}, 40));
      expiration = trx.transaction->tapos().expiration().unpack();
      ids.push_back(includedIdOf(trx));
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   }
   auto raw = includedRaw(t, expiration).value();
   // THE BYTES: 18 of the packed record (the length of its fixed part, 4;
   // the expiration, 8; the row's number, 2; the place of the list, 4),
   // and 6 bytes for each transaction, with nothing between them.
   CHECK(IncludedTrx::idBytes == 6);
   CHECK(raw.size() == includedHeader + 6 * count);
   auto row = psio::from_pssz<IncludedTrx>(raw);
   CHECK(row.expiration == expiration);
   CHECK(row.row == IncludedTrx::firstRow);
   REQUIRE(row.ids.size() == count);
   CHECK(std::ranges::is_sorted(row.ids));
   CHECK(std::ranges::adjacent_find(row.ids) == row.ids.end());
   // (The row is what the record packs as: the service wrote it by putting
   // six bytes into the stored ones.)
   CHECK(psio::to_pssz(row) == raw);
   // (As the bytes lie: each entry its 6 bytes, one after another.)
   for (int i = 0; i < count; ++i)
      REQUIRE(std::memcmp(raw.data() + includedHeader + 6 * i, row.ids[i].data(), 6) == 0);
   for (const auto& id : ids)
   {
      // An entry is the id's first 6 bytes, found in the bytes as stored.
      CHECK(std::memcmp(IncludedTrx::entry(id).data(), id.data(), 6) == 0);
      auto place = IncludedTrx::find(includedList(raw), IncludedTrx::entry(id));
      CHECK(place.found);
      CHECK(place.count == count);
      CHECK(row.ids[place.index] == IncludedTrx::entry(id));
   }
   // One row for the second: fewer than `firstRowIds` named it.
   auto found = includedRows(t, nowOf(t));
   auto key   = includedKey(expiration);
   // (The key: the table, the expiration, 8 bytes, and the row's number, 2.)
   CHECK(key.size() == 21);
   CHECK(found.seconds.count(std::vector<char>(key.end() - 10, key.end() - 2)) == 1);
   CHECK(found.rows == found.seconds.size());
}

// THE FIRST ROW HOLDS `firstRowIds` ENTRIES; the next transaction of the
// second goes to the overflow row of its id's first byte, and all of them
// are still found.
TEST_CASE("Transact: a full first row, then one more: an overflow row, and both are searched")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   t.startBlock();
   std::vector<SignedTransaction> trxs;
   for (std::size_t i = 0; i < IncludedTrx::firstRowIds + 2; ++i)
      trxs.push_back(t.signTransaction(t.makeTransaction({nopAction(alice, i)}, 40)));
   auto expiration = trxs[0].transaction->tapos().expiration().unpack();

   for (std::size_t i = 0; i < IncludedTrx::firstRowIds; ++i)
      REQUIRE(Result<void>{t.pushTransaction(trxs[i])}.succeeded());
   // EXACTLY FULL: one row, 18 + 6 * 128 bytes.
   auto rows = includedSecond(t, expiration);
   CHECK(rows.rows == 1);
   CHECK(rows.entries == IncludedTrx::firstRowIds);
   CHECK(includedRaw(t, expiration).value().size() == includedHeader + 6 * IncludedTrx::firstRowIds);
   CHECK(includedRaw(t, expiration).value().size() == 786);

   // ONE MORE: the first row is as it was, and the entry is in the
   // overflow row of the id's first byte.
   const auto& extra   = trxs[IncludedTrx::firstRowIds];
   auto        extraId = includedIdOf(extra);
   auto        before  = includedRaw(t, expiration).value();
   REQUIRE(Result<void>{t.pushTransaction(extra)}.succeeded());
   CHECK(includedRaw(t, expiration).value() == before);
   rows = includedSecond(t, expiration);
   CHECK(rows.rows == 2);
   CHECK(rows.entries == IncludedTrx::firstRowIds + 1);
   CHECK(rows.wellFormed);
   auto overflow = includedRaw(t, expiration, IncludedTrx::overflowRow(extraId));
   REQUIRE(!!overflow);
   CHECK(overflow->size() == includedHeader + 6);
   CHECK(IncludedTrx::overflowRow(extraId) == 1 + extraId[0]);
   // Both are found: one of the first row by one read, the other by two.
   auto inFirst = lookUpIncluded(t, expiration, includedIdOf(trxs[0]));
   CHECK(inFirst.found);
   CHECK(inFirst.rowsRead == 1);
   auto inOverflow = lookUpIncluded(t, expiration, extraId);
   CHECK(inOverflow.found);
   CHECK(inOverflow.rowsRead == 2);
   // One that was not applied is not.
   CHECK(!lookUpIncluded(t, expiration, includedIdOf(trxs.back())).found);

   // A DUPLICATE IS REFUSED FROM THE OVERFLOW ROW, and from the first row,
   // in this block and in the next.
   CHECK(Result<void>{t.pushTransaction(extra)}.failed(IncludedTrx::duplicateText));
   CHECK(Result<void>{t.pushTransaction(trxs[0])}.failed(IncludedTrx::duplicateText));
   t.startBlock();
   CHECK(Result<void>{t.pushTransaction(extra)}.failed(IncludedTrx::duplicateText));
   CHECK(Result<void>{t.pushTransaction(trxs[0])}.failed(IncludedTrx::duplicateText));
   // (A refused one wrote nothing.)
   CHECK(includedSecond(t, expiration).entries == IncludedTrx::firstRowIds + 1);
   // The last one is applied: also to an overflow row.
   CHECK(Result<void>{t.pushTransaction(trxs.back())}.succeeded());
   CHECK(includedSecond(t, expiration).entries == IncludedTrx::firstRowIds + 2);
   CHECK(includedRaw(t, expiration).value() == before);
}

TEST_CASE("Transact: a thousand transactions of one second: each is found, and refused a second time")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   t.startBlock();
   constexpr std::size_t          count = 1000;
   std::vector<SignedTransaction> trxs;
   for (std::size_t i = 0; i < count; ++i)
      trxs.push_back(t.signTransaction(t.makeTransaction({nopAction(alice, i)}, 40)));
   auto expiration = trxs[0].transaction->tapos().expiration().unpack();
   for (const auto& trx : trxs)
   {
      REQUIRE(trx.transaction->tapos().expiration().unpack() == expiration);
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   }
   auto rows = includedSecond(t, expiration);
   INFO("rows " << rows.rows << ", overflow rows " << rows.overflows << ", largest value "
                << rows.largest << " bytes");
   CHECK(rows.entries == count);
   CHECK(rows.wellFormed);
   // The first row is full and the other 872 are in the overflow rows of
   // their first bytes: well over a hundred of the 256.
   CHECK(includedRaw(t, expiration).value().size() == includedHeader + 6 * IncludedTrx::firstRowIds);
   CHECK(rows.overflows > 100);
   CHECK(rows.overflows <= 256);
   // No row is near its bound.
   CHECK(rows.largest == includedHeader + 6 * IncludedTrx::firstRowIds);
   std::size_t mostRead = 0;
   for (const auto& trx : trxs)
   {
      auto found = lookUpIncluded(t, expiration, includedIdOf(trx));
      REQUIRE(found.found);
      REQUIRE(found.rowsRead <= 2);
      mostRead = std::max(mostRead, found.bytesRead);
   }
   // A lookup read at most the first row and one small overflow row.
   CHECK(mostRead < 786 + 200);
   t.startBlock();
   for (const auto& trx : trxs)
      REQUIRE(Result<void>{t.pushTransaction(trx)}.failed(IncludedTrx::duplicateText));
   CHECK(includedSecond(t, expiration).entries == count);
}

// AN OVERFLOW ROW HOLDS `overflowRowIds` ENTRIES. The transaction that
// would be one more is refused in the service's words, and BEFORE ANY OF
// ITS ACTIONS RUNS: its one action is one that fails with words of its
// own, and those are not the words it is refused with.
TEST_CASE("Transact: a full overflow row refuses the next transaction before its actions run")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   t.startBlock();
   constexpr std::uint8_t lead = 0x5a;
   // (An action that fails when it runs: no such service.)
   auto failing = [&](std::uint32_t n)
   {
      return Action{.sender  = alice,
                    .service = AccountNumber{"no-such-svc"},
                    .rawData = psio::to_pssz(n)};
   };
   auto alone = t.pushTransaction(t.makeTransaction({failing(0)}, 40));
   REQUIRE(alone.error.has_value());
   INFO("the action's own failure: " << *alone.error);
   REQUIRE(alone.error->find("too many transactions") == std::string::npos);

   // The first row is filled by any transactions; then `overflowRowIds`
   // whose ids begin with one byte.
   TimePointSec expiration;
   for (std::size_t i = 0; i < IncludedTrx::firstRowIds; ++i)
   {
      auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, 1'000'000 + i)}, 40));
      expiration = trx.transaction->tapos().expiration().unpack();
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   }
   auto same = withLeadingByte(
       lead, IncludedTrx::overflowRowIds,
       [&](std::uint32_t n) { return t.signTransaction(t.makeTransaction({nopAction(alice, n)}, 40)); });
   for (const auto& trx : same)
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   auto row = IncludedTrx::overflowRow(includedIdOf(same[0]));
   CHECK(row == 1 + lead);
   auto full = includedRaw(t, expiration, row).value();
   CHECK(full.size() == includedHeader + 6 * IncludedTrx::overflowRowIds);
   CHECK(full.size() == 3090);
   CHECK(includedSecond(t, expiration).wellFormed);

   // ONE MORE of that first byte, whose action would fail: refused for the
   // row, not for the action.
   auto more = withLeadingByte(
       lead, 1,
       [&](std::uint32_t n) { return t.signTransaction(t.makeTransaction({failing(n)}, 40)); });
   auto refused = t.pushTransaction(more[0]);
   REQUIRE(refused.error.has_value());
   CHECK(*refused.error == IncludedTrx::secondFullText);
   // And one whose action would succeed: refused the same way.
   auto good = withLeadingByte(lead, 1, [&](std::uint32_t n) {
      return t.signTransaction(t.makeTransaction({nopAction(alice, 2'000'000 + n)}, 40));
   });
   CHECK(Result<void>{t.pushTransaction(good[0])}.failed(IncludedTrx::secondFullText));
   // NOTHING CHANGED: the row is as it was, and no other row was made.
   CHECK(includedRaw(t, expiration, row).value() == full);
   auto rows = includedSecond(t, expiration);
   CHECK(rows.entries == IncludedTrx::firstRowIds + IncludedTrx::overflowRowIds);
   CHECK(rows.rows == 2);
   // A transaction of another first byte, and the same one with another
   // expiration, are applied.
   auto other = withLeadingByte(lead + 1, 1, [&](std::uint32_t n) {
      return t.signTransaction(t.makeTransaction({nopAction(alice, 3'000'000 + n)}, 40));
   });
   CHECK(Result<void>{t.pushTransaction(other[0])}.succeeded());
   CHECK(Result<void>{t.pushTransaction(t.makeTransaction({nopAction(alice, 2'000'000)}, 41))}
             .succeeded());
   // An applied one of the full row is still refused as a duplicate.
   CHECK(Result<void>{t.pushTransaction(same[7])}.failed(IncludedTrx::duplicateText));
}

// A CHAIN WHOSE LARGEST VALUE IS SMALLER THAN A ROW MAY BECOME
// (`ConfigRow::maxValueSize`): the transaction whose row would not fit is
// refused in the service's words, before its actions, and not by the
// store's "value is too big" after them.
TEST_CASE("Transact: a chain with a small largest value refuses in the service's words")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   auto seed  = addIncludedSeed(t);
   t.startBlock();
   auto setLargestValue = [&](std::uint32_t size)
   {
      auto act = Action{.sender  = seed,
                        .service = seed,
                        .method  = MethodNumber{"setMaxValue"},
                        .rawData = psio::to_pssz(std::tuple{size})};
      REQUIRE(Result<void>{t.pushTransaction(t.makeTransaction({act}, 50))}.succeeded());
      REQUIRE(t.kvGet<ConfigRow>(ConfigRow::db, ConfigRow::key()).value().maxValueSize == size);
   };
   constexpr std::uint8_t lead = 0x33;

   SECTION("an overflow row stops at what fits")
   {
      // Room for a full first row (786 bytes) and for 200 entries of an
      // overflow row, not for its 512.
      constexpr std::size_t fits = 200;
      setLargestValue(includedHeader + 6 * fits);
      TimePointSec expiration;
      for (std::size_t i = 0; i < IncludedTrx::firstRowIds; ++i)
      {
         auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, 1'000'000 + i)}, 40));
         expiration = trx.transaction->tapos().expiration().unpack();
         REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
      }
      auto same = withLeadingByte(lead, fits + 1, [&](std::uint32_t n) {
         return t.signTransaction(t.makeTransaction({nopAction(alice, n)}, 40));
      });
      for (std::size_t i = 0; i < fits; ++i)
         REQUIRE(Result<void>{t.pushTransaction(same[i])}.succeeded());
      auto row = IncludedTrx::overflowRow(includedIdOf(same[0]));
      CHECK(includedRaw(t, expiration, row).value().size() == includedHeader + 6 * fits);
      auto refused = t.pushTransaction(same[fits]);
      REQUIRE(refused.error.has_value());
      CHECK(*refused.error == IncludedTrx::secondFullText);
      CHECK(includedRaw(t, expiration, row).value().size() == includedHeader + 6 * fits);
      // Another first byte has its own row, and room.
      auto other = withLeadingByte(lead + 1, 1, [&](std::uint32_t n) {
         return t.signTransaction(t.makeTransaction({nopAction(alice, 2'000'000 + n)}, 40));
      });
      CHECK(Result<void>{t.pushTransaction(other[0])}.succeeded());
   }
   SECTION("under a first row's bound, a second holds what fits in its one row")
   {
      // Room for 100 entries: the first row cannot fill, so the second
      // has no overflow rows.
      constexpr std::size_t fits = 100;
      setLargestValue(includedHeader + 6 * fits);
      std::vector<SignedTransaction> trxs;
      for (std::size_t i = 0; i < fits + 1; ++i)
         trxs.push_back(t.signTransaction(t.makeTransaction({nopAction(alice, i)}, 40)));
      auto expiration = trxs[0].transaction->tapos().expiration().unpack();
      for (std::size_t i = 0; i < fits; ++i)
         REQUIRE(Result<void>{t.pushTransaction(trxs[i])}.succeeded());
      auto refused = t.pushTransaction(trxs[fits]);
      REQUIRE(refused.error.has_value());
      CHECK(*refused.error == IncludedTrx::secondFullText);
      auto rows = includedSecond(t, expiration);
      CHECK(rows.rows == 1);
      CHECK(rows.entries == fits);
      // With another expiration it is applied; an applied one is a duplicate.
      CHECK(Result<void>{t.pushTransaction(t.makeTransaction({nopAction(alice, fits)}, 41))}
                .succeeded());
      CHECK(Result<void>{t.pushTransaction(trxs[0])}.failed(IncludedTrx::duplicateText));
   }
}

// TWO IDS THAT BEGIN WITH THE SAME 48 BITS ARE ONE ENTRY. Such a pair cannot
// be found by trying, so the other transaction's entry is written into the
// row of the second as that transaction would have left it (by a privileged
// service of the test), and the transaction is pushed: it is refused, and
// the words say what is true of it.
TEST_CASE("Transact: a transaction whose id begins as an applied one's of its second is refused")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   auto seed  = addIncludedSeed(t);
   t.startBlock();
   auto putRow = [&](const IncludedTrx& row)
   {
      // (In a transaction of another expiration: its own entry is elsewhere.)
      auto act = Action{.sender  = seed,
                        .service = seed,
                        .method  = MethodNumber{"putRow"},
                        .rawData = psio::to_pssz(std::tuple{row})};
      REQUIRE(Result<void>{t.pushTransaction(t.makeTransaction({act}, 50))}.succeeded());
   };
   auto trx        = t.signTransaction(t.makeTransaction({nopAction(alice, 1)}, 30));
   auto id         = includedIdOf(trx);
   auto expiration = trx.transaction->tapos().expiration().unpack();
   auto other      = id;
   other[IncludedTrx::idBytes] ^= 1;  // (the first byte past the 48 bits)
   REQUIRE(other != id);
   CHECK(IncludedTrx::entry(other) == IncludedTrx::entry(id));
   CHECK(IncludedTrx::overflowRow(other) == IncludedTrx::overflowRow(id));
   // One that differs within the 48 bits is another entry.
   auto third = id;
   third[IncludedTrx::idBytes - 1] ^= 1;
   CHECK(IncludedTrx::entry(third) != IncludedTrx::entry(id));

   // THE WORDS: not that this transaction was applied (it was not), but
   // that one with its expiration and the same first 48 bits was.
   CHECK(std::string_view{IncludedTrx::duplicateText} ==
         "duplicate transaction: one with this expiration and the same first 48 bits of its id "
         "was already applied");

   SECTION("the other one is in the first row")
   {
      REQUIRE(!includedRaw(t, expiration));
      putRow(IncludedTrx{expiration, IncludedTrx::firstRow, {IncludedTrx::entry(other)}});
      auto refused = t.pushTransaction(trx);
      REQUIRE(refused.error.has_value());
      CHECK(*refused.error == IncludedTrx::duplicateText);
      // It has no entry of its own.
      CHECK(includedSecond(t, expiration).entries == 1);
   }
   SECTION("the first row is full and the other one is in the overflow row")
   {
      // (A full first row of entries that are not this one's.)
      IncludedTrx first{expiration, IncludedTrx::firstRow, {}};
      for (std::size_t i = 0; i < IncludedTrx::firstRowIds; ++i)
      {
         auto entry = IncludedTrx::entry(id);
         entry[1]   = static_cast<std::uint8_t>(entry[1] + 1 + i / 250);
         entry[2]   = static_cast<std::uint8_t>(i);
         first.ids.push_back(entry);
      }
      std::ranges::sort(first.ids);
      REQUIRE(std::ranges::adjacent_find(first.ids) == first.ids.end());
      REQUIRE(!std::ranges::binary_search(first.ids, IncludedTrx::entry(id)));
      putRow(first);
      auto row = IncludedTrx::overflowRow(id);
      putRow(IncludedTrx{expiration, row, {IncludedTrx::entry(other)}});
      auto refused = t.pushTransaction(trx);
      REQUIRE(refused.error.has_value());
      CHECK(*refused.error == IncludedTrx::duplicateText);
      CHECK(includedSecond(t, expiration).entries == IncludedTrx::firstRowIds + 1);
   }
   SECTION("nothing of the other is there: it is applied, and then refused")
   {
      CHECK(Result<void>{t.pushTransaction(trx)}.succeeded());
      CHECK(Result<void>{t.pushTransaction(trx)}.failed(IncludedTrx::duplicateText));
   }
}

// EVERY ROW OF A SECOND GOES WHEN THE SECOND HAS PASSED: the first row and
// the overflow rows, at the start of the first block after it.
TEST_CASE("Transact: a passed second's rows are all removed, the overflow rows too")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   for (int i = 0; i < 8; ++i)
      t.startBlock();
   constexpr std::size_t count = 400;
   TimePointSec          expiration;
   for (std::size_t i = 0; i < count; ++i)
   {
      // (Two seconds to live; a block is a second.)
      auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, i)}, 2));
      expiration = trx.transaction->tapos().expiration().unpack();
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   }
   auto rows = includedSecond(t, expiration);
   CHECK(rows.entries == count);
   CHECK(rows.overflows > 100);
   REQUIRE(nowOf(t) < expiration);
   // Until the second has passed they stand.
   while (true)
   {
      t.startBlock();
      if (!(nowOf(t) < expiration))
         break;
      REQUIRE(includedSecond(t, expiration).entries == count);
   }
   // The block whose time is the expiration or after it: none is left.
   rows = includedSecond(t, expiration);
   CHECK(rows.rows == 0);
   auto found = includedRows(t, nowOf(t));
   CHECK(found.passed == 0);
   CHECK(found.rows == 0);
}

// A CHAIN THAT WAS STOPPED finds every standing second expired when it
// starts again. A block's start removes the rows of at most 64 seconds
// (`maxIncludedRemoved`), and a transaction lives less than an hour
// (`maxTrxLifetime`, 3600): at most 3,599 seconds stand, which 57 blocks
// remove. While they do, transactions are applied as ever.
TEST_CASE("Transact: after a stop the rows of an hour of seconds are removed in 57 blocks")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   for (int i = 0; i < 8; ++i)
      t.startBlock();
   REQUIRE(includedRows(t, nowOf(t)).rows == 0);
   // ONE TRANSACTION FOR EVERY SECOND a transaction may name: 1 to 3,599
   // seconds from now.
   constexpr std::uint32_t longest = 3599;
   constexpr std::uint32_t busy    = 1800;  // a second with overflow rows
   for (std::uint32_t life = 1; life <= longest; ++life)
      REQUIRE(Result<void>{t.pushTransaction(t.makeTransaction({nopAction(alice, life)}, life))}
                  .succeeded());
   CHECK(Result<void>{t.pushTransaction(t.makeTransaction({nopAction(alice, 0)}, longest + 1))}
             .failed("transaction was submitted too early"));
   TimePointSec busySecond;
   for (std::uint32_t i = 0; i < 300; ++i)
   {
      auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, 10'000 + i)}, busy));
      busySecond = trx.transaction->tapos().expiration().unpack();
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
   }
   auto busyRows = includedSecond(t, busySecond).rows;
   CHECK(busyRows > 100);
   auto standing = includedRows(t, nowOf(t));
   CHECK(standing.seconds.size() == longest);
   CHECK(standing.rows == longest + busyRows - 1);
   CHECK(standing.passed == 0);

   // THE STOP: the next block is two hours later. Every second has passed.
   t.startBlock(2 * 60 * 60 * 1000);
   // A transaction is applied while rows of passed seconds stand, once; a
   // row that stays refuses nothing. (Its own second is far off: one more
   // second and one more row stand from here on.)
   auto during = t.signTransaction(t.makeTransaction({nopAction(alice, 20'000)}, 1000));
   REQUIRE(Result<void>{t.pushTransaction(during)}.succeeded());
   REQUIRE(Result<void>{t.pushTransaction(during)}.failed(IncludedTrx::duplicateText));
   std::size_t left   = longest;
   int         blocks = 0;
   while (true)
   {
      ++blocks;
      // This block's start removed 64 seconds, whole: the oldest ones.
      left       = left > 64 ? left - 64 : 0;
      auto found = includedRows(t, nowOf(t));
      INFO("block " << blocks << " after the stop: " << found.seconds.size() << " seconds, "
                    << found.rows << " rows");
      REQUIRE(found.passed == found.rows - 1);
      REQUIRE(found.seconds.size() == left + 1);
      // A second goes whole: the busy one's rows are all there or all gone.
      auto ofBusy = includedSecond(t, busySecond).rows;
      REQUIRE((ofBusy == busyRows || ofBusy == 0));
      if (left == 0)
         break;
      t.startBlock();
   }
   CHECK(blocks == 57);
   CHECK(includedRows(t, nowOf(t)).rows == 1);
   CHECK(Result<void>{t.pushTransaction(during)}.failed(IncludedTrx::duplicateText));
}

// WHAT THIS TABLE COSTS THE STATE FOR A TRANSACTION (gofractally/psibase#2475):
// measured over a busy block and a quiet one.
TEST_CASE("Transact: what a transaction's record costs the state")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   // (Past the boot's own transactions: every row of them has gone.)
   for (int i = 0; i < 8; ++i)
      t.startBlock();
   auto push = [&](int n, std::uint32_t tag)
   {
      for (int i = 0; i < n; ++i)
         REQUIRE(Result<void>{t.pushTransaction(t.makeTransaction({nopAction(alice, tag + i)}, 30))}
                     .succeeded());
   };
   auto bytes = [&] { return includedRows(t, nowOf(t)).bytes; };
   t.startBlock();
   auto before = bytes();
   push(1, 1000);
   auto quiet = bytes() - before;
   t.startBlock();
   before = bytes();
   push(100, 2000);
   auto busy = bytes() - before;
   t.startBlock();
   before         = bytes();
   auto rowsThen  = includedRows(t, nowOf(t)).rows;
   push(400, 3000);
   auto crowded     = bytes() - before;
   auto crowdedRows = includedRows(t, nowOf(t)).rows - rowsThen;
   // One row's key (21 bytes) and 18 bytes, and 6 bytes for each transaction.
   auto key = includedKey(TimePointSec{}).size();
   CHECK(key == 21);
   CHECK(quiet == key + includedHeader + 6);
   CHECK(busy == key + includedHeader + 6 * 100);
   // Past the first row: a key and 18 bytes for each overflow row begun.
   CHECK(crowded == crowdedRows * (key + includedHeader) + 6 * 400);
   WARN("included transactions, bytes of state: a quiet block's one transaction "
        << quiet << "; a block's 100 transactions " << busy << " (" << busy / 100.0
        << " each); a block's 400 transactions " << crowded << " in " << crowdedRows << " rows ("
        << crowded / 400.0 << " each)");
}

// WHAT A TRANSACTION'S CHECK AND RECORD READ AND WRITE, by how many
// transactions of its second were applied before it
// (gofractally/psibase#2475). After: the rows as they are stored, measured
// (the first row is read; the overflow row of the id is read if the first
// row is full; the row the entry goes into is written). Before: one row
// for the second, 16 bytes and 6 for each transaction, read whole twice
// (the check, and again before the write) and written whole once.
TEST_CASE("Transact: bytes read and written for the n-th transaction of a second")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);
   t.startBlock();
   auto alice = t.addAccount("alice");
   for (int i = 0; i < 8; ++i)
      t.startBlock();
   constexpr std::size_t  sizes[] = {1, 128, 129, 1000, 5000};
   constexpr std::size_t  last    = 5000;
   TimePointSec           expiration;
   std::size_t            next          = 0;
   std::size_t            totalRead     = 0;
   std::size_t            totalWritten  = 0;
   std::size_t            oldRead       = 0;
   std::size_t            oldWritten    = 0;
   std::size_t            mostRead      = 0;
   std::size_t            mostWritten   = 0;
   std::string            report;
   for (std::size_t n = 1; n <= last; ++n)
   {
      auto trx   = t.signTransaction(t.makeTransaction({nopAction(alice, n)}, 40));
      auto id    = includedIdOf(trx);
      expiration = trx.transaction->tapos().expiration().unpack();
      // What the check reads
      auto        read  = lookUpIncluded(t, expiration, id);
      REQUIRE(!read.found);
      REQUIRE(Result<void>{t.pushTransaction(trx)}.succeeded());
      // What the record wrote: the row the entry is in now
      auto        first = includedRaw(t, expiration).value();
      std::size_t written;
      if (IncludedTrx::find(includedList(first), IncludedTrx::entry(id)).found)
         written = first.size();
      else
         written = includedRaw(t, expiration, IncludedTrx::overflowRow(id)).value().size();
      // The row of all n, as it was: 16 bytes and 6 for each
      std::size_t oldReadNow    = n == 1 ? 0 : 2 * (16 + 6 * (n - 1));
      std::size_t oldWrittenNow = 16 + 6 * n;
      totalRead += read.bytesRead;
      totalWritten += written;
      oldRead += oldReadNow;
      oldWritten += oldWrittenNow;
      mostRead    = std::max(mostRead, read.bytesRead);
      mostWritten = std::max(mostWritten, written);
      REQUIRE(read.rowsRead <= 2);
      REQUIRE(read.bytesRead <= 786 + 3090);
      REQUIRE(written <= 3090);
      if (n == sizes[next])
      {
         report += "\n  n = " + std::to_string(n) + ": before, read " + std::to_string(oldReadNow) +
                   " written " + std::to_string(oldWrittenNow) + " (all n: read " +
                   std::to_string(oldRead) + " written " + std::to_string(oldWritten) +
                   "); after, read " + std::to_string(read.bytesRead) + " in " +
                   std::to_string(read.rowsRead) + " rows, written " + std::to_string(written) +
                   " (all n: read " + std::to_string(totalRead) + " written " +
                   std::to_string(totalWritten) + ")";
         ++next;
      }
   }
   // However many transactions name the second, one of them reads and
   // writes no more than the two rows' bounds; at 5,000 a row is far below.
   CHECK(mostRead < 786 + 400);
   CHECK(mostWritten <= 786);
   CHECK(includedSecond(t, expiration).entries == last);
   CHECK(includedSecond(t, expiration).wellFormed);
   WARN("included transactions, value bytes read and written by the n-th transaction of one "
        "second (and by all n together):"
        << report);
}
