#pragma once

#include <psibase/ForkDb.hpp>
#include <psibase/blocknet.hpp>
#include <psio/to_hex.hpp>

#include <cstddef>
#include <span>
#include <string>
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
             ",\"termAhead\":" + rsTermAhead(consensus) + ",\"algorithm\":\"" + algorithm +
             "\",\"producers\":\"" + producers +
             "\",\"peers\":" + std::to_string(consensus._peers.size()) +
             ",\"readyPeers\":" + std::to_string(ready) +
             ",\"envelopesForwarded\":" + std::to_string(network.envelopesForwarded) +
             ",\"producerMessages\":{\"received\":" +
             std::to_string(consensus.producer_messages.received) +
             ",\"sent\":" + std::to_string(consensus.producer_messages.sent) +
             ",\"unrouted\":" + std::to_string(consensus.producer_messages.unrouted) +
             ",\"notReturned\":" + std::to_string(network.producerMessagesNotReturned) +
             "},\"logStart\":" + std::to_string(chain.getLogStart()) + "}";
   }
}  // namespace psibase::net
