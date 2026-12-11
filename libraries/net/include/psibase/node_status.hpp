#pragma once

#include <psibase/ForkDb.hpp>
#include <psibase/blocknet.hpp>
#include <psio/to_hex.hpp>

#include <cstddef>
#include <span>
#include <string>
#include <string_view>
#include <variant>

namespace psibase::net
{
   // The member `termAhead` of the status below: set while this node is a
   // BFT producer whose term is above the term the network commits in,
   // so that it signs nothing (basic_bft_consensus::TermAhead,
   // gofractally/psibase#2479), and null otherwise.
   template <typename Consensus>
   std::string rsTermAhead(const Consensus& consensus)
   {
      if (const auto& ahead = consensus.term_ahead)
      {
         return "{\"term\":" + std::to_string(ahead->term) +
                ",\"committedTerm\":" + std::to_string(ahead->committedTerm) +
                ",\"since\":" + std::to_string(ahead->since) + "}";
      }
      return "null";
   }

   // A text as a JSON string, written as the Rust node writes one
   // (json_string in rust/node/psinode/src/status.rs): `"`, `\` and a
   // line feed by their short forms, any other character below 0x20 as
   // \u00xx, everything else as it is. A Rust text is UTF-8; an error
   // text of this node may hold any bytes (a service's message), so what
   // is not UTF-8 here is written as U+FFFD and the answer stays JSON.
   inline std::string rsJsonString(std::string_view text)
   {
      static constexpr char hex[] = "0123456789abcdef";
      const auto byte = [&](std::size_t i) { return static_cast<unsigned char>(text[i]); };
      // How many bytes the UTF-8 sequence at `i` has; 0 if there is none
      const auto sequence = [&](std::size_t i) -> std::size_t
      {
         const auto b0   = byte(i);
         const auto tail = [&](std::size_t k, unsigned char low = 0x80, unsigned char high = 0xbf)
         { return i + k < text.size() && byte(i + k) >= low && byte(i + k) <= high; };
         if (b0 < 0x80)
            return 1;
         if (b0 >= 0xc2 && b0 <= 0xdf)
            return tail(1) ? 2 : 0;
         if (b0 == 0xe0)
            return tail(1, 0xa0) && tail(2) ? 3 : 0;
         if (b0 == 0xed)
            return tail(1, 0x80, 0x9f) && tail(2) ? 3 : 0;
         if (b0 >= 0xe1 && b0 <= 0xef)
            return tail(1) && tail(2) ? 3 : 0;
         if (b0 == 0xf0)
            return tail(1, 0x90) && tail(2) && tail(3) ? 4 : 0;
         if (b0 >= 0xf1 && b0 <= 0xf3)
            return tail(1) && tail(2) && tail(3) ? 4 : 0;
         if (b0 == 0xf4)
            return tail(1, 0x80, 0x8f) && tail(2) && tail(3) ? 4 : 0;
         return 0;
      };
      std::string out;
      out.reserve(text.size() + 2);
      out += '"';
      for (std::size_t i = 0; i < text.size();)
      {
         const auto c = byte(i);
         if (c == '"')
            out += "\\\"";
         else if (c == '\\')
            out += "\\\\";
         else if (c == '\n')
            out += "\\n";
         else if (c < 0x20)
         {
            out += "\\u00";
            out += hex[c >> 4];
            out += hex[c & 15];
         }
         else if (const auto size = sequence(i))
         {
            out.append(text.substr(i, size));
            i += size;
            continue;
         }
         else
            out += "\xef\xbf\xbd";
         ++i;
      }
      out += '"';
      return out;
   }

   // The member `blockStartFailure` of the status below: set while this
   // node is the leader and cannot start a block
   // (StartFailure in blocknet.hpp; doc/consensus/state-deltas.md,
   // section 1, rule 6): the error of the last attempt, when the first
   // one failed (seconds since 1970), how many failed. Null otherwise.
   template <typename Consensus>
   std::string rsBlockStartFailure(const Consensus& consensus)
   {
      if (const auto& failure = consensus.start_failure)
      {
         return "{\"error\":" + rsJsonString(failure->error) +
                ",\"since\":" + std::to_string(failure->since) +
                ",\"attempts\":" + std::to_string(failure->attempts) + "}";
      }
      return "null";
   }

   // What the node answers GET /native/admin/rs/status with: the members
   // of the Rust node's status read (Status::json in
   // rust/node/psinode/src/status.rs) that this node has, with the Rust
   // names, in the Rust order and written as the Rust writes them (ids
   // in upper-case hex). `implementation` says which node answers:
   // "psinode" here, "psinode-rs" there.
   //
   // Not here, because this node does not count them: blocksReceived,
   // blocksExecuted, messagesReceived, messagesSent,
   // stateChecksumsReceived, stateSignaturesVerified, checksumsComputed,
   // checksumsVerified, peersDisconnectedForError, lastRejected,
   // lastPeerError, snapshot. A reader takes a member that is absent as
   // not known, not as zero.
   //
   // `node`: a node with shortest_path_routing (the counters of the
   // envelopes are the routing's). Called on the node's thread.
   template <typename Node>
   std::string rsStatus(Node& node)
   {
      const auto id = [](const Checksum256& id)
      {
         return psio::to_hex(
             std::span<const char>{reinterpret_cast<const char*>(id.data()), id.size()});
      };
      const auto block = [&](BlockNum num, const Checksum256& which)
      { return "{\"blockNum\":" + std::to_string(num) + ",\"id\":\"" + id(which) + "\"}"; };
      const auto set = [](const ProducerSet& producers)
      {
         std::string text  = producers.algorithm == ConsensusAlgorithm::cft ? "CFT:[" : "BFT:[";
         bool        first = true;
         for (const auto& [name, claim] : producers.activeProducers)
         {
            if (!first)
               text += ',';
            first = false;
            text += name.str();
         }
         return text + "]";
      };
      auto&       chain        = node.chain();
      auto&       consensus    = node.consensus();
      auto&       network      = node.network();
      const auto* head         = chain.get_head_state();
      const auto  irreversible = chain.commit_index();
      std::string algorithm, producers;
      if (const auto& current = consensus.active_producers[0])
      {
         algorithm = current->algorithm == ConsensusAlgorithm::cft ? "cft" : "bft";
         producers = set(*current);
         if (const auto& next = consensus.active_producers[1])
            producers += ", " + set(*next);
      }
      std::size_t ready = 0;
      for (const auto& peer : consensus._peers)
         ready += std::holds_alternative<ConnectionStateReady>(peer->state);
      return "{\"implementation\":\"psinode\",\"head\":" +
             block(head->blockNum(), head->blockId()) +
             ",\"irreversible\":" + block(irreversible, chain.get_block_id(irreversible)) +
             ",\"term\":" + std::to_string(consensus.current_term) +
             ",\"termAhead\":" + rsTermAhead(consensus) +
             ",\"blockStartFailure\":" + rsBlockStartFailure(consensus) + ",\"algorithm\":\"" +
             algorithm + "\",\"producers\":\"" + producers +
             "\",\"peers\":" + std::to_string(consensus._peers.size()) +
             ",\"readyPeers\":" + std::to_string(ready) +
             ",\"envelopesForwarded\":" + std::to_string(network.envelopesForwarded) +
             ",\"producerMessages\":{\"received\":" +
             std::to_string(consensus.producer_messages.received) +
             ",\"sent\":" + std::to_string(consensus.producer_messages.sent) +
             ",\"unrouted\":" + std::to_string(consensus.producer_messages.unrouted) +
             ",\"notReturned\":" + std::to_string(network.producerMessagesNotReturned) +
             "},\"logStart\":" + std::to_string(chain.getLogStart()) +
             // Rows of consensus data stored for a block that did not
             // pass their check: replaced by data the node verified,
             // removed (gofractally/psibase#2503)
             ",\"blockData\":{\"replaced\":" + std::to_string(chain.blockDataReplaced()) +
             ",\"removed\":" + std::to_string(chain.blockDataRemoved()) + "}}";
   }
}  // namespace psibase::net
