// How many token transfers the chain processes, measured in the tester: no
// network, no HTTP, one block built in process.
//
// For each of {no signature, one P-256 signature, one secp256k1 signature} it
// prepares N distinct transfers, then times putting them all into one block. That is the node's full work per
// transaction as a block producer or validator does it: check the signature
// (if any), then execute. The unsigned run is the same work without the
// signature check.
//
// A second kind of transaction, the null action, calls a service that does
// nothing. It pays for everything a transaction pays for except the transfer:
// authentication, billing, bookkeeping. The difference between the two is what
// the transfer itself costs.
//
// A third kind is the same transfer in the tokens2 service (packages/user/
// Tokens2, gofractally/psibase#2325), which emits its events through the
// node's event stream (#2311): once to a receiver who accepts the token (it
// lands, like the Tokens case here) and once to a receiver who is asked (it
// waits, in an escrow of its own named from the transaction's id). To see what its events cost,
// build the package with `Chain::emit` in Tokens2/service/src/chain.rs cut
// short (no `emitEvent`, or neither that nor the stored record) and run the
// same cases; nothing in the service selects that at run time.
//
// The heavy cases are hidden so the normal test run only does a quick pass:
//   psitest TransferBench-test.wasm "[bench]"
// Each line of output beginning with BENCH is one result.

#include <catch2/catch_all.hpp>
#include <chrono>
#include <memory>
#include <string>
#include <vector>
#include <string_view>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/user/Nft.hpp>
#include <services/user/Nop.hpp>
#include <services/user/Tokens.hpp>

using namespace SystemService;
using namespace UserService;
using namespace psibase;

namespace
{
   // The actions of tokens2 that are used here. It is a Rust service with no
   // C++ header; this is only their shape (gofractally/psibase#2325).
   struct Tokens2Address
   {
      psibase::AccountNumber trustee;
      psibase::AccountNumber beneficiary;
      std::uint8_t           kind = 0;
      // Empty, or the 32 hex digits of a tag
      std::string tag;

      // An account's own balance
      static Tokens2Address own(psibase::AccountNumber account) { return {account, account, 0, {}}; }
   };
   PSIO_REFLECT(Tokens2Address, trustee, beneficiary, kind, tag)

   struct Tokens2
   {
      static constexpr auto service = psibase::AccountNumber{"tokens2"};
      std::uint32_t create(std::uint8_t precision, std::uint64_t max_issued);
      void          mint(std::uint32_t token_id, std::uint64_t amount, std::string memo);
      void          transfer(std::uint32_t     token_id,
                             Tokens2Address    from,
                             Tokens2Address    to,
                             std::uint64_t     amount,
                             std::string       memo,
                             std::vector<char> data,
                             bool              requireAck);
      // 0 ask, 1 accept, 2 reject
      void setState(std::uint32_t token_id, std::uint8_t state);
   };
   PSIO_REFLECT(Tokens2,
                method(create, precision, max_issued),
                method(mint, token_id, amount, memo),
                method(transfer, token_id, from, to, amount, memo, data, requireAck),
                method(setState, token_id, state))

   KeyPair senderKeys()
   {
      return KeyPair{
          AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(
              "-----BEGIN PUBLIC KEY-----\n"
              "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
              "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
              "-----END PUBLIC KEY-----\n")},
          AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(
              "-----BEGIN PRIVATE KEY-----\n"
              "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
              "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
              "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
              "-----END PRIVATE KEY-----\n")}};
   }

   double milliseconds(std::chrono::steady_clock::duration d)
   {
      return std::chrono::duration<double, std::milli>(d).count();
   }

   // `curve` is empty for no signature, or the key's group: "secp256r1" (P-256)
   // or "secp256k1".
   enum class Kind
   {
      transfer,
      null_action,
      // tokens2, to a receiver who accepts the token automatically
      tokens2_direct,
      // tokens2, to a receiver who does not: the transfer waits
      tokens2_waiting
   };

   const char* name(Kind kind)
   {
      switch (kind)
      {
         case Kind::null_action:
            return "null";
         case Kind::tokens2_direct:
            return "tokens2-direct";
         case Kind::tokens2_waiting:
            return "tokens2-waiting";
         default:
            return "transfer";
      }
   }

   // Every case can run on a chain that also has tokens2, so that the
   // services are compared on one chain.
   std::vector<std::string> packagesWithTokens2()
   {
      auto names = DefaultTestChain::defaultPackages();
      names.push_back("Tokens2");
      return names;
   }

   void run(std::size_t      count,
            std::string_view curve,
            Kind             kind        = Kind::transfer,
            bool             withTokens2 = false)
   {
      const bool sign  = !curve.empty();
      const bool tok2  = kind == Kind::tokens2_direct || kind == Kind::tokens2_waiting;
      withTokens2      = withTokens2 || tok2;
      auto       owned = withTokens2 ? std::make_unique<DefaultTestChain>(packagesWithTokens2())
                                     : std::make_unique<DefaultTestChain>();
      DefaultTestChain& t = *owned;
      KeyPair          keys = senderKeys();
      if (curve == "secp256k1")
      {
         auto priv = AuthSig::PrivateKeyInfo::create("secp256k1");
         keys      = KeyPair{AuthSig::getSubjectPublicKeyInfo(priv), priv};
      }
      auto             alice = t.from(t.addAccount("alice"_a));
      auto             bob   = t.from(t.addAccount("bob"_a));
      bob.to<Tokens>().setUserConf(Tokens::autoDebit, true);

      auto     a     = alice.to<Tokens>();
      uint32_t token = a.create(Precision{4}, 1'000'000'000e4).returnVal();
      REQUIRE(alice.to<Nft>().debit(a.getToken(token).returnVal().nft_id, "").succeeded());
      REQUIRE(a.mint(token, 100'000'000e4, "supply").succeeded());
      // The first use of a service pays for loading it; keep that out of the timing.
      REQUIRE(a.credit(token, bob, 1e4, "warm").succeeded());

      // The same set-up in tokens2: the same precision, supply and warm-up.
      uint32_t token2 = 0;
      if (tok2)
      {
         auto a2 = alice.to<Tokens2>();
         token2  = a2.create(std::uint8_t{4}, std::uint64_t{10'000'000'000'000u}).returnVal();
         REQUIRE(a2.mint(token2, std::uint64_t{1'000'000'000'000u}, std::string{"supply"}).succeeded());
         if (kind == Kind::tokens2_direct)
            REQUIRE(bob.to<Tokens2>().setState(token2, std::uint8_t{1}).succeeded());
         REQUIRE(a2.transfer(token2, Tokens2Address::own(alice.id), Tokens2Address::own(bob.id),
                             std::uint64_t{10'000}, std::string{"warm"}, std::vector<char>{}, false)
                     .succeeded());
      }

      KeyList signers;
      if (sign)
      {
         t.setAuth<AuthSig::AuthSig>(alice.id, keys.first);
         signers = {keys};
         REQUIRE(alice.with(signers).to<Tokens>().credit(token, bob, 1e4, "warm").succeeded());
      }
      t.finishBlock();

      // Build and sign everything first: only the chain's work is timed.
      t.startBlock();
      std::vector<SignedTransaction> transfers;
      transfers.reserve(count);
      std::size_t bytes = 0;
      for (std::size_t i = 0; i < count; ++i)
      {
         Action action{.sender  = alice.id,
                       .service = Tokens::service,
                       .method  = "credit"_m,
                       .rawData = psio::to_pssz(std::tuple(token, bob.id, Quantity{std::uint64_t{1}},
                                                           psibase::Memo{std::to_string(i)}))};
         if (tok2)
            action = Action{.sender  = alice.id,
                            .service = Tokens2::service,
                            .method  = "transfer"_m,
                            .rawData = psio::to_pssz(std::tuple(
                                token2, Tokens2Address::own(alice.id), Tokens2Address::own(bob.id),
                                std::uint64_t{1}, std::to_string(i), std::vector<char>{}, false))};
         if (kind == Kind::null_action)
            // The id only makes each transaction distinct; the service ignores it.
            action = Action{.sender  = alice.id,
                            .service = Nop::service,
                            .method  = "withId"_m,
                            .rawData = psio::to_pssz(std::tuple(std::uint32_t(i)))};
         auto signedTrx = t.signTransaction(t.makeTransaction({action}, 60), signers);
         bytes += signedTrx.transaction.size();
         for (const auto& proof : signedTrx.proofs)
            bytes += proof.size();
         transfers.push_back(std::move(signedTrx));
      }

      using clock      = std::chrono::steady_clock;
      const auto start = clock::now();
      std::size_t failed = 0;
      for (const auto& transfer : transfers)
      {
         auto trace = t.pushTransaction(transfer);
         failed += trace.error.has_value();
      }
      const auto pushed = clock::now();
      t.finishBlock();
      const auto finished = clock::now();

      const double total = milliseconds(finished - start);
      std::printf(
          "BENCH scenario=block action=%s signatures=%d curve=%s transfers=%zu failed=%zu bytes_each=%zu "
          "execute_ms=%.2f finish_block_ms=%.2f total_ms=%.2f per_second=%.0f ms_each=%.4f\n",
          name(kind), sign ? 1 : 0,
          sign ? std::string(curve).c_str() : "none", count, failed,
          count ? bytes / count : 0, milliseconds(pushed - start),
          milliseconds(finished - pushed), total, count * 1000.0 / total, total / count);
      std::fflush(stdout);
      REQUIRE(failed == 0);
   }
}  // namespace

TEST_CASE("Transfers fill a block, signed and unsigned")
{
   run(20, "");
   run(20, "secp256r1");
   run(20, "secp256k1");
}

TEST_CASE("Transfer throughput in one block", "[.][bench]")
{
   for (std::size_t count : {1000u, 5000u})
   {
      run(count, "");
      run(count, "secp256r1");
      run(count, "secp256k1");
   }
}

TEST_CASE("Transfer throughput in one full block", "[.][bench-full]")
{
   // About what a 4 MiB block of signed transfers holds.
   run(13700, "");
   run(13700, "secp256r1");
   run(13700, "secp256k1");
}

TEST_CASE("Null action throughput in one block", "[.][bench-null]")
{
   for (std::size_t count : {1000u, 5000u})
   {
      run(count, "", Kind::null_action);
      run(count, "secp256k1", Kind::null_action);
   }
}

// Single runs of two sizes: the difference between them is the cost of the
// extra transactions alone, with everything else in the process cancelled.
TEST_CASE("Unsigned transfers, 1000", "[.][bench-u1]") { run(1000, ""); }
TEST_CASE("Unsigned transfers, 5000", "[.][bench-u5]") { run(5000, ""); }
TEST_CASE("secp256k1 transfers, 1000", "[.][bench-k1]") { run(1000, "secp256k1"); }
TEST_CASE("secp256k1 transfers, 5000", "[.][bench-k5]") { run(5000, "secp256k1"); }
TEST_CASE("Unsigned null actions, 1000", "[.][bench-n1]") { run(1000, "", Kind::null_action); }
TEST_CASE("Unsigned null actions, 5000", "[.][bench-n5]") { run(5000, "", Kind::null_action); }
TEST_CASE("secp256k1 null actions, 1000", "[.][bench-m1]") { run(1000, "secp256k1", Kind::null_action); }
TEST_CASE("secp256k1 null actions, 5000", "[.][bench-m5]") { run(5000, "secp256k1", Kind::null_action); }

// tokens2 beside Tokens, each on a chain that has both.
TEST_CASE("tokens2: transfers fill a block, direct and waiting")
{
   run(20, "", Kind::tokens2_direct);
   run(20, "", Kind::tokens2_waiting);
}
TEST_CASE("Unsigned tokens2 direct transfers, 1000", "[.][bench-t2d]") { run(1000, "", Kind::tokens2_direct); }
TEST_CASE("Unsigned tokens2 waiting transfers, 1000", "[.][bench-t2w]") { run(1000, "", Kind::tokens2_waiting); }
TEST_CASE("Unsigned transfers, 1000, on the chain with tokens2", "[.][bench-u1x]") { run(1000, "", Kind::transfer, true); }
TEST_CASE("Unsigned null actions, 1000, on the chain with tokens2", "[.][bench-n1x]") { run(1000, "", Kind::null_action, true); }
