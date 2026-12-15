// The shared peer and consensus vectors, doc/consensus/vectors/peer-messages.json:
// frames a C++ psinode sent, one of each message type, what was signed in
// them, a block signature, a state signature and an irreversibility proof;
// and the shared consensus record file, consensus-record.bin beside it,
// which the Rust node wrote and ConsensusRecordStore reads here.
//
// The Rust node's tests read the same file
// (rust/node/psinode-net/tests/golden.rs), so the two nodes are held to the
// same bytes: neither can change a format alone. The format of the file and
// the rule for changing it are in doc/consensus/vectors/README.md.
//
// Everything here goes through the message types and the helpers the node
// itself uses: psio::from_pssz of the real structs, to_string(),
// message_serializer::serialize_unsigned_message, BlockInfo,
// BlockSignatureInfo and StateSignatureInfo. Two things are the test's own:
//
// * the dispatch table (which struct a type byte means). The node's is
//   routing_base::recv over the message lists of its consensus and routing
//   layers, which exist only inside a whole node. The list below is the same
//   one, written out.
// * the four messages of the x-peers service (types 64 to 67), which are
//   private to packages/local/XPeers/src/XPeers.cpp. They are declared again
//   below, member for member.
#include <psibase/ConsensusRecord.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/SnapshotThreshold.hpp>
#include <psibase/bft.hpp>
#include <psibase/block.hpp>
#include <psibase/blocknet.hpp>
#include <psibase/cft.hpp>
#include <psibase/crypto.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/routing_base.hpp>
#include <psibase/shortest_path_routing.hpp>

#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <psio/pssz.hpp>
#include <psio/to_hex.hpp>

#include <openssl/bn.h>
#include <openssl/ecdsa.h>
#include <openssl/evp.h>
#include <openssl/x509.h>

#include <catch2/catch_all.hpp>

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

using namespace psibase;
using namespace psibase::net;

namespace
{
   using json = psio::json_value;

   // ---- the x-peers service's messages (XPeers.cpp) -----------------------

   struct IdMessage
   {
      static const std::uint8_t type = 64;
      std::uint64_t             nodeId;
      std::int32_t              connectionId;
      PSIO_REFLECT(IdMessage, nodeId, connectionId)
   };
   struct DuplicateConnectionMessage
   {
      static const std::uint8_t type = 65;
      std::int32_t              connectionId;
      bool                      secure;
      PSIO_REFLECT(DuplicateConnectionMessage, connectionId, secure)
   };
   struct HostnamesMessage
   {
      static const std::uint8_t type = 66;
      std::vector<std::string>  hosts;
      PSIO_REFLECT(HostnamesMessage, hosts)
   };
   struct CheckDuplicatesMessage
   {
      static const std::uint8_t type = 67;
      PSIO_REFLECT(CheckDuplicatesMessage)
   };

   // ---- reading the file ---------------------------------------------------

   std::vector<json> readVectors(const std::string& path)
   {
      std::ifstream in(path);
      if (!in)
         throw std::runtime_error("cannot open " + path);
      std::stringstream text;
      text << in.rdbuf();
      auto        all   = psio::from_ijson<json>(text.str());
      const auto* items = all.as_array();
      if (!items)
         throw std::runtime_error(path + " is not a JSON array");
      return *items;
   }

   const std::vector<json>& vectors()
   {
      static const std::vector<json> result = []
      {
         const std::string path = PSIBASE_PEER_VECTORS;
         std::ifstream     in(path);
         if (!in)
            throw std::runtime_error("cannot open " + path);
         std::stringstream text;
         text << in.rdbuf();
         auto        all   = psio::from_ijson<json>(text.str());
         const auto* items = all.as_array();
         if (!items)
            throw std::runtime_error(path + " is not a JSON array");
         return *items;
      }();
      return result;
   }

   const json& member(const json& v, std::string_view key)
   {
      const json* found = v.find(key);
      if (!found)
         throw std::runtime_error("vector has no member " + std::string(key));
      return *found;
   }

   const std::string& text(const json& v, std::string_view key)
   {
      const std::string* found = member(v, key).as_string();
      if (!found)
         throw std::runtime_error("member " + std::string(key) + " is not text");
      return *found;
   }

   std::uint64_t number(const json& v, std::string_view key)
   {
      const auto* found = member(v, key).as_number();
      if (!found || !found->as_uint64())
         throw std::runtime_error("member " + std::string(key) + " is not an unsigned integer");
      return *found->as_uint64();
   }

   bool boolean(const json& v, std::string_view key)
   {
      const bool* found = member(v, key).as_bool();
      if (!found)
         throw std::runtime_error("member " + std::string(key) + " is not a boolean");
      return *found;
   }

   std::vector<char> bytes(const json& v, std::string_view key)
   {
      std::vector<char> result;
      if (!psio::from_hex(text(v, key), result))
         throw std::runtime_error("member " + std::string(key) + " is not hex");
      return result;
   }

   std::vector<json> ofKind(std::string_view kind)
   {
      std::vector<json> result;
      for (const auto& v : vectors())
         if (text(v, "kind") == kind)
            result.push_back(v);
      if (result.empty())
         throw std::runtime_error("no vector of kind " + std::string(kind));
      return result;
   }

   // Lower-case hex of any run of bytes
   std::string hex(const auto& data)
   {
      static const char digits[] = "0123456789abcdef";
      const auto*       begin    = reinterpret_cast<const unsigned char*>(std::data(data));
      std::string       result;
      result.reserve(2 * std::size(data));
      for (std::size_t i = 0; i < std::size(data); ++i)
      {
         result.push_back(digits[begin[i] >> 4]);
         result.push_back(digits[begin[i] & 15]);
      }
      return result;
   }

   Claim claimOf(const json& v)
   {
      return Claim{AccountNumber{text(v, "service")}, bytes(v, "rawData")};
   }

   // The captures predate the account codec change. The bytes covered by
   // their signatures cannot be regenerated. Match their exact numbers
   // (68523387ad), even when several now have the same empty debug text.
   // Constructed vectors continue to use the current codec.
   constexpr std::pair<std::string_view, AccountNumber> capturedAccounts[] = {
       {"a", AccountNumber{0x04981ee2fdb95b00ULL}},
       {"b", AccountNumber{0x050dbb934a4be400ULL}},
       {"c", AccountNumber{0x0583584396de6d00ULL}},
       {"d", AccountNumber{0x05f8f4f3e370f600ULL}},
       {"verify-k1", AccountNumber{0x0e700e814705fc00ULL}},
   };

   AccountNumber capturedNumber(std::string_view label)
   {
      for (const auto& [name, id] : capturedAccounts)
         if (name == label)
            return id;
      throw std::runtime_error("unknown account in capture: " + std::string(label));
   }

   std::string capturedLabel(AccountNumber number)
   {
      for (const auto& [name, id] : capturedAccounts)
         if (id == number)
            return std::string(name);
      throw std::runtime_error("unknown account number in capture: " +
                               std::to_string(number.value));
   }

   Claim capturedClaim(const json& v)
   {
      return Claim{capturedNumber(text(v, "service")), bytes(v, "rawData")};
   }

   // Only the account tokens in a capture's expected log are rendered by
   // today's formatter. The frame fields below still require exact IDs.
   std::string capturedLog(std::string log)
   {
      auto render = [&](std::size_t start, char delimiter)
      {
         auto label = std::string_view(log).substr(start);
         label      = label.substr(0, label.find(delimiter));
         log.replace(start, label.size(), capturedNumber(label).str());
      };
      if (log.starts_with("to "))
         render(3, ':');
      for (std::string_view prefix : {"seqno request: ", "route update: "})
         if (log.starts_with(prefix))
            render(prefix.size(), ' ');
      for (std::string_view field :
           {" leader=", " producer=", " follower=", " candidate=", " voter="})
         if (auto pos = log.find(field); pos != std::string::npos)
            render(pos + field.size(), ' ');
      return log;
   }

   enum class Origin
   {
      current,
      captured
   };

   using AccountText = std::string (*)(AccountNumber);

   // ---- the members of each message, as the file lists them ----------------
   //
   // Account names as text, bytes and checksums as lower-case hex, 64-bit
   // integers as decimal text.

   json num(std::uint64_t v)
   {
      return json{v};
   }
   json str(std::string v)
   {
      return json{std::move(v)};
   }
   json obj(json::object members)
   {
      return json{std::move(members)};
   }

   json fields(const Claim& claim, AccountText account)
   {
      return obj({{"service", str(account(claim.service))}, {"rawData", str(hex(claim.rawData))}});
   }

   json fields(const std::vector<ProducerConfirm>& confirms, AccountText account)
   {
      json::array result;
      for (const auto& c : confirms)
         result.push_back(
             obj({{"producer", str(account(c.producer))}, {"signature", str(hex(c.signature))}}));
      return json{std::move(result)};
   }

   json fields(const snapshot::StateSignature& s, AccountText account)
   {
      return obj({{"account", str(account(s.account))},
                  {"claim", fields(s.claim, account)},
                  {"rawData", str(hex(s.rawData))}});
   }

   json blockFields(const SignedBlock& signedBlock, AccountText account)
   {
      const auto& header = signedBlock.block.header;
      BlockInfo   info{header};
      return obj({{"blockId", str(hex(info.blockId))},
                  {"previous", str(hex(header.previous))},
                  {"blockNum", num(header.blockNum)},
                  {"producer", str(account(header.producer))},
                  {"term", num(header.term)},
                  {"commitNum", num(header.commitNum)},
                  {"transactions", num(signedBlock.block.transactions.size())},
                  {"signature", str(hex(signedBlock.signature))},
                  {"auxConsensusData", signedBlock.auxConsensusData
                                           ? str(hex(*signedBlock.auxConsensusData))
                                           : json{}}});
   }

   json fields(const InitMessage& m, AccountText)
   {
      return obj({{"version", num(m.version)}});
   }
   json fields(const RoutingEnvelope& m, AccountText account)
   {
      return obj({{"destination", str(account(m.destination))}, {"data", str(hex(m.data))}});
   }
   json fields(const RouteUpdateMessage& m, AccountText account)
   {
      return obj({{"producer", str(account(m.producer))},
                  {"seqno", num(m.seqno.value)},
                  {"metric", num(m.metric.value)},
                  {"router", str(std::to_string(m.router))}});
   }
   json fields(const RouteSeqnoRequest& m, AccountText account)
   {
      return obj({{"producer", str(account(m.producer))},
                  {"seqno", num(m.seqno.value)},
                  {"ttl", num(m.ttl)}});
   }
   json fields(const RequestRoutesMessage&, AccountText)
   {
      return obj({});
   }
   json fields(const RequestViewMessage&, AccountText)
   {
      return obj({});
   }
   json fields(const HelloRequest& m, AccountText)
   {
      return obj({{"id", str(hex(m.xid.id()))},
                  {"num", num(m.xid.num())},
                  {"committed", json{m.committed}}});
   }
   json fields(const BlockMessage& m, AccountText account)
   {
      return blockFields(m.block.unpack(), account);
   }
   json fields(const BlockHeaderMessage& m, AccountText account)
   {
      return blockFields(m.block.unpack(), account);
   }
   json fields(const ConfirmMessage& m, AccountText account)
   {
      return obj({{"term", num(m.term)},
                  {"follower_id", str(account(m.follower_id))},
                  {"head_num", num(m.head_num)},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const RequestVoteRequest& m, AccountText account)
   {
      return obj({{"term", num(m.term)},
                  {"candidate_id", str(account(m.candidate_id))},
                  {"last_log_index", num(m.last_log_index)},
                  {"last_log_term", num(m.last_log_term)},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const RequestVoteResponse& m, AccountText account)
   {
      return obj({{"term", num(m.term)},
                  {"candidate_id", str(account(m.candidate_id))},
                  {"voter_id", str(account(m.voter_id))},
                  {"vote_granted", json{m.vote_granted}},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const PrepareMessage& m, AccountText account)
   {
      return obj({{"block_id", str(hex(m.block_id))},
                  {"producer", str(account(m.producer))},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const LeaveMessage& m, AccountText account)
   {
      return obj({{"term", num(m.term)},
                  {"producer", str(account(m.producer))},
                  {"head", str(hex(m.head))},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const CommitMessage& m, AccountText account)
   {
      return obj({{"block_id", str(hex(m.block_id))},
                  {"producer", str(account(m.producer))},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const ViewChangeMessage& m, AccountText account)
   {
      return obj({{"term", num(m.term)},
                  {"producer", str(account(m.producer))},
                  {"signer", fields(m.signer, account)},
                  {"best_prepared", str(hex(m.best_prepared))},
                  {"best_prepared_term", num(m.best_prepared_term)},
                  {"prepares", fields(m.prepares, account)},
                  {"nextPrepares", m.nextPrepares ? fields(*m.nextPrepares, account) : json{}}});
   }
   // The two last members of a StateChecksum
   // (doc/consensus/state-deltas.md, section 6a), as a capture has them
   json eventsRootsOf(const snapshot::StateChecksum& checksum)
   {
      if (!checksum.eventsRoots)
         return json{};
      return obj({{"events1", str(hex(checksum.eventsRoots->events1))},
                  {"events2", str(hex(checksum.eventsRoots->events2))},
                  {"events3", str(hex(checksum.eventsRoots->events3))}});
   }
   json headDeltaOf(const snapshot::StateChecksum& checksum)
   {
      if (!checksum.headDelta)
         return json{};
      return obj({{"id", str(hex(checksum.headDelta->id))}, {"size", num(checksum.headDelta->size)}});
   }
   json fields(const StateChecksumMessage& m, AccountText account)
   {
      return obj({{"blockId", str(hex(m.blockId))},
                  {"serviceRoot", str(hex(m.state.serviceRoot))},
                  {"nativeRoot", str(hex(m.state.nativeRoot))},
                  {"eventsRoots", eventsRootsOf(m.state)},
                  {"headDelta", headDeltaOf(m.state)},
                  {"signature", fields(m.signature, account)}});
   }
   json fields(const SnapshotPartMessage& m, AccountText)
   {
      return obj({{"blockId", str(hex(m.blockId))},
                  {"db", num(static_cast<std::uint32_t>(m.db))},
                  {"lowKey", str(hex(m.lowKey))},
                  {"highKey", str(hex(m.highKey))},
                  {"rows", num(m.rows.size())}});
   }
   json fields(const SnapshotVerifyMessage& m, AccountText account)
   {
      json::array signatures;
      for (const auto& s : m.signatures)
         signatures.push_back(fields(s, account));
      return obj({{"blockId", str(hex(m.blockId))},
                  {"serviceRoot", str(hex(m.hash.serviceRoot))},
                  {"nativeRoot", str(hex(m.hash.nativeRoot))},
                  {"eventsRoots", eventsRootsOf(m.hash)},
                  {"headDelta", headDeltaOf(m.hash)},
                  {"signatures", json{std::move(signatures)}}});
   }
   json fields(const WasmProducerMessage& m, AccountText account)
   {
      return obj({{"data", str(hex(m.data))},
                  {"producer", str(account(m.producer))},
                  {"signer", fields(m.signer, account)}});
   }
   json fields(const IdMessage& m, AccountText)
   {
      return obj({{"nodeId", str(std::to_string(m.nodeId))},
                  {"connectionId", str(std::to_string(m.connectionId))}});
   }
   json fields(const DuplicateConnectionMessage& m, AccountText)
   {
      return obj({{"connectionId", str(std::to_string(m.connectionId))},
                  {"secure", json{m.secure}}});
   }
   json fields(const HostnamesMessage& m, AccountText)
   {
      json::array hosts;
      for (const auto& h : m.hosts)
         hosts.push_back(str(h));
      return obj({{"hosts", json{std::move(hosts)}}});
   }
   json fields(const CheckDuplicatesMessage&, AccountText)
   {
      return obj({});
   }
   // A signed message lists the members of the message it carries
   template <typename T>
   json fields(const SignedMessage<T>& m, AccountText account)
   {
      return fields(m.data.unpack(), account);
   }

   // ---- dispatch -----------------------------------------------------------

   template <typename... T>
   struct TypeList
   {
   };

   // What a node's native dispatch table holds: InitMessage, the routing
   // messages (shortest_path_routing.hpp) and the consensus messages
   // (blocknet.hpp, cft.hpp, bft.hpp).
   using NativeMessages = TypeList<InitMessage,
                                   RoutingEnvelope,
                                   RouteUpdateMessage,
                                   RouteSeqnoRequest,
                                   RequestRoutesMessage,
                                   HelloRequest,
                                   BlockMessage,
                                   ConfirmMessage,
                                   RequestVoteRequest,
                                   RequestVoteResponse,
                                   PrepareMessage,
                                   CommitMessage,
                                   ViewChangeMessage,
                                   RequestViewMessage,
                                   StateChecksumMessage,
                                   SnapshotPartMessage,
                                   BlockHeaderMessage,
                                   SnapshotVerifyMessage,
                                   WasmProducerMessage,
                                   LeaveMessage>;
   using ServiceMessages =
       TypeList<IdMessage, DuplicateConnectionMessage, HostnamesMessage, CheckDuplicatesMessage>;

#define VECTOR_MESSAGE_NAME(T) \
   constexpr const char* messageName(const T*) { return #T; }
   VECTOR_MESSAGE_NAME(InitMessage)
   VECTOR_MESSAGE_NAME(RoutingEnvelope)
   VECTOR_MESSAGE_NAME(RouteUpdateMessage)
   VECTOR_MESSAGE_NAME(RouteSeqnoRequest)
   VECTOR_MESSAGE_NAME(RequestRoutesMessage)
   VECTOR_MESSAGE_NAME(HelloRequest)
   VECTOR_MESSAGE_NAME(BlockMessage)
   VECTOR_MESSAGE_NAME(ConfirmMessage)
   VECTOR_MESSAGE_NAME(RequestVoteRequest)
   VECTOR_MESSAGE_NAME(RequestVoteResponse)
   VECTOR_MESSAGE_NAME(PrepareMessage)
   VECTOR_MESSAGE_NAME(CommitMessage)
   VECTOR_MESSAGE_NAME(ViewChangeMessage)
   VECTOR_MESSAGE_NAME(RequestViewMessage)
   VECTOR_MESSAGE_NAME(StateChecksumMessage)
   VECTOR_MESSAGE_NAME(SnapshotPartMessage)
   VECTOR_MESSAGE_NAME(BlockHeaderMessage)
   VECTOR_MESSAGE_NAME(SnapshotVerifyMessage)
   VECTOR_MESSAGE_NAME(WasmProducerMessage)
   VECTOR_MESSAGE_NAME(LeaveMessage)
   VECTOR_MESSAGE_NAME(IdMessage)
   VECTOR_MESSAGE_NAME(DuplicateConnectionMessage)
   VECTOR_MESSAGE_NAME(HostnamesMessage)
   VECTOR_MESSAGE_NAME(CheckDuplicatesMessage)
#undef VECTOR_MESSAGE_NAME

   // As routing_base::try_recv_impl: a message with a signer travels as a
   // SignedMessage
   template <typename T>
   using Wire = std::conditional_t<NeedsSignature<T>, SignedMessage<T>, T>;

   // Calls f(name, wire message) for the struct the frame's type byte names
   // in the list. False when the list has no such type.
   template <typename F, typename... T>
   bool dispatch(const std::vector<char>& frame, F&& f, TypeList<T...>*)
   {
      if (frame.empty())
         throw std::runtime_error("empty frame");
      const auto            key = static_cast<unsigned char>(frame[0]);
      std::span<const char> body(frame.data() + 1, frame.size() - 1);
      bool                  found = false;
      auto                  one   = [&]<typename M>(const M* tag)
      {
         if (key == static_cast<unsigned>(M::type))
         {
            found = true;
            f(messageName(tag), psio::from_pssz<Wire<M>>(body));
         }
      };
      (one(static_cast<const T*>(nullptr)), ...);
      return found;
   }

   // The node's serializer, with nothing of a node behind it: the functions
   // used here are static or use only the message.
   struct Serializer : message_serializer<Serializer>
   {
      // What RoutingEnvelope::to_string asks of its serializer
      // (routing_base::message_to_string(const std::vector<char>&))
      std::string message_to_string(const std::vector<char>& frame)
      {
         std::string result;
         dispatch(
             frame, [&](const char*, const auto& m) { result = message_to_string(m); },
             static_cast<NativeMessages*>(nullptr));
         return result;
      }
      // routing_base::message_to_string(const auto&)
      std::string message_to_string(const auto& msg)
      {
         if constexpr (requires { msg.to_string(); })
            return msg.to_string();
         else if constexpr (requires { msg.to_string(this); })
            return msg.to_string(this);
         else
            return "";
      }
   };

   // The type byte, then the PSSZ of the message: the node's own framing
   // for a native message, XPeers.cpp's serializeMessage for the service's
   // (the same bytes; the service's types are uint8_t and need no cast).
   template <typename M>
   std::vector<char> encode(const M& msg)
   {
      return Serializer::serialize_unsigned_message(msg);
   }

   // ---- signatures ---------------------------------------------------------
   //
   // What the verify-k1 service checks, natively: ECDSA over secp256k1 of
   // the SHA-256 of the data. The claim's rawData is the key's
   // SubjectPublicKeyInfo (DER); the signature is 64 bytes, r then s.

   struct Free
   {
      void operator()(EVP_PKEY* p) const { EVP_PKEY_free(p); }
      void operator()(EVP_MD_CTX* p) const { EVP_MD_CTX_free(p); }
      void operator()(ECDSA_SIG* p) const { ECDSA_SIG_free(p); }
   };

   bool verifyK1(const Claim&          claim,
                 std::span<const char> data,
                 std::span<const char> signature,
                 Origin                origin = Origin::current)
   {
      const auto verifier =
          origin == Origin::captured ? capturedNumber("verify-k1") : AccountNumber{"verify-k1"};
      if (claim.service != verifier)
         throw std::runtime_error("not a verify-k1 claim");
      if (signature.size() != 64)
         throw std::runtime_error("not a 64-byte signature");
      auto* keyPtr = reinterpret_cast<const unsigned char*>(claim.rawData.data());
      std::unique_ptr<EVP_PKEY, Free> key(
          d2i_PUBKEY(nullptr, &keyPtr, static_cast<long>(claim.rawData.size())));
      if (!key)
         throw std::runtime_error("the claim is not a public key");
      auto* sigPtr = reinterpret_cast<const unsigned char*>(signature.data());
      std::unique_ptr<ECDSA_SIG, Free> sig(ECDSA_SIG_new());
      BIGNUM*                          r = BN_bin2bn(sigPtr, 32, nullptr);
      BIGNUM*                          s = BN_bin2bn(sigPtr + 32, 32, nullptr);
      if (!sig || !r || !s || !ECDSA_SIG_set0(sig.get(), r, s))
         throw std::runtime_error("cannot build the signature");
      unsigned char* der    = nullptr;
      int            derLen = i2d_ECDSA_SIG(sig.get(), &der);
      if (derLen <= 0)
         throw std::runtime_error("cannot encode the signature");
      std::unique_ptr<EVP_MD_CTX, Free> ctx(EVP_MD_CTX_new());
      int                               ok = -1;
      if (ctx && EVP_DigestVerifyInit(ctx.get(), nullptr, EVP_sha256(), nullptr, key.get()) == 1)
         ok = EVP_DigestVerify(ctx.get(), der, static_cast<std::size_t>(derLen),
                               reinterpret_cast<const unsigned char*>(data.data()), data.size());
      OPENSSL_free(der);
      return ok == 1;
   }

   // ---- what is checked of a frame -----------------------------------------

   struct Seen
   {
      std::string       message;
      unsigned          type = 0;
      std::vector<char> encoded;
      std::string       log;
      json              members;
      bool              isSigned = false;
      // Of a signed message only
      std::vector<char> carried;    // the type byte and `data` as carried
      std::vector<char> packed;     // the type byte and the message packed again
      Claim             signer;
      std::vector<char> signature;
   };

   template <typename M>
   void describe(Seen& seen, const char* name, const M& wire, bool native, AccountText account)
   {
      seen.message = name;
      seen.type    = static_cast<unsigned>(M::type);
      seen.encoded = encode(wire);
      seen.log     = native ? Serializer{}.message_to_string(wire) : std::string{};
      seen.members = fields(wire, account);
   }

   template <typename T>
   void describeSigned(Seen& seen, const SignedMessage<T>& wire)
   {
      seen.isSigned = true;
      // What a receiver verifies (routing_base::verify_signature)
      seen.carried.push_back(static_cast<char>(T::type));
      seen.carried.insert(seen.carried.end(), wire.data.data(),
                          wire.data.data() + wire.data.size());
      // What a sender signs (message_serializer::sign_message)
      T msg         = wire.data.unpack();
      seen.packed   = Serializer::serialize_unsigned_message(msg);
      seen.signer   = msg.signer;
      seen.signature = wire.signature;
   }
   template <typename M>
   void describeSigned(Seen&, const M&)
   {
   }

   // Decodes a frame the way a node does: the content of a routing envelope
   // through the native table whatever its type; a frame off a socket by its
   // type (below 64 native, the rest the x-peers service's).
   Seen decode(const std::vector<char>& frame, bool enveloped, Origin origin = Origin::current)
   {
      AccountText account =
          origin == Origin::captured ? capturedLabel : [](AccountNumber id) { return id.str(); };
      Seen seen;
      bool found;
      if (enveloped || static_cast<unsigned char>(frame.at(0)) < 64)
      {
         found = dispatch(
             frame,
             [&](const char* name, const auto& wire)
             {
                describe(seen, name, wire, true, account);
                describeSigned(seen, wire);
             },
             static_cast<NativeMessages*>(nullptr));
      }
      else
      {
         found = dispatch(
             frame, [&](const char* name, const auto& wire)
             { describe(seen, name, wire, false, account); },
             static_cast<ServiceMessages*>(nullptr));
      }
      if (!found)
         throw std::runtime_error("no message has type " +
                                  std::to_string(static_cast<unsigned char>(frame.at(0))));
      return seen;
   }

   std::span<const char> span(const std::vector<char>& v)
   {
      return {v.data(), v.size()};
   }
}  // namespace

TEST_CASE("peer vectors: every vector has a known kind and its own name", "[vectors]")
{
   const std::set<std::string> kinds = {"frame",           "signed-preimage", "block-signature",
                                        "state-signature", "bft-proof",       "bft-proof-aggregate"};
   std::set<std::string>       names;
   for (const auto& v : vectors())
   {
      INFO(text(v, "name"));
      CHECK(kinds.contains(text(v, "kind")));
      CHECK(names.insert(text(v, "name")).second);
   }
   CHECK(names.size() >= 37);
}

TEST_CASE("peer vectors: frames decode, encode back and print as logged", "[vectors]")
{
   std::set<unsigned> nativeTypes;
   for (const auto& v : ofKind("frame"))
   {
      INFO(text(v, "name"));
      REQUIRE(text(v, "source").starts_with("captured"));
      auto frame     = bytes(v, "frame");
      bool enveloped = boolean(v, "enveloped");
      auto seen      = decode(frame, enveloped, Origin::captured);
      CHECK(seen.message == text(v, "message"));
      CHECK(seen.type == number(v, "type"));
      CHECK(seen.type == static_cast<unsigned char>(frame[0]));
      CHECK(hex(seen.encoded) == hex(frame));
      CHECK(seen.log == capturedLog(text(v, "log")));
      CHECK(psio::to_ijson(seen.members) == psio::to_ijson(member(v, "fields")));
      CHECK(seen.members == member(v, "fields"));
      CHECK(seen.isSigned == boolean(v, "signed"));
      if (seen.isSigned)
         CHECK(hex(seen.signature) == text(v, "signature"));
      else
         CHECK(v.find("signature") == nullptr);
      if (enveloped || seen.type < 64)
         nativeTypes.insert(seen.type);
   }
   // Every type of the native table has a frame, except the snapshot part
   // (the smallest captured is a megabyte).
   CHECK(nativeTypes == std::set<unsigned>{1, 3, 4, 5, 6, 32, 34, 35, 36, 37, 38, 39, 40, 41, 42,
                                           44, 45, 64});
}

TEST_CASE("peer vectors: what is signed is the type byte and the unsigned message", "[vectors]")
{
   std::set<unsigned> signedTypes;
   for (const auto& v : ofKind("signed-preimage"))
   {
      INFO(text(v, "name"));
      REQUIRE(text(v, "source").starts_with("captured"));
      auto frame    = bytes(v, "frame");
      auto preimage = bytes(v, "preimage");
      // A signed message is decoded through the native table, enveloped or
      // not (WasmProducerMessage has type 64).
      auto seen = decode(frame, true, Origin::captured);
      REQUIRE(seen.isSigned);
      CHECK(seen.message == text(v, "message"));
      CHECK(seen.type == number(v, "type"));
      CHECK(static_cast<unsigned char>(preimage.at(0)) == seen.type);
      // serialize_unsigned_message of the message, as sign_message calls it
      CHECK(hex(seen.packed) == hex(preimage));
      // the type byte and the data as carried, as verify_signature builds it
      CHECK(hex(seen.carried) == hex(preimage));
      CHECK(hex(sha256(preimage.data(), preimage.size())) == text(v, "sha256"));
      CHECK(seen.signer == capturedClaim(member(v, "signer")));
      CHECK(hex(seen.signature) == text(v, "signature"));
      CHECK(verifyK1(seen.signer, span(preimage), span(seen.signature), Origin::captured));
      auto other = preimage;
      other.at(1) ^= 1;
      CHECK(!verifyK1(seen.signer, span(other), span(seen.signature), Origin::captured));
      signedTypes.insert(seen.type);
   }
   // ConfirmMessage, RequestVoteRequest, RequestVoteResponse, PrepareMessage,
   // CommitMessage, ViewChangeMessage, WasmProducerMessage
   CHECK(signedTypes == std::set<unsigned>{35, 36, 37, 38, 39, 40, 64});
}

TEST_CASE("peer vectors: block signature preimage", "[vectors]")
{
   for (const auto& v : ofKind("block-signature"))
   {
      INFO(text(v, "name"));
      REQUIRE(text(v, "source").starts_with("captured"));
      auto packed = bytes(v, "header");
      auto header = psio::from_pssz<BlockHeader>(span(packed));
      std::vector<char> again;
      psio::to_pssz(header, again);
      CHECK(hex(again) == hex(packed));
      CHECK(header.blockNum == number(v, "blockNum"));
      CHECK(header.producer == capturedNumber(text(v, "producer")));
      BlockInfo info{header};
      CHECK(hex(info.blockId) == text(v, "blockId"));
      BlockSignatureInfo    signatureInfo{info};
      std::span<const char> preimage = signatureInfo;
      CHECK(hex(preimage) == text(v, "preimage"));
      CHECK(hex(preimage.subspan(0, 4)) == "00cea842");
      CHECK(hex(sha256(preimage.data(), preimage.size())) == text(v, "sha256"));
      auto signature = bytes(v, "signature");
      CHECK(verifyK1(capturedClaim(member(v, "signer")), preimage, span(signature),
                     Origin::captured));
   }
}

TEST_CASE("peer vectors: state signature preimage", "[vectors]")
{
   for (const auto& v : ofKind("state-signature"))
   {
      INFO(text(v, "name"));
      REQUIRE(text(v, "source").starts_with("captured"));
      auto frame = bytes(v, "frame");
      REQUIRE(static_cast<unsigned char>(frame.at(0)) == StateChecksumMessage::type);
      auto message =
          psio::from_pssz<StateChecksumMessage>(std::span<const char>(frame).subspan(1));
      CHECK(hex(message.blockId) == text(v, "blockId"));
      CHECK(hex(message.state.serviceRoot) == text(v, "serviceRoot"));
      CHECK(hex(message.state.nativeRoot) == text(v, "nativeRoot"));
      // The delta of the block the state is of is under the signature,
      // and this chain made no index request
      CHECK(eventsRootsOf(message.state) == member(v, "eventsRoots"));
      CHECK(headDeltaOf(message.state) == member(v, "headDelta"));
      CHECK(message.state.headDelta.has_value());
      CHECK(message.state.isCanonical());
      std::vector<char> packed;
      psio::to_pssz(message.state, packed);
      CHECK(hex(packed) == text(v, "state"));
      CHECK(hex(sha256(message.state)) == text(v, "stateSha256"));
      snapshot::StateSignatureInfo signatureInfo{message.state};
      std::span<const char>        preimage = signatureInfo;
      CHECK(hex(preimage) == text(v, "preimage"));
      CHECK(hex(preimage.subspan(0, 4)) == "00cea843");
      CHECK(hex(sha256(preimage.data(), preimage.size())) == text(v, "sha256"));
      CHECK(message.signature.account == capturedNumber(text(v, "account")));
      CHECK(message.signature.claim == capturedClaim(member(v, "signer")));
      CHECK(hex(message.signature.rawData) == text(v, "signature"));
      CHECK(verifyK1(message.signature.claim, preimage, span(message.signature.rawData),
                     Origin::captured));
   }
}

// As basic_bft_consensus::verifyMsig<CommitMessage> (bft.hpp): the commits
// are ordered by producer, and each signature is over
// serialize_unsigned_message(CommitMessage{id, producer, claim}), the
// message rebuilt from the id of the block and the producer's claim.
TEST_CASE("peer vectors: irreversibility proof", "[vectors]")
{
   for (const auto& v : ofKind("bft-proof"))
   {
      INFO(text(v, "name"));
      REQUIRE(text(v, "source").starts_with("captured"));
      auto aux   = bytes(v, "auxConsensusData");
      auto proof = psio::from_pssz<BlockConfirm>(span(aux));
      std::vector<char> again;
      psio::to_pssz(proof, again);
      CHECK(hex(again) == hex(aux));
      CHECK(proof.blockNum == number(v, "blockNum"));
      auto      packed = bytes(v, "header");
      BlockInfo info{psio::from_pssz<BlockHeader>(span(packed))};
      CHECK(info.header.blockNum == proof.blockNum);
      CHECK(hex(info.blockId) == text(v, "blockId"));
      const Checksum256& id = info.blockId;

      auto check = [&](const std::vector<ProducerConfirm>& confirms, const json& expected)
      {
         const auto* items = expected.as_array();
         REQUIRE(items);
         REQUIRE(items->size() == confirms.size());
         AccountNumber prevAccount{};
         for (std::size_t i = 0; i < confirms.size(); ++i)
         {
            const auto& [prod, sig] = confirms[i];
            const auto& item        = (*items)[i];
            INFO("commit by " << prod.value);
            CHECK(prevAccount < prod);
            prevAccount = prod;
            CHECK(prod == capturedNumber(text(item, "producer")));
            CHECK(hex(sig) == text(item, "signature"));
            Claim         claim = capturedClaim(member(item, "signer"));
            CommitMessage originalMsg{id, prod, claim};
            auto          msg = Serializer::serialize_unsigned_message(originalMsg);
            CHECK(hex(msg) == text(item, "preimage"));
            CHECK(static_cast<unsigned char>(msg.at(0)) == CommitMessage::type);
            CHECK(hex(sha256(msg.data(), msg.size())) == text(item, "sha256"));
            CHECK(verifyK1(claim, span(msg), span(sig), Origin::captured));
         }
      };
      CHECK(!proof.commits.empty());
      check(proof.commits, member(v, "commits"));
      if (proof.nextCommits)
         check(*proof.nextCommits, member(v, "nextCommits"));
      else
         CHECK(member(v, "nextCommits").is_null());
   }
}

// An irreversibility proof by one aggregated signature
// (gofractally/psibase#2399): a bitmap over the producers in ascending order
// of their account numbers (the value, not the text of the name), and the sum of the signatures that the producers named each
// made, with their finality keys, of the SHA-256 of AggregateCommitInfo: the
// same bytes for every producer.
//
// What is checked here is everything but the signatures themselves, which
// need the curve: the Rust reader verifies them (psinode-net/tests/golden.rs),
// and the verify-bls service's own test verifies the same construction from
// doc/consensus/vectors/bls.json (packages/system/VerifyBls/test).
TEST_CASE("peer vectors: irreversibility proof by one aggregated signature", "[vectors]")
{
   std::size_t seen = 0;
   for (const auto& v : ofKind("bft-proof-aggregate"))
   {
      INFO(text(v, "name"));
      auto              aux   = bytes(v, "auxConsensusData");
      auto              proof = psio::from_pssz<BlockConfirm>(span(aux));
      std::vector<char> again;
      psio::to_pssz(proof, again);
      CHECK(hex(again) == hex(aux));
      CHECK(proof.blockNum == number(v, "blockNum"));
      auto      packed = bytes(v, "header");
      BlockInfo info{psio::from_pssz<BlockHeader>(span(packed))};
      CHECK(info.header.blockNum == proof.blockNum);
      CHECK(hex(info.blockId) == text(v, "blockId"));

      AggregateCommitInfo   commit{info.blockId};
      std::span<const char> preimage = commit;
      CHECK(preimage.size() == 36);
      CHECK(hex(std::vector<char>(preimage.begin(), preimage.end())) == text(v, "preimage"));
      CHECK(hex(sha256(preimage.data(), preimage.size())) == text(v, "sha256"));
      CHECK(proof.commits.size() == number(v, "commits"));
      CHECK(!proof.nextCommits);

      auto check = [&](const std::optional<AggregateConfirm>& confirm, const json& expected)
      {
         if (!confirm)
         {
            CHECK(expected.is_null());
            return;
         }
         CHECK(hex(std::vector<char>(confirm->signers.begin(), confirm->signers.end())) ==
               text(expected, "signers"));
         CHECK(hex(confirm->signature) == text(expected, "signature"));
         CHECK(confirm->signature.size() == 96);
         const auto* producers = member(expected, "producers").as_array();
         REQUIRE(producers);
         // The bitmap: ceil(n / 8) bytes, producer i at bit (i % 8) of byte
         // (i / 8), nothing set past the last producer.
         REQUIRE(confirm->signers.size() == (producers->size() + 7) / 8);
         if (text(v, "name") == "bft-proof-aggregate-ten")
         {
            // Two bytes of bitmap, and producers whose order as account
            // numbers (which the bitmap goes by) is not their order as text
            CHECK(producers->size() == 10);
            std::vector<std::string> names;
            for (const auto& item : *producers)
               names.push_back(text(item, "producer"));
            CHECK(!std::ranges::is_sorted(names));
         }
         AccountNumber prevAccount{};
         for (std::size_t i = 0; i < confirm->signers.size() * 8; ++i)
         {
            bool named = (confirm->signers[i / 8] >> (i % 8)) & 1;
            if (i >= producers->size())
            {
               CHECK(!named);
               continue;
            }
            const auto&   item = (*producers)[i];
            AccountNumber prod{text(item, "producer")};
            INFO("producer " << prod.str());
            CHECK(prevAccount < prod);
            prevAccount = prod;
            const auto* signed_ = member(item, "signed").as_bool();
            REQUIRE(signed_);
            CHECK(named == *signed_);
            Claim finality = claimOf(member(item, "finality"));
            CHECK(finality.service == AccountNumber{"verify-bls"});
            CHECK(finality.rawData.size() == 48);
            // A producer whose finality key is another than its block key
            Producer producer{prod, Claim{}, finality};
            CHECK(producer.finalityClaim() == finality);
         }
      };
      check(proof.aggregate, member(v, "aggregate"));
      check(proof.nextAggregate, member(v, "nextAggregate"));
      CHECK((proof.aggregate || proof.nextAggregate));
      ++seen;
   }
   CHECK(seen == 3);
}

// A proof in the form of one signature of each producer has the bytes it
// had before the aggregated form existed.
TEST_CASE("peer vectors: a proof by commits has no aggregate members", "[vectors]")
{
   for (const auto& v : ofKind("bft-proof"))
   {
      auto aux   = bytes(v, "auxConsensusData");
      auto proof = psio::from_pssz<BlockConfirm>(span(aux));
      CHECK(!proof.aggregate);
      CHECK(!proof.nextAggregate);
   }
}

// ---- How finality is proved, in the consensus (gofractally/psibase#2399)

namespace
{
   // The declarations as they were before Producer::finality and
   // Consensus::aggregateFinality existed, kept to show that a consensus
   // without the two members has the bytes it had then.
   namespace before
   {
      struct Producer
      {
         AccountNumber name;
         Claim         auth;
         PSIO_REFLECT(Producer, name, auth);
      };
      struct CftConsensus
      {
         std::vector<Producer> producers;
         PSIO_REFLECT(CftConsensus, producers);
      };
      struct BftConsensus
      {
         std::vector<Producer> producers;
         PSIO_REFLECT(BftConsensus, producers);
      };
      using ConsensusData = std::variant<CftConsensus, BftConsensus>;
      struct Consensus
      {
         ConsensusData                       data;
         std::vector<BlockHeaderAuthAccount> services;
         BlockHeaderWasmConfig               wasmConfig;
         PSIO_REFLECT(Consensus, data, services, wasmConfig)
      };
      struct PendingConsensus
      {
         Consensus consensus;
         BlockNum  blockNum;
         PSIO_REFLECT(PendingConsensus, consensus, blockNum)
      };
      struct JointConsensus
      {
         Consensus                       current;
         std::optional<PendingConsensus> next;
         PSIO_REFLECT(JointConsensus, current, next)
      };

      Consensus consensus(const psibase::Consensus& c)
      {
         auto producers = [](const std::vector<psibase::Producer>& list)
         {
            std::vector<Producer> result;
            for (const auto& p : list)
               result.push_back({p.name, p.auth});
            return result;
         };
         return {std::visit(
                     [&](const auto& data) -> ConsensusData
                     {
                        if constexpr (std::is_same_v<std::decay_t<decltype(data)>,
                                                     psibase::CftConsensus>)
                           return CftConsensus{producers(data.producers)};
                        else
                           return BftConsensus{producers(data.producers)};
                     },
                     c.data),
                 c.services, c.wasmConfig};
      }
   }  // namespace before

   Checksum256 checksum(const std::vector<char>& b)
   {
      Checksum256 result;
      REQUIRE(b.size() == result.size());
      std::memcpy(result.data(), b.data(), result.size());
      return result;
   }
}  // namespace

// doc/consensus/vectors/snapshot-signature-threshold.json: how many distinct
// current producers must have signed a state checksum, for each algorithm and
// each number of producers from 1 to 10 (gofractally/psibase#2424). The
// function is the one load-snapshot and create-snapshot use, and the node's
// ProducerSet::weak_threshold is held to the same file; the Rust node's test
// (psinode/tests/snapshot_threshold_vector.rs) reads the same file.
TEST_CASE("snapshot vectors: how many producers must have signed a state checksum", "[vectors]")
{
   const std::string path = PSIBASE_SNAPSHOT_THRESHOLD_VECTORS;
   std::ifstream     in(path);
   REQUIRE(in);
   std::stringstream contents;
   contents << in.rdbuf();
   auto        all   = psio::from_ijson<json>(contents.str());
   const auto* cases = all.as_array();
   REQUIRE(cases);
   std::size_t bft = 0, cft = 0;
   for (const auto& v : *cases)
   {
      auto n = static_cast<std::size_t>(number(v, "producers"));
      INFO(text(v, "algorithm") << " with " << n << " producers");
      std::vector<Producer> producers(n);
      Consensus             consensus;
      if (text(v, "algorithm") == "bft")
      {
         consensus.data = BftConsensus{std::move(producers)};
         ++bft;
         // one honest signer: one more than the faulty a quorum of
         // n * 2 / 3 + 1 tolerates
         CHECK(snapshot::signatureThreshold(consensus) == n - (n * 2 / 3 + 1) + 1);
      }
      else
      {
         REQUIRE(text(v, "algorithm") == "cft");
         consensus.data = CftConsensus{std::move(producers)};
         ++cft;
      }
      CHECK(snapshot::signatureThreshold(consensus) ==
            static_cast<std::size_t>(number(v, "threshold")));
      // the node, for a snapshot it is sent or sends (distinct names: its
      // set is by name)
      auto named = std::visit([](const auto& c) { return c.producers; }, consensus.data);
      for (std::size_t i = 0; i < named.size(); ++i)
         named[i].name = AccountNumber{i + 1};
      if (std::holds_alternative<BftConsensus>(consensus.data))
         CHECK(ProducerSet{ConsensusData{BftConsensus{named}}}.weak_threshold() ==
               static_cast<std::size_t>(number(v, "threshold")));
      else
         CHECK(ProducerSet{ConsensusData{CftConsensus{named}}}.weak_threshold() ==
               static_cast<std::size_t>(number(v, "threshold")));
   }
   CHECK(bft == 10);
   CHECK(cft == 10);
}

// doc/consensus/vectors/consensus-finality.json: each consensus is built here
// from the members the file lists, and must have the bytes, the consensus
// state and the block id the file pins. The Rust node's test
// (psinode-difftest/tests/consensus_vectors.rs) wrote the file and reads it
// the same way.
TEST_CASE("consensus vectors: the members that say how finality is proved", "[vectors]")
{
   const std::string path = PSIBASE_CONSENSUS_FINALITY_VECTORS;
   std::ifstream     in(path);
   REQUIRE(in);
   std::stringstream contents;
   contents << in.rdbuf();
   auto        all   = psio::from_ijson<json>(contents.str());
   const auto* cases = all.as_array();
   REQUIRE(cases);
   std::size_t                seen = 0;
   std::optional<Checksum256> plainState;
   for (const auto& v : *cases)
   {
      INFO(text(v, "name"));
      std::vector<Producer> producers;
      bool                  hasMembers = false;
      for (const auto& p : *member(v, "producers").as_array())
      {
         Producer producer{AccountNumber{text(p, "name")}, claimOf(member(p, "auth")), {}};
         if (!member(p, "finality").is_null())
         {
            producer.finality = claimOf(member(p, "finality"));
            hasMembers        = true;
            CHECK(producer.finalityClaim() == *producer.finality);
         }
         else
            CHECK(producer.finalityClaim() == producer.auth);
         producers.push_back(std::move(producer));
      }
      Consensus consensus;
      if (text(v, "algorithm") == "bft")
         consensus.data = BftConsensus{std::move(producers)};
      else
         consensus.data = CftConsensus{std::move(producers)};
      for (const auto& s : *member(v, "services").as_array())
         consensus.services.push_back({AccountNumber{text(s, "codeNum")},
                                       checksum(bytes(s, "codeHash")),
                                       static_cast<std::uint8_t>(number(s, "vmType")),
                                       static_cast<std::uint8_t>(number(s, "vmVersion"))});
      if (!member(v, "aggregateFinality").is_null())
      {
         consensus.aggregateFinality = AccountNumber{text(v, "aggregateFinality")};
         hasMembers                  = true;
      }
      const bool* expectedMembers = member(v, "hasMembers").as_bool();
      REQUIRE(expectedMembers);
      CHECK(hasMembers == *expectedMembers);

      auto packed = psio::to_pssz(consensus);
      CHECK(hex(packed) == text(v, "consensus"));
      CHECK(psio::from_pssz<Consensus>(span(packed)) == consensus);

      JointConsensus joint{consensus, {}};
      if (!member(v, "pending").is_null())
         joint.next = PendingConsensus{consensus, static_cast<BlockNum>(number(v, "pending"))};
      auto jointPacked = psio::to_pssz(joint);
      CHECK(hex(jointPacked) == text(v, "jointConsensus"));
      // As BlockContext computes a header's consensusState
      auto state = sha256(joint);
      CHECK(hex(state) == text(v, "consensusState"));

      const auto& h = member(v, "header");
      BlockHeader header{};
      header.previous       = checksum(bytes(h, "previous"));
      header.blockNum       = static_cast<BlockNum>(number(h, "blockNum"));
      header.producer       = AccountNumber{text(h, "producer")};
      header.term           = static_cast<TermNum>(number(h, "term"));
      header.commitNum      = static_cast<BlockNum>(number(h, "commitNum"));
      header.consensusState = state;
      header.newConsensus   = consensus;
      CHECK(hex(psio::to_pssz(header)) == text(h, "packed"));
      CHECK(hex(BlockInfo{header}.blockId) == text(h, "blockId"));

      if (!hasMembers)
      {
         // The bytes and the state of the declarations as they were
         auto old = before::consensus(consensus);
         CHECK(hex(psio::to_pssz(old)) == hex(packed));
         before::JointConsensus oldJoint{old, {}};
         if (joint.next)
            oldJoint.next = before::PendingConsensus{old, joint.next->blockNum};
         CHECK(hex(psio::to_pssz(oldJoint)) == hex(jointPacked));
         CHECK(sha256(oldJoint) == state);
         // What was written then reads as a consensus without the members
         CHECK(psio::from_pssz<Consensus>(span(psio::to_pssz(old))) == consensus);
         if (!joint.next)
            plainState = state;
      }
      else
      {
         // The members are part of what the state commits to
         CHECK(plainState != state);
      }
      ++seen;
   }
   CHECK(seen == 5);
}

// The consensus record file (ConsensusRecord.hpp) is the same bytes in both
// nodes: consensus-record.bin was written by the Rust node's store
// (rust/node/psinode/tests/consensus_record_vector.rs) and is read here by
// the C++ reader, which must find what consensus-record.json lists.
TEST_CASE("consensus record: the file the Rust node wrote", "[vectors][record]")
{
   auto slurp = [](const std::string& path)
   {
      std::ifstream in(path, std::ios::binary);
      if (!in)
         throw std::runtime_error("cannot open " + path);
      std::stringstream content;
      content << in.rdbuf();
      return content.str();
   };
   const std::string file     = slurp(PSIBASE_RECORD_VECTOR);
   const json        expected = psio::from_ijson<json>(slurp(PSIBASE_RECORD_VECTOR_LIST));

   using Store = ConsensusRecordStore;
   REQUIRE(file.size() == Store::fileSize);
   CHECK(file.size() == number(expected, "size"));
   CHECK(Store::headerSize == number(expected, "headerSize"));
   CHECK(Store::slotSize == number(expected, "slotSize"));
   CHECK(Store::slotCount == number(expected, "slotCount"));
   CHECK(hex(sha256(file.data(), file.size())) == text(expected, "sha256"));
   CHECK(hex(Store::header()) == hex(std::string_view(file).substr(0, Store::headerSize)));

   auto checkBlock = [](const ConsensusRecordBlock& block, const json& item)
   {
      CHECK(block.term == number(item, "term"));
      CHECK(block.blockNum == number(item, "blockNum"));
      CHECK(hex(block.id) == text(item, "id"));
   };
   auto checkConfirms = [](const std::vector<ConsensusRecordConfirm>& confirms, const json& list)
   {
      const auto* items = list.as_array();
      REQUIRE(items);
      REQUIRE(items->size() == confirms.size());
      for (std::size_t i = 0; i < confirms.size(); ++i)
      {
         CHECK(confirms[i].producer.str() == text((*items)[i], "producer"));
         CHECK(hex(confirms[i].signature) == text((*items)[i], "signature"));
      }
   };
   auto checkRecords = [&](const Checksum256& chain, const std::vector<ConsensusRecord>& records)
   {
      CHECK(hex(chain) == text(expected, "chain"));
      const auto* items = member(expected, "records").as_array();
      REQUIRE(items);
      REQUIRE(items->size() == records.size());
      CHECK(records.size() == 3);
      for (std::size_t i = 0; i < records.size(); ++i)
      {
         const auto& record = records[i];
         const auto& item   = (*items)[i];
         INFO("record of " << record.producer.str());
         CHECK(record.producer.str() == text(item, "producer"));
         CHECK(record.term == number(item, "term"));
         CHECK(record.votedFor.str() == text(item, "votedFor"));
         checkBlock(record.bestConfirm, member(item, "bestConfirm"));
         checkBlock(record.bestPrepared, member(item, "bestPrepared"));
         checkConfirms(record.prepares, member(item, "prepares"));
         if (record.nextPrepares)
            checkConfirms(*record.nextPrepares, member(item, "nextPrepares"));
         else
            CHECK(member(item, "nextPrepares").is_null());
      }
   };

   // The reader a node uses, on the bytes of the file
   auto image = Store::read(std::span<const char>(file.data(), file.size()));
   REQUIRE(image.slot);
   CHECK(*image.slot == number(expected, "slot"));
   CHECK(image.sequence == number(expected, "sequence"));
   checkRecords(image.chain, image.records);
   // The payload of that slot is what the C++ encoder gives for the state
   CHECK(hex(Store::encode(image.chain, image.records)) == text(expected, "payload"));

   // And through the store, on a copy (the store maps its file for writing,
   // and this one belongs to the source tree)
   auto dir = std::filesystem::temp_directory_path() /
              ("psibase-record-vector-" + std::to_string(::getpid()));
   std::filesystem::create_directories(dir);
   auto copy = dir / "consensus-record";
   {
      std::ofstream out(copy, std::ios::binary | std::ios::trunc);
      out.write(file.data(), static_cast<std::streamsize>(file.size()));
   }
   {
      Store store{copy, ConsensusRecordSync::none, false};
      checkRecords(store.chainId(), store.records());
      CHECK(store.records() == image.records);
   }
   CHECK(slurp(copy.string()) == file);
   std::filesystem::remove(copy);
   std::filesystem::remove(dir);
}

// doc/consensus/leaving.md: the message a leader that stops cleanly sends
TEST_CASE("leaving vectors: the leave message", "[vectors]")
{
   auto all = readVectors(PSIBASE_LEAVING_VECTORS);
   REQUIRE(!all.empty());
   for (const auto& v : all)
   {
      INFO(text(v, "name"));
      auto frame = bytes(v, "frame");
      auto seen  = decode(frame, false);
      CHECK(seen.message == "LeaveMessage");
      CHECK(seen.type == 46);
      CHECK(seen.type == number(v, "type"));
      CHECK(hex(seen.encoded) == hex(frame));
      CHECK(seen.log == text(v, "log"));
      CHECK(seen.members == member(v, "fields"));
      REQUIRE(seen.isSigned);
      auto preimage = bytes(v, "preimage");
      CHECK(hex(seen.carried) == hex(preimage));
      CHECK(hex(seen.packed) == hex(preimage));
      CHECK(hex(sha256(preimage.data(), preimage.size())) == text(v, "sha256"));
      CHECK(seen.signer == claimOf(member(v, "signer")));
      CHECK(hex(seen.signature) == text(v, "signature"));
      CHECK(verifyK1(seen.signer, span(preimage), span(seen.signature)));
      // Inside a routing envelope, as it travels
      auto envelope = bytes(v, "envelope");
      REQUIRE(envelope.at(0) == RoutingEnvelope::type);
      auto outer = psio::from_pssz<RoutingEnvelope>(
          std::span<const char>{envelope.data() + 1, envelope.size() - 1});
      CHECK(outer.destination.str() == text(v, "envelopeTo"));
      CHECK(hex(outer.data) == hex(frame));
      CHECK(hex(encode(outer)) == hex(envelope));
   }
}
