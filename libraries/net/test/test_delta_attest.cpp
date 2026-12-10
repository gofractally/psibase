// The two messages between producers that attest a delta set
// (doc/consensus/delta-set-attestation.md, sections 3 and 9): `messages`
// of doc/consensus/vectors/delta-attest.json, which the Rust node makes
// (rust/node/psinode-net/tests/delta_attest_vectors.rs). The forms only:
// no node sends or takes them yet.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/message_serializer.hpp>

#include <rapidjson/document.h>

#include <fstream>

#include <catch2/catch_all.hpp>

using namespace psibase::net;
using namespace psibase;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_DELTA_ATTEST_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   std::vector<char> unhex(const rapidjson::Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   Checksum256 checksum(const rapidjson::Value& v)
   {
      auto        bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   template <typename Msg>
   std::vector<char> frame(const Msg& msg)
   {
      return message_serializer<int>::serialize_unsigned_message(msg);
   }

   template <typename Msg>
   Msg unframe(const std::vector<char>& bytes)
   {
      REQUIRE(!bytes.empty());
      REQUIRE(static_cast<unsigned>(bytes[0]) == Msg::type);
      auto body = std::span<const char>{bytes}.subspan(1);
      REQUIRE(psio::validate_pssz<Msg>(body).ok());
      return psio::from_pssz<Msg>(body);
   }
}  // namespace

TEST_CASE("delta attest: DeltaCommitMessage, the vector", "[delta-attest]")
{
   auto        doc    = loadVectors();
   const auto  bytes  = unhex(doc["messages"]["deltaCommit"]);
   const auto  packed = unhex(doc["commit"]["packed"]);
   const auto  commit = psio::from_pssz<DeltaCommit>(std::span<const char>{packed});
   const auto& c      = doc["commit"];

   CHECK(DeltaCommitMessage::type == 48);
   // The type, then the PSSZ of {commit}
   CHECK(frame(DeltaCommitMessage{commit}) == bytes);
   auto msg = unframe<DeltaCommitMessage>(bytes);
   CHECK(msg.commit == commit);
   CHECK(msg.commit.producer == AccountNumber{c["producer"].GetString()});
   CHECK(msg.commit.through == c["through"].GetUint());
   CHECK(msg.commit.commit == checksum(c["hash"]));
   CHECK(msg.commit.proof == unhex(c["proof"]));
   CHECK(frame(msg) == bytes);
   // The frame ends with the commit as a block carries it
   REQUIRE(bytes.size() > packed.size());
   CHECK(std::equal(packed.begin(), packed.end(), bytes.end() - packed.size()));
   // As it is logged
   CHECK(msg.to_string() == std::string("delta commit: producer=") + c["producer"].GetString() +
                                " through=" + std::to_string(c["through"].GetUint()) +
                                " commit=" + loggers::to_string(checksum(c["hash"])));
}

TEST_CASE("delta attest: DeltaRevealMessage, the vector", "[delta-attest]")
{
   auto        doc   = loadVectors();
   const auto  bytes = unhex(doc["messages"]["deltaReveal"]);
   const auto& c     = doc["commit"];
   const auto  set   = checksum(c["set"]);

   CHECK(DeltaRevealMessage::type == 49);
   CHECK(frame(DeltaRevealMessage{c["through"].GetUint(), set}) == bytes);
   auto msg = unframe<DeltaRevealMessage>(bytes);
   CHECK(msg.through == c["through"].GetUint());
   CHECK(msg.id == set);
   CHECK(frame(msg) == bytes);
   // The frame ends with the 36 bytes of a DeltaSetRef: the checkpoint and
   // the id name the same set in a header
   const auto ref = unhex(doc["deltaSetRef"]);
   REQUIRE(bytes.size() > ref.size());
   CHECK(std::equal(ref.begin(), ref.end(), bytes.end() - ref.size()));
   CHECK(msg.to_string() == "delta reveal: through=" + std::to_string(c["through"].GetUint()) +
                                " id=" + loggers::to_string(set));
}

// Neither message is one a node takes yet: the list of messages a node
// reads has no type 48 or 49, so a frame of either is dropped as any
// frame of a type the node does not know (routing_base::recv)
TEST_CASE("delta attest: the two types are no other message's", "[delta-attest]")
{
   // (blocknet's own, the consensus algorithms' and the routing's types
   // are checked for uniqueness where a node is made; these two are not
   // in a node's list, so they are held apart here)
   for (unsigned type : {unsigned{DeltaCommitMessage::type}, unsigned{DeltaRevealMessage::type}})
   {
      CHECK(type != BlockMessage::type);
      CHECK(type != BlockPartsMessage::type);
      CHECK(type != BlockHeaderMessage::type);
      CHECK(type != StateChecksumMessage::type);
      CHECK(type < 128);
   }
   CHECK(DeltaCommitMessage::type != DeltaRevealMessage::type);
}
