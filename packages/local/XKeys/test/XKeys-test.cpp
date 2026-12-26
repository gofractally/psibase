#include <services/local/XKeys.hpp>

#include <catch2/catch_test_macros.hpp>
#include <cstring>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/verifier.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Spki.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Nop.hpp>
#include "XKeysCaller.hpp"

using namespace psibase;
using namespace LocalService;
using namespace TestService;
using namespace SystemService::AuthSig;
using namespace UserService;

struct WasmFileBody
{
   std::string       contentType() const { return "application/wasm"; }
   std::vector<char> body() const { return readWholeFile(filename); }
   std::string       filename;
};

struct BytesBody
{
   static std::string contentType() { return "application/octet-stream"; }
   static BytesBody   unpack(std::vector<char>&& data) { return {std::move(data)}; }
   std::vector<char>  value;
};

namespace
{
   // Half the order of P-256, big-endian: a signature verify-r1 takes has
   // s at most this (VerifyR1.cpp: only the low-S form).
   constexpr unsigned char halfOrder[32] = {
       0x7f, 0xff, 0xff, 0xff, 0x80, 0x00, 0x00, 0x00, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
       0xde, 0x73, 0x7d, 0x56, 0xd3, 0x8b, 0xcf, 0x42, 0x79, 0xdc, 0xe5, 0x61, 0x7e, 0x31, 0x92, 0xa8};

   void installCaller(DefaultTestChain& t)
   {
      t.put(XAdmin::service, "/services/" + XKeysCaller::service.str(),
            WasmFileBody{"XKeysCaller.wasm"});
      t.post(XHttp::service, "/register_server",
             JsonBody{RegisteredServiceRow{XKeysCaller::service, XKeysCaller::service}});
   }

   SubjectPublicKeyInfo keyOf(DefaultTestChain& t)
   {
      auto der = t.post<BytesBody>(XKeysCaller::service, "/key", EmptyBody{}).value;
      return SubjectPublicKeyInfo{{der.begin(), der.end()}};
   }
}  // namespace

TEST_CASE("a node-local service signs as an account with its key in the node's vault")
{
   DefaultTestChain t;
   auto             alice = AccountNumber{"alice123"};
   installCaller(t);

   auto key = keyOf(t);
   // The same key each time it is asked for
   CHECK(keyOf(t).data == key.data);
   REQUIRE(t.to<AuthSig>().newAccount(alice, KeySpec::of(key), KeySpec::of(key), std::nullopt).succeeded());

   // The service counts the expiration from the head block's time, not
   // from the wall clock: the chain's time is the tester's own.
   t.startBlock();
   auto head = t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().current.time;

   auto sign = [&]
   {
      return t
          .post<PsszBody<SignedTransaction>>(
              XKeysCaller::service, "/sign",
              JsonBody{std::vector{Action{
                  .sender = alice, .service = Nop::service, .method = MethodNumber{"nop"}}}})
          .value;
   };
   auto tx = sign();

   // (The request ended the block that was in production: that block is
   // the head the transaction was signed at.)
   auto         tapos      = tx.transaction->tapos();
   TimePointSec expiration = tapos.expiration();
   CHECK(tapos.flags() == 0);
   CHECK(expiration > head);
   CHECK(expiration <= std::chrono::floor<Seconds>(head) + SystemService::hashSignAhead);

   expect(t.pushTransaction(tx));

   // EVERY SIGNATURE OF THE VAULT IS ONE THE CHAIN TAKES. verify-r1 takes
   // r and s as 64 bytes and only the low-S form; half of all signatures
   // made without care have s in the upper half. 128 transactions, each
   // over another digest (another head block), are each signed, checked
   // for the form, and pushed: the chain's own verify-r1 verifies each.
   // (The faults: a vault that does not normalise s; a signature in DER.)
   for (int i = 0; i < 128; ++i)
   {
      INFO(i);
      t.startBlock();
      auto next = sign();
      REQUIRE(next.proofs.size() == 1);
      REQUIRE(next.proofs[0].size() == 64);
      CHECK(std::memcmp(next.proofs[0].data() + 32, halfOrder, 32) <= 0);
      CHECK(next.transaction.data() != tx.transaction.data());
      expect(t.pushTransaction(next));
   }

   // A signature that is not the key's is refused by the chain: the pushes
   // above passed because verify-r1 checked them, not because nothing did.
   {
      t.startBlock();
      auto bad = sign();
      bad.proofs[0][5] ^= 1;
      CHECK(t.pushTransaction(bad).error.has_value());
   }

   // A locked vault signs nothing, and says so
   t.lockVault();
   {
      auto reply = t.post<HttpReply>(
          XKeysCaller::service, "/sign",
          JsonBody{std::vector{
              Action{.sender = alice, .service = Nop::service, .method = MethodNumber{"nop"}}}});
      CHECK(reply.status == HttpStatus::serviceUnavailable);
   }
}

TEST_CASE("x-keys asks as an account only for a service that proves it holds the account's key")
{
   DefaultTestChain t;
   auto             alice = AccountNumber{"alice123"};
   auto             bob   = AccountNumber{"bob12345"};
   installCaller(t);
   auto key = keyOf(t);
   REQUIRE(t.to<AuthSig>().newAccount(alice, KeySpec::of(key), KeySpec::of(key), std::nullopt).succeeded());
   t.startBlock();

   auto ask = [&](AccountNumber as)
   {
      return t.post<HttpReply>(
          XKeysCaller::service, "/ask",
          JsonBody{Action{.sender = as, .service = Nop::service, .method = MethodNumber{"nop"}}});
   };
   // As the account whose key the service holds
   CHECK(ask(alice).status == HttpStatus::ok);
   // Not as an account that has another key. (The fault: the key's
   // signature checked and the account's authority not.)
   {
      // A P-256 public key nobody here holds the private half of
      static constexpr unsigned char other[] = {
          0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
          0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04, 0x48,
          0xe8, 0xbd, 0xa9, 0x34, 0xff, 0x57, 0xe0, 0x66, 0x49, 0x47, 0x14, 0x52, 0x0c, 0x40,
          0xce, 0x83, 0x78, 0xfc, 0x5f, 0x28, 0x2b, 0xd0, 0xd8, 0x99, 0x46, 0x6e, 0x25, 0x9a,
          0x6e, 0xca, 0x34, 0xbc, 0xb8, 0xc4, 0x0d, 0x62, 0x43, 0xd3, 0x65, 0xb0, 0xcc, 0xf6,
          0xf3, 0x28, 0x07, 0x3f, 0x86, 0xd8, 0xc4, 0x91, 0x86, 0x67, 0xe3, 0xc7, 0x54, 0x75,
          0x89, 0x20, 0x44, 0x9f, 0x7f, 0x19, 0xca};
      SubjectPublicKeyInfo bobs{{std::begin(other), std::end(other)}};
      REQUIRE(t.to<AuthSig>()
                  .newAccount(bob, KeySpec::of(bobs), KeySpec::of(bobs), std::nullopt)
                  .succeeded());
      t.startBlock();
   }
   CHECK(ask(alice).status == HttpStatus::ok);
   CHECK(ask(bob).status != HttpStatus::ok);
}

// THE KEY'S CHECKER HAS TO ANSWER `true` (doc/consensus/claims-build.md,
// 3.3, "A caller by account takes `true` and nothing else"). x-keys has the
// account the table of verifiers names for the key's type check the
// caller's signature, before it asks the account's auth service anything.
// Here the code AT that account is replaced by code that answers every
// signature `false` and does not abort (CheckerStub, packages/
// psibase_tests). The signature is the vault's both times. The fault this
// fails on: a question that goes on past the checker because the checker
// "did not abort".
//
// What is held here is the checker's part alone. Whether the question is
// then asked is the auth service's to say, of a claim that names the
// checker by its account: that is the case above, and it moves with 3.5
// ("Who moves to it").
TEST_CASE("x-keys goes on past a key's checker only where the checker answers true")
{
   DefaultTestChain t;
   auto             alice = AccountNumber{"alice123"};
   installCaller(t);
   auto key = keyOf(t);
   REQUIRE(t.to<AuthSig>()
               .newAccount(alice, KeySpec::of(key), KeySpec::of(key), std::nullopt)
               .succeeded());
   t.startBlock();

   const std::string_view notAccepted = "the claim's code did not accept the proof";
   auto                   ask         = [&]
   {
      const Action nop{.sender = alice, .service = Nop::service, .method = MethodNumber{"nop"}};
      auto         reply = t.post<HttpReply>(XKeysCaller::service, "/ask", JsonBody{nop});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   // The chain's own checker answers `true` for the vault's signature: the
   // checker is not what the question stops at, if it stops.
   {
      auto [status, text] = ask();
      INFO(text);
      CHECK(text.find(notAccepted) == std::string::npos);
      CHECK(text.find("was not serialized as expected") == std::string::npos);
      CHECK(text.find("signature invalid") == std::string::npos);
   }

   // The same account with code that answers `false`
   {
      using SystemService::SetCode;
      const auto          checker = requireVerifierFor(key.data);
      transactor<SetCode> setCode{checker, SetCode::service};
      const auto          stated = notCompressed(readWholeFile("CheckerStub.wasm"));
      expect(t.pushTransaction(t.makeTransaction(
          {setCode.setCode(checker, 0, 0, stated.inflatedSize, stated.code)})));
      t.startBlock();
   }
   auto [status, text] = ask();
   INFO(text);
   CHECK(status == HttpStatus::internalServerError);
   CHECK(text.find(notAccepted) != std::string::npos);
}
