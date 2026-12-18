#pragma once

#include <psibase/ForkDb.hpp>
#include <psibase/SignedMessage.hpp>
#include <psibase/blocknet.hpp>
#include <psibase/message_serializer.hpp>

#include <boost/dynamic_bitset/dynamic_bitset.hpp>

#include <algorithm>
#include <cassert>
#include <cstring>
#include <map>
#include <memory>
#include <optional>
#include <tuple>
#include <type_traits>
#include <utility>
#include <vector>

namespace psibase::net
{
   enum class confirm_result
   {
      unconfirmed,
      confirmed,
      duplicate
   };
   inline confirm_result operator&(confirm_result lhs, confirm_result rhs)
   {
      return std::min(lhs, rhs);
   }
   inline confirm_result& operator&=(confirm_result& lhs, confirm_result rhs)
   {
      lhs = lhs & rhs;
      return lhs;
   }

   struct PrepareMessage
   {
      static constexpr unsigned type = 38;
      Checksum256               block_id;
      AccountNumber             producer;
      Claim                     signer;

      std::string to_string() const
      {
         return "prepare: id=" + loggers::to_string(block_id) + " producer=" + producer.str();
      }
   };
   PSIO_REFLECT(PrepareMessage, block_id, producer, signer)

   struct CommitMessage
   {
      static constexpr unsigned type = 39;
      Checksum256               block_id;
      AccountNumber             producer;
      Claim                     signer;

      std::string to_string() const
      {
         return "commit: id=" + loggers::to_string(block_id) + " producer=" + producer.str();
      }
   };
   // To save space, we're picking this apart and reconstituting it, while
   // assuming that the signature remains valid.
   PSIO_REFLECT(CommitMessage, definitionWillNotChange(), block_id, producer, signer)

   struct ProducerConfirm
   {
      AccountNumber     producer;
      std::vector<char> signature;
      friend bool       operator==(const ProducerConfirm&, const ProducerConfirm&) = default;
   };
   PSIO_REFLECT(ProducerConfirm, producer, signature)

   struct ViewChangeMessage
   {
      static constexpr unsigned type = 40;
      TermNum                   term;
      AccountNumber             producer;
      Claim                     signer;

      // This is the best block which is prepared in a previous term. This
      // is sufficient to guarantee the properties that we require
      // - The block must be prepared
      // - We must not commit a better block in a previous term
      Checksum256                                 best_prepared;
      TermNum                                     best_prepared_term;
      std::vector<ProducerConfirm>                prepares;
      std::optional<std::vector<ProducerConfirm>> nextPrepares;

      auto by_best_prepared() const { return std::tie(best_prepared_term, best_prepared); }

      // The producer the message says it is from
      static AccountNumber namedProducer(const auto& packed) { return packed->producer(); }

      friend bool operator==(const ViewChangeMessage&, const ViewChangeMessage&) = default;
      std::string to_string() const
      {
         return "view change: term=" + std::to_string(term) + " producer=" + producer.str() +
                " prepared=" + loggers::to_string(best_prepared);
      }
   };
   PSIO_REFLECT(ViewChangeMessage,
                term,
                producer,
                signer,
                best_prepared,
                best_prepared_term,
                prepares,
                nextPrepares)
   inline auto by_best_prepared(psio::pssz_view<ViewChangeMessage> message)
   {
      return std::tuple(message.best_prepared_term(), message.best_prepared().unpack());
   }

   struct RequestViewMessage
   {
      static constexpr unsigned type = 41;

      std::string to_string() const { return "request view"; }
   };
   PSIO_REFLECT(RequestViewMessage);

   // One signature for the commits of several producers
   // (gofractally/psibase#2399): the proof of a block's finality when the
   // consensus says so (Consensus::aggregateFinality).
   //
   // `signers` is a bitmap over the producers in ascending order of their
   // account numbers: the value of the AccountNumber, not the text of the
   // name (they differ for sub-accounts: prod+9 is before prod+10). It is the order of ProducerSet, which is
   // also the order a leader is chosen by. Producer i signed if bit (i % 8) of byte (i / 8) is set,
   // the least significant bit of a byte first. It has exactly
   // ceil(n / 8) bytes for n producers, and the bits past the last
   // producer are zero, so a set of signers has one encoding.
   //
   // `signature` is the sum of the signatures that the producers named
   // each made, with their finality keys (Producer::finalityClaim), of the
   // SHA-256 of AggregateCommitInfo{blockId}: the same bytes for all of
   // them. It is checked with one call of the verify service the consensus
   // names: `verifyAgg(hash, keys of the signers in that order, signature)`.
   struct AggregateConfirm
   {
      std::vector<std::uint8_t> signers;
      std::vector<char>         signature;
      friend bool operator==(const AggregateConfirm&, const AggregateConfirm&) = default;
   };
   PSIO_REFLECT(AggregateConfirm, signers, signature)

   // The proof that a block is irreversible, in one of two forms, by the
   // consensus of the block it is for:
   //
   // - one signature of each producer that committed: `commits`, and
   //   `nextCommits` during a change of producers; `aggregate` and
   //   `nextAggregate` are absent. A record of this form has the bytes it
   //   had before the two members existed.
   // - one signature in all (Consensus::aggregateFinality): `aggregate`,
   //   and `nextAggregate` where the next producers prove in that form too;
   //   `commits` is then empty.
   //
   // During a change between the two forms, the producers of each
   // consensus prove in the form of their own: `commits` with
   // `nextAggregate`, or `aggregate` with `nextCommits`.
   struct BlockConfirm
   {
      BlockNum                                    blockNum;
      std::vector<ProducerConfirm>                commits;
      std::optional<std::vector<ProducerConfirm>> nextCommits;
      std::optional<AggregateConfirm>             aggregate;
      std::optional<AggregateConfirm>             nextAggregate;
   };
   PSIO_REFLECT(BlockConfirm, blockNum, commits, nextCommits, aggregate, nextAggregate)

   // Checks that `confirms` holds valid signatures of M{id, producer, claim}
   // from at least a threshold of *distinct* producers of `prods`, on a
   // chain alone: for a consensus (basic_bft_consensus::verifyMsig is
   // this) and for code that has no node (deltaProofVerify.hpp). The twin
   // of verify_msig in rust/node/psinode/src/bft.rs.
   //
   // The list must be ordered by producer, which is what every honest
   // sender produces (save_commit_data and make_view_change sort) and
   // what puts a repeated producer next to its first entry.
   //
   // Commits: a producer may appear once, as in LightValidator. No
   // honest node has ever listed one twice (the commits of a block are
   // stored once per producer).
   //
   // Prepares: a repeated producer is verified like any other entry and
   // counted once, not refused. A node that predates the fix to
   // block_info::confirm can list one producer's prepare twice in a
   // view change during a BFT -> CFT joint consensus, and refusing it
   // would cost that node its view changes in a mixed network.
   //
   // What must never happen is that one producer's signature, repeated,
   // reaches the threshold.
   template <typename M>
   void verifyMsigOn(auto&              chain,
                     const auto&        revision,
                     const Checksum256& id,
                     const auto&        confirms,
                     const ProducerSet& prods)
   {
      constexpr bool repeatsAllowed = std::is_same_v<M, PrepareMessage>;
      AccountNumber  prevAccount{};
      std::size_t    distinct = 0;
      // A list this short cannot hold a threshold of producers; don't
      // verify any signature for it.
      if (confirms.size() < prods.threshold())
         check(false, "Not enough confirmations: " + std::to_string(confirms.size()) + "/" +
                          std::to_string(prods.threshold()) + " (" + prods.to_string() + ")");
      for (const ProducerConfirm& confirm : psio::value_of(confirms))
      {
         const auto& [prod, sig] = confirm;
         if (!repeatsAllowed || distinct == 0 || prod != prevAccount)
         {
            check(prevAccount < prod, "Confirmations must be ordered by producer");
            prevAccount = prod;
            ++distinct;
         }
         auto claim = prods.getClaim(prod);
         if (!claim)
            check(false, "Not a valid producer: " + prod.str() + " (" + prods.to_string() + ")");
         M    originalMsg{id, prod, *claim};
         auto msg = serializeUnsignedMessage(originalMsg);
         chain.verify(revision, {msg.data(), msg.size()}, *claim, sig);
      }
      if (distinct < prods.threshold())
         check(false, "Not enough confirmations: " + std::to_string(distinct) +
                          " distinct producers/" + std::to_string(prods.threshold()) + " (" +
                          prods.to_string() + ")");
   }

   // The light check of a header that ends a change of BFT producers, on
   // a chain alone (basic_bft_consensus::light_verify is this for such
   // producers): the BlockConfirm the header came with is of a block of
   // the change, by a threshold of the producers before it and of those
   // after it. The block it is of. The twin of the BFT part of
   // light_verify in rust/node/psinode/src/snapshot.rs.
   BlockNum bftLightVerify(auto&                                 chain,
                           const LightHeaderState&               state,
                           const BlockInfo&                      info,
                           const psio::shared_pssz<SignedBlock>& block)
   {
      if (!block->auxConsensusData())
         throw std::runtime_error("Consensus data missing for producer change");
      auto commits = exactPssz<BlockConfirm>(std::span<const char>{*block->auxConsensusData()});
      // (the range a block's data is held to as it arrives:
      // validate_aux_consensus_data)
      check(commits.blockNum >= info.header.commitNum && commits.blockNum <= info.header.blockNum,
            "blockNum out of range");

      const ExtendedBlockId* committed = nullptr;
      for (auto& xid : state.pendingBlocks)
      {
         if (xid.num() == commits.blockNum)
         {
            committed = &xid;
         }
      }
      if (!committed)
         throw std::runtime_error("Missing committed block");

      verifyMsigOn<CommitMessage>(chain, state.producers->authState->revision, committed->id(),
                                  commits.commits, *state.producers);
      check(!!state.nextProducers, "nextProducers required during joing consensus");
      check(!!commits.nextCommits, "nextCommits required during joint consensus");
      verifyMsigOn<CommitMessage>(chain, state.nextProducers->authState->revision, committed->id(),
                                  *commits.nextCommits, *state.nextProducers);
      return commits.blockNum;
   }

   // What became of the consensus data a block came with
   // (validate_aux_consensus_data; gofractally/psibase#2504).
   struct BlockData
   {
      enum Kind
      {
         // Verified, and used: stored, and what it proves irreversible is.
         used,
         // The node does not hold the state of the block it names, or it
         // could not run a check (a failure of its own, which says
         // nothing of the data): not looked at further, not used, not
         // stored.
         notChecked,
         // It is not data that holds, and `why`.
         failed,
      };
      Kind        kind = used;
      std::string why;
   };

   // The largest consensus data an ordinary block (one that does not end a
   // change of the producers) is taken with.
   inline constexpr std::size_t maxRelayedDataBytes = std::size_t{1} << 20;

   // What a BlockConfirm names and how many signatures it lists, read
   // from its bytes without unpacking them: the block's number, the number
   // of `commits`, and of `nextCommits` if they are there. The twin of
   // confirm_counts in rust/node/psinode/src/snapshot.rs.
   //
   // It is written out here, by the rules of the checked readers the Rust
   // function is made of (psio's pssz_checked.rs: field_bytes,
   // sequence_count; pssz_view.rs: try_has_value), and not on psio's C++
   // view: that view is safe to read but takes more (a list whose first
   // offset is 0 or not a multiple of four, an optional whose selector is
   // neither 0 nor 1), and the two nodes are to refuse the same bytes at
   // this step.
   struct ConfirmCounts
   {
      BlockNum                   blockNum = 0;
      std::size_t                commits  = 0;
      std::optional<std::size_t> nextCommits;
   };
   inline ConfirmCounts confirmCounts(std::span<const char> aux)
   {
      auto refuse = [](const char* what) -> std::size_t
      { throw std::runtime_error(std::string("BlockConfirm: ") + what); };
      auto le32 = [&](std::span<const char> bytes, std::size_t at) -> std::size_t
      {
         if (bytes.size() < 4 || at > bytes.size() - 4)
            return refuse("an offset is cut short");
         std::uint32_t value;
         std::memcpy(&value, bytes.data() + at, 4);
         return value;
      };
      // The record: the size of its fixed part; the fixed part (blockNum,
      // then an offset of four bytes for each member after it, counted
      // from the start of the fixed part; members at the end that are
      // absent have none); the members' bytes.
      const std::size_t fixed = le32(aux, 0);
      const auto        body  = aux.subspan(4);
      if (fixed > body.size())
         refuse("the fixed part is cut short");
      // blockNum and commits are not optional
      if (fixed < 8)
         refuse("a required member is absent");
      // The bytes of the member whose offset is at `slot`: from there to
      // where the next member's begin, or to the end of the record.
      auto member = [&](std::size_t slot) -> std::span<const char>
      {
         const std::size_t begin = le32(body, slot);
         const std::size_t end   = slot + 8 <= fixed ? le32(body, slot + 4) : body.size();
         if (begin < fixed || begin > end || end > body.size())
            refuse("a member's offset is not in the record");
         return body.subspan(begin, end - begin);
      };
      // A list of elements of variable size: empty is no bytes; else the
      // first offset of its table says how many there are.
      auto count = [&](std::span<const char> list) -> std::size_t
      {
         if (list.empty())
            return 0;
         const std::size_t first = le32(list, 0);
         if (first == 0 || first % 4 != 0 || first > list.size())
            refuse("the offsets of a list are not a table");
         return first / 4;
      };
      ConfirmCounts result;
      result.blockNum = static_cast<BlockNum>(le32(body, 0));
      result.commits  = count(member(4));
      if (fixed > 8)
      {
         if (fixed < 12)
            refuse("a required member is absent");
         // An optional list: one byte says whether it is there
         const auto next = member(8);
         if (!next.empty() && next[0] == 1)
            result.nextCommits = count(next.subspan(1));
         else if (!(next.size() == 1 && next[0] == 0))
            refuse("the selector of an optional member");
      }
      return result;
   }

   inline std::string tooManySignatures(BlockNum blockNum)
   {
      return "the consensus data of block " + std::to_string(blockNum) +
             " has more signatures than the producers it is checked against";
   }

   // The id of block `num` on the chain that the block of `state` is on:
   // taken from that block's own ancestry, not from the best chain by
   // number (a block on a fork names blocks of its fork). The states the
   // node holds are walked back; below the irreversible block, where it
   // holds none, the chain is one and the id is the chain's at that
   // number. It throws if the ancestry cannot be had (a state above the
   // irreversible block is missing on the way; no block the node holds is
   // like that: a block is taken only onto a state it holds). The twin of
   // ancestor_id in rust/node/psinode/src/snapshot.rs.
   Checksum256 ancestorId(auto& chain, const BlockHeaderState* state, BlockNum num)
   {
      check(num <= state->blockNum(), "blockNum out of range");
      const BlockHeaderState* at = state;
      while (at->blockNum() > num)
      {
         const BlockHeaderState* prev = chain.get_state(at->info.header.previous);
         if (!prev)
         {
            if (at->blockNum() - 1 <= chain.commit_index())
               return chain.get_block_id(num);
            throw std::runtime_error("the ancestry of block " +
                                     std::to_string(state->blockNum()) + " is not held");
         }
         at = prev;
      }
      return at->blockId();
   }

   // THE check of consensus data that is stored under a block's id or that
   // a block carries: exactly a BlockConfirm; of a block from `commitNum`
   // to `blockNum` (the carrying block's commitNum and its own number,
   // both inclusive); with no more signatures than `producers`, and
   // `next`, have producers (looked at before anything is unpacked);
   // signed by `producers`, and by `next` if a change is pending, over
   // idOf(the number the confirm names). The number. Under CFT no data
   // passes. The twin of verify_block_data in
   // rust/node/psinode/src/snapshot.rs (gofractally/psibase#2503, #2504).
   BlockNum verifyBlockData(auto&                 chain,
                            BlockNum              commitNum,
                            BlockNum              blockNum,
                            const ProducerSet&    producers,
                            const ProducerSet*    next,
                            auto&&                idOf,
                            std::span<const char> aux)
   {
      const auto counts = confirmCounts(aux);
      check(counts.blockNum >= commitNum && counts.blockNum <= blockNum,
            "blockNum out of range");
      check(producers.algorithm == ConsensusAlgorithm::bft,
            "a BlockConfirm of a block that is not under BFT");
      if (counts.commits > producers.size() ||
          counts.nextCommits.value_or(0) > (next ? next->size() : 0))
         throw std::runtime_error(tooManySignatures(blockNum));
      auto commits = exactPssz<BlockConfirm>(aux);
      auto revision = [](const ProducerSet& set)
      {
         check(!!set.authState, "Auth services not loaded");
         return set.authState->revision;
      };
      const Checksum256 id = idOf(commits.blockNum);
      verifyMsigOn<CommitMessage>(chain, revision(producers), id, commits.commits, producers);
      if (next)
      {
         check(!!commits.nextCommits, "nextCommits required during joint consensus");
         verifyMsigOn<CommitMessage>(chain, revision(*next), id, *commits.nextCommits, *next);
      }
      else
      {
         check(!commits.nextCommits, "Unexpected nextCommits outside joint consensus");
      }
      return commits.blockNum;
   }

   // verifyBlockData for the data of the block of `state` (what it came
   // with, or the row under its id): the sets are those of that block's
   // own state (a block that ends a change holds the set before as current
   // and the set after as next, so the confirm of an earlier block that it
   // came with passes), and the id of the block named is taken from that
   // block's own ancestry (ancestorId).
   BlockNum verifyBlockDataOf(auto&                   chain,
                              const BlockHeaderState* state,
                              std::span<const char>   aux)
   {
      return verifyBlockData(
          chain, state->info.header.commitNum, state->blockNum(), *state->producers,
          state->nextProducers.get(),
          [&](BlockNum num) { return ancestorId(chain, state, num); }, aux);
   }

   template <typename Base, typename Timer>
   struct basic_bft_consensus : Base
   {
      using Base::_state;
      using Base::active_producers;
      using Base::chain;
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
      enum class confirm_type
      {
         prepare,
         commit
      };

      // Checks that `confirms` holds valid signatures of M{id, producer, claim}
      // from at least a threshold of *distinct* producers of `prods`
      // (verifyMsigOn, which says what a list must be).
      template <typename M>
      void verifyMsig(const auto&        revision,
                      const Checksum256& id,
                      const auto&        confirms,
                      const ProducerSet& prods)
      {
         verifyMsigOn<M>(chain(), revision, id, confirms, prods);
      }

      // (for the node's light records, ForkDb::onConfirmVerify)
      void verify_block_confirm(const BlockHeaderState* state, std::span<const char> confirm)
      {
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
            return Base::verify_block_confirm(state, confirm);
         auto data = exactPssz<BlockConfirm>(confirm);
         check(data.blockNum == state->blockNum(), "BlockConfirm of another block");
         verifyIrreversibleSignature(data, state);
      }

      // (for the consensus data the node stores under a block's id,
      // ForkDb::onBlockDataVerify. Whatever the algorithm of the block:
      // under CFT no data passes.)
      BlockNum verify_block_data(const BlockHeaderState* state, std::span<const char> data)
      {
         return verifyBlockDataOf(chain(), state, data);
      }

      void verifyIrreversibleSignature(const BlockConfirm& commits, const BlockHeaderState* state)
      {
         verifyMsig<CommitMessage>(state->getProdsAuthRevision(), state->blockId(), commits.commits,
                                   *state->producers);
         if (state->nextProducers)
         {
            check(!!commits.nextCommits, "nextCommits required during joint consensus");
            verifyMsig<CommitMessage>(state->nextProducers->authState->revision, state->blockId(),
                                      *commits.nextCommits, *state->nextProducers);
         }
         else
         {
            check(!commits.nextCommits, "Unexpected nextCommits outside joint consensus");
         }
      }

      struct block_confirm_data
      {
         explicit block_confirm_data(const std::shared_ptr<ProducerSet>& ptr)
             : block_confirm_data(ptr ? ptr->size() : 0)
         {
         }
         explicit block_confirm_data(std::size_t num_producers)
             : confirms{boost::dynamic_bitset<>{num_producers},
                        boost::dynamic_bitset<>{num_producers}}
         {
         }
         boost::dynamic_bitset<> confirms[2];
         confirm_result          confirm(std::optional<std::size_t> idx,
                                         confirm_type               type,
                                         std::size_t                threshold)
         {
            auto& c = confirms[static_cast<unsigned>(type)];
            if (idx && !c[*idx])
            {
               c[*idx]    = true;
               auto count = c.count();
               if (count == threshold)
               {
                  return confirm_result::confirmed;
               }
               else if (count > threshold)
               {
                  return confirm_result::duplicate;
               }
               else
               {
                  return confirm_result::unconfirmed;
               }
            }
            return confirmed(type, threshold);
         }
         confirm_result confirmed(confirm_type type, std::size_t threshold) const
         {
            if (confirms[static_cast<unsigned>(type)].count() >= threshold)
            {
               return confirm_result::duplicate;
            }
            else
            {
               return confirm_result::unconfirmed;
            }
         }
      };

      struct block_info
      {
         explicit block_info(const BlockHeaderState* irreversible)
             : confirmations{block_confirm_data{irreversible->producers},
                             block_confirm_data{irreversible->nextProducers}},
               producers{irreversible->producers, irreversible->nextProducers}
         {
         }
         block_info(const auto& chain, const BlockHeaderState* state)
             : block_info(chain.get_state(chain.get_block_id(state->info.header.commitNum)))
         {
         }
         block_info(std::shared_ptr<ProducerSet> p0, std::shared_ptr<ProducerSet> p1)
             : confirmations{block_confirm_data{p0}, block_confirm_data{p1}},
               producers{std::move(p0), std::move(p1)}
         {
         }
         block_confirm_data                         confirmations[2];
         std::shared_ptr<ProducerSet>               producers[2];
         std::vector<SignedMessage<PrepareMessage>> prepares;
         std::vector<SignedMessage<CommitMessage>>  commits;
         bool                                       committedByBlock = false;
         void add_message(const SignedMessage<PrepareMessage>& msg) { prepares.push_back(msg); }
         void add_message(const SignedMessage<CommitMessage>& msg) { commits.push_back(msg); }
         static void get_type(const PrepareMessage&) { return confirm_type::prepare; }
         static void get_type(const CommitMessage&) { return confirm_type::commit; }
         bool        confirm(const std::optional<std::size_t>& idx0,
                             const std::optional<std::size_t>& idx1,
                             confirm_type                      type,
                             const auto&                       msg)
         {
            if (idx0 && !confirmations[0].confirms[static_cast<unsigned>(type)][*idx0] ||
                idx1 && !confirmations[1].confirms[static_cast<unsigned>(type)][*idx1])
            {
               add_message(msg);
            }
            auto result = confirmations[0].confirm(idx0, type, producers[0]->threshold());
            if (producers[1])
            {
               if (producers[1]->algorithm == ConsensusAlgorithm::bft ||
                   type == confirm_type::commit)
               {
                  result &= confirmations[1].confirm(idx1, type, producers[1]->threshold());
               }
               else if (idx1)
               {
                  // The prepares of a CFT group are not counted, but the
                  // message is now known. Without this the test above finds
                  // it new every time it arrives, it is stored again, and
                  // make_view_change lists the producer once per copy.
                  confirmations[1].confirms[static_cast<unsigned>(type)][*idx1] = true;
               }
            }
            return result == confirm_result::confirmed;
         }
         bool confirmed(confirm_type type) const
         {
            auto result = confirmations[0].confirmed(type, producers[0]->threshold());
            if (producers[1])
            {
               if (producers[1]->algorithm == ConsensusAlgorithm::bft ||
                   type == confirm_type::commit)
               {
                  result &= confirmations[1].confirmed(type, producers[1]->threshold());
               }
            }
            return result != confirm_result::unconfirmed;
         }
      };

      struct view_info
      {
         TermNum                                         term;
         std::optional<SignedMessage<ViewChangeMessage>> best_message;
      };

      std::map<Checksum256, block_info> confirmations;
      // Checks of a block's consensus data that failed and have not been
      // counted against a connection yet (take_data_failures)
      std::uint32_t dataFailures = 0;
      std::vector<view_info>            producer_views[2];
      // Blocks that are referenced by view change messages
      // When such a block is received, it requires the subtree
      // to be re-evaluated
      std::vector<Checksum256> pendingBlocks;

      using BlockOrder = decltype(std::declval<BlockHeaderState>().order());

      // best_prepared: the best block this node has seen prepared by a
      // quorum; its view changes name it.
      // best_confirm: the best block this producer itself has prepared or
      // committed; is_forbidden_fork keeps it from signing for a block that
      // conflicts with it.
      // Both are promises to the other producers, as is current_term (the
      // view this producer has announced). They are recorded
      // (save_consensus_record) before the message that makes the promise
      // is signed, and read back when the node starts: a producer that
      // forgot them could prepare or commit, after a restart, a block that
      // conflicts with one it signed for before.
      BlockOrder best_prepared = {};
      BlockOrder best_confirm  = {};

      // The prepares of best_prepared as they were last recorded or read
      // back. After a restart `confirmations` is empty, and a view change
      // of the leader is only accepted with them.
      struct prepared_proof
      {
         Checksum256                                 id = {};
         std::vector<ProducerConfirm>                prepares;
         std::optional<std::vector<ProducerConfirm>> nextPrepares;
      };
      prepared_proof _recorded_proof;
      // best_prepared as it was read back from the record, until the node
      // has the block again
      Checksum256 _restored_prepared = {};

      static ConsensusRecordBlock to_record(const BlockOrder& order)
      {
         return {std::get<0>(order), std::get<1>(order), std::get<2>(order)};
      }
      static BlockOrder from_record(const ConsensusRecordBlock& block)
      {
         return {block.term, block.blockNum, block.id};
      }
      static std::vector<ConsensusRecordConfirm> to_record(
          const std::vector<ProducerConfirm>& confirms)
      {
         std::vector<ConsensusRecordConfirm> result;
         for (const auto& [producer, signature] : confirms)
            result.push_back({producer, signature});
         return result;
      }
      static std::vector<ProducerConfirm> from_record(
          const std::vector<ConsensusRecordConfirm>& confirms)
      {
         std::vector<ProducerConfirm> result;
         for (const auto& [producer, signature] : confirms)
            result.push_back({producer, signature});
         return result;
      }

      void fill_consensus_record(ConsensusRecord& record)
      {
         Base::fill_consensus_record(record);
         record.bestConfirm  = to_record(best_confirm);
         record.bestPrepared = to_record(best_prepared);
         auto id             = orderToXid(best_prepared).id();
         if (id != Checksum256{})
         {
            if (auto* state = chain().get_state(id))
            {
               auto view_change = make_view_change(state);
               _recorded_proof  = {id, std::move(view_change.prepares),
                                   std::move(view_change.nextPrepares)};
            }
            else if (_recorded_proof.id != id)
            {
               _recorded_proof = {id, {}, {}};
            }
            record.prepares = to_record(_recorded_proof.prepares);
            if (_recorded_proof.nextPrepares)
               record.nextPrepares = to_record(*_recorded_proof.nextPrepares);
         }
      }

      void restore_consensus_record(const ConsensusRecord& record)
      {
         Base::restore_consensus_record(record);
         if (auto confirm = from_record(record.bestConfirm); confirm > best_confirm)
         {
            best_confirm = confirm;
         }
         if (auto prepared = from_record(record.bestPrepared); prepared > best_prepared)
         {
            best_prepared      = prepared;
            _restored_prepared = record.bestPrepared.id;
            _recorded_proof    = {record.bestPrepared.id, from_record(record.prepares), {}};
            if (record.nextPrepares)
               _recorded_proof.nextPrepares = from_record(*record.nextPrepares);
         }
      }

      Timer                     _new_term_timer;
      TermNum                   _ready_term    = -1;
      std::chrono::milliseconds _timeout       = std::chrono::seconds(10);
      std::chrono::milliseconds _timeout_delta = std::chrono::seconds(5);
      Timer                     _sync_term_timer;

      template <typename ExecutionContext>
      explicit basic_bft_consensus(ExecutionContext& ctx)
          : Base(ctx), _new_term_timer(ctx), _sync_term_timer(ctx)
      {
      }

      std::tuple<const std::shared_ptr<ProducerSet>&, const std::shared_ptr<ProducerSet>&>
      get_producers(const BlockHeaderState* state)
      {
         return {state->producers, state->nextProducers};
      }

      // TODO: reduce code bloat by passing msg through as const void*
      //
      // \p claim is the signer of \p msg. Every caller has it already (it
      // made the message, or it unpacked the signer to check the
      // producer), so it is passed in and the message's signer is not
      // unpacked again here: an unpack of a Claim allocates and copies
      // the key.
      bool confirm(const BlockHeaderState* state,
                   AccountNumber           producer,
                   const Claim&            claim,
                   confirm_type            type,
                   const auto&             msg)
      {
         const auto& [p0, p1] = get_producers(state);
         if (p0->size() == 0)
         {
            return true;
         }
         auto idx0 = p0->getIndex(producer, claim);
         auto idx1 = p1 ? p1->getIndex(producer, claim) : std::optional<std::size_t>();
         if (idx0 || idx1)
         {
            auto [iter, inserted] =
                confirmations.try_emplace(state->blockId(), std::move(p0), std::move(p1));
            return iter->second.confirm(idx0, idx1, type, msg);
         }
         else
         {
            // TODO: This shouldn't be possible, because we've already
            // validated the producer.
            throw std::runtime_error("Wrong signer for block");
         }
      }

      bool prepare(const BlockHeaderState* state,
                   AccountNumber           producer,
                   const Claim&            claim,
                   const auto&             msg)
      {
         return confirm(state, producer, claim, confirm_type::prepare, msg);
      }

      bool commit(const BlockHeaderState* state,
                  AccountNumber           producer,
                  const Claim&            claim,
                  const auto&             msg)
      {
         return confirm(state, producer, claim, confirm_type::commit, msg);
      }

      void addIrreversibleCommits(const BlockHeaderState*             state,
                                  const std::vector<ProducerConfirm>& confirms,
                                  const ProducerSet&                  prods)
      {
         for (const auto& confirm : confirms)
         {
            const auto& [prod, sig] = confirm;
            auto claim              = prods.getClaim(prod);
            if (!claim)
               check(false, "Not a valid producer: " + prod.str() + " (" + prods.to_string() + ")");
            CommitMessage originalMsg{state->blockId(), prod, *claim};
            commit(state, prod, *claim,
                   SignedMessage<CommitMessage>{std::move(originalMsg), sig});
         }
      }

      void addBlockConfirm(const BlockConfirm& commits, const BlockHeaderState* state)
      {
         addIrreversibleCommits(state, commits.commits, *state->producers);
         if (state->nextProducers)
         {
            check(commits.nextCommits.has_value(), "nextCommits required during joint consensus");
            addIrreversibleCommits(state, *commits.nextCommits, *state->nextProducers);
         }
         else
         {
            check(!commits.nextCommits, "Unexpected nextCommits outside joint consensus");
         }
      }

      bool isCommitted(const BlockHeaderState* state)
      {
         auto pos = confirmations.find(state->blockId());
         return pos != confirmations.end() &&
                (pos->second.confirmed(confirm_type::commit) || pos->second.committedByBlock);
      }

      using message_type = boost::mp11::mp_push_back<typename Base::message_type,
                                                     PrepareMessage,
                                                     CommitMessage,
                                                     ViewChangeMessage,
                                                     RequestViewMessage>;
      bool is_leader()
      {
         if (auto idx = active_producers[0]->getIndex(self))
         {
            auto num_producers = active_producers[0]->size();
            return *idx == current_term % num_producers;
         }
         return Base::is_sole_producer();
      }

      std::size_t get_leader_index(TermNum term)
      {
         if (auto num_producers = active_producers[0]->size())
            return term % num_producers;
         else
            return 0;
      }

      static bool is_leader(const ProducerSet& producers, TermNum term, AccountNumber prod)
      {
         auto num_producers = producers.size();
         if (auto idx = producers.getIndex(prod))
         {
            return *idx == term % num_producers;
         }
         return num_producers == 0;
      }

      void cancel()
      {
         _new_term_timer.cancel();
         producer_views[0].clear();
         producer_views[1].clear();
         Base::cancel();
      }
      // The node is stopping (blocknet::async_shutdown). It moves no view
      // from here on, so the timer of the view (10 seconds or more, set
      // again at every commit) and the timer that announces its view again
      // are not left waiting: the node's context ends when it has nothing
      // left to wait for, and would not end before they do.
      void async_shutdown(bool clean = true)
      {
         Base::async_shutdown(clean);
         _new_term_timer.cancel();
         _sync_term_timer.cancel();
      }
      void set_producers(
          std::pair<std::shared_ptr<ProducerSet>, std::shared_ptr<ProducerSet>> prods)
      {
         // (The chain may have got its first block just now: the record
         // can be matched to it.)
         Base::match_consensus_record();
         if (prods.first->algorithm != ConsensusAlgorithm::bft)
         {
            _new_term_timer.cancel();
            producer_views[0].clear();
            producer_views[1].clear();
            // (no BFT set: nothing is held for its peers' answers)
            Base::recall_hold_over();
            return Base::set_producers(std::move(prods));
         }
         bool start_bft =
             !active_producers[0] || active_producers[0]->algorithm != ConsensusAlgorithm::bft;
         if (start_bft)
         {
            PSIBASE_LOG(logger, info) << "Switching consensus: BFT";
            Base::cancel();
            if (_state == producer_state::candidate)
            {
               _state = producer_state::follower;
            }
         }
         bool new_producers  = !active_producers[0] || *active_producers[0] != *prods.first;
         bool need_view_sync = false;
         // Whether this call makes the node a producer of a set that it
         // was not a producer of before the call. The sets are compared
         // by what they say (the algorithm, the names and their keys),
         // not as objects: two heads with the same producers have two
         // objects. Only that starts the time for its peers' answers
         // again: see recall_holds.
         bool recall_new_set = false;
         if (this->_recall_open)
         {
            auto was_member_of = [&](const ProducerSet& set)
            {
               for (std::size_t group : {0, 1})
               {
                  if (active_producers[group] && !producer_views[group].empty() &&
                      active_producers[group]->isProducer(self) &&
                      active_producers[group]->algorithm == set.algorithm &&
                      active_producers[group]->activeProducers == set.activeProducers)
                     return true;
               }
               return false;
            };
            for (const auto& set : {prods.first, prods.second})
            {
               if (set && set->isProducer(self) && !was_member_of(*set))
                  recall_new_set = true;
            }
         }
         if (start_bft || new_producers)
         {
            producer_views[0].clear();
            producer_views[0].resize(prods.first->size());
            need_view_sync = true;
         }
         if ((!active_producers[1] && prods.second) ||
             (prods.second && *active_producers[1] == *prods.second))
         {
            producer_views[1].clear();
            producer_views[1].resize(prods.second->size());
            need_view_sync = true;
         }
         else if (!prods.second)
         {
            producer_views[1].clear();
         }
         if (new_producers || active_producers[1] != prods.second)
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
               maybe_start_timer();
               // If we became a producer due to renaming ourselves, instead of
               // because the producer set changed, this might not have been set
               // previously.
               need_view_sync = true;
            }
            else if (start_bft)
            {
               maybe_start_timer();
            }
         }
         else
         {
            if (_state != producer_state::shutdown)
            {
               if (_state != producer_state::nonvoting)
               {
                  PSIBASE_LOG(logger, info) << "Node is non-voting";
                  _new_term_timer.cancel();
                  stop_leader();
                  this->drop_deferred_transactions();
               }
               _state = producer_state::nonvoting;
            }
         }
         // (A producer without a record that has not asked under this
         // name yet, or that is a producer of a set it was not in
         // before, asks now: see recall_holds.)
         if (this->_recall_open && is_producer())
         {
            if (!this->_recall_asked || recall_new_set)
               need_view_sync = true;
         }
         else
         {
            // (no producer: nothing is held, and the time of a hold
            // that was running is counted)
            Base::recall_hold_over();
         }
         if (need_view_sync)
         {
            // A producer without a record asks first: its first
            // signature waits for the answers ("What this producer
            // signed before", WHEN), so sync_current_term below signs
            // nothing yet. For every other node the order is what it
            // was. The time for the answers counts from here only if the
            // node has become a producer of a set it was not in
            // (recall_new_set), or has not asked yet. This is also
            // reached when nothing of that kind happened: a fork switch
            // between heads with equal sets, and every call during joint
            // consensus (the condition on the second set above). Then
            // the question is put again and the time that runs is left
            // as it is.
            bool asks_first = this->_recall_open;
            if (asks_first)
            {
               network().multicast(RequestViewMessage{});
               if (is_producer() && (!this->_recall_asked || recall_new_set))
                  Base::recall_asked();
            }
            sync_current_term();
            if (!asks_first)
               network().multicast(RequestViewMessage{});
         }
         assert(producer_views[0].size() == active_producers[0]->size());
         assert(!active_producers[1] || producer_views[1].size() == active_producers[1]->size());
      }

      void start_timer()
      {
         if (_state == producer_state::follower || _state == producer_state::leader)
         {
            _new_term_timer.expires_after(_timeout);
            _new_term_timer.async_wait(
                [this, old_term = current_term](const std::error_code& ec)
                {
                   if (!ec && old_term == current_term)
                   {
                      auto committed = chain().get_block_by_num(chain().commit_index());
                      if (!committed || (*committed)->block().header().term() < current_term)
                      {
                         // If we have not committed a block in the current term, increase the block timer
                         //_timeout += _timeout_delta;
                         _timeout = _timeout * 3 / 2;
                         PSIBASE_LOG(logger, info)
                             << "Increased consensus timeout to " << _timeout.count() << " ms";
                      }
                      increase_view();
                   }
                });
         }
      }

      // returns true if a quorum of producers are believed to be in the current term.
      bool is_term_ready() { return get_subtree_from_leader() != nullptr; }

      // If the leader has provided a view change that is viable
      // as the root of the current view, return it. Otherwise,
      // return nullptr.
      BlockHeaderState* get_subtree_from_leader()
      {
         auto& leader_view = producer_views[0][get_leader_index(current_term)];
         if (leader_view.term != current_term)
         {
            PSIBASE_LOG(logger, debug)
                << "Leader "
                << (active_producers[0]->activeProducers.begin() + get_leader_index(current_term))
                       ->first.str()
                << " not in current term " << current_term << ": "
                << print_function{[&](std::ostream& os) { print_views(os, 0); }};
            return nullptr;
         }
         if (!leader_view.best_message)
         {
            PSIBASE_LOG(logger, debug) << "View change missing message";
            return nullptr;
         }
         Checksum256       id    = leader_view.best_message->data->best_prepared();
         BlockHeaderState* state = chain().get_state(id);
         // A view change whose block this node cannot check (it names no
         // block, or a committed block whose state is gone) carries no
         // prepares that could be verified. The view then starts from this
         // node's last irreversible block, and that is safe when that
         // block is at least as good as what the leader says it prepared:
         // the term it names must not be above the irreversible block's.
         // (The block it names, if any, is at or below that block.) A
         // producer that signed a commit for a later block holds a pair
         // above that limit and is not counted. With a higher term the
         // pair (best_prepared_term, best_prepared) would be an unproven
         // limit that outranks the view changes of producers holding real
         // prepares, and the view would start below a block they
         // committed (gofractally/psibase#2450; the Rust node's
         // `get_subtree_from_leader`, the same rule). If the irreversible
         // block's state cannot be had, only 0 passes.
         auto unproven = [&](const char* what) -> BlockHeaderState*
         {
            auto*   root  = chain().get_state(chain().get_block_id(chain().commit_index()));
            TermNum limit = root ? root->info.header.term : 0;
            TermNum term  = leader_view.best_message->data->best_prepared_term();
            if (term > limit)
            {
               PSIBASE_LOG(logger, warning)
                   << "invalid view change: " << what << " in term " << term
                   << ", above the irreversible block's term " << limit;
               return nullptr;
            }
            return root;
         };
         if (id == Checksum256{})
         {
            state = unproven("no block");
            if (!state)
               return nullptr;
         }
         else if (state)
         {
            // check prepares
            if (!validate_view_change(state, leader_view))
            {
               PSIBASE_LOG(logger, debug) << "View change validation failed";
               return nullptr;
            }
         }
         if (!state)
         {
            if (chain().get_block_id(getBlockNum(id)) == id)
            {
               // The block is committed and its state is gone. An honest
               // leader that still has the state sends the block's term
               // and the prepares; one that has dropped it too sends term
               // 0 (make_view_change). Both are at or below the
               // irreversible block's term.
               state = unproven("an irreversible block");
               if (!state)
                  return nullptr;
            }
            else
            {
               PSIBASE_LOG(logger, debug) << "leader view change refers to unknown state";
               return nullptr;
            }
         }

         auto n = std::count_if(
             producer_views[0].begin(), producer_views[0].end(),
             [current_term = current_term,
              limit        = by_best_prepared(*leader_view.best_message->data)](const auto& v)
             {
                return v.term == current_term && v.best_message &&
                       by_best_prepared(*v.best_message->data) <= limit;
             });
         if (!is_term_ready(0, *leader_view.best_message))
         {
            PSIBASE_LOG(logger, debug)
                << "Not enough producers in the current term " << current_term << ": "
                << print_function{[&](std::ostream& os)
                                  { print_views(os, 0, *leader_view.best_message); }};
            return nullptr;
         }
         if (active_producers[1] && !is_term_ready(1, *leader_view.best_message))
         {
            PSIBASE_LOG(logger, debug)
                << "Not enough joint producers in the current term " << current_term << ": "
                << print_function{[&](std::ostream& os)
                                  { print_views(os, 1, *leader_view.best_message); }};
            return nullptr;
         }
         PSIBASE_LOG(logger, debug) << "Term " << current_term << " ready";
         return state;
      }

      void print_views(std::ostream&                           os,
                       int                                     group,
                       const SignedMessage<ViewChangeMessage>& leader_msg)
      {
         os << '[';
         bool first = true;
         for (std::size_t i = 0; i < producer_views[group].size(); ++i)
         {
            const auto& view = producer_views[group][i];
            const auto& prod = (active_producers[group]->activeProducers.begin() + i)->first;
            if (first)
            {
               first = false;
            }
            else
            {
               os << ' ';
            }
            os << prod.str() << '=' << view.term;
            if (view.term == current_term &&
                !(view.best_message &&
                  by_best_prepared(*view.best_message->data) <= by_best_prepared(*leader_msg.data)))
            {
               os << '!';
            }
         }
         os << ']';
      }

      void print_views(std::ostream& os, int group)
      {
         os << '[';
         bool first = true;
         for (std::size_t i = 0; i < producer_views[group].size(); ++i)
         {
            const auto& view = producer_views[group][i];
            const auto& prod = (active_producers[group]->activeProducers.begin() + i)->first;
            if (first)
            {
               first = false;
            }
            else
            {
               os << ' ';
            }
            os << prod.str() << '=' << view.term;
         }
         os << ']';
      }

      bool is_term_ready(int group, const SignedMessage<ViewChangeMessage>& leader_msg)
      {
         auto n = std::ranges::count_if(producer_views[group],
                                        [current_term = current_term,
                                         limit = by_best_prepared(*leader_msg.data)](const auto& v)
                                        {
                                           return v.term == current_term && v.best_message &&
                                                  by_best_prepared(*v.best_message->data) <= limit;
                                        });
         return n >= active_producers[group]->threshold();
      }

      BlockHeaderState* get_subtree_from_view_change(view_info& info)
      {
         if (!info.best_message)
         {
            return nullptr;
         }
         if (info.best_message->data->best_prepared() == Checksum256{})
         {
            return chain().get_state(chain().get_block_id(chain().commit_index()));
         }
         BlockHeaderState* state = chain().get_state(info.best_message->data->best_prepared());
         if (!state)
         {
            if (getBlockNum(info.best_message->data->best_prepared()) > chain().commit_index())
            {
               pendingBlocks.push_back(info.best_message->data->best_prepared());
            }
            return nullptr;
         }
         if (!validate_view_change(state, info))
         {
            return nullptr;
         }
         return state;
      }

      bool validate_view_change(BlockHeaderState* state, view_info& info)
      {
         if (info.best_message->data->best_prepared_term() != state->info.header.term)
         {
            PSIBASE_LOG(logger, warning) << "invalid view change: wrong term";
            return false;
         }
         try
         {
            verifyMsig<PrepareMessage>(state->getProdsAuthRevision(), state->blockId(),
                                       info.best_message->data->prepares(), *state->producers);
            if (state->nextProducers && state->nextProducers->algorithm == ConsensusAlgorithm::bft)
            {
               if (auto nextPrepares = info.best_message->data->nextPrepares())
               {
                  verifyMsig<PrepareMessage>(state->nextProducers->authState->revision,
                                             state->blockId(), *nextPrepares,
                                             *state->nextProducers);
               }
               else
               {
                  PSIBASE_LOG(logger, warning) << "invalid view change: missing nextPrepares";
                  return false;
               }
            }
            else if (info.best_message->data->nextPrepares())
            {
               PSIBASE_LOG(logger, warning) << "invalid view change: unexpected nextPrepares";
               return false;
            }
         }
         catch (std::runtime_error& e)
         {
            PSIBASE_LOG(logger, warning)
                << "invalid view change term=" << info.best_message->data->term()
                << " producer=" << info.best_message->data->producer().unpack().str() << ": "
                << e.what();
            return false;
         }
         return true;
      }

      void load_prepares(const BlockHeaderState*                        state,
                         const ProducerSet&                             prods,
                         psio::pssz_view<std::vector<ProducerConfirm>> prepares)
      {
         for (const ProducerConfirm& confirm : prepares.unpack())
         {
            const auto& [prod, sig] = confirm;
            auto claim              = prods.getClaim(prod);
            check(!!claim, "Not a valid producer");
            PrepareMessage originalPrepare{state->blockId(), prod, *claim};
            on_prepare(state, prod, *claim, SignedMessage<PrepareMessage>{originalPrepare, sig});
         }
      }

      // \pre the msg has been validated, including all prepare signatures
      void load_prepares(BlockHeaderState* state, const SignedMessage<ViewChangeMessage>& msg)
      {
         load_prepares(state, *state->producers, msg.data->prepares());
         if (auto nextPrepares = msg.data->nextPrepares())
         {
            load_prepares(state, *state->nextProducers, *nextPrepares);
         }
      }

      void set_root()
      {
         // If the current producer's ViewChange for the current term is viable, use it
         // Otherwise, use the best ViewChange for the current term
         BlockHeaderState* state = get_subtree_from_leader();
         if (!state)
         {
            pendingBlocks.clear();
            view_info* best_view_change = nullptr;
            for (int i = 0; i < 2; ++i)
            {
               for (auto& view_change : producer_views[i])
               {
                  if (view_change.term == current_term)
                  {
                     BlockHeaderState* check_state = get_subtree_from_view_change(view_change);
                     if (check_state)
                     {
                        if (!best_view_change ||
                            by_best_prepared(*best_view_change->best_message->data) <
                                by_best_prepared(*view_change.best_message->data))
                        {
                           best_view_change = &view_change;
                           state            = check_state;
                        }
                     }
                     else
                     {
                        PSIBASE_LOG(logger, debug)
                            << "Cannot find subtree associated with view change";
                     }
                  }
               }
            }
            std::ranges::sort(pendingBlocks);
            auto [b, e] = std::ranges::unique(pendingBlocks);
            pendingBlocks.erase(b, e);
            if (state && is_leader())
            {
               // TODO: We should not assume that state corresponds to best_message
               load_prepares(state, *best_view_change->best_message);
               sync_current_term();
            }
            state             = chain().get_state(orderToXid(best_prepared).id());
            auto commit_index = chain().commit_index();
            if (!state || state->blockNum() < commit_index)
            {
               state = chain().get_state(chain().get_block_id(commit_index));
            }
            chain().set_subtree(state, "best prepared");
         }
         else
         {
            chain().set_subtree(state, "view change from current leader");
         }
      }

      ViewChangeMessage make_view_change(BlockHeaderState* state)
      {
         ViewChangeMessage result{.term = current_term, .producer = self};
         result.best_prepared      = state->blockId();
         result.best_prepared_term = state->info.header.term;
         auto pos                  = confirmations.find(state->blockId());
         if (state->nextProducers && state->nextProducers->algorithm == ConsensusAlgorithm::bft)
         {
            result.nextPrepares.emplace();
         }
         // (There is no entry after a restart, until a prepare arrives.)
         if (pos != confirmations.end())
         {
            for (const auto& msg : pos->second.prepares)
            {
               if (auto expected = state->producers->getClaim(msg.data->producer());
                   expected && expected == msg.data->signer())
               {
                  result.prepares.push_back({msg.data->producer(), msg.signature});
               }
               if (result.nextPrepares)
               {
                  if (auto expected = state->nextProducers->getClaim(msg.data->producer());
                      expected && expected == msg.data->signer())
                  {
                     result.nextPrepares->push_back({msg.data->producer(), msg.signature});
                  }
               }
            }
         }
         auto compareProducer = [](const auto& lhs, const auto& rhs)
         { return lhs.producer < rhs.producer; };
         std::ranges::sort(result.prepares, compareProducer);
         if (result.nextPrepares)
         {
            std::ranges::sort(*result.nextPrepares, compareProducer);
         }
         // A producer that was restarted has the prepares it recorded, and
         // possibly a few that arrived since. The recorded lists are taken
         // whenever they prove the block and the ones in memory do not,
         // both lists: a quorum of the first set that arrived since can
         // hold less than a quorum of the next set, and the record, which
         // is written from this, must never have a proof replaced by less.
         // (proves_prepared also says no to recorded lists of the wrong
         // shape: the empty ones written while the block's state was not
         // there, fill_consensus_record.)
         if (_recorded_proof.id == state->blockId() && !proves_prepared(state, result))
         {
            auto recorded         = result;
            recorded.prepares     = _recorded_proof.prepares;
            recorded.nextPrepares = _recorded_proof.nextPrepares;
            if (proves_prepared(state, recorded))
            {
               result = std::move(recorded);
            }
         }
         return result;
      }
      // Whether the prepares of a view change are those of a quorum of
      // the block's producers, and of the next set's too where the block
      // has a BFT next set; what validate_view_change asks of it at the
      // peers, without the signatures (they were verified when the
      // prepares arrived).
      static bool proves_prepared(const BlockHeaderState*  state,
                                  const ViewChangeMessage& view_change)
      {
         // (sorted by producer: make_view_change(state))
         auto distinct = [](const std::vector<ProducerConfirm>& confirms)
         {
            std::size_t n = 0;
            for (std::size_t i = 0; i < confirms.size(); ++i)
            {
               if (i == 0 || confirms[i - 1].producer != confirms[i].producer)
               {
                  ++n;
               }
            }
            return n;
         };
         if (distinct(view_change.prepares) < state->producers->threshold())
         {
            return false;
         }
         bool next_bft =
             state->nextProducers && state->nextProducers->algorithm == ConsensusAlgorithm::bft;
         if (next_bft && view_change.nextPrepares)
         {
            return distinct(*view_change.nextPrepares) >= state->nextProducers->threshold();
         }
         return !next_bft && !view_change.nextPrepares;
      }
      ViewChangeMessage make_view_change()
      {
         auto id = orderToXid(best_prepared);
         if (auto* state = chain().get_state(id.id()); state && state->blockId() != Checksum256{})
         {
            auto view_change = make_view_change(state);
            // The block is irreversible as far as this node knows: a
            // quorum of commits for it is here, or it is at or below the
            // commit point of this node's chain.
            bool irreversible =
                isCommitted(state) || (state->blockNum() <= chain().commit_index() &&
                                       chain().get_block_id(state->blockNum()) == state->blockId());
            if (proves_prepared(state, view_change) || !irreversible)
            {
               // (Not proven and not known irreversible: named as it is,
               // with what there is. That is no block this node learned
               // of from commits, so it may be one it has signed a commit
               // for, with its proof lost; its claim must stand in the
               // count of a ready view whether the peers can verify it or
               // not.)
               return view_change;
            }
            // best_prepared is also raised by a quorum of commits
            // (on_commit, and the proof a later block carries,
            // validate_aux_consensus_data), and a node that is sent the
            // commits is not always sent the prepares: a node that was no
            // producer holds those the peer that sent it the block had by
            // then. A view change that names a block must carry the
            // prepares of a quorum (validate_view_change at the peers), so
            // this one names no block: a producer signs only what it can
            // prove. Nothing is lost by that. The block is irreversible,
            // so a quorum has seen it prepared and no view becomes ready
            // below it without one of them; and every node starts a view
            // from its own irreversible block at least. If this producer
            // leads the view it takes the prepares from the first view
            // change that proves them and announces again (set_root).
            // (gofractally/psibase#2679)
            //
            // This is never a block this producer has itself seen
            // prepared (and may have signed a commit for) without the
            // commits of a quorum being here too. It holds those prepares
            // as long as it holds the block, in confirmations (dropped
            // with the block, on_erase_block) or, after a restart, in its
            // record (make_view_change(state) takes them from there); and
            // where they are lost all the same, the block is named as
            // before unless it is known irreversible. The test is made on
            // that list, both halves of it, as the peers make it. And only
            // the message is changed: best_prepared and the record stay as
            // they are.
            return ViewChangeMessage{.term = current_term, .producer = self};
         }
         else
         {
            // The absence of a state implies that a better block has been committed (The
            // fact that this block has been prepared prevents it from being forked out
            // by a worse block)
            // Therefore at least 2f+1 producers have seen a better prepared block
            // Therefore this view change will not be chosen
            // Therefore the list of prepares is not needed
            ViewChangeMessage result{
                .term = current_term, .producer = self, .best_prepared = id.id()};
            // That reasoning is about a block this node had and pruned. A
            // producer that read best_prepared back from its record can
            // also be without the block because its database is older than
            // its record (a restored backup, a loss of power). Then nothing
            // here says that a better block was committed, and the view
            // change still has to say in which view the block was prepared:
            // with term 0 it would rank below every other block, as if this
            // producer had seen nothing prepared.
            if (id.id() != Checksum256{} && id.id() == _restored_prepared &&
                chain().get_block_id(id.num()) != id.id())
            {
               result.best_prepared_term = orderToTerm(best_prepared);
            }
            return result;
         }
      }
      void sync_current_term()
      {
         // A view change announces current_term (this producer signs
         // nothing for an earlier view afterwards) and best_prepared:
         // recorded first. If that fails nothing is sent, and the timer
         // below tries again.
         if (is_producer() && !Base::save_consensus_record())
         {
            // (A producer that is waiting because it has no record
            // announces its view when the wait is over:
            // on_record_wait_over.)
            if (is_view_outdated() && !this->_abstain_until && _state != producer_state::shutdown)
            {
               _sync_term_timer.expires_after(std::chrono::seconds(30));
               _sync_term_timer.async_wait(
                   [this](const std::error_code& ec)
                   {
                      if (!ec && is_view_outdated())
                      {
                         sync_current_term();
                      }
                   });
            }
            return;
         }
         auto view_change = make_view_change();

         for_each_key(
             [&](const auto& k)
             {
                try
                {
                   view_change.signer = k;
                   auto msg           = network().sign_message(view_change);
                   set_producer_view(msg);
                   network().multicast(msg);
                }
                catch (std::exception& e)
                {
                   PSIBASE_LOG(logger, warning) << "Failed to send update view: " << e.what();
                }
             });
         // (a node that is stopping waits for nothing: async_shutdown)
         if (is_view_outdated() && _state != producer_state::shutdown)
         {
            _sync_term_timer.expires_after(std::chrono::seconds(30));
            _sync_term_timer.async_wait(
                [this](const std::error_code& ec)
                {
                   if (!ec)
                   {
                      PSIBASE_LOG(logger, info) << "Trying to sync current term";
                      if (is_view_outdated())
                      {
                         sync_current_term();
                      }
                   }
                });
         }
      }

      // The wait of a producer without a record is over
      // (blocknet::on_record_wait_over): it joins as a producer that had
      // been away does, by announcing the view it is in. If the view is
      // ready and it is the leader, receiving its own view change is what
      // makes it lead (set_producer_view).
      void on_record_wait_over()
      {
         Base::on_record_wait_over();
         if (active_producers[0] && active_producers[0]->algorithm == ConsensusAlgorithm::bft &&
             is_producer() &&
             (_state == producer_state::follower || _state == producer_state::leader))
         {
            sync_current_term();
         }
      }

      // If we were unable to sign for a view change, producer_views
      // might not match current_term.
      bool is_view_outdated()
      {
         for (std::size_t group : {0, 1})
         {
            if (active_producers[group] && !producer_views[group].empty())
            {
               if (auto idx = active_producers[group]->getIndex(self))
               {
                  if (producer_views[group][*idx].term != current_term)
                  {
                     return true;
                  }
               }
            }
         }
         return false;
      }

      void on_key_update()
      {
         Base::on_key_update();
         if (is_view_outdated())
         {
            sync_current_term();
         }
      }

      // Skip terms whose leaders have already advanced to a later view
      TermNum skip_advanced_leaders(TermNum new_term)
      {
         // Skip terms whose leaders have already advanced
         while (producer_views[0][get_leader_index(new_term)].term > new_term)
         {
            ++new_term;
         }
         return new_term;
      }

      void increase_view()
      {
         auto threshold = producer_views[0].size() * 2 / 3 + 1;
         if (std::count_if(producer_views[0].begin(), producer_views[0].end(),
                           [current_term = current_term](const auto& v)
                           { return v.term >= current_term; }) >= threshold)
         {
            set_view(skip_advanced_leaders(current_term + 1));
         }
      }

      // For a leave of `leaving` (doc/consensus/leaving.md, section 3):
      // whether the producers that stay and that this node is connected
      // to are enough for the view change the leave asks for. In each BFT
      // producer set (the next one too during a change), the producers of
      // the set other than `leaving` that are this node or that this node
      // has a route to must be a quorum of the set (two thirds and one).
      // Returns nothing when they are, and otherwise the count and the
      // quorum of the set that falls short.
      //
      // The measure is the routes: a leave goes out as one envelope for
      // each producer there is a route to, so these are the producers the
      // leave reaches, through relays too, and a route goes when the link
      // it uses does.
      //
      // Without this a producer that is told of a leave when the others
      // are gone moves to a term by itself and keeps it; a term is never
      // lowered, so it signs nothing until the others' next view change
      // (gofractally/psibase#2479).
      std::optional<std::pair<std::size_t, std::size_t>> leave_short_of_quorum(
          AccountNumber leaving)
      {
         for (const auto& set : active_producers)
         {
            if (!set || set->algorithm != ConsensusAlgorithm::bft)
               continue;
            std::size_t connected = 0;
            for (const auto& [name, claim] : set->activeProducers)
            {
               if (name != leaving && (name == self || network().is_reachable(name)))
                  ++connected;
            }
            auto quorum = set->activeProducers.size() * 2 / 3 + 1;
            if (connected < quorum)
               return std::pair{connected, quorum};
         }
         return {};
      }

      // Leaves of a leader this node did not act on because it was not
      // connected to a quorum of the producers, and leaves it did not
      // send, as a leader that stops, for the same reason.
      std::uint64_t leaves_ignored  = 0;
      std::uint64_t leaves_not_sent = 0;

      // The leader of this view has said that it is going
      // (doc/consensus/leaving.md): this producer moves to the next view
      // now, as it would when its timer for the view ends. Only while it
      // would not go there alone (leave_short_of_quorum); otherwise its
      // timer covers a leader that is gone.
      void on_leave(const LeaveMessage& msg)
      {
         if (active_producers[0] && active_producers[0]->algorithm == ConsensusAlgorithm::bft)
         {
            if (auto shortfall = leave_short_of_quorum(msg.producer))
            {
               ++leaves_ignored;
               PSIBASE_LOG(logger, info)
                   << "The leader of term " << msg.term << " (" << msg.producer.str()
                   << ") is leaving: not acted on, since this node is connected to "
                   << shortfall->first
                   << " of the producers that stay (itself counted) and a view change takes "
                   << shortfall->second << ". The timer covers a leader that is gone";
               return;
            }
            PSIBASE_LOG(logger, info) << "The leader of term " << msg.term << " ("
                                      << msg.producer.str() << ") is leaving";
            set_view(skip_advanced_leaders(current_term + 1));
         }
         else
            Base::on_leave(msg);
      }

      // The stop path of a leader (blocknet::send_leave): under BFT the
      // leave is sent only under the same count, with this node as the
      // one that leaves.
      bool can_send_leave()
      {
         if (active_producers[0] && active_producers[0]->algorithm == ConsensusAlgorithm::cft)
            return Base::can_send_leave();
         if (auto shortfall = leave_short_of_quorum(self))
         {
            ++leaves_not_sent;
            PSIBASE_LOG(logger, info)
                << "Stopping: the producers are not told that term " << current_term
                << " has lost its leader: this node has a route to " << shortfall->first
                << " of the producers that stay, and a view change takes " << shortfall->second
                << ". Their timers cover it";
            return false;
         }
         return true;
      }

      // A BFT producer signs only blocks of its own term, and a term is
      // never lowered. A producer whose term is above the one the network
      // commits in signs nothing until the others come to its term or
      // past it (the next view change): gofractally/psibase#2479.
      struct TermAhead
      {
         // This producer's term
         TermNum term;
         // The term of the newest irreversible block
         TermNum committedTerm;
         // The first block the network built in the lower term after this
         // producer was seen in its term
         BlockNum    since;
         friend bool operator==(const TermAhead&, const TermAhead&) = default;
      };
      // Set while this producer's term is above the term of the blocks
      // the network commits (note_term_ahead)
      std::optional<TermAhead> term_ahead;
      // The term note_term_ahead saw last, and the head this node had
      // when it first saw it
      std::optional<std::pair<TermNum, BlockNum>> term_ahead_mark;

      // Notes whether this producer's term is above the term of the
      // blocks the network commits, after anything that moved the head or
      // the irreversible block. Such a producer can prepare and commit
      // nothing (can_prepare, can_commit: the block's term must be its
      // own). That is so when blocks that came after this producer took
      // its term are irreversible with a lower term: two of them, since a
      // block the old leader made as the view changed can still become
      // irreversible. Said once when it begins and once when it ends, and
      // in the status (node_status.hpp).
      void note_term_ahead()
      {
         const bool signs =
             (_state == producer_state::leader || _state == producer_state::follower) &&
             active_producers[0] && active_producers[0]->algorithm == ConsensusAlgorithm::bft &&
             active_producers[0]->isProducer(self);
         const BlockNum head = chain().get_head()->blockNum;
         if (!signs || !term_ahead_mark || term_ahead_mark->first != current_term)
         {
            if (term_ahead)
            {
               PSIBASE_LOG(logger, info)
                   << "This producer was in term " << term_ahead->term
                   << " while the network committed in term " << term_ahead->committedTerm
                   << " (from block " << term_ahead->since << "): that is over, its term is "
                   << current_term << " now";
               term_ahead.reset();
            }
            if (signs)
               term_ahead_mark = std::pair{current_term, head};
            else
               term_ahead_mark.reset();
            return;
         }
         const BlockNum seenAt    = term_ahead_mark->second;
         const BlockNum committed = chain().commit_index();
         const auto*    state     = chain().get_state(chain().get_block_id(committed));
         if (!state)
            return;
         const TermNum committedTerm = state->info.header.term;
         if (committedTerm >= current_term)
         {
            if (term_ahead)
            {
               PSIBASE_LOG(logger, info)
                   << "This producer was in term " << term_ahead->term
                   << " while the network committed in term " << term_ahead->committedTerm
                   << " (from block " << term_ahead->since << "): the network commits in term "
                   << committedTerm << " now, and this producer signs again";
               term_ahead.reset();
            }
            // (blocks of a lower term that become irreversible after
            // this are not what the network builds now)
            term_ahead_mark = std::pair{current_term, head};
            return;
         }
         if (committed < seenAt + 2)
            return;
         if (term_ahead)
            term_ahead->committedTerm = committedTerm;
         else
         {
            term_ahead = TermAhead{current_term, committedTerm, seenAt + 1};
            PSIBASE_LOG(logger, warning)
                << "This producer is in term " << term_ahead->term
                << " and the network commits blocks of term " << term_ahead->committedTerm
                << " (from block " << term_ahead->since
                << " on): it can prepare and commit nothing until the other producers come to "
                   "its term, at their next view change. A term is never lowered";
         }
      }

      void set_view(TermNum term)
      {
         if (term > current_term)
         {
            PSIBASE_LOG(logger, info)
                << "view change: term=" << term << " leader="
                << active_producers[0]->activeProducers.nth(get_leader_index(term))->first.str();
            current_term = term;
            chain().setTerm(current_term);
            if (_state == producer_state::leader || _state == producer_state::follower)
            {
               sync_current_term();
            }
         }
      }

      bool compare_view_change(const ProducerSet&                  producers,
                               psio::pssz_view<ViewChangeMessage> lhs,
                               psio::pssz_view<ViewChangeMessage> rhs)
      {
         assert(lhs.producer() == rhs.producer());
         if (lhs.term() < rhs.term())
            return true;
         if (lhs.term() > rhs.term())
            return false;
         if (is_leader(producers, lhs.term(), lhs.producer()))
         {
            return by_best_prepared(lhs) < by_best_prepared(rhs);
         }
         else
         {
            return by_best_prepared(lhs) > by_best_prepared(rhs);
         }
      }

      const SignedMessage<ViewChangeMessage>* get_newer_view(
          const SignedMessage<ViewChangeMessage>& msg)
      {
         if (auto result = get_newer_view(0, msg))
            return result;
         if (active_producers[1])
            return get_newer_view(1, msg);
         return nullptr;
      }

      const SignedMessage<ViewChangeMessage>* get_newer_view(
          int                                     group,
          const SignedMessage<ViewChangeMessage>& msg)
      {
         if (producer_views[group].empty())
            return nullptr;
         if (auto idx = active_producers[group]->getIndex(msg.data->producer(), msg.data->signer()))
         {
            auto& view = producer_views[group][*idx];
            if (view.best_message &&
                compare_view_change(*active_producers[group], *msg.data, *view.best_message->data))
            {
               return &*view.best_message;
            }
         }
         return nullptr;
      }

      bool set_producer_view(TermNum term, AccountNumber prod, const Claim& claim)
      {
         bool r0 = set_producer_view(0, term, prod, claim);
         bool r1 = set_producer_view(1, term, prod, claim);
         return r0 || r1;
      }

      bool set_producer_view(const SignedMessage<ViewChangeMessage>& msg)
      {
         bool r0 = set_producer_view(0, msg);
         bool r1 = set_producer_view(1, msg);
         return r0 || r1;
      }

      bool set_producer_view(int group, const SignedMessage<ViewChangeMessage>& msg)
      {
         return set_producer_view(group, msg.data->term(), msg.data->producer(),
                                  msg.data->signer().unpack(),
                                  &msg);
      }

      bool set_producer_view(int                                     group,
                             TermNum                                 term,
                             AccountNumber                           prod,
                             const Claim&                            claim,
                             const SignedMessage<ViewChangeMessage>* msg = nullptr)
      {
         if (producer_views[group].empty())
            return false;
         bool result = false;
         if (auto idx = active_producers[group]->getIndex(prod, claim))
         {
            auto& view = producer_views[group][*idx];
            if (view.term < term)
            {
               view.term = term;
               result    = true;
            }
            if (msg &&
                (!view.best_message || compare_view_change(*active_producers[group],
                                                           *view.best_message->data, *msg->data)))
            {
               view.best_message = *msg;
               result            = true;
            }
            if (_state == producer_state::follower)
            {
               if (is_leader())
               {
                  // (Leading is signing: not while this producer waits
                  // to start its record, and not if the record cannot be
                  // written. Peers send it the view changes they hold, its
                  // own from before a restart among them, so the view can
                  // be ready and its own without it having signed
                  // anything in this life.)
                  if (is_term_ready() && !leading_forks_confirmed() &&
                      Base::save_consensus_record())
                  {
                     _state = producer_state::leader;

                     PSIBASE_LOG(logger, info) << "Starting block production for term "
                                               << current_term << " as " << self.str();
                     start_leader();
                  }
                  else
                  {
                     PSIBASE_LOG(logger, debug) << "Cannot start block production";
                  }
               }
            }
            else if (_state == producer_state::leader)
            {
               if (!is_leader() || !is_term_ready())
               {
                  stop_leader();
                  this->drop_deferred_transactions();
                  _state = producer_state::follower;
                  Base::switch_fork();
               }
            }
            maybe_start_timer();
         }
         return result;
      }

      // ---- What this producer signed before, as its peers hold it ----
      //
      // A producer normally knows what it has signed from its record. One
      // that lost the record (and waited, blocknet.hpp "the wait") starts
      // from its head and from what a threshold of the others say. Its
      // peers still hold messages it signed: its view change
      // (send_all_view_changes, at connect and when asked), and its
      // prepares and commits of the blocks they send it
      // (post_send_block). Some of what those say can be taken back, and
      // some cannot. The line between the two is whether the message is
      // tied to THIS chain.
      //
      // WHO. Only a producer that was found without a record and has not
      // signed since (Base::_recall_open). A producer that has its record
      // takes nothing from any of this: the record holds everything it
      // signed, and a replay of its own old messages changes nothing in
      // it and writes nothing. Every function below starts with that
      // test.
      //
      // WHAT IS TIED TO THIS CHAIN, and is taken:
      //
      // - Its own prepare or commit of a block that this node has
      //   (recall_own_confirm). The message names the block by id, the id
      //   covers the block's whole history, and the block is in this
      //   node's fork database: it was signed for this chain. The key
      //   must be this producer's key at the block (validate_producer)
      //   and its key now (is_own_key: a name that was registered again
      //   under another key is another signer). Then the block is one
      //   this producer confirmed (best_confirm: it prepares nothing that
      //   conflicts with it in that view, is_forbidden_fork), and it was
      //   in the block's view when it signed: it is in that view if it
      //   was in an earlier one. Both are exactly what its record would
      //   have said.
      //   A commit also says that it had seen the block prepared. That
      //   is NOT taken from the commit: best_prepared is what view
      //   changes name, and a view change that names a block must carry
      //   a quorum of prepares (validate_view_change at the peers); a
      //   leader that named a block it cannot prove would lose its view.
      //   The prepares come the ordinary way (the peers send them with
      //   the block, or in the view change below).
      //
      // - From its own view change, the block it named as prepared with
      //   the prepares, if this node has the block and the prepares are a
      //   quorum of the block's producers (recall_own_view_change; the
      //   same test a leader's view change must pass,
      //   validate_view_change). They are then counted as prepares that
      //   arrive are (load_prepares, on_prepare). Nothing in that rests
      //   on who sent the view change or what else it says: a quorum of
      //   prepares for a block of this chain is a fact about this chain,
      //   and any peer could have sent the prepares one by one. What it
      //   buys: the view change this producer signs next names no worse
      //   block than the one its peers hold. (Of two view changes of one
      //   producer for one view the others keep the one that is easier to
      //   satisfy, compare_view_change: one that named a worse block
      //   would replace the old one, and the block could then be left
      //   out of the next view although this producer had committed it.)
      //   If the node does not have the block yet (it is still
      //   syncing), the view change is kept and looked at again when the
      //   block arrives (_recall_pending, on_accept_block_header). Not in
      //   producer_views: that holds one view change for a producer, the
      //   one with the highest view, and a view change from elsewhere
      //   with a higher number would push this one out. A few are kept,
      //   by the block they name, first come; a peer that holds more than
      //   that many view changes of this producer from other chains can
      //   fill the places before the right one comes, and then nothing
      //   is taken, which is where a node is without any of this.
      //
      // WHAT IS NOT TIED TO THIS CHAIN, and is not taken: the VIEW of its
      // own view change. A ViewChangeMessage is signed over its type and
      // its fields (message_serializer.hpp, routing_base.hpp
      // verify_signature): no chain id, no producer set. The term in it
      // is a bare number. A producer that uses its key on a second chain
      // (a test network, a chain booted again, a chain forked from this
      // one) has signed view changes there, and anybody who has one can
      // send it here; it verifies, and is_own_key says the key is this
      // producer's. An earlier version of this code entered the view such
      // a message named. One replay with a huge term then moved the node
      // to a view the chain will not reach, its next save recorded it,
      // and nothing brings a single producer back: its liveness was in
      // the hands of anyone holding one old message from elsewhere, and
      // that included producers that had their record. The block named
      // in the message does not help: a chain forked from this one shares
      // blocks with it, so a known block with good prepares can stand
      // beside a foreign term. So the view is entered only on evidence
      // that is tied to the chain: this producer's own prepare or commit
      // of a block here (above), or what moves every node (a quorum of
      // prepares or commits for a block, more than a third of the
      // producers ahead).
      //
      // WHAT THAT LEAVES OPEN, plainly. This producer announced a view
      // that the others never entered, and lost its record. They keep its
      // view change (a view can last for days), and it counts toward that
      // view's quorum when they get there (is_term_ready), with the best
      // prepared block it named then. Back in the view below, the
      // producer can prepare and commit a block there; its old view
      // change does not name that block, and with f Byzantine producers
      // the next view can start from a root that excludes a block that
      // was committed with this producer's signature. The wait is what
      // stands against that (the view below has to stay undecided for
      // the whole wait, and the others have to stay out of the announced
      // view for it), and nothing else does. Closing it takes a signed
      // message that names its chain: the chain id (and the producer
      // set's epoch) in the bytes that are signed. That is a change of
      // the consensus format, for all nodes at once, and is left to the
      // team.
      //
      // WHAT A PEER CAN AND CANNOT DO with this producer's signed messages
      // from another chain (it may be Byzantine):
      // - To a producer that has its record: nothing through this code.
      //   (As before this code existed, any view change that verifies
      //   under a producer's current key is noted in producer_views, at
      //   every node, whatever chain it was signed for: the same missing
      //   chain id. One producer's entry moves nobody; more than a third
      //   of the producers' entries move everybody,
      //   check_view_change_threshold. Not new, and not cured here.)
      // - To a producer without a record: it cannot move its view (the
      //   term of a view change is not used). It cannot make it name a
      //   prepared block that is not prepared on this chain (the block
      //   must be here and the prepares must be a quorum of its
      //   producers). It cannot give it a confirmed block: prepares and
      //   commits of the other chain name blocks this node does not
      //   have, and are dropped before they get here (recv). A chain that
      //   shares blocks with this one shares them up to the fork; what
      //   was signed for a shared block was signed for this chain too.
      //   (A block is no more tied to a chain by its signature than a
      //   view change is. But a block of another chain that this node
      //   accepts descends from this node's last irreversible block and
      //   is signed by this chain's producer of its view: to every node
      //   it is a block of this chain, and a set of producers that signs
      //   two chains from one such block has signed two forks of one
      //   chain. That is the fault the protocol counts, not a hole in
      //   this code.)
      // - With this producer's own messages of THIS chain, to a producer
      //   without a record: it can replay them. The worst that does is
      //   put it in the highest view in which it ever prepared or
      //   committed a block that this node has, bound to the best such
      //   block: where it promised to be.
      //
      // WHEN. The messages have to arrive before this producer signs
      // again, and the wait does not see to that by itself: it counts
      // from when the name was taken, and a node that syncs from an old
      // state can be past its wait before it knows that it is a producer
      // with the key it holds (before that is_own_key says no, and what
      // the peers sent at connect was not looked at). So the first
      // signature of a producer without a record also waits until
      // Base::_recall_answer_time has passed since this node last asked
      // its peers for their view changes as a producer of the set
      // (set_producers asks, RequestViewMessage, whenever the node
      // becomes a producer or the set changes, and the peers answer with
      // all they hold; recall_holds). That is a fixed time after an
      // event of this chain, ten seconds: peers that do not answer do
      // not make it longer, and nothing a peer sends starts it again. It
      // counts again only when the node becomes a producer of a set it
      // was not a producer of (set_producers, recall_new_set: the
      // producers or the keys differ), not each time the sets are set:
      // that happens at a fork switch between heads with equal sets,
      // and every time they are set during joint consensus. A change of the set
      // is in a block, which the leader of a view signs: no bare
      // message of a peer does it, but a leader can, and forks with
      // different sets can alternate. So all of it is bounded together:
      // the time held since this producer was found without a record,
      // over all the times it was asked, is no more than
      // Base::recall_hold_limit (_recall_answer_time +
      // _recall_sync_time); after that it signs.
      // The time is not an option: it is not a judgement about the
      // operator's network like the wait, only the time for a round
      // trip, and a producer that is slower than that is told by its
      // peers' later messages no more than it would be in any case.
      // The answer can name a block that the node does not have yet: it
      // is still syncing (the state in which it became a producer can be
      // far behind the head). Then the first signature waits for that
      // block too, while the node's head is below the block's height,
      // and for no more than Base::_recall_sync_time (five minutes)
      // after the answers' time: a view change from another chain names
      // a block that never comes, and may cost that time once, not
      // more. When the head has reached the height without the block,
      // the block is not on the chain this node follows, and nothing
      // waits for it.
      // What all of this does not cover: a peer that connects later, a
      // sync that takes longer than that, or a view change that arrives
      // after the first signature. Then the producer has signed, its
      // record is the truth from there on, and what a peer holds from
      // before is not taken.
      bool is_own_key(const Claim& claim) const
      {
         for (std::size_t group : {0, 1})
         {
            if (active_producers[group] && !producer_views[group].empty() &&
                active_producers[group]->getIndex(self, claim))
               return true;
         }
         return false;
      }
      // Whether the first signature of this producer still waits for its
      // peers' answers (see WHEN above). Only for a producer of a BFT
      // set. (If it was never asked, it is asked now: nothing leaves a
      // producer waiting for an answer to a question it did not put.)
      bool recall_holds(typename Base::record_clock::time_point now)
      {
         bool member = false;
         for (std::size_t group : {0, 1})
         {
            if (active_producers[group] && !producer_views[group].empty() &&
                active_producers[group]->isProducer(self))
               member = true;
         }
         if (!member)
            return false;
         if (!this->_recall_asked)
         {
            this->_recall_asked = now;
            network().multicast(RequestViewMessage{});
         }
         // (the bound on all of it together: Base::recall_hold_limit)
         if (now >= this->recall_hold_end())
            return false;
         auto answered = *this->_recall_asked + this->_recall_answer_time;
         if (now < answered)
            return true;
         // (still syncing toward a block its own view change named)
         if (now < answered + this->_recall_sync_time)
         {
            auto head = chain().get_head_state()->blockNum();
            for (const auto& [id, msg] : _recall_pending)
            {
               if (getBlockNum(id) > head)
                  return true;
            }
         }
         return false;
      }
      void recall_own_view_change(const SignedMessage<ViewChangeMessage>& msg)
      {
         if (!this->_recall_open || msg.data->producer() != self)
            return;
         if (!is_own_key(msg.data->signer().unpack()))
            return;
         // (The term is not looked at: see above.)
         Checksum256 id = msg.data->best_prepared().unpack();
         // A view change that names no block has nothing in it that is
         // tied to a chain, and nothing is taken from it.
         if (id == Checksum256{})
            return;
         // Not a block of this chain as far as this node has it. If it
         // arrives, on_accept_block_header comes back here.
         BlockHeaderState* state = chain().get_state(id);
         if (!state)
         {
            if (getBlockNum(id) > chain().commit_index() &&
                (_recall_pending.size() < recall_pending_limit || _recall_pending.contains(id)))
               _recall_pending.insert_or_assign(id, msg);
            return;
         }
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
            return;
         if (state->order() <= best_prepared)
            return;
         view_info named{msg.data->term(), msg};
         if (_recall_probe)
            _recall_probe();
         if (!validate_view_change(state, named))
            return;
         PSIBASE_LOG(logger, warning)
             << self.str() << " has named " << loggers::to_string(id)
             << " as prepared before (a peer holds its view change), and the prepares are a "
                "quorum for that block of this chain: its view changes name no worse block";
         load_prepares(state, msg);
      }
      // The view changes of this producer that named a block the node
      // did not have, by that block
      std::map<Checksum256, SignedMessage<ViewChangeMessage>> _recall_pending;
      static constexpr std::size_t                            recall_pending_limit = 16;
      // A block has arrived: the view change that named it is looked at
      // again.
      void recall_own_view_changes(const Checksum256& arrived)
      {
         if (!this->_recall_open)
         {
            _recall_pending.clear();
            return;
         }
         // The caller is accepting a block (on_accept_block_header), and
         // what is tried here must never cost that block. The look at
         // the view change verifies signatures (chain().verify, which
         // runs a service), and validate_view_change catches a
         // runtime_error only. Whatever else comes out is caught here:
         // the entry is gone (extract), and nothing was taken from it.
         if (auto node = _recall_pending.extract(arrived))
            recall_guarded([&] { recall_own_view_change(node.mapped()); });
      }
      // An attempt to take something back fails for itself only: not for
      // the block or the message that it was made for. One thing passes:
      // a consensus_failure, which is the node's halt and no failure of
      // the attempt (the prepares that are taken are counted like
      // prepares that arrive, and what follows from a quorum is the
      // same; it is not an exception type so that no handler stops it).
      template <typename F>
      void recall_guarded(F&& attempt)
      {
         try
         {
            attempt();
         }
         catch (consensus_failure&)
         {
            throw;
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, warning)
                << "A view change of " << self.str()
                << " that a peer holds could not be looked at, and nothing is taken from it: "
                << e.what();
         }
         catch (...)
         {
            PSIBASE_LOG(logger, warning)
                << "A view change of " << self.str()
                << " that a peer holds could not be looked at, and nothing is taken from it";
         }
      }
      // (a test makes the validation fail in a way that nothing here
      // expects)
      std::function<void()> _recall_probe;
      // \pre the block is one this node has, and the signer is a key of
      // the producer at that block (validate_producer)
      void recall_own_confirm(const BlockHeaderState* state,
                              AccountNumber           producer,
                              const Claim&            claim)
      {
         if (!this->_recall_open || producer != self || !is_own_key(claim))
            return;
         if (state->order() > best_confirm)
         {
            PSIBASE_LOG(logger, warning)
                << self.str() << " has signed for block " << loggers::to_string(state->blockId())
                << " of view " << state->info.header.term
                << " before (a peer holds the message): it signs for nothing that conflicts "
                   "with it in that view";
            best_confirm = state->order();
         }
         if (state->info.header.term > current_term)
         {
            PSIBASE_LOG(logger, warning)
                << self.str() << " was in view " << state->info.header.term
                << " when it signed for that block, and this node had it in view "
                << current_term << ": it is in view " << state->info.header.term
                << " and signs nothing for an earlier one";
            set_view(state->info.header.term);
         }
      }

      void do_view_change(AccountNumber producer, const Claim& claim, TermNum term)
      {
         if (set_producer_view(term, producer, claim))
         {
            check_view_change_threshold();
         }
      }

      void maybe_start_timer()
      {
         if (_ready_term != current_term)
         {
            auto n = std::ranges::count_if(producer_views[0], [current_term = current_term](auto& v)
                                           { return v.term >= current_term; });
            if (n >= active_producers[0]->threshold())
            {
               _ready_term = current_term;
               PSIBASE_LOG(logger, debug) << "Starting consensus timer for term " << current_term;
               start_timer();
            }
         }
      }

      TermNum minimum_viable_view(int group) const
      {
         if (producer_views[group].empty())
            return 0;
         std::vector<TermNum> view_copy;
         for (const auto& [term, _] : producer_views[group])
         {
            view_copy.push_back(term);
         }
         auto offset = active_producers[group]->size() * 2 / 3;
         // if > 1/3 are ahead of current view trigger view change
         std::nth_element(view_copy.begin(), view_copy.begin() + offset, view_copy.end());
         return view_copy[offset];
      }

      TermNum minimum_viable_view() const
      {
         return std::max({minimum_viable_view(0), minimum_viable_view(1), current_term});
      }

      void check_view_change_threshold()
      {
         auto new_term = skip_advanced_leaders(minimum_viable_view());
         if (new_term > current_term)
         {
            set_view(new_term);
            maybe_start_timer();
         }
      }

      // Whether the block this producer last confirmed (C) cannot be in
      // conflict with a block of its best chain: C is in the best chain
      // (among the blocks from the last irreversible one, L, to the head),
      // or C is not above L.
      //
      // The rule (is_forbidden_fork) forbids signing for a block S that is
      // not on one chain with C, unless S is of a later view than C: C may
      // have been committed with this producer's signature, and S must not
      // be committed beside it. It lets S pass without looking at the view
      // only if S is in the best chain and this function says yes.
      //
      // The first case: S and C are both in the best chain, one chain.
      //
      // The second case, C at or below the height of L. S is in the best
      // chain, so S descends from L (or is L). Either C is the block at
      // its height on L's chain; then S descends from C and they are on
      // one chain, as in the first case. Or C is not on L's chain; then C
      // conflicts with L, which is irreversible: a threshold of producers
      // has committed L, so no threshold has committed C or ever will,
      // unless more than a third of them signed both, and then safety was
      // lost before this producer signs anything here. Either way signing
      // for S puts nothing beside C that was not there: the promise about
      // C is void once the chain is irreversible at C's height.
      //
      // Which of the two holds is deliberately not looked up. It cannot
      // always be: a producer that loaded a snapshot beyond C has no block
      // log behind the snapshot, and one that was restored has none of
      // another fork. An earlier version looked C up in the log of L's
      // state and answered no when it could not; such a producer then
      // signed nothing for any block of C's view, and in a network where
      // nothing forces a view change that is for good.
      //
      // (A producer whose database is behind its record, with C above its
      // L, is still held: that is what keeps a leader that lost its own
      // block from producing a second one in the view.)
      bool is_confirmed_in_chain()
      {
         auto confirmed = orderToXid(best_confirm);
         return chain().in_best_chain(confirmed) || confirmed.num() <= chain().commit_index();
      }

      bool is_forbidden_fork(const BlockHeaderState* state)
      {
         // If we have not confirmed anything, there are no restrictions
         if (orderToXid(best_confirm).id() == Checksum256{})
         {
            return false;
         }
         // If the block does not fork, then we can confirm it
         if (chain().in_best_chain(state->xid()) && is_confirmed_in_chain())
         {
            return false;
         }
         // Forks are allowed on a new term
         return orderToTerm(best_confirm) >= state->info.header.term;
      }

      // Whether a block produced now, in current_term on the head, would
      // be a block this producer may not prepare (is_forbidden_fork): it
      // has confirmed a block of this view or a later one that is not in
      // its chain. Only a producer whose database is behind its record
      // gets here: the leader of a view confirms its own blocks, and they
      // are in its chain. It must not lead the view a second time from an
      // older head; the view times out and the next leader takes over.
      bool leading_forks_confirmed()
      {
         if (orderToXid(best_confirm).id() == Checksum256{})
         {
            return false;
         }
         return orderToTerm(best_confirm) >= current_term && !is_confirmed_in_chain();
      }

      // track best committed, best prepared, best prepared on different fork
      bool can_prepare(const BlockHeaderState* state)
      {
         if (_state != producer_state::leader && _state != producer_state::follower)
         {
            return false;
         }
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
         {
            return false;
         }
         if (state->info.header.term != current_term ||
             active_producers[0]->algorithm != ConsensusAlgorithm::bft || !is_term_ready())
         {
            return false;
         }
         // CFT joint producers should not prepare
         if (state->nextProducers && state->nextProducers->algorithm != ConsensusAlgorithm::bft)
         {
            if (!state->producers->isProducer(self))
               return false;
         }
         if (is_forbidden_fork(state))
         {
            return false;
         }
         return true;
      }
      bool can_commit(const BlockHeaderState* state)
      {
         if (_state != producer_state::leader && _state != producer_state::follower)
         {
            return false;
         }
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
         {
            return false;
         }
         if (state->info.header.term != current_term ||
             active_producers[0]->algorithm != ConsensusAlgorithm::bft || !is_term_ready())
         {
            return false;
         }
         return !is_forbidden_fork(state);
      }
      // \p claim is the signer of \p msg (see confirm)
      void on_prepare(const BlockHeaderState* state,
                      AccountNumber           producer,
                      const Claim&            claim,
                      const auto&             msg)
      {
         const auto& id = state->blockId();
         if (prepare(state, producer, claim, msg))
         {
            if (state->order() > best_prepared)
            {
               best_prepared = state->order();
               set_view(state->info.header.term);
               //chain().set_subtree(state, "prepared by a quorum of producers");
               // Fork switch handled by caller. It cannot be handled
               // here because we might already by in the process of
               // switching forks
            }
            if (can_commit(state))
            {
               do_commit(state, producer);
            }
         }
      }
      void do_prepare(const BlockHeaderState* state)
      {
         const auto& id = state->blockId();
         assert(chain().in_best_chain(state->xid()));
         if (state->order() > best_confirm)
         {
            best_confirm = state->order();
         }
         // The block is recorded as confirmed before the prepare is
         // signed. A producer that is killed after it has sent the
         // prepare finds the block when it starts again, and prepares no
         // block that conflicts with it in this view.
         if (!Base::save_consensus_record())
            return;
         for_each_key(state,
                      [&](const auto& key)
                      {
                         try
                         {
                            auto message = network().sign_message(
                                PrepareMessage{.block_id = id, .producer = self, .signer = key});
                            on_prepare(state, self, key, message);
                            network().multicast_producers(id, message);
                         }
                         catch (std::exception& e)
                         {
                            PSIBASE_LOG(logger, warning) << "Failed to prepare: " << e.what();
                         }
                      });
      }
      void save_commit_data(const BlockHeaderState* state)
      {
         auto iter = confirmations.find(state->blockId());
         assert(iter != confirmations.end());
         BlockConfirm result{state->blockNum()};
         if (state->nextProducers)
         {
            result.nextCommits.emplace();
         }
         for (const auto& msg : iter->second.commits)
         {
            if (auto expected = state->producers->getClaim(msg.data->producer());
                expected && expected == msg.data->signer())
            {
               result.commits.push_back({msg.data->producer(), msg.signature});
            }
            if (state->nextProducers)
            {
               if (auto expected = state->nextProducers->getClaim(msg.data->producer());
                   expected && expected == msg.data->signer())
               {
                  result.nextCommits->push_back({msg.data->producer(), msg.signature});
               }
            }
         }
         auto compareProducer = [](const auto& lhs, const auto& rhs)
         { return lhs.producer < rhs.producer; };
         std::sort(result.commits.begin(), result.commits.end(), compareProducer);
         if (result.nextCommits)
         {
            std::sort(result.nextCommits->begin(), result.nextCommits->end(), compareProducer);
         }
         // (the node's own count of the block's commits)
         chain().setVerifiedBlockData(state->blockId(), psio::to_pssz(result));
      }
      void verify_commit(const BlockHeaderState* state)
      {
         // The test is "the committed block is not an ancestor of the
         // best prepared block", and is_ancestor answers no when it
         // cannot walk back from the prepared block because this node
         // does not have it (a producer that read best_prepared back
         // from its record, with a database older than the record:
         // _restored_prepared). That case raises the failure too. It
         // can be a false alarm (the committed block may be behind the
         // prepared one), but the other possibility is the real one: a
         // quorum committed B while this producer holds a quorum of
         // prepares, possibly its own commit, for a block that does not
         // descend from B, which is the evidence that the fault
         // threshold was exceeded, and a node that went on would follow
         // B without a word.
         // A check that tells the two apart would be deferred: remember
         // the commit that cannot be verified, and raise the failure
         // when it can be decided (the commit index reaches the
         // prepared block's height with another id there, or the
         // prepared block arrives and does not link to the committed
         // one). That is a change of its own and is not made here.
         if (state->order() < best_prepared &&
             !chain().is_ancestor(state->xid(), orderToXid(best_prepared)))
         {
            PSIBASE_LOG(logger, critical)
                << "Consensus failure: committing a block that that is not in the best "
                   "chain. This means that either there is a severe bug in the software, or "
                   "the maximum number of byzantine faults was exceeded.";
            throw consensus_failure{};
         }
      }
      // \p claim is the signer of \p msg (see confirm)
      void on_commit(const BlockHeaderState*             state,
                     AccountNumber                       producer,
                     const Claim&                        claim,
                     const SignedMessage<CommitMessage>& msg)
      {
         const auto& id = state->blockId();
         if (commit(state, producer, claim, msg))
         {
            save_commit_data(state);
            if (!chain().in_best_chain(state->xid()))
            {
               verify_commit(state);
               // This is possible if we receive the commits before the corresponding prepares
               set_view(state->info.header.term);
               chain().set_subtree(state, "committed by a quorum of producers");
            }
            else if (chain().commit(state->blockNum()))
            {
               start_timer();
            }
            if (state->order() > best_prepared)
            {
               best_prepared = state->order();
            }
         }
      }
      void do_commit(const BlockHeaderState* state, AccountNumber producer)
      {
         const auto& id = state->blockId();
         if (state->order() > best_confirm)
         {
            best_confirm = state->order();
         }
         // A commit says that this producer has seen the block prepared
         // by a quorum, and its later view changes must say so too:
         // best_prepared and the prepares are recorded before the commit
         // is signed.
         if (!Base::save_consensus_record())
            return;
         for_each_key(state,
                      [&](const auto& key)
                      {
                         try
                         {
                            auto message = network().sign_message(
                                CommitMessage{.block_id = id, .producer = self, .signer = key});
                            on_commit(state, self, key, message);
                            network().multicast_producers(id, message);
                         }
                         catch (std::exception& e)
                         {
                            PSIBASE_LOG(logger, warning) << "Failed to commit: " << e.what();
                         }
                      });
      }
      std::optional<std::vector<char>> makeBlockData(const BlockHeaderState* state)
      {
         if (state->producers->algorithm == ConsensusAlgorithm::bft)
         {
            // This may be empty if the last committed block is not BFT.
            // In that case, the block data is never required, because
            // a block that changes consensus cannot come before the
            // current consensus goes live.
            return chain().getBlockData(chain().get_block_id(state->info.header.commitNum));
         }
         else
         {
            return Base::makeBlockData(state);
         }
      }
      void on_produce_block(const BlockHeaderState* state)
      {
         Base::on_produce_block(state);
         if (can_prepare(state))
         {
            do_prepare(state);
         }
      }
      void on_accept_block(const BlockHeaderState* state)
      {
         Base::on_accept_block(state);
         if (state->producers->algorithm == ConsensusAlgorithm::bft)
         {
            if (state->singleProducer())
            {
               chain().commit(state->info.header.commitNum);
               if (state->order() > best_prepared)
               {
                  best_prepared = state->order();
               }
            }
            // When a block outside the current best chain is committed, we
            // can't commit it immediately, because the best committed block
            // is tracked by blockNum rather than blockId. Commit it here instead.
            if (isCommitted(state))
            {
               chain().commit(state->blockNum());
            }
         }
         // if we can confirm the block, send confirmation
         if (can_prepare(state))
         {
            do_prepare(state);
         }
      }
      void on_erase_block(const Checksum256& id)
      {
         Base::on_erase_block(id);
         confirmations.erase(id);
      }
      void post_send_block(peer_id peer, const Checksum256& id)
      {
         if (auto iter = confirmations.find(id); iter != confirmations.end())
         {
            for (const auto& msg : iter->second.prepares)
            {
               network().async_send(peer, msg, [](const std::error_code&) {});
            }
            for (const auto& msg : iter->second.commits)
            {
               network().async_send(peer, msg, [](const std::error_code&) {});
            }
         }
         Base::post_send_block(peer, id);
      }

      // The irreversibility proof a block carries for the block named by
      // its commitNum. What became of the data: used, not checked (the
      // block it names is irreversible here and its state is gone, or
      // this node could not run a check: a failure of its own), or
      // failed. What it throws is the node's own (the store), not the
      // data's. The Rust node: validate_aux_consensus_data
      // (gofractally/psibase#2504).
      BlockData validate_aux_consensus_data(const BlockHeaderState*            state,
                                            psio::pssz_view<std::vector<char>> aux)
      {
         const std::span<const char> bytes{aux};
         const auto&                 header = state->info.header;
         auto failed = [](std::string why) { return BlockData{BlockData::failed, std::move(why)}; };
         // Whether a step of the check holds: what became of the data, if
         // not. Data fails only where a check ANSWERS no. A failure of
         // the node's own under a check (the engine, a timeout, work put
         // off, the store: ForkDb::blockDataNotChecked) says nothing of
         // the data or of the peer: the data is not checked, so not used
         // and not kept, the block is taken as it came, and nothing is
         // counted against the connection.
         auto refused = [&](auto&& step) -> std::optional<BlockData>
         {
            try
            {
               step();
               return std::nullopt;
            }
            catch (std::exception& e)
            {
               if (chain().blockDataNotChecked(state,
                                               "the consensus data it came with was not checked",
                                               std::current_exception()))
                  return BlockData{BlockData::notChecked, {}};
               return BlockData{BlockData::failed, e.what()};
            }
         };
         // L1: the block that ends a change (and is not a one-producer
         // block) is the one block that needs its data, and the data is
         // held to the whole check as the block arrives, against the
         // block's OWN two sets (it holds the set before as current and
         // the set after as next, and the block its data names is under
         // the same two): whether or not the node still holds the state
         // of the block named.
         const bool end = state->needsIrreversibleSignature() && !state->singleProducer();
         if (end)
         {
            if (auto answer = refused(
                    [&]
                    {
                       chain().takeBlockDataFault();
                       verifyBlockDataOf(chain(), state, bytes);
                    }))
               return std::move(*answer);
         }
         // L2, the part that needs no state. First of all, before anything
         // is unpacked: the data of a block that does not need it is no
         // larger than a node sends on (data that cannot be checked here
         // goes on with its block as it came). Not for the end of a
         // change: its data is bounded by the sets it was checked against.
         if (!end && bytes.size() > maxRelayedDataBytes)
            return failed("the consensus data of block " + std::to_string(header.blockNum) +
                          " is larger than a node sends on");
         // Then: exactly a BlockConfirm, of a block from the carrier's
         // commitNum to the carrier.
         ConfirmCounts counts;
         if (auto answer = refused([&] { counts = confirmCounts(bytes); }))
            return std::move(*answer);
         if (!(counts.blockNum >= header.commitNum && counts.blockNum <= header.blockNum))
            return failed("blockNum out of range");
         auto committed = state;
         while (committed->blockNum() > counts.blockNum)
         {
            committed = chain().get_state(committed->info.header.previous);
            if (!committed)
            {
               // The node does not hold the state of the block named (it
               // is irreversible here and let go). The data of an end
               // block has been checked above and is kept under the end
               // block; any other data is not checked, not used and not
               // kept, and the block goes on with it as it came (no
               // larger than maxRelayedDataBytes, above).
               return BlockData{end ? BlockData::used : BlockData::notChecked, {}};
            }
         }
         // The sets are known: more signatures than they have producers
         // cannot hold, and nothing is unpacked for them.
         const std::size_t setsNext =
             committed->nextProducers ? committed->nextProducers->size() : 0;
         if (counts.commits > committed->producers->size() ||
             counts.nextCommits.value_or(0) > setsNext)
            return failed(tooManySignatures(header.blockNum));
         // (exactly a packed BlockConfirm: L3 of
         // doc/consensus/header-v2.md. The bytes are stored and sent on
         // as they came.)
         BlockConfirm data;
         if (auto answer = refused([&] { data = exactPssz<BlockConfirm>(bytes); }))
            return std::move(*answer);
         if (!end)
         {
            if (auto answer = refused(
                    [&]
                    {
                       chain().takeBlockDataFault();
                       verifyIrreversibleSignature(data, committed);
                    }))
               return std::move(*answer);
         }
         addBlockConfirm(data, committed);
         if (committed->producers->algorithm == ConsensusAlgorithm::bft)
         {
            chain().setVerifiedBlockData(committed->blockId(), aux.unpack());
         }
         // Ensure that the committed block is a candidate for the best block
         set_view(committed->info.header.term);
         if (!chain().in_best_chain(committed->xid()))
         {
            verify_commit(committed);
            // The block is irreversible: a quorum of the producers in force
            // at it committed it, and the proof was checked above. The node
            // leaves whatever subtree it was held to (a block it prepared,
            // a view that never became ready) for this one. Without this a
            // node that is not a producer on the chain that won, and so is
            // sent no commit messages, stayed on a fork the producers had
            // left (gofractally/psibase#2468). The Rust node:
            // validate_aux_consensus_data.
            chain().set_subtree(committed, "made irreversible by a subsequent block");
            // fork switch will be handled by the caller
            auto [iter, _] = confirmations.try_emplace(committed->blockId(), state->producers,
                                                       state->nextProducers);
            // Signal to on_accept_block that it should commit this block
            // as soon as it is applied.
            iter->second.committedByBlock = true;
         }
         else if (chain().commit(data.blockNum))
         {
            start_timer();
         }
         if (committed->order() > best_prepared)
         {
            best_prepared = committed->order();
         }
         return BlockData{BlockData::used, {}};
      }

      // Data that did not verify, with a block that was taken without it
      // (or with a copy of a block the node holds): written down, and
      // counted against the connection that brought the block
      // (take_data_failures).
      void note_data_failure(const BlockHeaderState* state, const std::string& why)
      {
         PSIBASE_LOG(logger, debug) << "the consensus data of block " << state->blockNum()
                                    << " does not verify and is not used: " << why;
         ++dataFailures;
      }

      // The failures counted since the last call (blocknet: recv_block)
      std::uint32_t take_data_failures() { return std::exchange(dataFailures, 0); }

      // A copy of a block the node holds without a proof of
      // irreversibility arrived with one. The proof is not part of the
      // block's id, so the copy is "already known"; before, what it proved
      // was never looked at. It is verified, acted on as a proof in a new
      // block is, and kept (gofractally/psibase#2469). A proof that does
      // not verify is not used: the held copy stays as it is, and the peer
      // too, but for the count (gofractally/psibase#2504).
      void on_block_proof(const BlockHeaderState*               state,
                          const psio::shared_pssz<SignedBlock>& block)
      {
         if (state->producers->algorithm == ConsensusAlgorithm::bft)
         {
            if (auto aux = block->auxConsensusData())
            {
               auto data = validate_aux_consensus_data(state, *aux);
               switch (data.kind)
               {
                  case BlockData::used:
                     chain().takeProof(state, block);
                     break;
                  case BlockData::notChecked:
                     break;
                  case BlockData::failed:
                     note_data_failure(state, data.why);
                     break;
               }
            }
         }
         else
         {
            Base::on_block_proof(state, block);
         }
      }

      void on_accept_block_header(const BlockHeaderState* state)
      {
         if (state->producers->algorithm == ConsensusAlgorithm::bft)
         {
            check(
                is_leader(*state->producers, state->info.header.term, state->info.header.producer),
                "Wrong producer");
            auto       block = *chain().get(state->blockId());
            const bool end   = state->needsIrreversibleSignature() && !state->singleProducer();
            if (auto aux = block->auxConsensusData())
            {
               auto data = validate_aux_consensus_data(state, *aux);
               switch (data.kind)
               {
                  case BlockData::used:
                     // verified: it stays with the block across a restart
                     // (gofractally/psibase#2469)
                     chain().keepProof(state);
                     break;
                  case BlockData::notChecked:
                     // (L3: nothing is stored from data that was not
                     // checked)
                     break;
                  case BlockData::failed:
                     // The end of a change whose data does not hold is not
                     // taken from this peer: the block is not kept and not
                     // marked invalid (the caller lets go of it), so the
                     // same block with true data, from another peer, is
                     // taken.
                     if (end)
                        throw std::runtime_error(data.why);
                     // Any other block is taken without the data: the copy
                     // the node holds and sends on has none.
                     note_data_failure(state, data.why);
                     chain().dropBlockData(state->blockId());
                     break;
               }
            }
            else
            {
               // Allow most signatures to be pruned, but don't advance
               // irreversibility until we receive a valid set of signatures
               check(state->singleProducer() || !state->needsIrreversibleSignature(),
                     "Missing irreversibility proof");
            }
            if (std::ranges::binary_search(pendingBlocks, state->blockId()))
            {
               set_root();
            }
            recall_own_view_changes(state->blockId());
         }
         return Base::on_accept_block_header(state);
      }

      void connect(peer_id peer)
      {
         Base::connect(peer);
         send_all_view_changes(peer);
      }

      void recv(peer_id peer, const SignedMessage<PrepareMessage>& msg)
      {
         auto* state = chain().get_state(msg.data->block_id());
         if (!state)
         {
            return;
         }
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
         {
            return;
         }
         // The signer is unpacked once here and passed on
         const AccountNumber producer = msg.data->producer();
         const Claim         signer   = msg.data->signer().unpack();
         validate_producer(state, producer, signer);
         recall_own_confirm(state, producer, signer);
         do_view_change(producer, signer, state->info.header.term);
         on_prepare(state, producer, signer, msg);
         //Base::switch_fork();
      }
      void recv(peer_id peer, const SignedMessage<CommitMessage>& msg)
      {
         auto* state = chain().get_state(msg.data->block_id());
         if (!state)
         {
            return;
         }
         if (state->producers->algorithm != ConsensusAlgorithm::bft)
         {
            return;
         }
         // The signer is unpacked once here and passed on
         const AccountNumber producer = msg.data->producer();
         const Claim         signer   = msg.data->signer().unpack();
         validate_producer(state, producer, signer);
         recall_own_confirm(state, producer, signer);
         do_view_change(producer, signer, state->info.header.term);
         on_commit(state, producer, signer, msg);
         Base::switch_fork();
      }

      void recv(peer_id peer, const SignedMessage<ViewChangeMessage>& msg)
      {
         auto saved_term = current_term;
         // (if this fails, the message is still a view change like any
         // other)
         recall_guarded([&] { recall_own_view_change(msg); });
         if (set_producer_view(msg))
         {
            check_view_change_threshold();
            set_root();
            Base::switch_fork();
            // If this is a new view, notify our peers
            network().multicast(msg);
         }
         if (current_term != saved_term)
         {
            Base::switch_fork();
         }
      }

      std::optional<Checksum256> validate_message(const PrepareMessage& msg)
      {
         // TODO: actual validation
         return msg.block_id;
      }

      std::optional<Checksum256> validate_message(const CommitMessage& msg)
      {
         // TODO: actual validation
         return msg.block_id;
      }

      void recv(peer_id peer, const RequestViewMessage&) { send_all_view_changes(peer); }

      void send_all_view_changes(peer_id peer)
      {
         if (active_producers[0]->algorithm == ConsensusAlgorithm::bft)
         {
            for (const auto& [term, msg] : producer_views[0])
            {
               if (msg)
               {
                  network().async_send(peer, *msg, [](const std::error_code&) {});
               }
            }
            if (active_producers[1])
            {
               for (const auto& [term, msg] : producer_views[1])
               {
                  if (msg)
                  {
                     network().async_send(peer, *msg, [](const std::error_code&) {});
                  }
               }
            }
         }
      }
      BlockNum light_verify(const LightHeaderState&                   state,
                            const BlockInfo&                          info,
                            const psio::shared_pssz<SignedBlock>& block)
      {
         if (state.producers->algorithm == ConsensusAlgorithm::bft)
         {
            return bftLightVerify(chain(), state, info, block);
         }
         else
         {
            return Base::light_verify(state, info, block);
         }
      }
   };

}  // namespace psibase::net
