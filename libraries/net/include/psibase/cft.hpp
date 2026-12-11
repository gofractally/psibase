#pragma once

#include <psibase/ForkDb.hpp>
#include <psibase/auto_timeout.hpp>
#include <psibase/blocknet.hpp>
#include <psibase/net_base.hpp>
#include <psibase/random_timer.hpp>
#include <psio/reflect.hpp>

#include <algorithm>
#include <cassert>
#include <chrono>
#include <cstdint>
#include <memory>
#include <variant>
#include <vector>

#include <iostream>

namespace psibase::net
{

   struct ConfirmMessage
   {
      static constexpr unsigned type = 35;
      TermNum                   term;
      producer_id               follower_id;
      BlockNum                  head_num;
      Claim                     signer;

      // The producer the message says it is from
      static AccountNumber namedProducer(const auto& packed) { return packed->follower_id(); }

      std::string to_string() const
      {
         return "confirm: term=" + std::to_string(term) + " follower=" + follower_id.str() +
                " blocknum=" + std::to_string(head_num);
      }
   };
   PSIO_REFLECT(ConfirmMessage, term, follower_id, head_num, signer);

   struct RequestVoteRequest
   {
      static constexpr unsigned type = 36;
      TermNum                   term;
      producer_id               candidate_id;
      BlockNum                  last_log_index;
      TermNum                   last_log_term;
      Claim                     signer;

      // The producer the message says it is from
      static AccountNumber namedProducer(const auto& packed) { return packed->candidate_id(); }

      std::string to_string() const
      {
         return "request vote: term=" + std::to_string(term) + " candidate=" + candidate_id.str();
      }
   };
   PSIO_REFLECT(RequestVoteRequest, term, candidate_id, last_log_index, last_log_term, signer)
   struct RequestVoteResponse
   {
      static constexpr unsigned type = 37;
      TermNum                   term;
      producer_id               candidate_id;
      producer_id               voter_id;
      bool                      vote_granted;
      Claim                     signer;

      // The producer the message says it is from
      static AccountNumber namedProducer(const auto& packed) { return packed->voter_id(); }

      std::string to_string() const
      {
         return "vote: term=" + std::to_string(term) + " candidate=" + candidate_id.str() +
                " voter=" + voter_id.str() + " vote granted=" + std::to_string(vote_granted);
      }
   };
   PSIO_REFLECT(RequestVoteResponse, term, candidate_id, voter_id, vote_granted, signer)

   // The light check of a header that ends a change of CFT producers, on
   // a chain alone (basic_cft_consensus::light_verify is this for such
   // producers; deltaProofVerify.hpp uses it without a node): the block is
   // signed by its producer, one of the producers before the change. The
   // block its header commits. (The chain's first producers are no one:
   // the first block is taken on the word of whoever names it.) The twin
   // of the CFT part of light_verify in rust/node/psinode/src/snapshot.rs.
   BlockNum cftLightVerify(auto&                                 chain,
                           const LightHeaderState&               state,
                           const BlockInfo&                      info,
                           const psio::shared_pssz<SignedBlock>& block)
   {
      if (state.producers->size() != 0)
      {
         auto claim = state.producers->getClaim(info.header.producer);
         auto sig   = block->signature();
         if (!claim)
            abortMessage(info.header.producer.str() + " is not a producer at block " +
                         loggers::to_string(info.blockId));
         chain.verify(state.producers->authState->revision, BlockSignatureInfo(info), *claim,
                      sig.unpack());
      }
      return info.header.commitNum;
   }

   // This protocol is based on RAFT, with some simplifications.
   // i.e. the blockchain structure is sufficient to guarantee log matching.
   template <typename Base, typename Timer>
   struct basic_cft_consensus : Base
   {
      using block_num = std::uint32_t;

      using Base::_state;
      using Base::active_producers;
      using Base::chain;
      using Base::consensus;
      using Base::current_term;
      using Base::for_each_key;
      using Base::is_producer;
      using Base::logger;
      using Base::network;
      using Base::recv;
      using Base::self;
      using Base::start_leader;
      using Base::stop_leader;
      using Base::validate_message;
      using Base::validate_producer;
      using typename Base::producer_state;

      template <typename ExecutionContext>
      explicit basic_cft_consensus(ExecutionContext& ctx) : Base(ctx), _election_timer(ctx)
      {
      }

      // The vote of this producer in current_term. With current_term it is
      // what RAFT keeps on stable storage: it is recorded
      // (save_consensus_record) before anything that depends on it is
      // sent, and read back when the node starts.
      producer_id              voted_for = null_producer;
      std::vector<producer_id> votes_for_me[2];

      void fill_consensus_record(ConsensusRecord& record)
      {
         Base::fill_consensus_record(record);
         record.votedFor = voted_for;
      }
      void restore_consensus_record(const ConsensusRecord& record)
      {
         Base::restore_consensus_record(record);
         // The vote belongs to the term it was cast in. In a later term
         // (the chain has moved on) this producer has not voted.
         if (record.term == current_term && record.votedFor != null_producer)
         {
            voted_for = record.votedFor;
         }
      }

      basic_random_timer<Timer>                _election_timer;
      auto_timeout<typename Timer::clock_type> _timeout{std::chrono::seconds{3}};

      std::vector<block_num> match_index[2];

      using message_type = boost::mp11::mp_push_back<typename Base::message_type,
                                                     ConfirmMessage,
                                                     RequestVoteRequest,
                                                     RequestVoteResponse>;

      void cancel()
      {
         _election_timer.cancel();
         _timeout.stop();
         match_index[0].clear();
         match_index[1].clear();
         Base::cancel();
      }
      // The node is stopping (blocknet::async_shutdown). It starts no
      // election from here on, so its election timer is not left waiting:
      // while blocks still arrive the wait is put off again and again, and
      // the node's context, which ends when it has nothing left to wait
      // for, would not end before the timer does.
      void async_shutdown(bool clean = true)
      {
         Base::async_shutdown(clean);
         _election_timer.cancel();
         _timeout.stop();
      }
      bool is_cft() const { return active_producers[0]->algorithm == ConsensusAlgorithm::cft; }
      void set_producers(
          std::pair<std::shared_ptr<ProducerSet>, std::shared_ptr<ProducerSet>> prods)
      {
         // (The chain may have got its first block just now: the record
         // can be matched to it.)
         Base::match_consensus_record();
         bool start_cft = false;
         if (prods.first->algorithm != ConsensusAlgorithm::cft)
         {
            _election_timer.cancel();
            _timeout.stop();
            return Base::set_producers(std::move(prods));
         }
         if (active_producers[0] && active_producers[0]->algorithm != ConsensusAlgorithm::cft)
         {
            PSIBASE_LOG(logger, info) << "Switching consensus: CFT";
            Base::cancel();
            start_cft = true;
         }
         if (_state == producer_state::leader)
         {
            // match_index
            if (start_cft)
            {
               match_index[0].clear();
               match_index[0].resize(prods.first->size());
            }
            else if (*active_producers[0] != *prods.first)
            {
               if (active_producers[1] && *active_producers[1] == *prods.first)
               {
                  // Leaving joint consensus
                  match_index[0] = match_index[1];
               }
               else
               {
                  match_index[0].clear();
                  match_index[0].resize(prods.first->size());
               }
            }
            // Second match_index is only active during joint consensus
            if (!prods.second)
            {
               match_index[1].clear();
            }
            else if (start_cft || !active_producers[1] || *active_producers[1] != *prods.second)
            {
               match_index[1].clear();
               match_index[1].resize(prods.second->size());
            }
            // Before boot, every node can be be a leader. This is the only time when
            // it is possble to have multiple leaders. Exit leader mode and start a new
            // election.
            if (active_producers[0]->size() == 0 && !active_producers[1])
            {
               _election_timer.cancel();
               _timeout.stop();
               stop_leader("Stopping boot block production");
               this->drop_deferred_transactions();
               _state = producer_state::unknown;
            }
         }
         if (active_producers[0] != prods.first || active_producers[1] != prods.second)
         {
            PSIBASE_LOG(logger, info) << "Active producers: " << *prods.first
                                      << print_function{[&](std::ostream& os)
                                                        {
                                                           if (prods.second)
                                                           {
                                                              os << ", " << *prods.second;
                                                           }
                                                        }};
         }
         active_producers[0] = std::move(prods.first);
         active_producers[1] = std::move(prods.second);
         if (is_producer())
         {
            if (_state == producer_state::nonvoting || _state == producer_state::unknown)
            {
               PSIBASE_LOG(logger, info) << "Node is active producer";
               _state = producer_state::follower;
               _timeout.start();
               randomize_timer();
            }
            else if (start_cft)
            {
               _timeout.start();
               randomize_timer();
            }
         }
         else if (_state != producer_state::shutdown)
         {
            if (_state != producer_state::nonvoting)
            {
               PSIBASE_LOG(logger, info) << "Node is non-voting";
               _election_timer.cancel();
               _timeout.stop();
               stop_leader();
               this->drop_deferred_transactions();
            }
            _state = producer_state::nonvoting;
         }
      }
      // Since this check is not associated with a block, we have to be permissive
      // and ignore wrong produers, to avoid closing connections due to network delays.
      bool is_valid_producer(producer_id producer, const Claim& claim)
      {
         auto expected0 = active_producers[0]->getClaim(producer);
         auto expected1 =
             active_producers[1] ? active_producers[1]->getClaim(producer) : decltype(expected0)();
         if (!(expected0 && claim == *expected0) && !(expected1 && claim == *expected1))
         {
            return false;
         }
         return true;
      }

      void on_fork_switch(const BlockHeader* new_head)
      {
         // (The confirmation names current_term: recorded first.)
         if (is_cft() && _state == producer_state::follower && new_head->term == current_term &&
             new_head->blockNum > chain().commit_index() && Base::save_consensus_record())
         {
            for_each_key(
                [&](const auto& k)
                {
                   try
                   {
                      network().sendto(new_head->producer,
                                       ConfirmMessage{current_term, self, new_head->blockNum, k});
                   }
                   catch (std::exception& e)
                   {
                      PSIBASE_LOG(logger, warning) << "Failed to confirm: " << e.what();
                   }
                });
         }
         Base::on_fork_switch(new_head);
      }
      // ---------------- block production loop --------------------------

      void on_accept_block_header(const BlockHeaderState* state)
      {
         if (state->producers->algorithm == ConsensusAlgorithm::cft)
         {
            auto term = state->info.header.term;
            update_term(term);
            if (term >= current_term)
            {
               _election_timer.restart();
               _timeout.reset();
            }
            if (state->info.header.commitNum > chain().commit_index())
            {
               // Find the committed block
               auto committed = state;
               while (committed->blockNum() > state->info.header.commitNum)
               {
                  committed = chain().get_state(committed->info.header.previous);
                  // Since state is valid and is ahead of commitIndex, all
                  // the states [commitNum, blockNum] definitely exist.
                  assert(committed);
               }
               // Ensure that the committed block is considered viable
               if (!chain().in_best_chain(committed->xid()))
               {
                  chain().set_subtree(committed, "made irreversible by a subsequent block");
               }
            }
         }
         return Base::on_accept_block_header(state);
      }
      void on_produce_block(const BlockHeaderState* state)
      {
         Base::on_produce_block(state);
         if (is_cft())
         {
            // The leader's own block counts for a set as a follower's
            // confirmation does: when it signs for it under the claim
            // that set has for it. (The confirmation is not sent.)
            bool producer = false;
            for_each_key(
                [&](const Claim& k)
                {
                   producer = true;
                   if (signs(ConfirmMessage{current_term, self, state->blockNum(), k}))
                      update_match_index(self, k, state->blockNum());
                });
            // (a chain with no producers yet: its first blocks)
            if (!producer)
               update_match_index(self, Claim{}, state->blockNum());
         }
      }
      void on_accept_block(const BlockHeaderState* state)
      {
         Base::on_accept_block(state);
         if (state->producers->algorithm == ConsensusAlgorithm::cft)
         {
            chain().commit(state->info.header.commitNum);
         }
      }
      // ------------------- Implementation utilities ----- -----------
      // Whether this node signs `message` under the claim it names: whether
      // it holds that claim's key.
      template <typename Msg>
      bool signs(const Msg& message)
      {
         try
         {
            network().sign_message(message);
            return true;
         }
         catch (std::exception&)
         {
            return false;
         }
      }
      // `claim`: the claim the confirmation is signed under. It counts for
      // a set whose claim for the producer that is (as bft.hpp counts a
      // prepare or a commit): a producer whose claim differs between the
      // two sets confirms under each.
      void update_match_index(producer_id producer, const Claim& claim, block_num match)
      {
         auto jointCommitIndex = std::min(update_match_index(producer, claim, match, 0),
                                          update_match_index(producer, claim, match, 1));
         if (jointCommitIndex == std::numeric_limits<BlockNum>::max())
         {
            assert(active_producers[0]->size() == 0);
            assert(!active_producers[1]);
            assert(producer == self);
            jointCommitIndex = match;
         }
         if (chain().commit(jointCommitIndex))
         {
            _election_timer.restart();
            _timeout.reset();
            consensus().set_producers(chain().getProducers());
         }
      }
      BlockNum update_match_index(producer_id  producer,
                                  const Claim& claim,
                                  BlockNum     confirmed,
                                  std::size_t  group)
      {
         if (active_producers[group])
         {
            if (auto idx = active_producers[group]->getIndex(producer, claim))
            {
               match_index[group][*idx] = std::max(match_index[group][*idx], confirmed);
            }
            if (!match_index[group].empty())
            {
               std::vector<block_num> match = match_index[group];
               auto mid = active_producers[group]->size() - active_producers[group]->threshold();
               std::nth_element(match.begin(), match.begin() + mid, match.end());
               return match[mid];
            }
         }
         return std::numeric_limits<BlockNum>::max();
      }
      // This should always run first when handling any message
      void update_term(TermNum term)
      {
         if (term > current_term)
         {
            votes_for_me[0].clear();
            votes_for_me[1].clear();
            current_term = term;
            chain().setTerm(current_term);
            voted_for = null_producer;
            if (_state == producer_state::leader)
            {
               match_index[0].clear();
               match_index[1].clear();
               stop_leader();
               this->drop_deferred_transactions();
               _state = producer_state::follower;
               randomize_timer();
               Base::switch_fork();
            }
            else if (_state == producer_state::candidate)
            {
               _state = producer_state::follower;
            }
         }
      }
      void check_votes()
      {
         // (The leader signs blocks: not without the record, see
         // request_vote.)
         if (votes_for_me[0].size() > active_producers[0]->size() / 2 &&
             (!active_producers[1] || votes_for_me[1].size() >= active_producers[1]->threshold()) &&
             Base::save_consensus_record())
         {
            _state = producer_state::leader;
            match_index[0].clear();
            match_index[0].resize(active_producers[0]->size());
            if (active_producers[1])
            {
               match_index[1].clear();
               match_index[1].resize(active_producers[1]->size());
            }
            PSIBASE_LOG(logger, info)
                << "Starting block production for term " << current_term << " as " << self.str();
            start_leader();
         }
      }
      bool is_quorum_reachable(const ProducerSet& prods)
      {
         auto remaining = prods.threshold();
         for (const auto& [account, _] : prods.activeProducers)
         {
            if (network().is_reachable(account) || account == self)
               if (--remaining == 0)
                  return true;
         }
         return false;
      }
      bool is_quorum_reachable()
      {
         return is_quorum_reachable(*active_producers[0]) &&
                (!active_producers[1] || is_quorum_reachable(*active_producers[1]));
      }
      // -------------- The timer loop --------------------
      void randomize_timer()
      {
         // (a node that is stopping waits for nothing: async_shutdown)
         if (_state == producer_state::shutdown)
            return;
         // Don't bother waiting if we're the only producer
         // (one that may sign: otherwise the timer, which looks again)
         if (this->is_sole_producer() && _state == producer_state::follower &&
             Base::save_consensus_record())
         {
            request_vote();
         }
         else if (!active_producers[1] ||
                  active_producers[1]->algorithm == ConsensusAlgorithm::cft ||
                  active_producers[0]->isProducer(self))
         {
            auto timeout = _timeout.get();
            _election_timer.expires_after(timeout, timeout * 2);
            _election_timer.async_wait(
                [this](const std::error_code& ec)
                {
                   if (ec || !is_cft())
                      return;
                   // The timer is re-armed when a block commits, and for a
                   // sole producer that happens on this thread. So when it
                   // expires here, this thread was busy for that long (a
                   // slow transaction, a loaded machine) and no other node
                   // was waiting for it: there is none that could be
                   // elected. Standing down would only throw away the
                   // block in progress and start a term that this node wins
                   // at once.
                   if (_state == producer_state::leader && this->is_sole_producer())
                   {
                      randomize_timer();
                      return;
                   }
                   // A producer that may not sign now starts no election
                   // (request_vote), and its timeout is not that of a
                   // network that failed to elect: it is left as it is.
                   if ((_state == producer_state::follower ||
                        _state == producer_state::candidate) &&
                       !Base::save_consensus_record())
                   {
                      request_vote();
                      return;
                   }
                   // (An expiry that a leaving leader brought forward says
                   // nothing about how long an election takes.)
                   if (is_quorum_reachable() && !_election_timer.was_brought_forward())
                      _timeout.increase();
                   if (_state == producer_state::leader)
                   {
                      stop_leader();
                      this->drop_deferred_transactions();
                      _state = producer_state::candidate;
                   }
                   if (_state == producer_state::follower || _state == producer_state::candidate)
                   {
                      PSIBASE_LOG(logger, info)
                          << "Timeout: Starting leader election for term " << (current_term + 1);
                      request_vote();
                   }
                });
         }
      }
      // The leader of this term has said that it is going
      // (doc/consensus/leaving.md): the wait for it is cut short. What
      // restarts the timer afterwards restarts it with its ordinary time.
      void on_leave(const LeaveMessage& msg)
      {
         if (is_cft())
         {
            PSIBASE_LOG(logger, info) << "The leader is leaving: " << msg.to_string();
            _election_timer.bring_forward(std::chrono::milliseconds(250));
         }
         else
            Base::on_leave(msg);
      }
      void request_vote()
      {
         // A candidate signs (its request, and its blocks if it wins), so
         // a producer that may not sign now is not one: it has no record
         // yet and waits, or its record cannot be written. It stays a
         // follower in the term it is in and does not count a vote for
         // itself; an answer to a request it made in an earlier life of
         // this process's producer finds no candidate. The timer comes
         // back here, and when it may sign again it starts an election
         // like any follower whose timer expires.
         if (!Base::save_consensus_record())
         {
            if (_state == producer_state::candidate)
               _state = producer_state::follower;
            votes_for_me[0].clear();
            votes_for_me[1].clear();
            randomize_timer();
            return;
         }
         ++current_term;
         chain().setTerm(current_term);
         voted_for = self;
         votes_for_me[0].clear();
         votes_for_me[1].clear();
         // Its own vote counts for a set as any vote does: when it signs
         // its request under the claim that set has for it.
         auto signsUnder = [&](const std::optional<Claim>& claim)
         {
            return claim &&
                   signs(RequestVoteRequest{current_term, self, chain().get_head()->blockNum,
                                            chain().get_head()->term, *claim});
         };
         if (active_producers[0]->size() == 0 || signsUnder(active_producers[0]->getClaim(self)))
         {
            votes_for_me[0].push_back(self);
         }
         if (active_producers[1] && signsUnder(active_producers[1]->getClaim(self)))
         {
            votes_for_me[1].push_back(self);
         }
         _state = producer_state::candidate;
         randomize_timer();
         // The new term and this producer's vote for itself are recorded
         // before anybody is asked for a vote, and before it can become
         // leader on its own vote. If that fails it has asked nobody and
         // is no candidate: no vote counts for it, and no answer makes it
         // leader. (In memory it has voted for itself in this term, and
         // votes for nobody else in it.) The timer tries again.
         if (!Base::save_consensus_record())
         {
            _state = producer_state::follower;
            votes_for_me[0].clear();
            votes_for_me[1].clear();
            return;
         }
         for_each_key(
             [&](const auto& k)
             {
                try
                {
                   network().multicast_producers(RequestVoteRequest{current_term, self,
                                                                    chain().get_head()->blockNum,
                                                                    chain().get_head()->term, k});
                }
                catch (std::exception& e)
                {
                   PSIBASE_LOG(logger, warning) << "Failed to request vote: " << e.what();
                }
             });
         check_votes();
      }
      // ----------- handling of incoming messages -------------
      void recv(peer_id, const ConfirmMessage& response)
      {
         if (!is_cft())
         {
            return;
         }
         if (response.head_num < chain().commit_index())
         {
            return;
         }
         auto  id    = chain().get_block_id(response.head_num);
         auto* state = chain().get_state(id);
         if (!state || state->info.header.term != response.term)
         {
            return;
         }
         validate_producer(state, response.follower_id, response.signer);
         update_term(response.term);
         if (response.term == current_term)
         {
            if (_state == producer_state::leader)
            {
               update_match_index(response.follower_id, response.signer, response.head_num);
            }
         }
         // otherwise ignore out-dated response
      }
      void recv(peer_id, const RequestVoteRequest& request)
      {
         if (!is_cft())
         {
            return;
         }
         if (!is_valid_producer(request.candidate_id, request.signer))
         {
            return;
         }
         update_term(request.term);
         bool vote_granted = false;
         // Can we vote for this candidate?
         if (_state == producer_state::follower)
         {
            if (request.term >= current_term &&
                (voted_for == null_producer || voted_for == request.candidate_id))
            {
               // Is the candidate up-to-date?
               auto head = chain().get_head();
               if (request.last_log_term > head->term || (request.last_log_term == head->term &&
                                                          request.last_log_index >= head->blockNum))
               {
                  _election_timer.restart();
                  _timeout.reset();
                  vote_granted = true;
                  voted_for    = request.candidate_id;
               }
            }
            // The vote (and the term, also when the vote is refused) is on
            // disk before the answer leaves. A producer that is killed
            // after it has answered finds the vote when it starts again
            // and gives no other candidate its vote in this term.
            if (!Base::save_consensus_record())
               return;
            for_each_key(
                [&](const auto& k)
                {
                   try
                   {
                      network().sendto(request.candidate_id,
                                       RequestVoteResponse{.term         = current_term,
                                                           .candidate_id = request.candidate_id,
                                                           .voter_id     = self,
                                                           .vote_granted = vote_granted,
                                                           .signer       = k});
                   }
                   catch (std::exception& e)
                   {
                      PSIBASE_LOG(logger, warning) << "Failed to vote: " << e.what();
                   }
                });
         }
      }
      void recv(peer_id, const RequestVoteResponse& response)
      {
         if (!is_cft())
         {
            return;
         }
         if (!is_valid_producer(response.voter_id, response.signer))
         {
            return;
         }
         update_term(response.term);
         // Nothing is taken from an answer about what this producer signed
         // before (bft.hpp has the BFT case, "What this producer signed
         // before"). An answer carries the VOTER's term, not the term of
         // the request it answers (recv(RequestVoteRequest) sends
         // current_term, also when it refuses): an answer with a term
         // above this node's says that the voter is in that term, not
         // that this producer ever asked for votes in it. A version of
         // this code set voted_for = self there; a producer that had asked
         // in term 5 and was answered from term 6 then held a vote for
         // itself in term 6 that it never cast, refused the candidate of
         // term 6, and recorded it. In the term it did ask in during this
         // life, voted_for is itself already (request_vote), and
         // update_term to the same term does not clear it. What it asked
         // in an earlier life it cannot learn from this message (nobody
         // keeps a request or a vote and sends it again): for that there
         // is the wait, and nothing else.
         if (response.candidate_id == self && response.term == current_term &&
             response.vote_granted && _state == producer_state::candidate)
         {
            for (auto i : {0, 1})
            {
               auto& votes = votes_for_me[i];
               // (a vote counts for a set when it is signed under the
               // claim that set has for the voter)
               if (active_producers[i] &&
                   active_producers[i]->getIndex(response.voter_id, response.signer) &&
                   std::find(votes.begin(), votes.end(), response.voter_id) == votes.end())
               {
                  votes.push_back(response.voter_id);
               }
            }
            check_votes();
         }
      }
      bool validate_message(const ConfirmMessage&)
      {
         // TODO:
         return true;
      }
      bool validate_message(const RequestVoteRequest&)
      {
         // TODO:
         return true;
      }
      bool validate_message(const RequestVoteResponse&)
      {
         // TODO:
         return true;
      }
      BlockNum light_verify(const LightHeaderState&                   state,
                            const BlockInfo&                          info,
                            const psio::shared_pssz<SignedBlock>& block)
      {
         if (state.producers->algorithm == ConsensusAlgorithm::cft)
         {
            return cftLightVerify(chain(), state, info, block);
         }
         else
         {
            return Base::light_verify(state, info, block);
         }
      }
   };

}  // namespace psibase::net
