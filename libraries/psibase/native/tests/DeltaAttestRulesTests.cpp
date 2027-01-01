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

#include <algorithm>
#include <cstring>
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

// The leader's choice (attest::takeCommits, attest::newestRevealable): of
// the commits a leader holds its block takes, for each producer, the one
// to the newest checkpoint that is valid in the block.
//
// Three of seven producers do not commit for forty checkpoints, then do:
// the leader's blocks take the commits to the newest checkpoint, and a set
// is revealed in the first block that has five of them. (With the oldest
// held commit offered first the rows of the four went round in a circle
// and nothing was ever revealed again.) The twin of
// after_many_open_checkpoints_the_newest_is_revealed in
// rust/node/psinode-native/src/delta_attest.rs.
TEST_CASE("delta attest rules: after many open checkpoints the newest is revealed",
          "[delta-attest][rules][leader]")
{
   std::vector<AccountNumber> all;
   for (auto name : {"a", "b", "c", "d", "e", "f", "g"})
      all.push_back(AccountNumber{name});
   attest::Producers producers{.current = all};
   Mem               rows;
   auto              id = [](BlockNum through)
   {
      char bytes[4];
      std::memcpy(bytes, &through, 4);
      return sha256(bytes, 4);
   };
   // What a leader holds: every commit it was sent that no reveal has
   // closed
   std::vector<DeltaCommit>                   held;
   std::optional<std::pair<BlockNum, BlockNum>> revealed;
   std::size_t                                mostInABlock = 0;
   for (BlockNum block = 10; block < 400; ++block)
   {
      // A checkpoint every fourth block; its commits are made when it is
      // irreversible, here two blocks later.
      if (block % 4 == 1)
      {
         const BlockNum    through    = block - 2;
         const std::size_t committing = through < 170 ? 4 : 7;
         for (std::size_t i = 0; i < committing; ++i)
            held.push_back(attest::makeCommit(all[i], through, id(through), {}));
      }
      const auto taken = attest::takeCommits(rows, block - 1, producers, held);
      mostInABlock     = std::max(mostInABlock, taken.size());
      // at most one of a producer, each the newest it could be
      for (std::size_t i = 0; i < taken.size(); ++i)
         for (std::size_t j = 0; j < i; ++j)
            REQUIRE(taken[i].producer != taken[j].producer);
      std::vector<DeltaSetRef> known;
      for (const auto& c : held)
         known.push_back(DeltaSetRef{.through = c.through, .id = id(c.through)});
      if (auto set = attest::newestRevealable(rows, producers, known))
      {
         attest::applyReveal(rows, block, producers, *set);
         std::erase_if(held, [&](const DeltaCommit& c) { return c.through <= set->through; });
         revealed = std::pair{block, set->through};
         break;
      }
      // No producer has more rows than the bound.
      const auto open = attest::commits(rows);
      for (const auto& producer : all)
         REQUIRE(static_cast<std::size_t>(std::ranges::count_if(
                     open, [&](const DeltaCommitRow& c) { return c.producer == producer; })) <=
                 attest::maxOpenCommits);
   }
   // The first checkpoint all seven commit to is 171 (block 173): the
   // newest checkpoint is revealed in the block its commits come in
   REQUIRE(revealed.has_value());
   CHECK(revealed->first == 173);
   CHECK(revealed->second == 171);
   CHECK(mostInABlock <= 7);
   // The reveal closes every older checkpoint
   CHECK(attest::commits(rows).empty());
}

// What takeCommits takes and leaves, case by case
TEST_CASE("delta attest rules: the commits a leader's block takes", "[delta-attest][rules][leader]")
{
   std::vector<AccountNumber> all;
   for (auto name : {"a", "b", "c", "d"})
      all.push_back(AccountNumber{name});
   attest::Producers producers{.current = all};
   const Checksum256 set{{7}};
   auto commit = [&](std::string_view who, BlockNum through)
   { return attest::makeCommit(AccountNumber{who}, through, set, {}); };

   // The newest of a producer, whatever the order they are held in; one
   // that is not valid in the block (not irreversible yet, not a
   // producer) is left, and an older one of the same producer is taken
   // in its place
   {
      Mem  rows;
      auto taken = attest::takeCommits(
          rows, 20, producers,
          {commit("b", 8), commit("a", 12), commit("a", 16), commit("b", 24), commit("z", 16),
           commit("c", 16)});
      REQUIRE(taken.size() == 3);
      // by checkpoint, the newest first, then by the producer's number
      const bool aFirst = AccountNumber{"a"}.value < AccountNumber{"c"}.value;
      CHECK(taken[0] == commit(aFirst ? "a" : "c", 16));
      CHECK(taken[1] == commit(aFirst ? "c" : "a", 16));
      CHECK(taken[2] == commit("b", 8));
      // they are applied: the rows
      const auto open = attest::commits(rows);
      REQUIRE(open.size() == 3);
      CHECK(open[0].producer == AccountNumber{"b"});
      CHECK(open[0].through == 8);
      // what the chain has already is not taken again
      CHECK(attest::takeCommits(rows, 20, producers, {commit("a", 16), commit("b", 8)}).empty());
      // and a set is revealed when two thirds (3 of 4) commit to it
      const DeltaSetRef sixteen{.through = 16, .id = set};
      CHECK(!attest::newestRevealable(rows, producers, std::vector{sixteen}));
      CHECK(attest::takeCommits(rows, 20, producers, {commit("d", 16)}).size() == 1);
      // of the sets known, the newest the commits let a block reveal
      const std::vector<DeltaSetRef> known{DeltaSetRef{.through = 8, .id = set}, sixteen,
                                           DeltaSetRef{.through = 16, .id = Checksum256{{9}}},
                                           DeltaSetRef{.through = 24, .id = set}};
      auto best = attest::newestRevealable(rows, producers, known);
      REQUIRE(best.has_value());
      CHECK(*best == sixteen);
      CHECK(!attest::newestRevealable(rows, producers, std::span<const DeltaSetRef>{}));
   }

   // A producer whose rows are full (maxOpenCommits): a commit below its
   // lowest row is not taken (it would drop the row it puts back next),
   // one above is, and its lowest row goes
   {
      Mem rows;
      for (BlockNum through = 100; through < 100 + attest::maxOpenCommits; ++through)
         attest::applyCommit(rows, 1000, producers, commit("a", through));
      REQUIRE(attest::commits(rows).size() == attest::maxOpenCommits);
      CHECK(attest::takeCommits(rows, 1000, producers, {commit("a", 50)}).empty());
      CHECK(attest::commits(rows).size() == attest::maxOpenCommits);
      CHECK(attest::commits(rows).front().through == 100);
      // (a producer with room takes one below its rows)
      CHECK(attest::takeCommits(rows, 1000, producers, {commit("b", 50)}).size() == 1);
      auto taken = attest::takeCommits(rows, 1000, producers, {commit("a", 50), commit("a", 200)});
      REQUIRE(taken.size() == 1);
      CHECK(taken[0] == commit("a", 200));
      const auto open = attest::commits(rows);
      CHECK(std::ranges::count_if(open, [](const DeltaCommitRow& c)
                                  { return c.producer == AccountNumber{"a"}; }) ==
            static_cast<std::ptrdiff_t>(attest::maxOpenCommits));
      CHECK(std::ranges::none_of(open, [](const DeltaCommitRow& c)
                                 { return c.producer == AccountNumber{"a"} && c.through == 100; }));
   }
}

// What a node shows of the attested set (GET <admin>/delta-set-attested,
// statusOf): the rows as JSON, byte for byte what the Rust node writes
// (delta_set_attested_status in rust/node/psinode/src/http.rs).
TEST_CASE("delta attest rules: what a node shows", "[delta-attest][shows]")
{
   const std::string files =
       "{\"standingBytes\":1,\"waitingBytes\":2,\"freedBytes\":3,\"removedFiles\":4,"
       "\"slowestRate\":5}";
   Mem rows;
   // A state without the rows
   CHECK(attest::statusOf(rows, 0, 0, files) ==
         "{\"attested\":null,\"revealed\":null,\"commits\":[],"
         "\"held\":{\"commits\":0,\"sets\":0},\"files\":" +
             files + "}");
   // A set revealed and not attested yet, with two commits open
   Checksum256 one, two;
   one.fill(0xab);
   two.fill(0x0c);
   DeltaAttestRow row;
   row.revealed   = DeltaSetRef{.through = 36, .id = one};
   row.revealedAt = 41;
   rows.put(attestKey(), psio::to_pssz(row));
   for (const auto& [through, name] :
        std::vector<std::pair<BlockNum, std::string_view>>{{44, "alice"}, {40, "bob"}})
      rows.put(keyOf(through, AccountNumber{name}),
               psio::to_pssz(DeltaCommitRow{
                   .producer = AccountNumber{name}, .through = through, .commit = two}));
   const std::string revealed =
       "{\"through\":36,\"id\":"
       "\"abababababababababababababababababababababababababababababababab\","
       "\"revealedBy\":41}";
   const std::string open =
       "[{\"through\":40,\"producer\":\"bob\"},{\"through\":44,\"producer\":\"alice\"}]";
   CHECK(attest::statusOf(rows, 7, 16, files) ==
         "{\"attested\":null,\"revealed\":" + revealed + ",\"commits\":" + open +
             ",\"held\":{\"commits\":7,\"sets\":16},\"files\":" + files + "}");
   // An older set attested
   row.attested   = DeltaSetRef{.through = 20, .id = two};
   row.attestedAt = 25;
   rows.put(attestKey(), psio::to_pssz(row));
   CHECK(attest::statusOf(rows, 0, 1, files) ==
         "{\"attested\":{\"through\":20,\"id\":"
         "\"0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c\","
         "\"revealedBy\":25},\"revealed\":" +
             revealed + ",\"commits\":" + open +
             ",\"held\":{\"commits\":0,\"sets\":1},\"files\":" + files + "}");
   // A row that is not one: it is not shown as something else (status
   // then answers with the three members alone)
   rows.put(attestKey(), std::vector<char>{1, 2, 3});
   CHECK_THROWS(attest::statusOf(rows, 0, 1, files));
}
