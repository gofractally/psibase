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

namespace
{
   // The id of the code `account` holds: what a claim names to have that
   // code check it.
   CodeId idOfCode(TestChain& t, AccountNumber account)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      return codeId(row->codeHash);
   }

   constexpr std::string_view notAccepted = "the claim's code did not accept the proof";
   // x-keys' words for a claim whose 8 bytes are not the id of code that a
   // verifier allowed for the key holds now (the words of the Rust
   // services for the same refusal)
   constexpr std::string_view notCurrent = "Claim must name a verifier allowed for its key";
}  // namespace

// THE KEY'S CHECKER IS ASKED BY THE ID OF ITS CODE, READ NOW
// (doc/consensus/claims-build.md, 3.5, "Who moves to it"). x-keys has the
// caller's signature checked by the code the claim's 8 bytes name
// (`psibase::checkerAccepts`), and goes on only where that code answers
// `true`. The caller forms its claim with the id of the code the key
// type's checker account holds when it asks (VaultSign::claim). Here that
// account is given other code, which answers every signature `false` and
// does not abort (CheckerStub, packages/psibase_tests): the next question
// names that code and is refused in x-keys' words. The signature is the
// vault's both times. (The faults: a question that goes on because the
// code "did not abort"; an id kept from before the account's code changed.)
//
// WRITTEN, NOT BUILT OR RUN: the first whole build runs it. It passes only
// on the Rust tester: the node program written in C++ refuses the value 3
// of `call`'s flags until its half of 3.5 is built
// (gofractally/psibase#3275; rust/node/psitest/compare.py, RUST_ONLY).
TEST_CASE("x-keys asks the code the key's checker holds now, and goes on only where it answers "
          "true")
{
   DefaultTestChain t;
   auto             alice = AccountNumber{"alice123"};
   installCaller(t);
   auto key = keyOf(t);
   REQUIRE(t.to<AuthSig>()
               .newAccount(alice, KeySpec::of(key), KeySpec::of(key), std::nullopt)
               .succeeded());
   t.startBlock();

   auto ask = [&]
   {
      const Action nop{.sender = alice, .service = Nop::service, .method = MethodNumber{"nop"}};
      auto         reply = t.post<HttpReply>(XKeysCaller::service, "/ask", JsonBody{nop});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   // The chain's own checker answers `true` for the vault's signature, and
   // the account's auth service has the key with that code's id: asked.
   {
      auto [status, text] = ask();
      INFO(text);
      CHECK(status == HttpStatus::ok);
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

// THE CLAIM'S 8 BYTES ARE AN ID, AND NOT ANY ID: the id of the code that a
// verifier the table allows for the key's type holds NOW
// (`psibase::isCurrentChecker`). The key is one no rule of the chain ties
// to an id until the account's auth service is asked, and the node runs
// whatever stored code an id names: so x-keys refuses every other id
// before any code is asked, in the words of the Rust services. Then the
// account's auth service is asked with the claim AS IT IS: a current
// checker's id that is not the one stored beside the account's key is no
// claim of the account's.
//
// The caller here names the 8 bytes the test gives (POST /ask-named of
// XKeysCaller); the signature is the vault's, of this very question, each
// time. The faults, by the words of the refusal: without the test of the
// id, the stored code that is no checker is asked and answers the vault's
// signature `false` (`the claim's code did not accept the proof`), and the
// number of the checker's account reaches the node (`the claim names code
// this chain does not hold`); with a claim formed anew for the auth
// service, the question under the second checker's id is asked.
//
// WRITTEN, NOT BUILT OR RUN. It passes only on the Rust tester, as the
// case above (gofractally/psibase#3275).
TEST_CASE("x-keys asks only under a claim that names the code a checker of the key's type "
          "holds now")
{
   DefaultTestChain t;
   auto             alice = AccountNumber{"alice123"};
   installCaller(t);
   auto key = keyOf(t);
   REQUIRE(t.to<AuthSig>()
               .newAccount(alice, KeySpec::of(key), KeySpec::of(key), std::nullopt)
               .succeeded());
   // Stored code that is nobody's checker (CheckerStub: no flag, no place
   // in the table of verifiers)
   const auto stubAccount = t.addService(AccountNumber{"checkerstub"}, "CheckerStub.wasm");
   t.startBlock();

   const AccountNumber checker = requireVerifierFor(key.data);
   const CodeId        real    = idOfCode(t, checker);
   const CodeId        stub    = idOfCode(t, stubAccount);
   REQUIRE(real != stub);
   auto askNamed = [&](const CodeId& id)
   {
      const Action nop{.sender = alice, .service = Nop::service, .method = MethodNumber{"nop"}};
      auto         reply =
          t.post<HttpReply>(XKeysCaller::service, "/ask-named", PsszBody{AskNamed{nop, id}});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   auto refusedWith = [&](const CodeId& id, std::string_view words)
   {
      auto [status, text] = askNamed(id);
      INFO(text);
      CHECK(status == HttpStatus::internalServerError);
      CHECK(text.find(words) != std::string::npos);
   };

   // The id of the code the key's checker holds now: asked
   {
      auto [status, text] = askNamed(real);
      INFO(text);
      CHECK(status == HttpStatus::ok);
   }
   // Stored code that is no checker, by its id
   refusedWith(stub, notCurrent);
   // The old form: the number of the checker's account, as 8 bytes
   {
      CodeId old{};
      for (std::size_t i = 0; i < old.size(); ++i)
         old[i] = static_cast<std::uint8_t>(checker.value >> (8 * i));
      refusedWith(old, notCurrent);
   }
   // An id no code has, and the id of 8 zero bytes
   refusedWith(CodeId{7, 7, 7, 7, 7, 7, 7, 7}, notCurrent);
   refusedWith(CodeId{}, notCurrent);

   // THE AUTH SERVICE IS ASKED WITH THE CLAIM AS IT IS. The second account
   // the table allows for this type of key holds other code, which takes
   // the vault's signature as well: a current checker's id, and not the
   // one stored beside alice's key.
   {
      const AccountNumber second = verifier::br1;
      REQUIRE(isAllowedVerifier(second, key.data));
      const CodeId other = idOfCode(t, second);
      REQUIRE(other != real);
      refusedWith(other, "the caller does not hold the keys of " + alice.str());
   }
   // (and the refusals left x-keys as it was)
   CHECK(askNamed(real).first == HttpStatus::ok);
}

// gofractally/psibase#2775. The tests run with -s, so a passing CHECK prints
// what it compared, and Catch2 wraps the printed lines. Catch2 3.8.1 took a
// byte 0xff in the text for its own mark and ended the tester with
// std::length_error when one stood where a line wraps: about one run in 250
// with a fresh key's bytes. This holds the pinned Catch2 to one that prints them.
TEST_CASE("issue 2775: a passing check of bytes 0xff is printed with -s")
{
   std::vector<char> bytes(40, static_cast<char>(0xff));
   CHECK(bytes == bytes);
}
