// doc/consensus/vectors/delta-attest-rules.json: the rules a block is held
// to when it attests delta sets (doc/consensus/delta-set-attestation.md,
// section 9, "The rules, as a block is applied"), as cases a second
// implementation runs: a state, a block, and whether the block is accepted
// (with exactly which rows after) or refused.
//
// The file's outcomes come from a model of the rules written from the
// document (vectors/delta-attest-rules.py); the Rust node is held to the
// file by rust/node/psinode-native/tests/delta_attest_rules.rs, and this
// holds the C++ rules (psibase/deltaAttest.hpp: noteBlock, applyReceived,
// which BlockContext::start calls for a block it was given) to it.
//
// C1: the file says with which key each commit's proof is to verify and
// whether it does. This test checks that with secp256k1 itself (OpenSSL),
// and takes a commit that does not verify as refusing the block. That the
// node asks the producer's verify service with that key is not shown here.

#include <psibase/block.hpp>
#include <psibase/deltaAttest.hpp>
#include <psibase/nativeTables.hpp>

#include <catch2/catch_test_macros.hpp>

#include <openssl/bn.h>
#include <openssl/ec.h>
#include <openssl/ecdsa.h>
#include <openssl/evp.h>
#include <openssl/obj_mac.h>
#include <openssl/x509.h>

#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <rapidjson/document.h>

#include <fstream>
#include <iterator>
#include <map>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
namespace attest = psibase::deltaAttest;
using Value      = rapidjson::Value;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_DELTA_ATTEST_RULES_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   std::vector<char> unhex(const Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   Checksum256 checksum(const Value& v)
   {
      auto        bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   AccountNumber account(const Value& v)
   {
      return AccountNumber{std::string_view{v.GetString(), v.GetStringLength()}};
   }

   BlockNum number(const Value& v)
   {
      return static_cast<BlockNum>(v.GetUint64());
   }

   std::optional<DeltaSetRef> setRef(const Value& v)
   {
      if (v.IsNull())
         return std::nullopt;
      return DeltaSetRef{.through = number(v["through"]), .id = checksum(v["id"])};
   }

   DeltaCommitRow commitRow(const Value& v)
   {
      return DeltaCommitRow{.producer = account(v["producer"]),
                            .through  = number(v["through"]),
                            .commit   = checksum(v["commit"])};
   }

   std::optional<DeltaAttestRow> attestRow(const Value& v)
   {
      if (v.IsNull())
         return std::nullopt;
      DeltaAttestRow row;
      row.revealed   = setRef(v["revealed"]);
      row.revealedAt = number(v["revealedAt"]);
      row.attested   = setRef(v["attested"]);
      row.attestedAt = number(v["attestedAt"]);
      for (const auto& range : v["changes"].GetArray())
         row.changes.push_back({number(range[0]), number(range[1])});
      return row;
   }

   // The rows of a `state` or an `after`
   struct RowsOf
   {
      std::vector<DeltaCommitRow>   commits;
      std::optional<DeltaAttestRow> attest;
      friend bool                   operator==(const RowsOf&, const RowsOf&) = default;
   };
   RowsOf rowsOf(const Value& v)
   {
      RowsOf result;
      for (const auto& c : v["commits"].GetArray())
         result.commits.push_back(commitRow(c));
      result.attest = attestRow(v["attest"]);
      return result;
   }

   std::vector<AccountNumber> names(const Value& v)
   {
      std::vector<AccountNumber> result;
      for (const auto& name : v.GetArray())
         result.push_back(account(name));
      return result;
   }

   // The rows in memory, in the order of their key bytes (std::string
   // compares its characters as unsigned)
   struct Mem final : attest::Rows
   {
      std::map<std::string, std::vector<char>> rows;
      static std::string                       text(std::span<const char> key)
      {
         return std::string{key.data(), key.size()};
      }
      std::optional<std::span<const char>> get(std::span<const char> key) override
      {
         if (auto pos = rows.find(text(key)); pos != rows.end())
            return std::span<const char>{pos->second};
         return std::nullopt;
      }
      void put(std::span<const char> key, std::span<const char> value) override
      {
         rows[text(key)].assign(value.begin(), value.end());
      }
      void remove(std::span<const char> key) override { rows.erase(text(key)); }
      std::optional<Row> atOrAfter(std::span<const char> key, std::size_t prefix) override
      {
         auto pos = rows.lower_bound(text(key));
         if (pos == rows.end() || pos->first.size() < prefix ||
             std::string_view{pos->first}.substr(0, prefix) !=
                 std::string_view{key.data(), prefix})
            return std::nullopt;
         return Row{std::span<const char>{pos->first.data(), pos->first.size()},
                    std::span<const char>{pos->second}};
      }
   };

   RowsOf rowsNow(Mem& rows)
   {
      RowsOf result;
      result.commits = attest::commits(rows);
      if (attest::hasState(rows))
         result.attest = attest::state(rows);
      return result;
   }

   struct Free
   {
      void operator()(EVP_PKEY* p) const { EVP_PKEY_free(p); }
      void operator()(EVP_MD_CTX* p) const { EVP_MD_CTX_free(p); }
      void operator()(ECDSA_SIG* p) const { ECDSA_SIG_free(p); }
      void operator()(BIGNUM* p) const { BN_free(p); }
      void operator()(EC_GROUP* p) const { EC_GROUP_free(p); }
   };

   // Whether `proof` is a signature of sha256(`signedBytes`) by the key
   // whose SubjectPublicKeyInfo is `spki` (the rawData of a verify-k1
   // claim): 64 bytes, r then s, with a low s.
   bool verifies(std::span<const char> spki,
                 std::span<const char> signedBytes,
                 std::span<const char> proof)
   {
      if (proof.size() != 64)
         return false;
      auto* keyPtr = reinterpret_cast<const unsigned char*>(spki.data());
      std::unique_ptr<EVP_PKEY, Free> key(
          d2i_PUBKEY(nullptr, &keyPtr, static_cast<long>(spki.size())));
      if (!key)
         return false;
      auto*   sigPtr = reinterpret_cast<const unsigned char*>(proof.data());
      BIGNUM* r      = BN_bin2bn(sigPtr, 32, nullptr);
      BIGNUM* s      = BN_bin2bn(sigPtr + 32, 32, nullptr);
      // (a low s: at most half the order of the group)
      {
         std::unique_ptr<EC_GROUP, Free> group(EC_GROUP_new_by_curve_name(NID_secp256k1));
         std::unique_ptr<BIGNUM, Free>   half(BN_new());
         if (!group || !half || !r || !s || !BN_rshift1(half.get(), EC_GROUP_get0_order(group.get())) ||
             BN_cmp(s, half.get()) > 0)
         {
            BN_free(r);
            BN_free(s);
            return false;
         }
      }
      std::unique_ptr<ECDSA_SIG, Free> sig(ECDSA_SIG_new());
      if (!sig || !ECDSA_SIG_set0(sig.get(), r, s))
      {
         BN_free(r);
         BN_free(s);
         return false;
      }
      unsigned char* der    = nullptr;
      int            derLen = i2d_ECDSA_SIG(sig.get(), &der);
      if (derLen <= 0)
         return false;
      std::unique_ptr<EVP_MD_CTX, Free> ctx(EVP_MD_CTX_new());
      int                               ok = -1;
      if (ctx && EVP_DigestVerifyInit(ctx.get(), nullptr, EVP_sha256(), nullptr, key.get()) == 1)
         ok = EVP_DigestVerify(ctx.get(), der, static_cast<std::size_t>(derLen),
                               reinterpret_cast<const unsigned char*>(signedBytes.data()),
                               signedBytes.size());
      OPENSSL_free(der);
      return ok == 1;
   }

   std::vector<char> keyOf(BlockNum through, AccountNumber producer)
   {
      return psio::encode(psio::key{}, deltaCommitKey(through, producer));
   }
   std::vector<char> attestKey()
   {
      return psio::encode(psio::key{}, deltaAttestKey());
   }
}  // namespace

TEST_CASE("delta attest rules: the rules as a block is applied", "[delta-attest][rules]")
{
   auto doc = loadVectors();
   // The names and their numbers
   for (const auto& entry : doc["producers"].GetObject())
   {
      INFO(entry.name.GetString());
      CHECK(std::to_string(account(entry.name).value) == entry.value.GetString());
   }
   // The key a name of `keys` stands for: what a verify-k1 claim holds
   auto spki = [&](const Value& key)
   {
      const auto& claim = doc["keys"][key.GetString()]["claim"];
      REQUIRE(std::string_view{claim["service"].GetString()} == "verify-k1");
      return unhex(claim["rawData"]);
   };
   // The signatures, each once
   std::size_t signatures = 0, good = 0, bad = 0;
   for (const auto& signature : doc["signatures"].GetArray())
   {
      INFO("signature " << signatures << " of " << signature["key"].GetString());
      const bool result =
          verifies(spki(signature["key"]), unhex(signature["signed"]), unhex(signature["proof"]));
      CHECK(result == signature["verifies"].GetBool());
      ++signatures;
      ++(result ? good : bad);
   }
   CHECK(good >= 1);
   CHECK(bad >= 1);

   std::size_t accepted = 0, refused = 0;
   for (const auto& c : doc["cases"].GetArray())
   {
      const std::string name = c["name"].GetString();
      INFO(name);
      Mem        rows;
      const auto before = rowsOf(c["state"]);
      for (const auto& commit : before.commits)
         rows.put(keyOf(commit.through, commit.producer), psio::to_pssz(commit));
      if (before.attest)
         rows.put(attestKey(), psio::to_pssz(*before.attest));
      // (the state is as the file gives it: in key order)
      REQUIRE(attest::commits(rows) == before.commits);

      const auto& block   = c["block"];
      const auto  current = names(block["producers"]);
      std::optional<std::vector<AccountNumber>> next;
      if (!block["nextProducers"].IsNull())
         next = names(block["nextProducers"]);
      attest::Producers producers{.current = current};
      if (next)
         producers.next = std::span<const AccountNumber>{*next};

      bool                                    isSigned = true;
      std::optional<std::vector<DeltaCommit>> blockCommits;
      if (!block["deltaCommits"].IsNull())
      {
         blockCommits.emplace();
         for (const auto& v : block["deltaCommits"].GetArray())
         {
            DeltaCommit commit{.producer = account(v["producer"]),
                               .through  = number(v["through"]),
                               .commit   = checksum(v["commit"]),
                               .proof    = unhex(v["proof"])};
            // The commit is of the set the file says, and its proof
            // verifies with the key the file says, or not
            CHECK(commit.commit ==
                  deltaCommitHash(checksum(v["set"]), commit.producer, commit.through));
            const auto message =
                deltaCommitSigned(commit.producer, commit.through, commit.commit);
            const bool ok = verifies(spki(v["key"]), message, commit.proof);
            CHECK(ok == v["verifies"].GetBool());
            isSigned &= ok;
            blockCommits->push_back(std::move(commit));
         }
      }
      const auto reveal       = setRef(block["deltaSet"]);
      const auto num          = number(block["num"]);
      const auto irreversible = number(block["irreversible"]);

      std::optional<std::string> error;
      if (!isSigned)
         error = "a commit's signature does not verify";
      else
      {
         try
         {
            attest::noteBlock(rows, num, irreversible, block["previousWithinChange"].GetBool());
            attest::applyReceived(rows, num, irreversible, producers,
                                  blockCommits ? &*blockCommits : nullptr,
                                  reveal ? &*reveal : nullptr);
         }
         catch (std::exception& e)
         {
            error = e.what();
         }
      }
      const std::string_view outcome = c["outcome"].GetString();
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      if (outcome == "accepted")
      {
         INFO("refused with: " << error.value_or(""));
         CHECK(!error);
         if (!error)
         {
            ++accepted;
            const auto now = rowsNow(rows);
            CHECK(now == rowsOf(c["after"]));
            // Nothing else was written
            CHECK(rows.rows.size() == now.commits.size() + (now.attest ? 1 : 0));
         }
      }
      else
      {
         CHECK(!!error);
         if (error)
            ++refused;
      }
   }
   CHECK(accepted + refused == doc["cases"].Size());
   CHECK(accepted >= 30);
   CHECK(refused >= 30);
}

// `freshChain`: the first five blocks of a chain with one producer, no
// commit and no reveal. The first block of a chain leaves a change of the
// producers pending (block 2), so block 3 writes the row of table 26 with
// the range [2, 2]. Here the rules alone are run over one state, block
// after block.
TEST_CASE("delta attest rules: the rows of the first blocks of a chain", "[delta-attest][rules]")
{
   auto        doc = loadVectors();
   Mem         rows;
   bool        pending = false;
   std::size_t blocks  = 0, withRow = 0;
   for (const auto& entry : doc["freshChain"].GetArray())
   {
      const auto& block = entry["block"];
      INFO("block " << block["num"].GetUint());
      REQUIRE(block["deltaCommits"].IsNull());
      REQUIRE(block["deltaSet"].IsNull());
      // (what the block before left is what the file says this block reads)
      CHECK(block["previousWithinChange"].GetBool() == pending);
      attest::noteBlock(rows, number(block["num"]), number(block["irreversible"]),
                        block["previousWithinChange"].GetBool());
      attest::applyReceived(rows, number(block["num"]), number(block["irreversible"]),
                            attest::Producers{}, nullptr, nullptr);
      const auto now = rowsNow(rows);
      CHECK(now == rowsOf(entry["after"]));
      pending = entry["leavesAChangePending"].GetBool();
      ++blocks;
      withRow += now.attest.has_value();
   }
   CHECK(blocks == 5);
   // from block 3 on
   CHECK(withRow == 4);
}
