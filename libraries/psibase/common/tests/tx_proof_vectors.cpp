// The body of /tx_proof and its answer as bytes (PUSH-LEVELS.md, "Asking for
// the proof"): the records RTransact.hpp declares, packed by the packing the
// service answers with, and held here to a packing written out by hand.
// Native: the records and their packing call no host function.
//
// What is written is packages/system/Transact/test/tx-proof-vectors.json, for
// a reader that is not this code (PSIBASE_WRITE_TX_PROOF_VECTORS=1 writes it
// again: see the last test for which file that is in each build). The answer
// of outcome "proof" carries a record of
// doc/consensus/vectors/inclusion-proof.json, so that the two files join.
//
// Built for wasm too (psibase-common-tests under the build's tester). There a
// refusal ends the program instead of throwing, so the line that expects one
// is the native build's alone (#ifndef COMPILING_WASM).

#include <services/system/Accounts.hpp>
#include <services/system/PushRefusal.hpp>
#include <services/system/RTransact.hpp>

#include <psio/json_value.hpp>

#include <catch2/catch_all.hpp>

#include <cstdint>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

using namespace psibase;
using SystemService::InclusionProof;
using SystemService::TxProofAnswer;
using SystemService::TxProofBlock;
using SystemService::TxProofQuery;

namespace
{
   using Bytes = std::vector<char>;

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (char c : bytes)
      {
         const auto b = static_cast<unsigned char>(c);
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }
   std::string hex(const Checksum256& c)
   {
      return hex(std::span{reinterpret_cast<const char*>(c.data()), c.size()});
   }
   Bytes unhex(std::string_view text)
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
      Bytes result;
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         const int high = digit(text[i]), low = digit(text[i + 1]);
         REQUIRE((high >= 0 && low >= 0));
         result.push_back(static_cast<char>(high * 16 + low));
      }
      return result;
   }
   Checksum256 checksum(std::string_view text)
   {
      const auto bytes = unhex(text);
      REQUIRE(bytes.size() == 32);
      Checksum256 result;
      std::memcpy(result.data(), bytes.data(), 32);
      return result;
   }
   // 32 bytes counting up from `first`
   Checksum256 counting(unsigned char first)
   {
      Checksum256 result;
      for (std::size_t i = 0; i < 32; ++i)
         result[i] = static_cast<unsigned char>(first + i);
      return result;
   }
   void put(Bytes& out, std::span<const char> bytes)
   {
      out.insert(out.end(), bytes.begin(), bytes.end());
   }
   void put(Bytes& out, const Checksum256& c)
   {
      out.insert(out.end(), c.begin(), c.end());
   }
   void le32(Bytes& out, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(value >> (8 * i)));
   }
   Bytes join(std::initializer_list<Bytes> parts)
   {
      Bytes result;
      for (const auto& part : parts)
         put(result, part);
      return result;
   }

   // --- the request -------------------------------------------------

   // The packing of TxProofQuery, by hand. No member is longer than 255
   // bytes, so every count is one byte:
   //   one byte: the length of the fixed part, 32 + one for each optional
   //             member up to the last that is there (later ones are not
   //             written at all);
   //   the fixed part: the id, then for each of those members one byte,
   //             where its bytes start, counted from the start of the
   //             fixed part;
   //   the members' bytes in order: block as le32, have as 32 bytes. A
   //             member that is not there, before one that is, has no
   //             bytes: its start is the next one's.
   Bytes queryByHand(const TxProofQuery& q)
   {
      const std::size_t written = q.have ? 2 : q.block ? 1 : 0;
      const std::size_t fixed   = 32 + written;
      Bytes             out;
      out.push_back(static_cast<char>(fixed));
      put(out, q.id);
      std::size_t at = fixed;
      if (written >= 1)
      {
         out.push_back(static_cast<char>(at));
         at += q.block ? 4 : 0;
      }
      if (written >= 2)
         out.push_back(static_cast<char>(at));
      if (q.block)
         le32(out, *q.block);
      if (q.have)
         put(out, *q.have);
      return out;
   }

   struct QueryCase
   {
      std::string  name;
      TxProofQuery query;
   };
   const Checksum256 theId   = counting(0xa0);
   const Checksum256 theHave = counting(0x10);
   std::vector<QueryCase> queries()
   {
      return {
          {"the id alone", {.id = theId}},
          {"the id and the block to look in", {.id = theId, .block = 0x01020304}},
          {"the id, the block and the id of the block the asker's proof is of",
           {.id = theId, .block = 0x01020304, .have = theHave}},
          {"the id and the id of the block the asker's proof is of",
           {.id = theId, .have = theHave}},
          {"block 0", {.id = counting(0x00), .block = 0}},
          {"the highest block number", {.id = counting(0xe0), .block = 0xffffffff}},
      };
   }

   // Bytes that are not one of the forms above, and what the service's
   // check of the body (psio::validate_pssz<TxProofQuery>, RTransact.cpp)
   // makes of each. `taken`: it is read as the request `as`.
   struct OddBody
   {
      std::string                 name;
      Bytes                       bytes;
      std::optional<TxProofQuery> as;
   };
   std::vector<OddBody> oddBodies()
   {
      const Bytes id{theId.begin(), theId.end()};
      const Bytes have{theHave.begin(), theHave.end()};
      const Bytes block{4, 3, 2, 1};
      auto        cut = [](Bytes b)
      {
         b.pop_back();
         return b;
      };
      const TxProofQuery whole{.id = theId, .block = 0x01020304, .have = theHave};
      return {
          {"no bytes at all", {}, {}},
          {"the first byte alone", {0x20}, {}},
          {"the id cut short by a byte", cut(join({{0x20}, id})), {}},
          {"the id and a byte after it", join({{0x20}, id, {0}}), {}},
          {"a fixed part of 31 bytes", cut(join({{0x1f}, id})), {}},
          {"a fixed part said to be 31 bytes, and 32 bytes", join({{0x1f}, id}), {}},
          {"a fixed part of no bytes", {0}, {}},
          {"the length of the fixed part as four bytes", join({{0x20, 0, 0, 0}, id}), {}},
          {"block written as not there (the last member written must be there)",
           join({{0x21}, id, {0x21}}), {}},
          {"block of 3 bytes", join({{0x21}, id, {0x21}, {4, 3, 2}}), {}},
          {"block of 5 bytes", join({{0x21}, id, {0x21}, block, {0}}), {}},
          {"block said to start inside the fixed part", join({{0x21}, id, {0x20}, block}), {}},
          {"block said to start a byte late", join({{0x21}, id, {0x22}, block}), {}},
          {"block said to start at the end", join({{0x21}, id, {0x25}, block}), {}},
          {"block said to start past the end", join({{0x21}, id, {static_cast<char>(0xff)}, block}),
           {}},
          {"block and have both written as not there", join({{0x22}, id, {0x22, 0x22}}), {}},
          {"block, and have written as not there", join({{0x22}, id, {0x22, 0x26}, block}), {}},
          {"the starts of block and have out of order",
           join({{0x22}, id, {0x26, 0x22}, block, have}), {}},
          {"have of 31 bytes", cut(join({{0x22}, id, {0x22, 0x26}, block, have})), {}},
          {"have of 33 bytes", join({{0x22}, id, {0x22, 0x26}, block, have, {0}}), {}},
          {"have said to start past the end", join({{0x22}, id, {0x22, 0x50}, have}), {}},
          {"a byte between the fixed part and block",
           join({{0x22}, id, {0x23, 0x27}, {0}, block, have}), {}},
          // The record may grow: a member this service does not know,
          // after the ones it does, is passed over
          {"a third optional member, of no bytes",
           join({{0x23}, id, {0x23, 0x27, 0x47}, block, have}), whole},
          {"a third optional member, of two bytes",
           join({{0x23}, id, {0x23, 0x27, 0x47}, block, have, {1, 2}}), whole},
      };
   }

   bool sameQuery(const TxProofQuery& a, const TxProofQuery& b)
   {
      return a.id == b.id && a.block == b.block && a.have == b.have;
   }

   // --- the answer --------------------------------------------------

   // The packing of TxProofBlock: one byte, 36 (the length of its fixed
   // part, which is all of it), the number as le32, the id
   Bytes blockByHand(const TxProofBlock& b)
   {
      Bytes out{36};
      le32(out, b.number);
      put(out, b.id);
      return out;
   }

   // The packing of TxProofAnswer, by hand. `outcome` has no longest
   // length, so every count is four bytes:
   //   le32: the length of the fixed part, 4 for each member up to the
   //         last that is there (outcome always is);
   //   the fixed part: for each of those members le32, where its bytes
   //         start, counted from the start of the fixed part;
   //   the members' bytes in order: outcome as its characters, block as
   //         TxProofBlock, final as one byte (0 or 1), proof as the
   //         record of InclusionProof.hpp (no length leads it). A member
   //         that is not there, before one that is, has no bytes.
   Bytes answerByHand(const std::string&                 outcome,
                      const std::optional<TxProofBlock>& block,
                      const std::optional<bool>&         final,
                      const std::optional<Bytes>&        proof)
   {
      const std::size_t written = proof ? 4 : final ? 3 : block ? 2 : 1;
      const std::size_t fixed   = 4 * written;
      Bytes             out;
      le32(out, fixed);
      std::size_t at = fixed;
      le32(out, at);
      at += outcome.size();
      if (written >= 2)
      {
         le32(out, at);
         at += block ? 37 : 0;
      }
      if (written >= 3)
      {
         le32(out, at);
         at += final ? 1 : 0;
      }
      if (written >= 4)
         le32(out, at);
      put(out, outcome);
      if (block)
         put(out, blockByHand(*block));
      if (final)
         out.push_back(*final ? 1 : 0);
      if (proof)
         put(out, *proof);
      return out;
   }

   // The record of inclusion-proof.json the "proof" answers carry
   const char* const joinedName = "the second of two";
   struct Joined
   {
      Checksum256   transactionId;
      Checksum256   blockId;
      std::uint32_t blockNum = 0;
      Bytes         packed;
   };
   const Joined& joined()
   {
      static const Joined result = []
      {
         std::ifstream file(PSIBASE_INCLUSION_PROOF_VECTORS);
         REQUIRE(file.good());
         const std::string text{std::istreambuf_iterator<char>(file), {}};
         const auto        all    = psio::from_json<psio::json_value>(text);
         const auto*       proves = all.find("proves");
         REQUIRE((proves && proves->as_array()));
         for (const auto& p : *proves->as_array())
         {
            const auto* name = p.find("name");
            REQUIRE((name && name->as_string()));
            if (*name->as_string() != joinedName)
               continue;
            const auto number = p.find("headerBlockNum")->as_number()->as_uint64();
            REQUIRE(number.has_value());
            return Joined{checksum(*p.find("transactionId")->as_string()),
                          checksum(*p.find("blockId")->as_string()),
                          static_cast<std::uint32_t>(*number),
                          unhex(*p.find("packed")->as_string())};
         }
         FAIL("inclusion-proof.json has no record of that name");
         return Joined{};
      }();
      return result;
   }

   struct AnswerCase
   {
      std::string                 name;
      std::string                 outcome;
      std::optional<TxProofBlock> block;
      std::optional<bool>         final;
      bool                        proof = false;
   };
   std::vector<AnswerCase> answers()
   {
      const TxProofBlock in{joined().blockNum, joined().blockId};
      const TxProofBlock looked{0x01020304, theHave};
      return {
          {"proof, of a block that is not yet final", "proof", in, false, true},
          {"proof, of a final block", "proof", in, true, true},
          {"unchanged, the block not yet final", "unchanged", in, false},
          {"unchanged, the block final", "unchanged", in, true},
          {"no_proof, the asker named no block", "no_proof"},
          {"no_proof, in the block the asker named", "no_proof", looked},
          {"over_limit, of the block named or recorded", "over_limit", looked},
          {"unknown", "unknown"},
          {"not_held", "not_held"},
      };
   }
   TxProofAnswer answerOf(const AnswerCase& c)
   {
      TxProofAnswer answer{.outcome = c.outcome, .block = c.block, .final = c.final};
      if (c.proof)
         answer.proof = psio::from_pssz<InclusionProof>(joined().packed);
      return answer;
   }
   std::string jsonOf(const TxProofAnswer& answer)
   {
      // As RTransact.cpp writes the answer where JSON is asked for
      std::vector<char> text;
      psio::to_ijson(answer, text);
      return {text.begin(), text.end()};
   }

   // --- the file ----------------------------------------------------

   std::string vectorsText()
   {
      std::ostringstream out;
      auto               str  = [](const std::string& s) { return "\"" + s + "\""; };
      auto               hash = [&](const std::optional<Checksum256>& c)
      { return c ? str(hex(*c)) : std::string{"null"}; };
      auto number = [](const std::optional<std::uint32_t>& n)
      { return n ? std::to_string(*n) : std::string{"null"}; };
      out << "{\n";
      out << " \"about\": \"The body of POST /tx_proof and its answer, packed "
             "(packages/system/Transact/PUSH-LEVELS.md, 'Asking for the proof'; "
             "gofractally/psibase#3278). Written by "
             "libraries/psibase/common/tests/tx_proof_vectors.cpp from the records the service "
             "answers with; the same test packs each by hand and says the layout in words. "
             "`packed` and the members are lower-case hex. The request, TxProofQuery { id: 32 "
             "bytes, block: u32?, have: 32 bytes? }: one byte, the length of the fixed part (32 "
             "and one for each optional member up to the last that is there); the id; for each of "
             "those members one byte, where its bytes start counted from the start of the fixed "
             "part; then block as le32 and have as 32 bytes. A member that is not there and is "
             "followed by one that is has no bytes; members that are not there at the end are not "
             "written. The answer, TxProofAnswer { outcome: text, block: { number: u32, id: 32 "
             "bytes }?, final: bool?, proof: InclusionProof? }: le32, the length of the fixed part "
             "(4 for each member up to the last that is there); for each of those members le32, "
             "where its bytes start counted from the start of the fixed part; then outcome as its "
             "characters, block as one byte 36 then le32 number then the id, final as one byte, "
             "proof as the record of doc/consensus/vectors/inclusion-proof.json (`proof` here is "
             "that record's `packed`; `proofOf` is its name there). `json` is the same answer as "
             "the node writes it where JSON is asked for: there hashes and bytes are UPPER-case "
             "hex. `requestsRefused` are bodies the service answers with status 400; "
             "`requestsTakenAs` are bodies that are not the packing above and are still read, as "
             "the request shown.\",\n";
      out << " \"requests\": [\n";
      const auto qs = queries();
      for (std::size_t i = 0; i < qs.size(); ++i)
      {
         const auto& q = qs[i].query;
         out << "  {\n   \"name\": " << str(qs[i].name) << ",\n   \"id\": " << str(hex(q.id))
             << ",\n   \"block\": " << number(q.block) << ",\n   \"have\": " << hash(q.have)
             << ",\n   \"packed\": " << str(hex(psio::to_pssz(q))) << "\n  }"
             << (i + 1 < qs.size() ? "," : "") << "\n";
      }
      out << " ],\n \"requestsRefused\": [\n";
      const auto  odd   = oddBodies();
      bool        first = true;
      for (const auto& o : odd)
      {
         if (o.as)
            continue;
         out << (first ? "" : ",\n") << "  {\"name\": " << str(o.name)
             << ", \"bytes\": " << str(hex(o.bytes)) << "}";
         first = false;
      }
      out << "\n ],\n \"requestsTakenAs\": [\n";
      first = true;
      for (const auto& o : odd)
      {
         if (!o.as)
            continue;
         out << (first ? "" : ",\n") << "  {\"name\": " << str(o.name)
             << ", \"bytes\": " << str(hex(o.bytes)) << ", \"id\": " << str(hex(o.as->id))
             << ", \"block\": " << number(o.as->block) << ", \"have\": " << hash(o.as->have)
             << "}";
         first = false;
      }
      out << "\n ],\n \"answers\": [\n";
      const auto as = answers();
      for (std::size_t i = 0; i < as.size(); ++i)
      {
         const auto& c      = as[i];
         const auto  answer = answerOf(c);
         out << "  {\n   \"name\": " << str(c.name) << ",\n   \"outcome\": " << str(c.outcome)
             << ",\n   \"block\": ";
         if (c.block)
            out << "{\"number\": " << c.block->number << ", \"id\": " << str(hex(c.block->id))
                << "}";
         else
            out << "null";
         out << ",\n   \"final\": " << (c.final ? (*c.final ? "true" : "false") : "null")
             << ",\n   \"proof\": " << (c.proof ? str(hex(joined().packed)) : "null");
         if (c.proof)
            out << ",\n   \"proofOf\": " << str(joinedName) << ",\n   \"transactionId\": "
                << str(hex(joined().transactionId));
         out << ",\n   \"packed\": " << str(hex(psio::to_pssz(answer)))
             << ",\n   \"json\": " << jsonOf(answer) << "\n  }" << (i + 1 < as.size() ? "," : "")
             << "\n";
      }
      out << " ]\n}\n";
      return out.str();
   }

   const psio::json_value& member(const psio::json_value& object, const char* name)
   {
      const auto* found = object.find(name);
      REQUIRE(found != nullptr);
      return *found;
   }
   std::optional<std::uint32_t> numberOrNull(const psio::json_value& v)
   {
      if (!v.as_number())
         return std::nullopt;
      const auto n = v.as_number()->as_uint64();
      REQUIRE((n.has_value() && *n <= 0xffffffffu));
      return static_cast<std::uint32_t>(*n);
   }
   std::optional<Checksum256> hashOrNull(const psio::json_value& v)
   {
      if (!v.as_string())
         return std::nullopt;
      return checksum(*v.as_string());
   }
   TxProofQuery queryIn(const psio::json_value& entry)
   {
      return {.id    = checksum(*member(entry, "id").as_string()),
              .block = numberOrNull(member(entry, "block")),
              .have  = hashOrNull(member(entry, "have"))};
   }
}  // namespace

TEST_CASE("The request of /tx_proof is packed as written out by hand", "[tx-proof-vectors]")
{
   for (const auto& c : queries())
   {
      INFO(c.name);
      const auto packed = psio::to_pssz(c.query);
      CHECK(hex(packed) == hex(queryByHand(c.query)));
      REQUIRE(psio::validate_pssz<TxProofQuery>(packed).ok());
      CHECK(sameQuery(psio::from_pssz<TxProofQuery>(psio::trusted{packed}), c.query));
   }
   // The four forms: 33, 38, 71 and 67 bytes
   CHECK(queryByHand({.id = theId}).size() == 33);
   CHECK(queryByHand({.id = theId, .block = 1}).size() == 38);
   CHECK(queryByHand({.id = theId, .block = 1, .have = theHave}).size() == 71);
   CHECK(queryByHand({.id = theId, .have = theHave}).size() == 67);
}

TEST_CASE("A body of /tx_proof that is not the packing is refused, or read as said",
          "[tx-proof-vectors]")
{
   std::size_t refused = 0, taken = 0;
   for (const auto& o : oddBodies())
   {
      INFO(o.name << ": " << hex(o.bytes));
      // (what RTransact.cpp asks of the body before it reads it)
      const bool ok = psio::validate_pssz<TxProofQuery>(o.bytes).ok();
      CHECK(ok == o.as.has_value());
      if (ok && o.as)
      {
         CHECK(sameQuery(psio::from_pssz<TxProofQuery>(psio::trusted{o.bytes}), *o.as));
         ++taken;
      }
      else
         ++refused;
   }
   CHECK(refused == 22);
   CHECK(taken == 2);
}

TEST_CASE("The answer of /tx_proof is packed as written out by hand", "[tx-proof-vectors]")
{
   std::size_t withProof = 0;
   for (const auto& c : answers())
   {
      INFO(c.name);
      const auto answer = answerOf(c);
      const auto packed = psio::to_pssz(answer);
      const auto byHand = answerByHand(
          c.outcome, c.block, c.final, c.proof ? std::optional{joined().packed} : std::nullopt);
      CHECK(hex(packed) == hex(byHand));
      REQUIRE(psio::validate_pssz<TxProofAnswer>(packed).ok());
      CHECK(psio::from_pssz<TxProofAnswer>(packed) == answer);
      // The same answer as JSON reads back as itself, by the reader of
      // the form the node writes (psio::ijson: hashes and bytes are hex
      // strings). The plain reader (psio::json) reads a hash from the
      // same text and does not read a proof: there bytes are a list of
      // numbers.
      {
         const auto    text = jsonOf(answer);
         TxProofAnswer back;
         REQUIRE(psio::decode_json_checked(psio::ijson{}, std::span<const char>{text}, back).ok());
         CHECK(back == answer);
         TxProofAnswer plain;
         const bool    read =
             psio::decode_json_checked(psio::json{}, std::span<const char>{text}, plain).ok();
         CHECK(read == !answer.proof);
         if (read)
            CHECK(plain == answer);
      }
      if (c.proof)
      {
         ++withProof;
         // The record inside is the bytes of inclusion-proof.json, and
         // proves its transaction in the block the answer names
         REQUIRE(answer.proof.has_value());
         CHECK(hex(psio::to_pssz(*answer.proof)) == hex(joined().packed));
         REQUIRE(c.block.has_value());
         CHECK(SystemService::checkInclusionProof(joined().transactionId, *answer.proof,
                                                  c.block->id));
         CHECK(!SystemService::checkInclusionProof(joined().transactionId, *answer.proof, theHave));
      }
   }
   CHECK(withProof == 2);
}

TEST_CASE("The node writes hashes and bytes in JSON as upper-case hex", "[tx-proof-vectors]")
{
   const auto as = answers();
   const auto text = jsonOf(answerOf(as[0]));
   // By hand: the block's id as the answer's JSON has it
   std::string upper = hex(joined().blockId);
   for (auto& c : upper)
      if (c >= 'a' && c <= 'f')
         c = static_cast<char>(c - 'a' + 'A');
   CHECK(text.find("\"id\":\"" + upper + "\"") != std::string::npos);
   CHECK(text.find(hex(joined().blockId)) == std::string::npos);
   CHECK(text.starts_with("{\"outcome\":\"proof\",\"block\":{\"number\":" +
                          std::to_string(joined().blockNum) + ",\"id\":\""));
   CHECK(text.find("\"final\":false,\"proof\":{\"place\":") != std::string::npos);
   // An answer without the later members writes them as null
   CHECK(jsonOf(answerOf(as[7])) ==
         "{\"outcome\":\"unknown\",\"block\":null,\"final\":null,\"proof\":null}");
}

// PUSH-LEVELS.md, "The case of hex in the JSON": in a push reply the
// block's id is text the service made (lower-case), the proof's members
// are written by psio (upper-case)
TEST_CASE("A push reply's JSON has the block's id in lower case and the proof's hex in upper",
          "[tx-proof-vectors]")
{
   using SystemService::PushBlock;
   using SystemService::PushReply;
   const auto  proof = psio::from_pssz<InclusionProof>(joined().packed);
   const auto  lower = hex(joined().blockId);
   std::string upperHash = hex(proof.proofHash);
   for (auto& c : upperHash)
      if (c >= 'a' && c <= 'f')
         c = static_cast<char>(c - 'a' + 'A');
   // (a hash with no letter in it would show nothing)
   REQUIRE(upperHash != hex(proof.proofHash));
   REQUIRE(lower.find_first_of("abcdef") != std::string::npos);
   PushReply reply{.level   = "block",
                   .outcome = "ok",
                   .id      = hex(joined().transactionId),
                   .block   = PushBlock{joined().blockNum, lower},
                   .proof   = proof};
   std::vector<char> bytes;
   psio::to_ijson(reply, bytes);
   const std::string text{bytes.begin(), bytes.end()};
   INFO(text);
   CHECK(text.find("\"id\":\"" + hex(joined().transactionId) + "\"") != std::string::npos);
   CHECK(text.find("\"block\":{\"number\":" + std::to_string(joined().blockNum) + ",\"id\":\"" +
                   lower + "\"}") != std::string::npos);
   CHECK(text.find("\"proofHash\":\"" + upperHash + "\"") != std::string::npos);
   CHECK(text.find("\"proofHash\":\"" + hex(proof.proofHash) + "\"") == std::string::npos);
}

// The native program reads, and with the variable writes, the tree's file
// (packages/system/Transact/test/tx-proof-vectors.json). The wasm program
// reads and writes the build's copy of it,
// psibase-common-tests-vectors/tx-proof-vectors.json in the build directory.
// To make the tree's file again where only the wasm program is built: in the
// build directory, run the tester on psibase-common-tests.wasm with
// PSIBASE_WRITE_TX_PROOF_VECTORS=1 in its environment, and copy that file
// over the tree's. (A configure of the build puts the tree's file over the
// copy again.)
TEST_CASE("The vector file of /tx_proof is what this test writes, and reads back",
          "[tx-proof-vectors]")
{
   const std::string path = PSIBASE_TX_PROOF_VECTORS;
   const auto        text = vectorsText();
   if (std::getenv("PSIBASE_WRITE_TX_PROOF_VECTORS"))
   {
      std::ofstream out(path, std::ios::binary);
      out << text;
   }
   std::ifstream in(path, std::ios::binary);
   REQUIRE(in.good());
   const std::string file{std::istreambuf_iterator<char>(in), {}};
   CHECK(file == text);

   // Read back as a reader would: from the file's bytes and values alone
   const auto all = psio::from_json<psio::json_value>(file);
   std::size_t count = 0;
   for (const auto& entry : *member(all, "requests").as_array())
   {
      INFO(*member(entry, "name").as_string());
      const auto packed = unhex(*member(entry, "packed").as_string());
      REQUIRE(psio::validate_pssz<TxProofQuery>(packed).ok());
      CHECK(sameQuery(psio::from_pssz<TxProofQuery>(psio::trusted{packed}), queryIn(entry)));
      CHECK(hex(queryByHand(queryIn(entry))) == hex(packed));
      ++count;
   }
   CHECK(count == 6);
   count = 0;
   for (const auto& entry : *member(all, "requestsRefused").as_array())
   {
      INFO(*member(entry, "name").as_string());
      CHECK(!psio::validate_pssz<TxProofQuery>(unhex(*member(entry, "bytes").as_string())).ok());
      ++count;
   }
   CHECK(count == 22);
   count = 0;
   for (const auto& entry : *member(all, "requestsTakenAs").as_array())
   {
      INFO(*member(entry, "name").as_string());
      const auto bytes = unhex(*member(entry, "bytes").as_string());
      REQUIRE(psio::validate_pssz<TxProofQuery>(bytes).ok());
      CHECK(sameQuery(psio::from_pssz<TxProofQuery>(psio::trusted{bytes}), queryIn(entry)));
      ++count;
   }
   CHECK(count == 2);
   count = 0;
   std::vector<std::string> outcomes;
   for (const auto& entry : *member(all, "answers").as_array())
   {
      INFO(*member(entry, "name").as_string());
      const auto packed = unhex(*member(entry, "packed").as_string());
      REQUIRE(psio::validate_pssz<TxProofAnswer>(packed).ok());
      const auto answer = psio::from_pssz<TxProofAnswer>(packed);
      CHECK(answer.outcome == *member(entry, "outcome").as_string());
      outcomes.push_back(answer.outcome);
      const auto& block = member(entry, "block");
      if (block.find("number"))
      {
         REQUIRE(answer.block.has_value());
         CHECK(std::optional{answer.block->number} == numberOrNull(member(block, "number")));
         CHECK(answer.block->id == checksum(*member(block, "id").as_string()));
      }
      else
         CHECK(!answer.block.has_value());
      const auto& final = member(entry, "final");
      if (final.as_bool())
         CHECK(answer.final == std::optional{*final.as_bool()});
      else
         CHECK(!answer.final.has_value());
      const auto& proof = member(entry, "proof");
      std::optional<Bytes> proofBytes;
      if (proof.as_string())
      {
         proofBytes = unhex(*proof.as_string());
         REQUIRE(answer.proof.has_value());
         CHECK(hex(psio::to_pssz(*answer.proof)) == *proof.as_string());
         CHECK(SystemService::checkInclusionProof(
             checksum(*member(entry, "transactionId").as_string()), *answer.proof,
             answer.block.value().id));
      }
      else
         CHECK(!answer.proof.has_value());
      CHECK(hex(answerByHand(answer.outcome, answer.block, answer.final, proofBytes)) ==
            hex(packed));
      ++count;
   }
   CHECK(count == 9);
   CHECK(outcomes == std::vector<std::string>{"proof", "proof", "unchanged", "unchanged",
                                              "no_proof", "no_proof", "over_limit", "unknown",
                                              "not_held"});
}
