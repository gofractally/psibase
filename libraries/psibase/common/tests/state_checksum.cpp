// What producers sign for a state (doc/consensus/state-deltas.md,
// section 6a; doc/consensus/header-v2.md, section 10): the vectors of
// doc/consensus/vectors/state-checksum.json, which the Rust node makes
// and reads (rust/node/psinode-native/tests/index_vectors.rs). Each is a
// checksum's members, its packed bytes and the 36 bytes a producer signs.

#include <psibase/KvMerkle.hpp>
#include <psibase/SnapshotHeader.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>
#include <fstream>
#include <psio/pssz.hpp>
#include <string>
#include <vector>

using namespace psibase;
using psibase::snapshot::EventsRoots;
using psibase::snapshot::StateChecksum;
using psibase::snapshot::StateSignatureInfo;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_STATE_CHECKSUM_VECTORS, std::ios::binary};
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

   // The checksum a case's members say
   StateChecksum made(const rapidjson::Value& c)
   {
      StateChecksum result{.serviceRoot = checksum(c["serviceRoot"]),
                           .nativeRoot  = checksum(c["nativeRoot"])};
      const auto stateRoot = unhex(c["stateRoot"]);
      REQUIRE(stateRoot.size() == result.stateRoot.size());
      std::memcpy(result.stateRoot.data(), stateRoot.data(), stateRoot.size());
      if (!c["eventsRoots"].IsNull())
         result.eventsRoots = EventsRoots{checksum(c["eventsRoots"]["events1"]),
                                          checksum(c["eventsRoots"]["events2"]),
                                          checksum(c["eventsRoots"]["events3"])};
      if (!c["headDelta"].IsNull())
         result.headDelta =
             StateDeltaRef{checksum(c["headDelta"]["id"]), c["headDelta"]["size"].GetUint64()};
      return result;
   }
}  // namespace

TEST_CASE("state checksum: the vectors", "[state-checksum][snapshot]")
{
   auto        doc     = loadVectors();
   const auto& vectors = doc["vectors"];
   REQUIRE(vectors.Size() == 8);
   // how many of each form: [eventsRoots there][headDelta there]
   std::size_t forms[2][2] = {};
   for (const auto& c : vectors.GetArray())
   {
      INFO("case " << c["name"].GetString());
      const auto packed    = unhex(c["packed"]);
      const auto signedFor = unhex(c["signed"]);
      CHECK(packed.size() == c["size"].GetUint());

      // Made from its members, it packs to the bytes
      const auto checksumOf = made(c);
      CHECK(psio::to_pssz(checksumOf) == packed);
      CHECK(checksumOf.isCanonical());
      // and the bytes are read back as the members
      REQUIRE(psio::validate_pssz<StateChecksum>(std::span<const char>{packed}).ok());
      const auto read = psio::from_pssz<StateChecksum>(std::span<const char>{packed});
      CHECK(read == checksumOf);
      CHECK(read.eventsRoots.has_value() == !c["eventsRoots"].IsNull());
      CHECK(read.headDelta.has_value() == !c["headDelta"].IsNull());
      CHECK(read.isCanonical());
      ++forms[read.eventsRoots.has_value()][read.headDelta.has_value()];

      // eventsRoots is absent exactly when the three databases have no row
      {
         const auto& rows = c["eventsRows"];
         REQUIRE(rows.Size() == 3);
         const bool any = rows[0].GetUint64() || rows[1].GetUint64() || rows[2].GetUint64();
         CHECK(read.eventsRoots.has_value() == any);
      }

      // The four sizes (section 6a, 5)
      const std::size_t size =
          85 + (read.eventsRoots ? 97 : 0) + (read.headDelta ? 42 : 0) -
          (read.eventsRoots && read.headDelta ? 1 : 0);
      CHECK(packed.size() == size);

      // What a producer signs: 00 ce a8 43, then sha256 of the packed
      // checksum. Both members are under the signature.
      REQUIRE(signedFor.size() == 36);
      const StateSignatureInfo   info{checksumOf};
      const std::span<const char> preimage = info;
      CHECK(std::vector<char>(preimage.begin(), preimage.end()) == signedFor);
      {
         std::vector<char> byHand{'\x00', '\xce', '\xa8', '\x43'};
         auto              hash = sha256(packed.data(), packed.size());
         byHand.insert(byHand.end(), hash.begin(), hash.end());
         CHECK(byHand == signedFor);
      }
      if (read.headDelta)
      {
         // Another delta of the head is another checksum, and no
         // signature of this one is one of it
         auto other = checksumOf;
         other.headDelta->size += 1;
         const StateSignatureInfo    otherInfo{other};
         const std::span<const char> otherPreimage = otherInfo;
         CHECK(other != checksumOf);
         CHECK(std::vector<char>(otherPreimage.begin(), otherPreimage.end()) != signedFor);
         other = checksumOf;
         other.headDelta.reset();
         CHECK(other != checksumOf);
         CHECK(psio::to_pssz(other) != packed);
      }
   }
   // Each of the four forms is there: one without either member, one with
   // headDelta alone, three with eventsRoots alone and three with both
   // (the text of section 6a says two of each)
   CHECK(forms[0][0] == 1);
   CHECK(forms[0][1] == 1);
   CHECK(forms[1][0] == 3);
   CHECK(forms[1][1] == 3);
}

// A checksum has one form: eventsRoots is not there with the roots of
// three databases that have no row
TEST_CASE("state checksum: the form that is refused", "[state-checksum][snapshot]")
{
   auto        doc     = loadVectors();
   const auto& refused = doc["refused"];
   REQUIRE(refused.Size() == 1);
   // The root of a database without a row
   const Checksum256 empty = KvMerkle{}.root();
   CHECK(empty == Checksum256{});
   for (const auto& c : refused.GetArray())
   {
      INFO("refused: " << c["name"].GetString());
      const auto packed = unhex(c["packed"]);
      // The bytes are those of a checksum, and it is not in its one form
      REQUIRE(psio::validate_pssz<StateChecksum>(std::span<const char>{packed}).ok());
      const auto read = psio::from_pssz<StateChecksum>(std::span<const char>{packed});
      REQUIRE(read.eventsRoots.has_value());
      CHECK(*read.eventsRoots == EventsRoots{empty, empty, empty});
      CHECK(!read.isCanonical());
      // Without the member it is the checksum of that state
      auto one = read;
      one.eventsRoots.reset();
      CHECK(one.isCanonical());
      CHECK(psio::to_pssz(one) != packed);
   }
   // One database with a row is enough for the member to be there
   {
      StateChecksum some{};
      some.eventsRoots.emplace();
      CHECK(!some.isCanonical());
      some.eventsRoots->events2[0] = 1;
      CHECK(some.isCanonical());
   }
}
