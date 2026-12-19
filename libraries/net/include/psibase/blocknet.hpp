#pragma once

#include <psibase/SignedMessage.hpp>
#include <psibase/ConsensusRecord.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/Socket.hpp>
#include <psibase/net_base.hpp>
#include <psibase/stateDeltaMerger.hpp>
#include <psio/reflect.hpp>
#include <psibase/finally.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <cassert>
#include <cerrno>
#include <chrono>
#include <cstdint>
#include <deque>
#include <exception>
#include <filesystem>
#include <format>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <random>
#include <set>
#include <stdexcept>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <variant>
#include <vector>

#include <limits.h>
#include <poll.h>
#include <unistd.h>

#include <boost/asio/io_context.hpp>
#include <boost/asio/post.hpp>

namespace psibase
{
   struct UsageRecord;
}

namespace psibase::net
{

   // round tp to the nearest multiple of d towards negative infinity
   template <typename Clock, typename Duration1, typename Duration2>
   std::chrono::time_point<Clock, Duration1> floor2(std::chrono::time_point<Clock, Duration1> tp,
                                                    Duration2                                 d)
   {
      Duration1 d1{d};
      auto      rem = tp.time_since_epoch() % d1;
      if (rem < Duration1{})
      {
         rem += d1;
      }
      return tp - rem;
   }

   template <typename F>
   struct print_function
   {
      F                    f;
      friend std::ostream& operator<<(std::ostream& os, const print_function& f)
      {
         f.f(os);
         return os;
      }
   };

   struct HelloRequest
   {
      static constexpr unsigned type = 32;
      ExtendedBlockId           xid;
      bool                      committed;
      std::string               to_string() const
      {
         return "hello: id=" + loggers::to_string(xid.id()) +
                " blocknum=" + std::to_string(xid.num());
      }
   };
   PSIO_REFLECT(HelloRequest, xid, committed)

   struct BlockMessage
   {
      static constexpr unsigned type = 34;
      BlockMessage()                 = default;
      BlockMessage(psio::shared_pssz<SignedBlock> block) : block(std::move(block)) {}
      // Packs the block
      BlockMessage(const SignedBlock& block) : block(block) {}
      psio::shared_pssz<SignedBlock> block;
      std::string                        to_string() const
      {
         BlockInfo info{block->block().header().unpack()};
         return "block: term=" + std::to_string(TermNum{block->block().header().term()}) +
                " leader=" + block->block().header().producer().unpack().str() +
                " id=" + loggers::to_string(info.blockId) +
                " blocknum=" + std::to_string(BlockNum{block->block().header().blockNum()}) +
                " irreversible=" + std::to_string(BlockNum{block->block().header().commitNum()}) +
                (block->auxConsensusData() ? " auxConsensusData" : "");
      }
   };
   PSIO_REFLECT(BlockMessage, block)

   // What the exactness of the bytes of a message that carries a signed
   // block is that of (exactPssz.hpp): the frame around the block. The
   // block's own bytes are held to their packing where the block is
   // taken (ForkDb::insert; the header message's handler), as the Rust
   // node does it, and once.
   namespace detail
   {
      struct CarriedBlockExactShape
      {
         std::vector<char> block;
         PSIO_REFLECT(CarriedBlockExactShape, block)
      };
   }  // namespace detail

   // A block in the parts its first node deflated
   // (doc/consensus/block-sections.md, section 12). Nothing of it is
   // signed: ids, hashes and signatures are over the block's own bytes.
   struct BlockPartsMessage
   {
      static constexpr unsigned type = 47;
      // The Block in the stored block form (section 11)
      std::vector<char> block;
      // SignedBlock.signature
      std::vector<char> signature;
      // SignedBlock.auxConsensusData
      std::optional<std::vector<char>> auxConsensusData;
      std::string                      to_string() const
      {
         std::string result = "block parts:";
         try
         {
            // (the id of the header's bytes as they lie in the row)
            result += " num=" + std::to_string(storedHeader(block).blockNum) +
                      " id=" + loggers::to_string(storedBlockId(block));
         }
         catch (...)
         {
         }
         result += " bytes=" + std::to_string(block.size());
         if (auxConsensusData)
            result += " auxConsensusData";
         return result;
      }
   };
   PSIO_REFLECT(BlockPartsMessage, block, signature, auxConsensusData)

   // The most the parts of a block may say they are when inflated: the
   // most a frame may be, so the most a BlockMessage could have carried
   // (W5)
   inline constexpr std::size_t maxBlockPartsInflated = 16 * 1024 * 1024;

   /// The block of a BlockPartsMessage, by W5's steps 1 to 3. Step 4 is
   /// the block's own arrival.
   inline SignedBlock blockOfParts(const BlockPartsMessage& msg,
                                   std::size_t              limit = maxBlockPartsInflated)
   {
      SignedBlock result;
      try
      {
         result.block = fromStoredWithin(msg.block, limit);
      }
      catch (std::exception& e)
      {
         std::string_view why{e.what()};
         if (why.starts_with(notAStoredBlock))
            why.remove_prefix(notAStoredBlock.size());
         else
            why = ": it is not read";
         throw std::runtime_error("block parts are not a block" + std::string(why));
      }
      result.signature        = msg.signature;
      result.auxConsensusData = msg.auxConsensusData;
      return result;
   }

   struct StateChecksumMessage
   {
      static const unsigned    type = 42;
      Checksum256              blockId;
      snapshot::StateChecksum  state;
      snapshot::StateSignature signature;
      std::string              to_string() const
      {
         return "state checksum: id=" + loggers::to_string(blockId) +
                " producer=" + signature.account.str() +
                " service=" + loggers::to_string(state.serviceRoot) +
                " native=" + loggers::to_string(state.nativeRoot);
      }
   };
   PSIO_REFLECT(StateChecksumMessage, blockId, state, signature)

   // A producer's commit to the delta set it has at a checkpoint, for
   // the leaders to put in a block
   // (doc/consensus/delta-set-attestation.md, section 3). It is not
   // signed as a message: the commit carries the producer's signature,
   // which the block it is put in is held to.
   struct DeltaCommitMessage
   {
      static constexpr unsigned type = 48;
      DeltaCommit               commit;
      std::string               to_string() const
      {
         return "delta commit: producer=" + commit.producer.str() +
                " through=" + std::to_string(commit.through) +
                " commit=" + loggers::to_string(commit.commit);
      }
   };
   PSIO_REFLECT(DeltaCommitMessage, commit)

   // DeltaReveal: the id of the set at a checkpoint, from a producer that
   // holds it, when two thirds have committed (C7). Unsigned: whoever
   // uses it checks it against the commits in the chain by hashing.
   struct DeltaRevealMessage
   {
      static constexpr unsigned type    = 49;
      BlockNum                  through = 0;
      Checksum256               id      = {};
      std::string               to_string() const
      {
         return "delta reveal: through=" + std::to_string(through) +
                " id=" + loggers::to_string(id);
      }
   };
   PSIO_REFLECT(DeltaRevealMessage, through, id)

   struct BlockHeaderMessage
   {
      static constexpr unsigned type = 44;
      BlockHeaderMessage()           = default;
      BlockHeaderMessage(psio::shared_pssz<SignedBlock> block) : block(std::move(block)) {}
      psio::shared_pssz<SignedBlock> block;
      std::string                        to_string() const
      {
         BlockInfo info{block->block().header().unpack()};
         return "block header: term=" + std::to_string(TermNum{block->block().header().term()}) +
                " leader=" + block->block().header().producer().unpack().str() +
                " id=" + loggers::to_string(info.blockId) +
                " blocknum=" + std::to_string(BlockNum{block->block().header().blockNum()}) +
                " irreversible=" + std::to_string(BlockNum{block->block().header().commitNum()}) +
                (block->auxConsensusData() ? " auxConsensusData" : "");
      }
   };
   PSIO_REFLECT(BlockHeaderMessage, block)
}  // namespace psibase::net

namespace psibase
{
   template <>
   struct ExactShape<net::BlockMessage>
   {
      using type = net::detail::CarriedBlockExactShape;
   };
   template <>
   struct ExactShape<net::BlockHeaderMessage>
   {
      using type = net::detail::CarriedBlockExactShape;
   };
}  // namespace psibase

namespace psibase::net
{

   // snapshot protocol
   //
   // A->B offer snapshot
   // B->A request snapshot
   // A->B signed block headers
   // A->B snapshot data
   struct SnapshotPartMessage
   {
      static const unsigned     type = 43;
      Checksum256               blockId;
      DbId                      db;
      std::vector<char>         lowKey;
      std::vector<char>         highKey;
      std::vector<SnapshotItem> rows;
      std::string               to_string() const
      {
         return "snapshot part: blockid=" + loggers::to_string(blockId) +
                " nrows=" + std::to_string(rows.size()) +
                " db=" + std::to_string(static_cast<unsigned>(db)) + " [" + psio::to_hex(lowKey) +
                "," + psio::to_hex(highKey) + ")";
      }
   };
   PSIO_REFLECT(SnapshotPartMessage, blockId, db, lowKey, highKey, rows)

   struct SnapshotVerifyMessage
   {
      static const unsigned                 type = 45;
      Checksum256                           blockId;
      snapshot::StateChecksum               hash;
      std::vector<snapshot::StateSignature> signatures;
      std::string                           to_string() const
      {
         return "snapshot verify: block=" + loggers::to_string(blockId) +
                " nsig=" + std::to_string(signatures.size());
      }
   };
   PSIO_REFLECT(SnapshotVerifyMessage, blockId, hash, signatures)

   // A producer-to-producer message with contents completely defined by services.
   struct WasmProducerMessage
   {
      static constexpr unsigned type = 64;
      std::vector<char>         data;
      AccountNumber             producer;
      Claim                     signer;

      // The producer the message says it is from
      static AccountNumber namedProducer(const auto& packed) { return packed->producer(); }

      std::string to_string() const { return "wasm prod: producer=" + producer.str(); }
   };
   PSIO_REFLECT(WasmProducerMessage, data, producer, signer)

   // Whether `claim` is the claim `producer` has in the current schedule
   // or in the next one. If it is not: which of the two things failed.
   // (producer_claim_check in rust/node/psinode/src/node.rs.)
   inline std::optional<std::string> producerClaimRefusal(const ProducerSet* current,
                                                          const ProducerSet* next,
                                                          AccountNumber      producer,
                                                          const Claim&       claim)
   {
      bool known = false;
      for (const ProducerSet* set : {current, next})
      {
         if (!set)
            continue;
         if (auto theirs = set->getClaim(producer))
         {
            if (*theirs == claim)
               return std::nullopt;
            known = true;
         }
      }
      if (!known)
         return producer.str() + " is not a producer of the head's schedule nor of the next";
      return "the claim it names is not the one the schedule has for " + producer.str();
   }

   // The producers a service's message could not be sent to for lack of
   // a route: since when, for each, and when that was last said. A
   // producer that is down, or not connected yet right after a start, is
   // the ordinary course of a network: it is a warning only when the same
   // producer has had no route for `warnAfter` with messages for it all
   // the while, and this node has a peer. (Unrouted in
   // rust/node/psinode/src/producer.rs.)
   struct UnroutedProducers
   {
      using time_point = std::chrono::steady_clock::time_point;
      // For how long a producer must have had no route before that is a
      // warning
      static constexpr std::chrono::seconds warnAfter{10};
      // How often at most the warning is given
      static constexpr std::chrono::seconds logInterval{10};
      // What to warn of: the producers, and how many messages did not go
      // to every producer since the last warning
      using Warning = std::pair<std::vector<AccountNumber>, std::uint64_t>;

      // One message of a service was sent: `routed` got it, `unrouted`
      // did not. What to warn of, if anything.
      //
      // Nothing is a warning while this node has no peer at all (it is
      // starting, or alone: there is nobody to have a route through), nor
      // more often than `logInterval`. A producer that got a message, or
      // that no message was tried for in the last `warnAfter`, starts
      // anew.
      std::optional<Warning> note(const std::vector<AccountNumber>& routed,
                                  const std::vector<AccountNumber>& unrouted,
                                  std::size_t                       peers,
                                  time_point                        now)
      {
         for (auto producer : routed)
            since.erase(producer);
         // (a producer that left the schedule is in neither list)
         std::erase_if(since, [&](const auto& entry)
                       { return std::ranges::find(unrouted, entry.first) == unrouted.end(); });
         if (unrouted.empty())
            return std::nullopt;
         ++sinceLog;
         std::vector<AccountNumber> overdue;
         for (auto producer : unrouted)
         {
            auto& [first, latest] = since.try_emplace(producer, now, now).first->second;
            if (now - latest >= warnAfter)
               first = now;
            latest = now;
            if (now - first >= warnAfter)
               overdue.push_back(producer);
         }
         if (peers == 0 || overdue.empty())
            return std::nullopt;
         if (logged && now - *logged < logInterval)
            return std::nullopt;
         logged = now;
         return Warning{std::move(overdue), std::exchange(sinceLog, 0)};
      }

     private:
      // The producer, with the first and the latest message that did not
      // go to it in the present run of such messages
      std::map<AccountNumber, std::pair<time_point, time_point>> since;
      std::optional<time_point>                                  logged;
      std::uint64_t                                              sinceLog = 0;
   };

   // A leader that stops cleanly tells the other producers that it is going
   // (doc/consensus/leaving.md), so that they choose the next leader now
   // and not when their timers say that this one is gone. `head` is the
   // sender's head, a block that it produced in `term`; the signature is
   // verified against that block, as a prepare's is against its block.
   struct LeaveMessage
   {
      static constexpr unsigned type = 46;
      TermNum                   term;
      AccountNumber             producer;
      Checksum256               head;
      Claim                     signer;

      std::string to_string() const
      {
         return "leave: term=" + std::to_string(term) + " producer=" + producer.str() +
                " head=" + loggers::to_string(head);
      }
   };
   PSIO_REFLECT(LeaveMessage, term, producer, head, signer)

   struct ConnectionStateStart
   {
      // The most recent hello message sent or the next queued hello message
      HelloRequest                   hello;
      bool                           hello_sent;
      std::optional<ExtendedBlockId> common;
   };

   struct ConnectionStateSendFastForward
   {
      BlockNum blockNum;
   };

   // How long a peer this node is receiving a snapshot from may send no
   // header and no part (gofractally/psibase#2503). The time is the
   // receiver's idle time: it runs from when the handler of the peer's
   // last header or part returned, and the time the node spends handling
   // messages (applying a snapshot is one handler) is not counted. The
   // node's own sender waits for nothing between headers and parts (each
   // is sent when the write of the one before completes), so a true
   // transfer pauses only as long as one turn of the sender's thread: the
   // one case that can exceed this is a sender that is at that moment
   // applying a snapshot or a delta-set join itself. The receiver then
   // drops the peer and joins again later. The twins of RECEIVE_IDLE and
   // TRANSFER_STOPPED in rust/node/psinode/src/snapshot.rs.
   inline constexpr std::chrono::seconds snapshotReceiveIdle{30};
   inline constexpr std::string_view     snapshotTransferStopped =
       "the snapshot transfer of this peer stopped";

   // How many times a connection may send consensus data that does not
   // verify (with a block that is taken without it) before it is dropped
   // (gofractally/psibase#2504). The twins of MAX_DATA_FAILURES and
   // TOO_MANY_DATA_FAILURES in rust/node/psinode/src/bft.rs.
   inline constexpr std::uint32_t    maxDataFailures = 16;
   inline constexpr std::string_view tooManyDataFailures =
       "this peer sent consensus data that does not verify too many times";

   // A block dated ahead of this node's clock (gofractally/psibase#2591).
   //
   // A block is "ahead" when its time is more than blockAheadBound after
   // the node's clock in whole seconds; a block dated exactly that far is
   // not ahead. A node does not build on such a block, confirm it, vote
   // for it or make it irreversible until its clock is within the bound of
   // the block's time. The block is never invalid for its date: the rule
   // says only when this node acts on it, and a chain of the past is not
   // touched by it. The Rust node has the same rule and the same numbers.
   //
   // The block is held at the door: before the fork database, before its
   // hash and its signature, with what came with it (its parts, the proof
   // of irreversibility inside it). It is taken, as if it had just arrived
   // from that peer, when the clock has reached its time less the bound.
   // Until then it is not stored and not sent on.
   //
   // - The hold belongs to the connection the block came on and is gone
   //   with it: a peer delays only what it sends itself. (One hold for the
   //   node would let any peer stop it with one block dated in 2106.)
   // - While a connection has anything held, every later block of that
   //   connection waits behind it, ahead or not: the blocks of a
   //   connection are taken in the order they came.
   // - A message that is held to a block waits as well, behind the block
   //   on the connection the two came on: a signed message that names a
   //   block (a BFT prepare or commit), whose signature is verified in
   //   that block's state, and a state checksum. The sender orders such
   //   a message after its block and sends it once; without the block it
   //   does not verify and is dropped (routing_base), or is refused. It
   //   waits where it arrives, before anything of it is verified, also in
   //   a relay that would carry it on, and is received again, whole, when
   //   the block has been taken. A message that names a block only
   //   another connection holds is not held. A view change is never held.
   // - What has come due is taken in the order it arrived, across
   //   connections.
   // - A connection holds at most maxHeldEntries entries and maxHeldBytes
   //   bytes of them. An arrival past either is refused, which closes the
   //   connection as other refusals do; the peer sends what this node
   //   lacks when it connects again.
   // - A block that two peers sent, the same bytes, is kept once.
   //
   // The node's clock is the clock of its timers (Timer::clock_type), the
   // one a block's time is read from when it is produced: in psinode the
   // system clock, in a test psibase::test::mock_clock.
   inline constexpr std::chrono::seconds blockAheadBound{30};
   inline constexpr std::size_t          maxHeldEntries = 256;
   inline constexpr std::size_t          maxHeldBytes   = std::size_t{32} << 20;
   // (The sentences of the Rust node: FUTURE_BLOCK_NOT_HELD and
   // FUTURE_BLOCK_REFUSED of rust/node/psinode/src/blocknet.rs. They are
   // logged where the peer is dropped; nothing of them is sent.)
   inline constexpr std::string_view tooMuchHeld =
       "a block dated too far ahead of this node's clock is not held: too much waits on this "
       "connection already";
   // A snapshot, and a header on the way to one: nothing of them is held
   inline constexpr std::string_view blockAheadRefused =
       "the block is dated too far ahead of this node's clock: it is not taken until its time "
       "comes";

   // The instant from which a block of this time is not ahead: its time
   // less the bound
   template <typename TimePoint>
   TimePoint blockNotAheadFrom(BlockTime time)
   {
      return TimePoint{std::chrono::seconds{secondsOf(time)} - blockAheadBound};
   }

   // Whether a block of this time is ahead for a node whose clock says
   // `now`: its time is more than the bound after the clock's whole
   // seconds. (A whole second is after the clock's whole seconds exactly
   // when it is after the clock: so this is the instant above, and a
   // timer set for that instant never finds the block still ahead.)
   template <typename TimePoint>
   bool blockIsAhead(BlockTime time, TimePoint now)
   {
      return now < blockNotAheadFrom<TimePoint>(time);
   }

   struct ConnectionStateReceiveFastForward
   {
      std::unique_ptr<LightHeaderState> state;
   };

   struct ConnectionStateSendSnapshot
   {
      Checksum256                     blockId;
      std::unique_ptr<SnapshotSender> sender;
   };

   struct ConnectionStateReceiveSnapshot
   {
      std::unique_ptr<SnapshotLoader> loader;
   };

   struct ConnectionStateReady
   {
      ExtendedBlockId last_sent;
      ExtendedBlockId last_received;
   };

   using ConnectionState = std::variant<ConnectionStateStart,
                                        ConnectionStateSendFastForward,
                                        ConnectionStateReceiveFastForward,
                                        ConnectionStateSendSnapshot,
                                        ConnectionStateReceiveSnapshot,
                                        ConnectionStateReady>;

   // The leader could not start a block. It makes no block, stays up and
   // tries again at the next block time (blocknet::start_leader); this is
   // what it remembers of the failures, for its log and its status
   // (doc/consensus/state-deltas.md, section 1, rule 6). The Rust node's
   // twin is StartFailure in rust/node/psinode/src/producer.rs.
   //
   // Clock: the clock of the node's timers, which is the clock the block
   // times are read from (seconds since 1970) and the one a test moves.
   template <typename Clock>
   struct StartFailure
   {
      using time_point = typename Clock::time_point;
      using duration   = typename Clock::duration;
      // The first line is logged at the first failure, the next no
      // sooner than this after it; each wait is twice the one before, up
      // to longestWait.
      static constexpr std::chrono::seconds firstWait{1};
      static constexpr std::chrono::seconds longestWait{60};

      // The error of the last attempt.
      std::string error;
      // When the first attempt failed: seconds since 1970.
      std::uint64_t since = 0;
      // Attempts that failed, one after another.
      std::uint64_t attempts = 0;
      // Lines logged for them.
      std::uint64_t logged = 0;
      time_point    first;
      time_point    lastLogged;
      // The time from the last line to the next.
      duration wait;

      // Counts a failed attempt. Whether it is to be logged.
      static bool note(std::optional<StartFailure>& failure, std::string error, time_point now)
      {
         if (!failure)
         {
            const auto since =
                std::chrono::duration_cast<std::chrono::seconds>(now.time_since_epoch()).count();
            failure = StartFailure{.error      = std::move(error),
                                   .since      = since < 0 ? 0 : static_cast<std::uint64_t>(since),
                                   .attempts   = 1,
                                   .logged     = 1,
                                   .first      = now,
                                   .lastLogged = now,
                                   .wait       = firstWait};
            return true;
         }
         failure->error = std::move(error);
         ++failure->attempts;
         // (a clock that was set back counts as no time gone by)
         if (now < failure->lastLogged || now - failure->lastLogged < failure->wait)
            return false;
         ++failure->logged;
         failure->lastLogged = now;
         failure->wait       = std::min<duration>(failure->wait * 2, longestWait);
         return true;
      }

      // How long the failures have lasted, in whole seconds.
      std::int64_t lasted(time_point now) const
      {
         if (now < first)
            return 0;
         return std::chrono::duration_cast<std::chrono::seconds>(now - first).count();
      }
   };

   // This class manages production and distribution of blocks
   // The consensus algorithm is provided by the derived class
   template <typename Derived, typename Timer>
   struct blocknet
   {
      auto& network() { return static_cast<Derived*>(this)->network(); }
      auto& consensus() { return static_cast<Derived*>(this)->consensus(); }
      auto& chain() { return static_cast<Derived*>(this)->chain(); }

      enum class producer_state : std::uint8_t
      {
         unknown,
         follower,
         candidate,
         leader,
         nonvoting,
         shutdown,
      };

      template <typename ExecutionContext>
      explicit blocknet(ExecutionContext& ctx)
          : _record_timer(ctx),
            _ioctx(ctx),
            _block_timer(ctx),
            _receive_idle_timer(ctx),
            _held_timer(ctx),
            prods_socket(std::make_shared<ProducerMulticastSocket>(this))
      {
         logger.add_attribute("Channel",
                              boost::log::attributes::constant(std::string("consensus")));
      }

      // What a connection sent and the node has not taken yet
      // (blockAheadBound)
      struct HeldEntry
      {
         // The order of arrival, across connections
         std::uint64_t arrival = 0;
         // The block, or the block that a vote names
         Checksum256 id;
         // That block's time: the entry is due when it is no longer ahead
         BlockTime time;
         // What the entry counts for against maxHeldBytes
         std::size_t bytes = 0;
         // A block, not a vote for one
         bool block = false;
         // Gives it to the node as if it had just arrived
         std::function<void()> take;
      };

      struct peer_connection
      {
         explicit peer_connection(peer_id id) : id(id) {}
         ~peer_connection() {}
         peer_id id;
         bool    closed  = false;
         bool    sending = false;
         // What the peer's InitMessage said
         // (doc/consensus/block-sections.md, sections 4 and 12). Until
         // it has: blocks whole, as BlockMessage.
         bool hasProofs  = true;
         bool wantsParts = false;
         // How many times this connection sent consensus data that did
         // not verify (maxDataFailures)
         std::uint32_t dataFailures = 0;

         ConnectionState state;

         // ReceiveFastForward, ReceiveSnapshot: when the handler of the
         // last header, part or verify message of the peer returned,
         // moved on by the time the node spent in handlers since
         // (snapshotReceiveIdle).
         std::optional<typename Timer::clock_type::time_point> receivingSince;

         // What this connection sent that waits for its time
         // (blockAheadBound), in the order it came
         std::deque<HeldEntry> held;
         std::size_t           heldBytes = 0;
      };

      struct ProducerMulticastSocket : Socket
      {
         ProducerMulticastSocket(blocknet* self) : self(self) {}
         blocknet* self;
         void      send(Writer&, std::span<const char> data, std::uint32_t flags) override
         {
            boost::asio::post(self->_ioctx, [this, data = std::vector(data.begin(), data.end())]
                              { self->send_producer_data(data); });
         }
         SocketInfo info() const override { return ProducerMulticastSocketInfo{}; }
      };

      producer_id                  self = null_producer;
      std::shared_ptr<ProducerSet> active_producers[2];
      TermNum                      current_term = 0;

      // What this producer has promised and must not forget when the
      // process is restarted (ConsensusRecord.hpp). Without a store nothing
      // is kept, as before: psinode always opens one; a test that does not
      // restart its nodes need not.
      std::unique_ptr<ConsensusRecordStore> _consensus_record;
      // The record of `self` as it is in the file.
      std::optional<ConsensusRecord> _saved_record;
      // ---- A producer name without a record: the wait ----
      //
      // The rule, one for every case: a node that has a producer name and
      // no record for that name on its chain signs nothing until a time
      // drawn at random between five and ten minutes has passed since this
      // process took the name; then it starts the record.
      //
      // - "Took the name": the start of the node for the name it was
      //   started with, set_producer_id for a name it is given later. A
      //   process that has run for hours and is then given the name of a
      //   producer whose machine has just died (and its record with it)
      //   waits from that moment: that producer's last messages can be
      //   seconds old.
      // - The wait does not look at the producer sets. It runs whether or
      //   not the name is a producer at this node's head, which can be an
      //   old head (a restored backup, a sync from genesis) that says
      //   nothing about what the name is now. A node that syncs for ten
      //   minutes and is then made a producer has waited by then: it
      //   starts its record and signs at once (in a BFT set: once its
      //   peers have had _recall_answer_time to send back what they hold
      //   of it, below). That is so within one process. The record is
      //   not stored before the name is a producer (_recall_open says
      //   why), so a node that is restarted before that waits again.
      // - It does not look at whether the node is caught up either, on
      //   purpose: a producer that is still syncing when the wait ends
      //   starts its record then, and signs when it reaches the head.
      //   That is right because the time has passed either way.
      // - No wait in one case only: this process itself booted the chain
      //   (push_boot produced the first block on an empty database).
      //   Nothing can have been signed on that chain before. A chain that
      //   is learned, from a peer's blocks, from a snapshot or from a
      //   database that already has it, never gets that: an empty
      //   directory is what a lost disk or a newly provisioned machine
      //   under an old producer name looks like.
      // - The time is measured on a steady clock (_record_now), not on the
      //   clock of the timers, which in psinode is the wall clock: a step
      //   of the system time must not end the wait. A steady clock may
      //   stand still while the machine is suspended; that only makes the
      //   wait longer, which is the safe side.
      // - The operator can end the wait (_skip_record_wait), for the name
      //   the node was started with only.
      //
      // What the wait is for: whatever this producer signed before the
      // record was lost has, after that time, been counted in a decision
      // or been abandoned by a later term or view; and the operator has
      // the time to look. Its limit: more than a third of the producers of
      // a BFT set, or a majority of a CFT set, restarted together without
      // records. While they all wait, the view (the term) does not
      // advance, so what they signed before is as undecided at the end of
      // the wait as it was at the start. The wait does not make that safe.
      //
      // (An earlier rule gave a name that was not a producer at the local
      // head its record at once, and a node without a chain too. Both
      // judged from what the node had locally, which is what is missing
      // or stale exactly when the record was lost.)
      using record_clock = std::chrono::steady_clock;
      // (a member so that a test can choose the clock)
      std::function<record_clock::time_point()> _record_now = [] { return record_clock::now(); };
      // When this process took the name `self`
      record_clock::time_point _name_taken = _record_now();
      // Whether `self` is the name the node was started with
      bool _name_from_start = true;
      // The wait of `self`, once drawn: one draw for each name taken
      std::optional<std::chrono::milliseconds> _record_wait;
      // Set while this producer has no record and waits: until then it
      // signs nothing (apply_consensus_record)
      std::optional<record_clock::time_point> _abstain_until;
      // Wakes the node when the wait is over. Only that: the time is
      // _record_now's (on_record_timer).
      Timer _record_timer;
      // The bounds of the draw. These are the defaults; psinode sets the
      // members below from its options consensus-record-wait-min and
      // consensus-record-wait-max (config file or command line), and warns
      // when the maximum is set below the default minimum: a wait that
      // short, or none (0), lets a producer that lost its record sign
      // before what it signed earlier is decided, at every start, which
      // is what the override is kept out of the config file to prevent.
      static constexpr std::chrono::seconds missing_record_wait_min =
          default_missing_record_wait_min;
      static constexpr std::chrono::seconds missing_record_wait_max =
          default_missing_record_wait_max;
      static constexpr const char* record_wait_min_option = "consensus-record-wait-min";
      static constexpr const char* record_wait_max_option = "consensus-record-wait-max";
      std::chrono::milliseconds             _missing_record_wait_min = missing_record_wait_min;
      std::chrono::milliseconds             _missing_record_wait_max = missing_record_wait_max;
      // (a member so that a test can choose the draw)
      std::function<std::chrono::milliseconds(std::chrono::milliseconds, std::chrono::milliseconds)>
          _draw_record_wait = [](std::chrono::milliseconds min, std::chrono::milliseconds max)
      {
         std::random_device rng;
         return std::chrono::milliseconds{
             std::uniform_int_distribution<std::chrono::milliseconds::rep>{min.count(),
                                                                          max.count()}(rng)};
      };
      // psinode --skip-consensus-record-wait: the operator asserts that
      // this producer has signed nothing that is still undecided, and the
      // wait is not made. Command line only, so that it holds for the start
      // it was given on and cannot be left in a config file to skip the
      // wait after a record that is lost later. It is the operator's word
      // about the producer the node was started as: a name the node is
      // given while it runs waits, or brings its record.
      bool _skip_record_wait = false;
      static constexpr const char* skip_record_wait_option = "--skip-consensus-record-wait";
      // Whether the record file has been matched to this node's chain and
      // the record of `self` read back. It cannot be while the node has no
      // chain (resolve_record_chain).
      bool _record_applied = false;
      // Set by push_boot when it hands the chain it has just made to the
      // record: the one case without a wait. It stays set until the record
      // of the name that booted the chain has been applied (or the node is
      // given another name): if the file could not be matched to the new
      // chain at that moment (resolve_record_chain), the next attempt is
      // still that of the node that made the chain, see push_boot.
      bool _booting_chain = false;
      // ---- What a producer without a record may still be told ----
      //
      // bft.hpp, "What this producer signed before, as its peers hold it",
      // has the rule and its limits. Here are the two things it needs
      // from the record:
      //
      // _recall_open: this producer was found without a record on a chain
      // it did not boot, its operator did not vouch for it, and it has
      // not signed since. Only then does the node take anything from its
      // own earlier messages. A producer that read its record back never
      // does (the record holds what it signed), nor one that has signed
      // in this life (its record holds it from then on). The flag is
      // dropped by the save that lets the producer sign for the first
      // time, once that save has stored the record
      // (save_consensus_record).
      //
      // The record on disk cannot say "written while the question was
      // open": a record that is found means "this producer has signed
      // under it", and the next start takes nothing back and holds
      // nothing. So no record is stored while the question is open: a
      // name that is no producer of the chain when its wait ends has
      // waited (in this process the wait is over) and has no record
      // yet. Its record starts with the first save it makes as a
      // producer, which is the save that closes the question. A process
      // that is restarted before that finds no record and waits again
      // from the start, with the question open again: the conservative
      // side. (An earlier version stored the record when the wait ended,
      // producer or not, so that a later start would not wait again. A
      // node restarted between that and becoming a producer then found
      // a record, and signed at once as a producer: no question, no
      // time for the answers. A name that is never a producer now waits
      // at every start, and signs nothing either way.)
      // What "as a producer" does not look at is the key: a name that
      // is a producer at this node's head under an older key than the
      // one the node holds (it is syncing through a key change) is a
      // producer here, its save stores the record and closes the
      // question, and nothing is taken when the head reaches the
      // current key (before that, is_own_key in bft.hpp refuses the
      // answers, which claim the current key). That errs toward taking
      // less. Telling the two apart needs "does this node hold the key
      // of this claim" from the prover, which nothing here asks today.
      //
      // _recall_asked, _recall_answer_time: the first signature also
      // waits until the peers have had that long to send back what they
      // hold, counted from the last time this node asked them for it
      // because it had become a producer of a BFT set it was not a
      // producer of before (consensus().recall_holds and set_producers,
      // bft.hpp). That is a bound, not a condition on the peers: nothing
      // they do or leave undone makes it longer.
      //
      // _recall_sync_time: if a view change of its own that came back in
      // that time names a block this node does not have yet, and the
      // node's head is still below that block's height, the node is
      // still syncing toward what it had seen prepared: the first
      // signature waits for the block, at most this much longer. Also a
      // bound: a block that never comes (the view change was of another
      // chain) costs this time once, and no more.
      //
      // recall_hold_limit, _recall_spent: the bound on all of it. The
      // time can start again (the node becomes a producer of another
      // set: a change of producers or keys, or a switch to a fork with
      // other sets), and each start could hold for the whole of the two
      // times above. All holds since the question was opened, together,
      // last no longer than _recall_answer_time + _recall_sync_time (the
      // most a single one can take); after that the producer signs. A
      // hold that is replaced or dropped is counted from when it was
      // asked until then, as if it had held all that time: that can
      // count too much (a hold that had ended already), never too
      // little.
      bool                                    _recall_open = false;
      std::optional<record_clock::time_point> _recall_asked;
      static constexpr std::chrono::seconds   record_recall_answer_time{10};
      std::chrono::milliseconds               _recall_answer_time = record_recall_answer_time;
      static constexpr std::chrono::seconds   record_recall_sync_time{300};
      std::chrono::milliseconds               _recall_sync_time = record_recall_sync_time;
      // What the holds before the current one have used of the limit
      record_clock::duration _recall_spent{};
      record_clock::duration recall_hold_limit() const
      {
         return _recall_answer_time + _recall_sync_time;
      }
      // When the current hold is over whatever else is true
      // \pre _recall_asked
      record_clock::time_point recall_hold_end() const
      {
         return *_recall_asked +
                std::max(recall_hold_limit() - _recall_spent, record_clock::duration{});
      }
      // (a consensus that has nothing to be told: cft)
      bool recall_holds(record_clock::time_point) { return false; }
      // The hold that was running, if any, is over: another starts, or
      // the name is no producer of a BFT set any more. Its time is
      // counted.
      void recall_hold_over()
      {
         if (_recall_asked)
         {
            _recall_spent += std::clamp<record_clock::duration>(
                _record_now() - *_recall_asked, record_clock::duration{}, recall_hold_limit());
            _recall_asked.reset();
         }
      }
      // The peers have just been asked for what they hold, by a node
      // that has become a producer of a set (bft.hpp set_producers): the
      // time for their answers counts from here
      void recall_asked()
      {
         if (_recall_open)
         {
            recall_hold_over();
            _recall_asked = _record_now();
            wait_for_record();
         }
      }
      // The question is closed (or put anew)
      void recall_reset(bool open)
      {
         _recall_open = open;
         _recall_asked.reset();
         _recall_spent = {};
      }
      // Whether this producer's first signature is still held back: by
      // the wait, or by the answers of its peers
      bool record_held()
      {
         auto now = _record_now();
         return (_abstain_until && now < *_abstain_until) ||
                (_recall_open && consensus().recall_holds(now));
      }

      // ---- The wait is visible ----
      //
      // A producer that waits looks hung: it is up, it syncs, and it
      // signs nothing for minutes. So the operator is told, three ways:
      // - When the wait starts: the warning in the log (how long, until
      //   when, why, and the option that ends it), and the same text once
      //   on standard error, written directly and not through the logger
      //   (_record_notice). A logger configuration that has no console
      //   sink, or one that passes errors only, must not hide the one
      //   message whose absence looks like a hang. That write is made on
      //   the node's thread and must never hold it: standard error can be
      //   a pipe that nobody reads. So it is written only as far as it
      //   can be without blocking (poll with no timeout before each
      //   piece, and no piece larger than PIPE_BUF, which a pipe that
      //   poll calls writable takes whole); what does not fit is dropped,
      //   and the log has the message in any case. The descriptor is not
      //   made non-blocking: that flag belongs to the open file, which
      //   other writers and other processes share.
      // - About once a minute while it waits: a short line in the log
      //   with the seconds left (wait_for_record, which the timer runs:
      //   nothing of this is on the path of a signature).
      // - When it ends: one line (save_consensus_record).
      // The node's status says so too (_on_record_waiting; in psinode the
      // "consensus-record-wait" condition of /native/admin/status).
      // All of it stops when the node no longer waits: the wait ended,
      // the node was given another name, or it is shutting down.
      std::function<void(const std::string&)> _record_notice = [](const std::string& text)
      { write_record_notice(STDERR_FILENO, text); };
      static void write_record_notice(int out, const std::string& text)
      {
         std::string line = "psinode: " + text + "\n";
         std::size_t done = 0;
         while (done < line.size())
         {
            struct pollfd fd = {.fd = out, .events = POLLOUT, .revents = 0};
            auto          ready = ::poll(&fd, 1, 0);
            if (ready < 0 && errno == EINTR)
               continue;
            // (not writable now, or closed: the rest is dropped)
            if (ready <= 0 || (fd.revents & (POLLOUT | POLLERR | POLLHUP | POLLNVAL)) != POLLOUT)
               break;
            auto n = ::write(out, line.data() + done,
                             std::min<std::size_t>(line.size() - done, PIPE_BUF));
            if (n < 0 && errno == EINTR)
               continue;
            if (n <= 0)
               break;
            done += n;
         }
      }
      // (a test can listen to the reminders)
      std::function<void(const std::string&)> _record_reminder;
      // Told when the node starts and stops waiting
      std::function<void(bool)> _on_record_waiting;
      bool                      _record_waiting_told = false;
      // When the wait was last mentioned
      record_clock::time_point              _record_reminded = {};
      static constexpr std::chrono::seconds record_reminder_interval{60};
      void tell_record_waiting(bool waiting)
      {
         if (waiting != _record_waiting_told)
         {
            _record_waiting_told = waiting;
            if (_on_record_waiting)
               _on_record_waiting(waiting);
         }
      }
      bool record_waiting() const { return !!_abstain_until; }
      // Whether the last attempt to write the record failed. Nothing is
      // signed then (save_consensus_record tries again each time).
      bool _record_failed = false;
      // A store that keeps failing is reported once, and then once a
      // minute: every message that asks for a signature tries again, and
      // a line for each would bury the log.
      std::optional<record_clock::time_point> _record_error_at;
      std::size_t                             _record_errors_held = 0;
      static constexpr std::chrono::seconds   record_error_interval{60};

      producer_state _state = producer_state::unknown;
      // Counts the total number of times block production has been stopped.
      // This is used to allow the timer callback to know when the block
      // that it is trying to produce has been aborted.
      std::uint64_t _leader_cancel = 0;

      // Set while the leader cannot start a block (start_leader).
      std::optional<StartFailure<typename Timer::clock_type>> start_failure;

      boost::asio::io_context&  _ioctx;
      Timer                     _block_timer;
      // Fires when a peer this node is receiving a snapshot from has sent
      // nothing for too long (snapshotReceiveIdle)
      Timer         _receive_idle_timer;
      bool          _receive_idle_armed = false;
      // Peers dropped because their snapshot transfer stopped
      std::uint64_t snapshotTransfersStopped = 0;
      // Fires when the first of what the connections hold comes due
      // (blockAheadBound)
      Timer         _held_timer;
      std::uint64_t _held_arrivals = 0;
      // A held block as it came
      struct HeldBlock
      {
         psio::shared_pssz<SignedBlock>           block;
         std::shared_ptr<const std::vector<char>> row;
      };
      // The blocks that are held, on any connection: the time of each, how
      // many entries hold it, and the bytes of its first copy, which a
      // later copy of the same bytes shares
      struct HeldId
      {
         BlockTime                      time;
         std::size_t                    entries = 0;
         std::weak_ptr<const HeldBlock> first;
      };
      std::map<Checksum256, HeldId> _held_ids;
      // Blocks and votes held since the node started, and connections
      // refused for holding too much
      std::uint64_t heldTotal        = 0;
      std::uint64_t heldRefusedTotal = 0;
      // What was held is being received: nothing of it is held again
      bool _taking_held = false;

      std::chrono::milliseconds _timeout        = std::chrono::seconds(3);
      std::chrono::milliseconds _block_interval = std::chrono::seconds(1);

      bool _trx_loop_running = false;

      // A transaction taken from the queue that did not fit in the block
      // that was open (ConfigRow::maxBlockSize). It goes first in the next
      // block this node produces.
      std::optional<SignedTransaction> _held_transaction;
      // Transactions taken from the queue that need service code this node
      // has not compiled yet (ForkDb::pushTransaction). They are not applied
      // and not failed: when the next block opens they move to _retry and
      // are offered again, ahead of the queue. Unlike a held transaction
      // they do not stop the loop.
      std::vector<SignedTransaction> _deferred_transactions;
      std::deque<SignedTransaction>  _retry_transactions;
      // The ids of both. The queue can hand out a transaction a second
      // time while it waits here (the transaction service queues everything
      // again when the verify services change): that copy is dropped, or
      // the transaction would be applied once and fail once.
      std::set<Checksum256> _deferred_ids;
      static Checksum256    transaction_id(const SignedTransaction& trx)
      {
         return sha256(trx.transaction.data(), trx.transaction.size());
      }

      std::vector<std::unique_ptr<peer_connection>> _peers;

      std::shared_ptr<ProducerMulticastSocket> prods_socket;

      loggers::common_logger logger;

      using message_type = std::variant<HelloRequest,
                                        BlockMessage,
                                        BlockPartsMessage,
                                        StateChecksumMessage,
                                        BlockHeaderMessage,
                                        SnapshotPartMessage,
                                        SnapshotVerifyMessage,
                                        WasmProducerMessage,
                                        LeaveMessage,
                                        DeltaCommitMessage,
                                        DeltaRevealMessage>;

      peer_connection& get_connection(peer_id id)
      {
         for (const auto& peer : _peers)
         {
            if (peer->id == id)
            {
               return *peer;
            }
         }
         assert(!"Unknown peer connection");
         __builtin_unreachable();
      }

      void disconnect(peer_id id)
      {
         auto pos =
             std::find_if(_peers.begin(), _peers.end(), [&](const auto& p) { return p->id == id; });
         assert(pos != _peers.end());
         // What the connection held goes with it
         release_held(**pos);
         if ((*pos)->sending)
         {
            (*pos)->closed = true;
            (*pos)->receivingSince.reset();
         }
         else
         {
            _peers.erase(pos);
         }
         arm_receive_idle();
      }

      // ---- the idle time of a peer a snapshot is being received from ----
      //
      // The twin of note_receiving, receiving_not_idle_for and
      // receive_idle_on_deadline in rust/node/psinode/src/snapshot.rs.

      // The handler of a header, a part or the verify message of the peer
      // returns: the peer's idle time starts again if the node is still
      // receiving from it.
      void note_receiving(peer_id id)
      {
         for (auto& peer : _peers)
         {
            if (peer->id == id)
            {
               if (!peer->closed &&
                   (std::holds_alternative<ConnectionStateReceiveFastForward>(peer->state) ||
                    std::holds_alternative<ConnectionStateReceiveSnapshot>(peer->state)))
                  peer->receivingSince = Timer::clock_type::now();
               else
                  peer->receivingSince.reset();
            }
         }
         arm_receive_idle();
      }
      // The same at the end of a handler's scope, however it is left
      struct NoteReceiving
      {
         blocknet* self;
         peer_id   peer;
         // false: only if the handler returns (not if it throws)
         bool always     = true;
         int  exceptions = std::uncaught_exceptions();
         ~NoteReceiving()
         {
            if (always || std::uncaught_exceptions() == exceptions)
               self->note_receiving(peer);
         }
      };

      // The time a handler of the node took is not idle time of a peer:
      // the routing layer holds one of these while it handles a message
      // (routing_base::try_recv_impl).
      void receiving_not_idle_for(typename Timer::clock_type::duration took)
      {
         for (auto& peer : _peers)
         {
            if (peer->receivingSince)
               *peer->receivingSince += took;
         }
      }
      struct HandlerTime
      {
         explicit HandlerTime(blocknet* self) : self(self), began(Timer::clock_type::now()) {}
         HandlerTime(const HandlerTime&) = delete;
         ~HandlerTime() { self->receiving_not_idle_for(Timer::clock_type::now() - began); }
         blocknet*                              self;
         typename Timer::clock_type::time_point began;
      };
      HandlerTime handler_time() { return HandlerTime{this}; }

      // When the first peer's transfer will have stopped, if nothing
      // comes from it
      std::optional<typename Timer::clock_type::time_point> receive_idle_deadline() const
      {
         std::optional<typename Timer::clock_type::time_point> first;
         for (const auto& peer : _peers)
         {
            if (peer->receivingSince && (!first || *peer->receivingSince < *first))
               first = peer->receivingSince;
         }
         if (first)
            *first += snapshotReceiveIdle;
         return first;
      }

      // The timer waits while a snapshot is being received from any peer.
      // A time it was set for only moves on (another header, a handler's
      // time), so a timer that is set is left alone: it fires no later
      // than it has to, finds nobody, and is set again.
      void arm_receive_idle()
      {
         const auto deadline = receive_idle_deadline();
         if (!deadline)
         {
            if (_receive_idle_armed)
            {
               _receive_idle_armed = false;
               _receive_idle_timer.cancel();
            }
            return;
         }
         if (_receive_idle_armed)
            return;
         _receive_idle_armed = true;
         _receive_idle_timer.expires_at(*deadline);
         _receive_idle_timer.async_wait(
             [this](const std::error_code& ec)
             {
                if (ec)
                   return;
                _receive_idle_armed = false;
                on_receive_idle();
             });
      }

      // Drops every peer whose transfer has stopped
      void on_receive_idle()
      {
         const auto           now = Timer::clock_type::now();
         std::vector<peer_id> stopped;
         for (auto& peer : _peers)
         {
            if (peer->receivingSince && *peer->receivingSince + snapshotReceiveIdle <= now)
            {
               peer->receivingSince.reset();
               stopped.push_back(peer->id);
            }
         }
         for (peer_id id : stopped)
         {
            ++snapshotTransfersStopped;
            network().drop_peer(id, snapshotTransferStopped);
         }
         arm_receive_idle();
      }

      // This should be called by any async callback that is part of a send loop.
      // If the connection has been cancelled, it will destroy it and return true.
      bool check_cancel(peer_connection& connection)
      {
         assert(connection.sending);
         connection.sending = false;
         if (connection.closed)
         {
            auto pos =
                std::ranges::find_if(_peers, [&](const auto& p) { return p.get() == &connection; });
            assert(pos != _peers.end());
            _peers.erase(pos);
            return true;
         }
         else
         {
            return false;
         }
      }

      void connect(peer_id id)
      {
         _peers.push_back(std::make_unique<peer_connection>(id));
         peer_connection& connection = get_connection(id);
         connection.state =
             ConnectionStateStart{.hello = {chain().get_head_state()->xid()}, .hello_sent = false};
         async_send_next(connection);
      }
      auto send_handler(peer_connection& connection)
      {
         return [&](const std::error_code& ec)
         {
            if (check_cancel(connection) || ec)
               return;
            async_send_next(connection);
         };
      }
      void async_send_next(peer_connection& connection)
      {
         assert(!connection.sending);
         std::visit(
             [&](auto& state)
             {
                if constexpr (requires { async_send_next(connection, state); })
                {
                   async_send_next(connection, state);
                }
             },
             connection.state);
      }
      void async_send_next(peer_connection& connection, ConnectionStateStart& state)
      {
         if (state.hello.committed)
         {
            if (state.common)
            {
               if (auto* b = chain().get_state(state.common->id()))
               {
                  state.common = chain().get_common_ancestor(b->xid());
               }
               else if (state.common->num() > chain().commit_index())
               {
                  // The peer gave us a future block. It is impossible for both peers
                  // to reach this state.
                  return;
               }
               connection.state = make_connection_ready(state);
               async_send_next(connection);
            }
            return;
         }
         if (state.hello_sent)
         {
            auto b = chain().get_state(state.hello.xid.id());
            if (b)
               b = chain().get_state(b->info.header.previous);
            if (!b)
            {
               // If the state is missing, it means that irreversibility advanced
               // Just reset to the committed block.
               b = chain().get_state(chain().get_block_id(chain().commit_index()));
            }
            state.hello = {b->xid()};
         }
         state.hello_sent      = true;
         state.hello.committed = state.hello.xid.num() <= chain().commit_index();
         network().async_send(connection.id, state.hello, send_handler(connection));
         connection.sending = true;
      }

      ConnectionStateReady make_connection_ready(const ConnectionStateStart& state)
      {
         return ConnectionStateReady{.last_sent = *state.common, .last_received = *state.common};
      }

      void recv(peer_id origin, const HelloRequest& request)
      {
         auto& connection = get_connection(origin);
         auto* state      = std::get_if<ConnectionStateStart>(&connection.state);
         if (!state || state->common)
         {
            // If we've already found a common block, we can ignore the
            // rest of the peer's hello messages.
            return;
         }
         if (request.committed && request.xid.num() < chain().getLogStart())
         {
            if (std::holds_alternative<ConnectionStateStart>(connection.state))
            {
               PSIBASE_LOG(logger, info) << "Sending snapshot because the block log is truncated "
                                            "and the peer is too far behind";
               connection.state = ConnectionStateSendFastForward{request.xid.num()};
               if (!connection.sending)
               {
                  async_send_next(connection);
               }
            }
            return;
         }
         // Skip blocks that we know the peer doesn't have.
         if (!state->hello.committed &&
             state->hello.xid.num() > request.xid.num() + state->hello_sent)
         {
            state->hello.xid  = {chain().get_block_id(request.xid.num()), request.xid.num()};
            state->hello_sent = false;
         }
         if (request.xid.id() == Checksum256{})
         {
            // sync from genesis
            state->common = {Checksum256{}, 1};
         }
         else
         {
            if (auto* b = chain().get_state(request.xid.id()))
            {
               state->common = chain().get_common_ancestor(b->xid());
            }
            else if (chain().get_block_id(request.xid.num()) == request.xid.id())
            {
               state->common = request.xid;
            }
            else if (request.committed && request.xid.num() <= chain().commit_index())
            {
               // The peer sent a block id that it claims is committed, but it doesn't
               // match the block id that we have for that block number
               throw std::runtime_error("No common block found");
            }
            else if (request.committed)
            {
               // Do NOT ready the connection. If we've already sent
               // our committed block ID, then we know that the peer is
               // definitely ahead of us, and we need to wait.
               // If we have not yet sent our committed block ID, then
               // we'll re-evaluate when we do.
               state->common = request.xid;
               return;
            }
            else
            {
               // We don't know the block. Wait for one that we do know.
               return;
            }
         }
         if (state->hello.committed)
         {
            connection.state = make_connection_ready(*state);
            if (!connection.sending)
            {
               async_send_next(connection);
            }
         }
      }

      void async_send_next(peer_connection& connection, ConnectionStateSendFastForward& state)
      {
         auto snapshotId = chain().get_last_snapshot_id();
         PSIBASE_LOG(logger, debug) << "Last snapshot: " << loggers::to_string(snapshotId);
         if (auto headerNum = chain().get_next_light_header_num(state.blockNum, snapshotId);
             headerNum && *headerNum <= getBlockNum(snapshotId))
         {
            // Lookup block and discard transactions
            auto blockptr = chain().get_block_by_num(*headerNum);
            if (!blockptr)
            {
               throw std::runtime_error("Missing block header " + std::to_string(*headerNum));
            }
            auto header           = (*blockptr)->block().header().unpack();
            auto signature        = (*blockptr)->signature().unpack();
            auto auxConsensusData = (*blockptr)->auxConsensusData().unpack();
            auto headerptr        = psio::shared_pssz<SignedBlock>(SignedBlock{
                Block{std::move(header)}, std::move(signature), std::move(auxConsensusData)});
            state.blockNum        = *headerNum;
            network().async_send(connection.id, BlockHeaderMessage{std::move(headerptr)},
                                 send_handler(connection));
            connection.sending = true;
         }
         else
         {
            connection.state = ConnectionStateSendSnapshot{
                snapshotId, std::unique_ptr<SnapshotSender>{
                                new SnapshotSender(chain().send_snapshot(snapshotId))}};
            async_send_next(connection);
         }
      }

      void async_send_next(peer_connection& connection, ConnectionStateSendSnapshot& state)
      {
         SnapshotPartMessage msg;
         if (state.sender->next(msg.db, msg.lowKey, msg.highKey, msg.rows))
         {
            msg.blockId = state.blockId;
            network().async_send(connection.id, std::move(msg), send_handler(connection));
            connection.sending = true;
         }
         else
         {
            auto row         = chain().get_snapshot_info(state.blockId);
            auto id          = ExtendedBlockId{state.blockId, getBlockNum(state.blockId)};
            connection.state = ConnectionStateReady{id, id};
            network().async_send(
                connection.id,
                SnapshotVerifyMessage{row.id, row.state->state, row.state->signatures},
                send_handler(connection));
            connection.sending = true;
         }
      }

      // TODO: rename this function to a more generic init routine
      void load_producers()
      {
         chain().setSocket(SocketRow::producer_multicast, prods_socket);
         chain().onChangeNextTransaction(
             [this]
             {
                boost::asio::post(_ioctx,
                                  [this]
                                  {
                                     PSIBASE_LOG(logger, debug) << "transactions available";
                                     schedule_process_transactions();
                                  });
             });
         // The node's records for a light client hold a producer change
         // only if it passes the check a snapshot's headers go through.
         chain().onLightVerify(
             [this](const LightHeaderState& state, const BlockInfo& info,
                    const psio::shared_pssz<SignedBlock>& block)
             { return consensus().light_verify(state, info, block); });
         chain().onConfirmVerify(
             [this](const BlockHeaderState* state, std::span<const char> confirm)
             { consensus().verify_block_confirm(state, confirm); });
         // The consensus data stored under a block's id is held to one
         // check (gofractally/psibase#2503).
         chain().onBlockDataVerify(
             [this](const BlockHeaderState* state, std::span<const char> data)
             { return consensus().verify_block_data(state, data); });
         // (the blocks after the irreversible one were read with their
         // rows before the check was installed)
         try
         {
            chain().checkBlockDataAtStart();
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, error)
                << "the stored consensus data of the blocks read at start was not checked: "
                << e.what();
         }
         chain().onCommit(
             [this](BlockHeaderState* state)
             {
                if (chain().should_make_snapshot(state))
                {
                   auto fn       = chain().snapshot_builder(state);
                   auto checksum = fn();
                   // The signature of a state checksum is not a consensus
                   // promise and the record holds nothing about it: it
                   // says "the state of this irreversible block has this
                   // hash", which is computed, not chosen. A producer
                   // that forgot everything signs the same hash again.
                   // Two different hashes for one block from one honest
                   // producer take a database that computed a wrong state
                   // in one of its lives (a disk that was failing before
                   // it was lost is such a case) or a chain that already
                   // has two irreversible blocks at one height. A snapshot
                   // is accepted on the signatures of f+1 producers
                   // (ForkDb::verifySnapshotSignatures), so one such
                   // signature beside f Byzantine ones verifies a false
                   // state for a node that loads it. That is conceivable,
                   // so the rule is kept whole: a producer that may not
                   // sign now (it waits to start its record, or cannot
                   // write it) does not sign this either. The checksum is
                   // still computed and kept, and the others' signatures
                   // are still collected; only this node's is missing for
                   // the snapshots that fall into the wait.
                   if (auto sig = chain().on_state_checksum(state->blockId(), checksum,
                                                            state_checksum_signer()))
                   {
                      network().multicast(
                          state->blockId(),
                          StateChecksumMessage{state->blockId(), checksum, std::move(*sig)});
                   }
                }
             });
         current_term = chain().get_head()->term;
         // Before set_producers, which can already send a view change
         load_consensus_record();
         consensus().set_producers(chain().getProducers());
      }

      // Opens the file that holds what this node's producers have promised.
      // Call it before load_producers. Throws if there is a file and it
      // cannot be read back: a producer that does not know what it signed
      // must not sign.
      void open_consensus_record(std::filesystem::path file,
                                 ConsensusRecordSync   sync = ConsensusRecordSync::none)
      {
         _consensus_record = std::make_unique<ConsensusRecordStore>(std::move(file), sync);
         // (psinode opens the record right before it gives the node its
         // name: the start of the node, for the wait)
         _name_taken = _record_now();
      }

      // The ends of the chains through the consensus mixins (cft, bft)
      void fill_consensus_record(ConsensusRecord&) {}
      void restore_consensus_record(const ConsensusRecord&) {}

      // The record file is that of one chain (ConsensusRecord.hpp). This
      // matches it to the chain this node has, which it can do once the
      // node has a block of it: its own boot block, a block from a peer,
      // or the state of a snapshot.
      // - No file, or a file that names no chain: the store is this
      //   chain's from now on. Records in a file that names no chain are
      //   not taken over (ConsensusRecordStore::forChain).
      // - A file of another chain is not used. It is renamed, not removed,
      //   and said so: the node directory was used for another chain
      //   before, or the node was pointed at the wrong database.
      // Returns false if the file could not be brought in line (nothing is
      // signed then).
      // \pre the node has a chain (chain().chainId() is not zero)
      bool resolve_record_chain()
      {
         auto  id    = chain().chainId();
         auto& store = *_consensus_record;
         try
         {
            if (store.chainId() == Checksum256{})
            {
               if (auto dropped = store.forChain(id))
               {
                  PSIBASE_LOG(logger, warning)
                      << "The consensus record file names no chain: its " << dropped
                      << " record(s) were written before this node had a chain and say "
                         "nothing about this one. They are not used";
               }
            }
            else if (store.chainId() != id)
            {
               auto other = store.chainId();
               auto aside = store.setAside(id);
               PSIBASE_LOG(logger, warning)
                   << "The consensus record is of another chain ("
                   << loggers::to_string(other) << "; this chain is " << loggers::to_string(id)
                   << "). It is not used, and was renamed to " << aside.string();
            }
            return true;
         }
         catch (std::exception& e)
         {
            _record_failed = true;
            if (record_error_due())
            {
               PSIBASE_LOG(logger, error)
                   << "Cannot match the consensus record to the chain, nothing is signed: "
                   << e.what() << record_errors_held();
            }
            return false;
         }
      }

      // Whether a failure of the record is to be reported now: the first
      // one, and then one a minute (on the clock of the wait).
      bool record_error_due()
      {
         auto now = _record_now();
         if (_record_error_at && now - *_record_error_at < record_error_interval)
         {
            ++_record_errors_held;
            return false;
         }
         _record_error_at = now;
         return true;
      }
      // What a report says about the failures since the last one
      std::string record_errors_held()
      {
         auto held           = _record_errors_held;
         _record_errors_held = 0;
         return held == 0 ? std::string()
                          : " (failed " + std::to_string(held) +
                                " more time(s) since this was last reported)";
      }
      void record_works()
      {
         if (_record_failed)
         {
            PSIBASE_LOG(logger, info)
                << "The consensus record can be written again"
                << (_record_errors_held == 0
                        ? std::string()
                        : " (" + std::to_string(_record_errors_held) +
                              " failure(s) were not reported)");
         }
         _record_failed      = false;
         _record_errors_held = 0;
         _record_error_at.reset();
      }

      void restore_record_of_self(const ConsensusRecord& record)
      {
         _saved_record = record;
         if (record.term > current_term)
         {
            current_term = record.term;
            chain().setTerm(current_term);
         }
         consensus().restore_consensus_record(record);
         PSIBASE_LOG(logger, info)
             << "Restored consensus record of " << self.str() << ": term=" << record.term
             << " voted for=" << record.votedFor.str()
             << " confirmed=" << loggers::to_string(record.bestConfirm.id)
             << " prepared=" << loggers::to_string(record.bestPrepared.id);
      }

      // The record of `self` on this chain, now that the file is known to
      // be this chain's: read back if there is one; otherwise the rule at
      // _record_now above.
      void apply_consensus_record()
      {
         _record_applied = true;
         bool at_start   = _skip_record_wait && _name_from_start;
         // (the word of push_boot is used once, here)
         bool booted    = std::exchange(_booting_chain, false);
         if (auto* record = _consensus_record->find(self))
         {
            restore_record_of_self(*record);
            if (at_start)
            {
               PSIBASE_LOG(logger, warning)
                   << skip_record_wait_option << " was given, but " << self.str()
                   << " has a consensus record: there is no wait to skip, and the record holds";
            }
         }
         else if (booted)
         {
            PSIBASE_LOG(logger, info)
                << "New consensus record for " << self.str()
                << ": this node has booted the chain, nothing was signed on it before";
            save_consensus_record();
         }
         else if (at_start)
         {
            PSIBASE_LOG(logger, warning)
                << "No consensus record for " << self.str() << " on this chain. "
                << skip_record_wait_option
                << " was given: it signs without waiting, on its operator's word that it has "
                   "signed nothing that is still undecided";
            save_consensus_record();
         }
         else
         {
            if (_skip_record_wait)
            {
               PSIBASE_LOG(logger, warning)
                   << skip_record_wait_option << " is about the producer this node was started "
                   << "as. It does not end the wait of " << self.str()
                   << ", a name it was given later";
            }
            if (!_record_wait)
               _record_wait = _draw_record_wait(_missing_record_wait_min, _missing_record_wait_max);
            auto until = _name_taken + *_record_wait;
            auto now   = _record_now();
            // (what it signed before is not known: see _recall_open)
            recall_reset(true);
            if (now >= until)
            {
               PSIBASE_LOG(logger, info)
                   << "No consensus record for " << self.str()
                   << " on this chain. This node has had the name for "
                   << std::chrono::duration_cast<std::chrono::seconds>(now - _name_taken).count()
                   << " s, longer than the wait of a producer without a record ("
                   << std::chrono::duration_cast<std::chrono::seconds>(*_record_wait).count()
                   << " s): the wait is over, and its record starts as soon as it is a producer "
                      "of the chain";
               // (a producer of a BFT set is still held until its peers
               // have had the time to answer: recall_holds)
               if (!save_consensus_record())
                  wait_for_record();
            }
            else
            {
               _abstain_until = until;
               auto left      = until - now;
               auto end       = std::chrono::floor<std::chrono::seconds>(
                   std::chrono::system_clock::now() +
                   std::chrono::duration_cast<std::chrono::system_clock::duration>(left));
               std::string text =
                   "No consensus record for " + self.str() +
                   " on this chain: what it signed before, if anything, is not known. It "
                   "signs nothing for another " +
                   std::to_string(
                       std::chrono::duration_cast<std::chrono::seconds>(left).count()) +
                   " s, until about " + std::format("{:%FT%TZ}", end) + " (" +
                   std::to_string(
                       std::chrono::duration_cast<std::chrono::seconds>(*_record_wait).count()) +
                   " s after it took the name), and then starts a record. If this producer "
                   "has signed nothing that is still undecided and the node was started "
                   "with this name, restart it with " +
                   skip_record_wait_option +
                   " to end the wait. (The wait is drawn between " +
                   std::to_string(std::chrono::duration_cast<std::chrono::seconds>(
                                      _missing_record_wait_min)
                                      .count()) +
                   " and " +
                   std::to_string(std::chrono::duration_cast<std::chrono::seconds>(
                                      _missing_record_wait_max)
                                      .count()) +
                   " s: " + record_wait_min_option + ", " + record_wait_max_option + ")";
               PSIBASE_LOG(logger, warning) << text;
               // (see "The wait is visible")
               if (_record_notice)
                  _record_notice(text);
               _record_reminded = now;
               tell_record_waiting(true);
               wait_for_record();
            }
         }
      }

      // Looks again when the wait may be over. The timer runs on the
      // timers' clock, which can be stepped; it only wakes the node, at
      // least once a second, and the node then reads the steady clock.
      void wait_for_record()
      {
         auto left = _abstain_until ? *_abstain_until - _record_now() : record_clock::duration{};
         // (the wait is over and only the peers' answers are awaited:
         // looked at a few times a second)
         if (left <= record_clock::duration{} && record_held())
            left = std::chrono::milliseconds(250);
         auto next = std::clamp<record_clock::duration>(left, std::chrono::milliseconds(1),
                                                        std::chrono::seconds(1));
         _record_timer.expires_after(std::chrono::duration_cast<typename Timer::duration>(next));
         _record_timer.async_wait(
             [this](const std::error_code& ec)
             {
                if (ec || _state == producer_state::shutdown)
                   return;
                // (The wait can also have been found over by something
                // that wanted to sign, save_consensus_record: what follows
                // the wait is done here in both cases.)
                if (record_held())
                {
                   // About once a minute: it still waits, and for how long
                   auto now = _record_now();
                   if (_abstain_until && now < *_abstain_until &&
                       now - _record_reminded >= record_reminder_interval)
                   {
                      _record_reminded = now;
                      std::string text =
                          "Still waiting to start the consensus record of " + self.str() +
                          ": it signs nothing for another " +
                          std::to_string(std::chrono::duration_cast<std::chrono::seconds>(
                                             *_abstain_until - now)
                                             .count()) +
                          " s. Restarting the node with " + skip_record_wait_option +
                          " ends the wait (only if this producer has signed nothing that is "
                          "still undecided)";
                      PSIBASE_LOG(logger, warning) << text;
                      if (_record_reminder)
                         _record_reminder(text);
                   }
                   wait_for_record();
                }
                else
                   consensus().on_record_wait_over();
             });
      }

      // The wait is over. A producer's record is started now (that of a
      // name that is no producer starts when it is one: _recall_open),
      // and it takes part as one that had been away: a BFT producer
      // announces its view (bft.hpp); a CFT producer waits for its
      // election timer like any follower. (A producer of a BFT set whose
      // peers have not had their time to answer yet is not through: the
      // save refuses, and the timer comes back here. _recall_open)
      void on_record_wait_over() { save_consensus_record(); }

      // Reads back the record of `self` and applies it, if the node has a
      // chain. Without one (an empty database) the file cannot be matched
      // to a chain yet, nothing is signed, and nothing is written: see
      // match_consensus_record.
      void load_consensus_record()
      {
         _saved_record.reset();
         _abstain_until.reset();
         recall_reset(false);
         _record_timer.cancel();
         _record_applied = false;
         // (a name that waits says so again, apply_consensus_record)
         tell_record_waiting(false);
         if (!_consensus_record || self == null_producer)
            return;
         if (!match_consensus_record() && _consensus_record->chainId() != Checksum256{})
         {
            PSIBASE_LOG(logger, info)
                << "The consensus record is of chain "
                << loggers::to_string(_consensus_record->chainId())
                << " and this node has no chain yet: it is used if that is the chain it gets";
         }
      }

      // The record once the node has its chain, if it had none when the
      // record was looked for (load_consensus_record). Called when the
      // producers are set, which is the first thing that happens when the
      // chain gets its first block, and again before anything is signed
      // (save_consensus_record).
      // Returns false if the record cannot be used yet: while the node has
      // no chain. (Whether a file of some chain is of the chain this node
      // is about to get is not known then; and a node without a chain has
      // nothing to sign.)
      bool match_consensus_record()
      {
         if (_record_applied || !_consensus_record || self == null_producer)
            return true;
         if (chain().chainId() == Checksum256{})
            return false;
         if (!resolve_record_chain())
            return false;
         apply_consensus_record();
         return true;
      }

      // Makes what this producer is about to sign durable. Every place
      // that signs a consensus message calls this first and sends nothing
      // if it returns false. It writes (and syncs) only when something has
      // changed since the last write, so the messages of one decision cost
      // one sync, and a repeated message none.
      //
      // It is also the answer to "may this producer sign now": false while
      // it waits because it has no record, and when the record could not
      // be written. Leading is signing: a node for which this is false
      // does not become leader, does not count votes for itself, and does
      // not produce a block (start of the block timer's handler below,
      // cft.hpp request_vote and check_votes, bft.hpp set_producer_view).
      bool save_consensus_record()
      {
         if (!_consensus_record || self == null_producer)
            return true;
         if (!match_consensus_record())
            return false;
         // (the wait, and for a producer of a BFT set the time its peers
         // have to send back what it signed: _recall_open)
         if (record_held())
            return false;
         bool member = active_producers[0] && is_producer();
         if (_abstain_until)
         {
            _abstain_until.reset();
            tell_record_waiting(false);
            if (member || !_recall_open)
            {
               PSIBASE_LOG(logger, warning)
                   << "The wait is over: starting a consensus record for " << self.str()
                   << ", which signs as " << self.str() << " from now on";
            }
            else
            {
               PSIBASE_LOG(logger, warning)
                   << "The wait of " << self.str() << " is over. It is no producer of the chain "
                   << "as this node has it: its consensus record starts when it is one. (If "
                   << "the node is restarted before that, it waits again.)";
            }
         }
         // A name that is no producer signs nothing, and while what it
         // signed before is an open question nothing is stored for it:
         // a record that is found says that the question is closed
         // (_recall_open).
         if (_recall_open && !member)
            return true;
         ConsensusRecord record{.producer = self, .term = current_term};
         consensus().fill_consensus_record(record);
         if (_saved_record)
         {
            // Nothing recorded is ever taken back
            record.term = std::max(record.term, _saved_record->term);
            if (*_saved_record == record)
            {
               // (After a failure this is reached when the file could
               // not be matched to the chain and now could, and the
               // record read back is the state: nothing to write.)
               record_works();
               recall_reset(false);
               return true;
            }
         }
         try
         {
            _consensus_record->store(record);
            _saved_record = std::move(record);
            record_works();
            // From here this producer signs, and its record has what it
            // signs: it takes nothing from its earlier messages any
            // more. (Only now that the record is stored: after a write
            // that failed nothing is signed, and the question is as
            // open as it was.)
            recall_reset(false);
            return true;
         }
         catch (std::exception& e)
         {
            _record_failed = true;
            if (record_error_due())
            {
               PSIBASE_LOG(logger, error)
                   << "Cannot record consensus state, nothing is signed: " << e.what()
                   << record_errors_held();
            }
            return false;
         }
      }

      // Whether this producer may sign now, without trying to write
      // anything: not while it waits to start its record, and not after a
      // write of the record that failed (until one works again). For what
      // is signed outside the consensus messages and changes nothing in
      // the record (the state checksum of a snapshot, load_producers);
      // everything else asks save_consensus_record, which also writes.
      bool may_sign_now() const
      {
         if (!_consensus_record || self == null_producer)
            return true;
         // (_recall_open: a producer that has not been let through
         // save_consensus_record yet)
         return _record_applied && !_abstain_until && !_record_failed &&
                !(_recall_open && active_producers[0] && is_producer());
      }
      // The producer that state checksums are signed as: none while this
      // one may not sign (the commit callback in load_producers says why)
      producer_id state_checksum_signer() const
      {
         return may_sign_now() ? self : null_producer;
      }

      // A leader that may not sign (save_consensus_record) stops leading:
      // the block it has open is abandoned, and it follows. Its term or
      // view goes on without it by the ordinary timeouts.
      void stand_down()
      {
         if (_state == producer_state::leader)
         {
            stop_leader("Stopping block production: this producer may not sign now (it waits to "
                        "start its consensus record, or the record cannot be written)");
            drop_deferred_transactions();
            _state = producer_state::follower;
            switch_fork();
         }
      }
      bool is_sole_producer() const
      {
         if (self == AccountNumber())
         {
            return false;
         }
         if (active_producers[1])
         {
            if (active_producers[1]->size() != 1 || !active_producers[1]->isProducer(self))
               return false;
            if (active_producers[0]->size() == 0)
               return true;
         }
         return (active_producers[0]->size() == 1 && active_producers[0]->isProducer(self));
      }
      bool is_producer() const
      {
         return active_producers[0]->isProducer(self) ||
                (active_producers[1] && active_producers[1]->isProducer(self));
      }
      bool is_producer(AccountNumber account) const
      {
         return active_producers[0]->isProducer(account) ||
                (active_producers[1] && active_producers[1]->isProducer(account));
      }
      producer_id producer_name() const { return self; }

      void set_producer_id(producer_id prod)
      {
         if (self != prod)
         {
            self = prod;
            // The wait of a name without a record counts from here (see
            // _record_now). Before load_producers this is the name the
            // node is started with.
            _name_taken      = _record_now();
            _name_from_start = !active_producers[0];
            _record_wait.reset();
            // (another name did not boot the chain)
            _booting_chain = false;
            // If set_producer_id is called before load_producers, active_producers
            // may not be initialized yet.
            if (active_producers[0])
            {
               // The promises of the new name, if it has produced before.
               // (Those of the old name are in the file already. What is
               // in memory stays: it is this node's, and keeping it can
               // only make the node sign less.)
               load_consensus_record();
               // Re-evaluates producer state
               // This may leave the leader running even if it changed names.
               // I believe that this is safe because the fact that it's
               // still the same node guarantees that the hand-off is atomic.
               consensus().set_producers({active_producers[0], active_producers[1]});
               network().on_producer_change();
               // set_producers may abort the current block,
               // if we are no longer an active producer
               switch_fork();
            }
         }
      }
      template <typename F>
      void for_each_key(F&& f)
      {
         auto claim0 = active_producers[0]->getClaim(self);
         if (claim0)
         {
            f(*claim0);
         }
         if (active_producers[1])
         {
            auto claim1 = active_producers[1]->getClaim(self);
            if (claim1 && claim0 != claim1)
            {
               f(*claim1);
            }
         }
      }
      template <typename F>
      void for_each_key(const BlockHeaderState* state, F&& f)
      {
         auto claim0 = state->producers->getClaim(self);
         if (claim0)
         {
            f(*claim0);
         }
         if (state->nextProducers)
         {
            auto claim1 = state->nextProducers->getClaim(self);
            if (claim1 && claim0 != claim1)
            {
               f(*claim1);
            }
         }
      }

      void validate_producer(BlockHeaderState* state, AccountNumber producer, const Claim& claim)
      {
         bool found = false;
         if (auto claim0 = state->producers->getClaim(producer))
         {
            found = true;
            if (claim == *claim0)
            {
               return;
            }
         }
         if (state->nextProducers)
         {
            if (auto claim1 = state->nextProducers->getClaim(producer))
            {
               found = true;
               if (claim == *claim1)
               {
                  return;
               }
            }
         }
         if (!found)
         {
            throw std::runtime_error(producer.str() + " is not an active producer");
         }
         else
         {
            throw std::runtime_error("Wrong key for " + producer.str());
         }
      }

      // \pre _state == leader
      // \pre no pending block
      // \post pending block, or none if the block could not be opened:
      // the block timer is armed all the same, and produce_block tries
      // again when the block's time is over
      void start_leader()
      {
         assert(_state == producer_state::leader);
         auto head = chain().get_head();
         // The next block production time is the later of:
         // - The last block interval boundary before the current time
         // - The head block time + the block interval
         //
         auto head_time = typename Timer::time_point{
             std::chrono::duration_cast<std::chrono::seconds>(head->time.time_since_epoch())};
         const auto now         = Timer::clock_type::now();
         const auto clock_floor = floor2(now, _block_interval);
         // A producer does not date a block ahead of its clock
         // (blockAheadBound, gofractally/psibase#2591). The next block is
         // at least one interval after the head; while that time is still
         // to come, no block is opened: the timer is set for it, and
         // produce_block, which finds no block open, comes back here. (The
         // head may be dated up to the bound ahead of this clock: a
         // received block is taken when its time is within the bound. Or
         // this node made it before its clock was set back.) The time is
         // held against the clock as it is, not against its last interval
         // boundary, so that the timer set for it always finds it has come.
         if (head_time + _block_interval > now)
         {
            PSIBASE_LOG(consensus().logger, debug)
                << "The head block is dated ahead of this node's clock: the next block starts at "
                << std::chrono::duration_cast<std::chrono::seconds>(
                       (head_time + _block_interval).time_since_epoch())
                       .count();
            _block_timer.expires_at(head_time + _block_interval);
            _block_timer.async_wait(
                [this, saved_leader_cancel = _leader_cancel](const std::error_code& ec)
                {
                   if (_leader_cancel == saved_leader_cancel)
                   {
                      produce_block();
                   }
                });
            return;
         }
         auto block_start = std::max(head_time + _block_interval, clock_floor);
         _block_timer.expires_at(block_start + _block_interval);
         auto commit_index = chain().commit_index();
         bool started      = false;
         try
         {
            // (the clock's seconds become a block's time by the checked
            // conversion: a clock outside 1970 to 2106 is refused here, as
            // any other failure to open the block, and is not wrapped)
            chain().start_block(
                blockTimeFrom(TimePointSec{duration_cast<Seconds>(block_start.time_since_epoch())}),
                self, current_term, commit_index);
            started = true;
         }
         catch (std::exception& e)
         {
            // The block could not be opened. A node that has no reference
            // of the state delta of its head does not produce
            // (doc/consensus/state-deltas.md, section 1, rule 6, and the
            // table of section 6: it logs it and neither runs nor
            // produces the next block). The exception must not leave
            // here: the caller is the handler of the block timer, or of
            // a message that made this node the leader, and an exception
            // out of a handler ends the node. As the Rust node
            // (producer.rs, start_leader): nothing is left open, it is
            // logged, the node stays the leader with no block open, and
            // the timer tries again one block time later.
            //
            // Whatever the error: no block, the node stays up, and the
            // next block time tries again. Logged at the first failure
            // and then at lengthening intervals, and in the status
            // (node_status.hpp, blockStartFailure).
            if (chain().getBlockContext())
               chain().abort_block();
            const auto now = Timer::clock_type::now();
            if (StartFailure<typename Timer::clock_type>::note(start_failure, e.what(), now))
            {
               const auto& failure = *start_failure;
               if (failure.attempts == 1)
                  PSIBASE_LOG(consensus().logger, error)
                      << "Failed to start a block: " << e.what()
                      << ". No block is made; the node tries again at each block time";
               else
                  PSIBASE_LOG(consensus().logger, error)
                      << "Failed to start a block: " << e.what() << " (" << failure.attempts
                      << " attempts failed in " << failure.lasted(now)
                      << " s; the node tries again at each block time)";
            }
         }
         if (started)
         {
            if (auto failure = std::exchange(start_failure, std::nullopt))
               PSIBASE_LOG(consensus().logger, info)
                   << "A block starts again (block " << head->blockNum + 1 << "), after "
                   << failure->attempts << " attempts failed in "
                   << failure->lasted(Timer::clock_type::now())
                   << " s. The last error was: " << failure->error;
            // A new block: what was deferred in the last one is offered again.
            retry_deferred_transactions();
         }
         _block_timer.async_wait(
             [this, saved_leader_cancel = _leader_cancel](const std::error_code& ec)
             {
                if (_leader_cancel == saved_leader_cancel)
                {
                   produce_block();
                }
             });
         if (started)
            schedule_process_transactions();
      }

      // The open block ends here: it is finished and goes to the peers, and
      // the next one is opened (start_leader), unless this producer may not
      // sign and stands down.
      // \pre _state == leader
      // \pre pending block, or none because the last start_leader could
      // not open one: then this is the next attempt
      void produce_block()
      {
          // A block is a signed consensus message like the others
          // (in BFT a second block of a view at one height is what
          // a prepare must never be given for). Nothing is produced
          // by a producer that may not sign.
          //
          // The gap that remains. This save, before finish_block,
          // records the state from before the block: usually
          // there is nothing new in it and it writes nothing. So
          // a store that has begun to fail is first discovered
          // by the save after block B exists (below, and in
          // do_prepare): B goes out (on_fork_switch) without this
          // producer's prepare, and then the leader stands down.
          // The record does not say that B was produced. A second
          // BLOCK of this view at B's height (not a second
          // prepare: none was signed for B) then takes all of:
          // that failed store, which only a sync that fails
          // (database-sync flush or full) or a record that no
          // longer fits its file can cause once the file exists;
          // a restart with a database that has lost B; and the
          // view still being this producer's. Recording "about to
          // produce at this height" before finish_block would
          // close it, at the price of one more update of the
          // record for every block.
          if (!save_consensus_record())
          {
             stand_down();
             return;
          }
          if (!chain().getBlockContext())
          {
             // The last start_leader could not open a block.
             start_leader();
             return;
          }
          if (auto* b = chain().finish_block([this](const BlockHeaderState* state)
                                             { return consensus().makeBlockData(state); }))
          {
             // Calling start_leader first allows the other functions
             // to rely on the invariant that there is an active block
             // iff _state == leader.
             start_leader();
             bool updatedProducers = false;
             // If a new consensus was set while building this block,
             // our current producers might be out-dated
             if (b->info.header.newConsensus)
             {
                consensus().set_producers({b->producers, b->nextProducers});
                updatedProducers = true;
             }
             // on_produce_block and on_fork_switch should both run
             // before set_producers, because they should see the
             // producers of this of this block.
             consensus().on_produce_block(b);
             consensus().on_fork_switch(&b->info.header);
             // Set tentative producers for the next block
             if (b->endsJointConsensus())
             {
                consensus().set_producers({b->nextProducers, nullptr});
                updatedProducers = true;
             }
             if (updatedProducers)
             {
                network().on_producer_change();
             }
             // do_gc needs to run after on_fork_switch, because
             // on_fork_switch is responsible for cleaning up any
             // pointers that will become dangling.
             do_gc();
             // (What the block made this producer promise, its
             // own prepare in BFT, could not be recorded: no
             // further block.)
             if (!save_consensus_record())
                stand_down();
          }
          else
          {
             start_leader();
          }
      }

      // \pre common invariants
      // \post no pending block
      void stop_leader(const char* log_message = "Stopping block production")
      {
         if (_state == producer_state::leader)
         {
            ++_leader_cancel;
            _block_timer.cancel();
            PSIBASE_LOG(consensus().logger, info) << log_message;
            // (none is open if the last start_leader could not open one)
            if (chain().getBlockContext())
               chain().abort_block();
         }
      }

      // Called where this node stops producing (not where it only abandons
      // a block and opens the next one). What was deferred is forgotten: it
      // is only ever drained while this node produces, so anything left
      // would be offered when the node next leads, possibly much later, and
      // a transaction another producer included meanwhile would then fail
      // here as a duplicate. Nothing is reported for a transaction dropped
      // here: it was never applied and never failed. It is still pending in
      // the transaction service and with the producers it was forwarded
      // to. This node's queue offers it again if the block it was taken in
      // was abandoned (the queue position is part of that block's state);
      // if that block was produced, the queue has moved past it and it is
      // for the other producers to include, or it expires.
      void drop_deferred_transactions()
      {
         _deferred_transactions.clear();
         _retry_transactions.clear();
         _deferred_ids.clear();
      }

      // Offers the deferred transactions again: when a block opens, and
      // when the compiles this node was waiting for have finished
      // (WasmCache::onCompilesFinished), so that a deferral costs the time
      // of the compile and not the rest of the block.
      void retry_deferred_transactions()
      {
         for (auto& trx : _deferred_transactions)
            _retry_transactions.push_back(std::move(trx));
         _deferred_transactions.clear();
         if (!_retry_transactions.empty())
            schedule_process_transactions();
      }

      bool push_boot(std::vector<SignedTransaction>&& transactions, TransactionTrace& trace)
      {
         bool result = false;
         if (self == null_producer)
         {
            trace.error = "no producer name set";
            return result;
         }
         if (chain().getBlockContext())
         {
            trace.error = "chain is already booted";
            return result;
         }
         try
         {
            auto block_start  = floor2(Timer::clock_type::now(), _block_interval);
            auto commit_index = chain().commit_index();
            // (the clock's seconds become a block's time by the checked
            // conversion: a clock outside 1970 to 2106 is refused here, as
            // any other failure to open the block, and is not wrapped)
            chain().start_block(
                blockTimeFrom(TimePointSec{duration_cast<Seconds>(block_start.time_since_epoch())}),
                self, current_term, commit_index);
            auto  cleanup = psibase::finally{[&]
                                         {
                                            if (!result)
                                            {
                                               chain().abort_block();
                                            }
                                         }};
            auto& bc      = *chain().getBlockContext();
            if (!bc.needGenesisAction)
            {
               trace.error = "chain is already booted";
            }
            else
            {
               for (auto& trx : transactions)
               {
                  if (!trx.proofs.empty())
                  {
                     // Proofs execute as of the state at the beginning of a block.
                     // That state is empty, so there are no proof services installed.
                     trace.error = "Transactions in boot block may not have proofs";
                     return result;
                  }
                  else
                     bc.pushTransaction(std::move(trx), trace, std::nullopt);
               }
               if (auto* b = chain().finish_block([this](const BlockHeaderState* state)
                                                  { return consensus().makeBlockData(state); }))
               {
                  result = true;
                  // This process has made the chain: its first block was
                  // produced here, on an empty database, a moment ago.
                  // Nothing was signed on this chain before, by this name
                  // or any other, so the record of `self` starts now, with
                  // no wait. This is the only place that says so.
                  //
                  // match_consensus_record can fail here, in one way: the
                  // directory holds a record file of another chain and it
                  // cannot be renamed (resolve_record_chain; a file that
                  // names no chain, or no file, cannot fail). Then nothing
                  // is signed until that is put right, and it is said
                  // loudly: the node has a chain that only it can extend.
                  // _booting_chain stays set for that later attempt, so
                  // the node does not then wait on its own new chain as if
                  // it had learned it. (apply_consensus_record clears it.)
                  _booting_chain = !!_consensus_record;
                  if (!match_consensus_record())
                  {
                     PSIBASE_LOG(logger, error)
                         << "This node has booted the chain, but its consensus record file "
                         << _consensus_record->path().string()
                         << " could not be made this chain's (see the error above): " << self.str()
                         << " signs nothing and produces no block until the file can be "
                            "renamed or is moved away";
                  }
                  consensus().set_producers({b->producers, b->nextProducers});
                  consensus().on_accept_block(b);
                  consensus().on_fork_switch(&b->info.header);
                  consensus().set_producers({b->nextProducers, nullptr});
                  network().on_producer_change();
                  // do_gc needs to run after on_fork_switch, because
                  // on_fork_switch is responsible for cleaning up any
                  // pointers that will become dangling.
                  do_gc();
               }
               else
               {
                  trace.error = "Failed to produce boot block";
                  return result;
               }
            }
         }
         catch (std::bad_alloc&)
         {
            throw;
         }
         catch (...)
         {
            // Don't give a false positive
            if (!trace.error)
               throw;
         }
         return result;
      }

      // This async loop is active when running as the leader and
      // there is at least one pending transaction
      void process_transactions()
      {
         if (_state == producer_state::leader && !chain().getBlockContext())
         {
            // A leader with no block open (it waits for the second after
            // its head's time, or could not open a block): what is held
            // for the next block and what waits to be tried again stays
            // as it is, and start_leader resumes this loop when a block
            // opens. (fitsInBlock needs the open block.)
            _trx_loop_running = false;
         }
         else if (_state == producer_state::leader)
         {
            auto trx = std::move(_held_transaction);
            _held_transaction.reset();
            if (!trx && !_retry_transactions.empty())
            {
               trx = std::move(_retry_transactions.front());
               _retry_transactions.pop_front();
               _deferred_ids.erase(transaction_id(*trx));
            }
            if (!trx)
            {
               trx = chain().nextTransaction();
               if (trx && _deferred_ids.contains(transaction_id(*trx)))
               {
                  // Already waiting here; see _deferred_ids.
                  boost::asio::post(_ioctx, [this] { process_transactions(); });
                  return;
               }
            }
            if (!trx)
            {
               _trx_loop_running = false;
            }
            else if (!chain().fitsInBlock(*trx))
            {
               // The block is full. start_leader resumes this loop when the
               // next block opens.
               _held_transaction = std::move(trx);
               _trx_loop_running = false;
            }
            else
            {
               if (auto deferred = chain().pushTransaction(std::move(*trx)))
               {
                  _deferred_ids.insert(transaction_id(*deferred));
                  _deferred_transactions.push_back(std::move(*deferred));
               }
               boost::asio::post(_ioctx, [this] { process_transactions(); });
            }
         }
         else
         {
            _trx_loop_running = false;
         }
      }
      void schedule_process_transactions()
      {
         if (!_trx_loop_running && _state == producer_state::leader)
         {
            _trx_loop_running = true;
            boost::asio::post(_ioctx, [this] { process_transactions(); });
         }
      }

      // \pre common invariants
      // `clean`: the node was asked to stop and ends at a block
      // (doc/consensus/leaving.md). Otherwise it drops what it was doing,
      // as before.
      void async_shutdown(bool clean = true)
      {
         // A leader that is told to stop ends at a block and not in the
         // middle of one: the transactions of the open block came from a
         // queue that does not outlive the process, and their callers wait
         // for the block (gofractally/psibase#2419). An open block that
         // holds transactions is finished now, before its time is up, and
         // goes to the peers the ordinary way; an empty one is abandoned.
         // (The block that start_leader opens after it is empty and is
         // abandoned below.)
         // Then the other producers are told that this one is going
         // (send_leave), so that they need not wait for their timers to
         // choose the next leader.
         if (clean && _state == producer_state::leader)
         {
            if (auto* bc = chain().getBlockContext(); bc && !bc->current.transactions.empty())
            {
               PSIBASE_LOG(consensus().logger, info)
                   << "Stopping: finishing the open block (" << bc->current.transactions.size()
                   << " transactions)";
               ++_leader_cancel;
               _block_timer.cancel();
               produce_block();
            }
         }
         // (produce_block may have stood down: then it says nothing.)
         if (clean && _state == producer_state::leader)
         {
            stop_leader();
            send_leave();
         }
         stop_leader();
         drop_deferred_transactions();
         _state = producer_state::shutdown;
         // No timer of a node that is stopping is left waiting: nothing
         // it would do is wanted any more (its handler looks at the state
         // and returns), and a wait that is pending keeps the node's
         // context running, and so the process, until it expires. The
         // consensus on top cancels its own in its async_shutdown.
         _record_timer.cancel();
         // (What is held stays with its connection until that closes; it
         // is not taken any more.)
         _held_timer.cancel();
      }

      // Whether every peer that blocks are sent to has been sent this
      // node's head, nothing is still being written to it, and no message
      // waits for it to have the head. A node that
      // stops waits for this (within a bound) before it closes its
      // connections, so that the last block it produced is not lost with
      // them.
      bool peers_have_head()
      {
         auto head = chain().get_head()->blockNum;
         for (const auto& peer : _peers)
         {
            if (auto* state = std::get_if<ConnectionStateReady>(&peer->state))
            {
               if (peer->sending || state->last_sent.num() != head)
                  return false;
               if constexpr (requires { network().has_deferred(peer->id, state->last_sent.id()); })
               {
                  if (network().has_deferred(peer->id, state->last_sent.id()))
                     return false;
               }
            }
         }
         return true;
      }

      // The block broadcast algorithm is mostly independent of consensus.
      // The primary potential variation is whether a block is forwarded
      // before or after validation.

      // invariants: if the head block is not the last sent block, then
      //             exactly one instance of async_send_fork is active
      void async_send_next(peer_connection& peer, ConnectionStateReady& state)
      {
         if (state.last_sent.num() != chain().get_head()->blockNum)
         {
            auto next_block_id = chain().get_block_id(state.last_sent.num() + 1);
            assert(next_block_id != Checksum256());
            state.last_sent = {next_block_id, state.last_sent.num() + 1};
            // W2: what is sent is what the peer asked. This node has the
            // proofs sections, so every peer is sent blocks.
            if (peer.wantsParts)
            {
               auto              next_block = chain().get(next_block_id);
               auto              row        = chain().getStored(next_block_id);
               BlockPartsMessage msg;
               // To a peer without the proofs sections the proofs part
               // is 00 and the other parts are the same bytes
               msg.block     = peer.hasProofs ? *row : storedWithoutProofs(*row);
               msg.signature = (*next_block)->signature().unpack();
               msg.auxConsensusData = (*next_block)->auxConsensusData().unpack();
               network().async_send(peer.id, msg, send_handler(peer));
            }
            else if (peer.hasProofs)
            {
               auto next_block = chain().get(next_block_id);
               network().async_send(peer.id, BlockMessage{*next_block}, send_handler(peer));
            }
            else
            {
               auto next_block = chain().get(next_block_id);
               auto block      = (*next_block)->unpack();
               block.block.proofs.reset();
               network().async_send(peer.id, BlockMessage{block}, send_handler(peer));
            }
            peer.sending = true;
            consensus().post_send_block(peer.id, state.last_sent.id());
         }
      }
      // This should be run whenever there is a new head block on the local chain
      // Note: this needs to run before orphaned blocks in the old fork
      // are pruned.  It must remove references to blocks that are not
      // part of the new best fork.
      void on_fork_switch(const BlockHeader* new_head)
      {
         // TODO: how do we handle a fork switch during connection startup?
         for (auto& peer : _peers)
         {
            // ---------- TODO: dispatch to peer connection strand -------------
            if (auto* state = std::get_if<ConnectionStateStart>(&peer->state))
            {
               auto new_id = chain().get_common_ancestor(state->hello.xid);
               if (state->hello.xid != new_id)
               {
                  state->hello.xid  = new_id;
                  state->hello_sent = false;
               }
               if (state->common)
               {
                  if (auto common_state = chain().get_state(state->common->id()))
                  {
                     state->common = chain().get_common_ancestor(common_state->xid());
                  }
               }
            }
            // if last sent block is after committed, back it up to the nearest block in the chain
            if (auto* state = std::get_if<ConnectionStateReady>(&peer->state))
            {
               // Note: Checking best_received primarily prevents received blocks
               // from being echoed back to their origin.
               state->last_sent = chain().get_common_ancestor(state->last_sent);
               if (chain().get_state(state->last_received.id()))
               {
                  auto best_received = chain().get_common_ancestor(state->last_received);
                  if (best_received.num() > state->last_sent.num())
                  {
                     state->last_sent = best_received;
                  }
               }
               // if the peer is synced, start async_send_next
               if (!peer->sending)
               {
                  async_send_next(*peer);
               }
            }
            else
            {
               PSIBASE_LOG(logger, debug) << "Peer " << peer->id << " not ready";
            }
            // ------------------------------------------------------------------
         }
      }

      void update_last_received(auto& peer, const ExtendedBlockId& xid)
      {
         if (std::holds_alternative<ConnectionStateStart>(peer.state))
         {
            peer.state = ConnectionStateReady{.last_sent     = chain().get_common_ancestor(xid),
                                              .last_received = xid};
         }
         else if (auto* state = std::get_if<ConnectionStateReady>(&peer.state))
         {
            state->last_received = xid;
            if (chain().in_best_chain(xid) && xid.num() > state->last_sent.num())
            {
               state->last_sent = xid;
            }
         }
         consensus().post_send_block(peer.id, xid.id());
      }

      void set_block_form(peer_id peer, bool proofs, bool compressed)
      {
         auto& connection      = get_connection(peer);
         connection.hasProofs  = proofs;
         connection.wantsParts = compressed;
      }

      void recv(peer_id origin, const BlockPartsMessage& request)
      {
         if constexpr (requires { network().asks_compressed(); })
         {
            if (!network().asks_compressed())
               throw std::runtime_error("block parts were not asked for");
         }
         // W5, 1 to 3: nothing of the parts is believed
         SignedBlock block = blockOfParts(request);
         // W6: of a block this node has, the parts are dropped. W4:
         // otherwise they are kept as they came.
         recv_block(origin, psio::shared_pssz<SignedBlock>{block},
                    std::make_shared<const std::vector<char>>(request.block));
      }

      void recv(peer_id origin, const BlockMessage& request)
      {
         recv_block(origin, request.block, nullptr);
      }

      // ---- Blocks dated ahead of this node's clock (blockAheadBound) ----

      bool block_is_ahead(BlockTime time) const
      {
         return blockIsAhead(time, Timer::clock_type::now());
      }

      peer_connection* find_connection(peer_id id)
      {
         for (const auto& peer : _peers)
            if (peer->id == id)
               return peer.get();
         return nullptr;
      }

      // Room for one more entry of this size, or the connection is refused
      void check_held_room(const peer_connection& connection, std::size_t bytes)
      {
         if (connection.held.size() >= maxHeldEntries || bytes > maxHeldBytes ||
             connection.heldBytes > maxHeldBytes - bytes)
         {
            ++heldRefusedTotal;
            throw std::runtime_error(std::string(tooMuchHeld));
         }
      }

      // The entry is no longer held: it was taken, or its connection is gone
      void held_released(const HeldEntry& entry)
      {
         if (entry.block)
         {
            if (auto pos = _held_ids.find(entry.id);
                pos != _held_ids.end() && --pos->second.entries == 0)
               _held_ids.erase(pos);
         }
      }

      void release_held(peer_connection& connection)
      {
         if (connection.held.empty())
            return;
         for (const auto& entry : connection.held)
            held_released(entry);
         connection.held.clear();
         connection.heldBytes = 0;
         arm_held_timer();
      }

      // The block waits if it is ahead of this node's clock, or if its
      // connection has something waiting already. Whether it was held.
      bool hold_block(peer_id                                         origin,
                      const psio::shared_pssz<SignedBlock>&           block,
                      const std::shared_ptr<const std::vector<char>>& row)
      {
         auto& connection = get_connection(origin);
         // (read where it lies: nothing is unpacked, hashed or verified
         // for a block that is taken at once)
         const BlockTime time = block->block().header().time().unpack();
         if (connection.held.empty() && !block_is_ahead(time))
            return false;
         // The id of a block is the hash of its header's bytes as they
         // lie, and bytes that are not exactly a block have none: refused
         // here as the fork database refuses them
         // (L2 and L3 of doc/consensus/header-v2.md).
         if (!isExactPssz(block))
            throw std::runtime_error("block: " + std::string(notExactPssz));
         const auto        packed = psio::bytes(block);
         const Checksum256 id     = packedHeaderBlockId(packedSignedBlockHeaderBytes(packed));
         const std::size_t bytes  = packed.size() + (row ? row->size() : 0);
         check_held_room(connection, bytes);

         // The same bytes from two peers are kept once. (The same id is
         // not enough: a copy may carry a proof the other lacks, and a copy
         // whose body is wrong must not stand in for a right one.)
         {
            const BlockHeader header = block->block().header().unpack();
            PSIBASE_LOG_CONTEXT_BLOCK(logger, header, id);
            if (connection.held.empty())
               PSIBASE_LOG(logger, info)
                   << "Block held, and what its connection sends after it: it is dated "
                   << secondsOf(time) << ", more than " << blockAheadBound.count()
                   << " s ahead of this node's clock";
            else
               PSIBASE_LOG(logger, debug) << "Block held behind what its connection holds";
         }
         auto&                            known = _held_ids[id];
         std::shared_ptr<const HeldBlock> copy  = known.first.lock();
         if (copy)
         {
            const auto first   = psio::bytes(copy->block);
            const bool sameRow = copy->row && row ? *copy->row == *row : !copy->row && !row;
            if (!sameRow || first.size() != packed.size() ||
                !std::equal(first.begin(), first.end(), packed.begin()))
               copy = nullptr;
         }
         if (!copy)
         {
            copy = std::make_shared<const HeldBlock>(HeldBlock{block, row});
            if (known.first.expired())
               known.first = copy;
         }
         known.time = time;
         ++known.entries;
         connection.held.push_back(HeldEntry{
             .arrival = _held_arrivals++,
             .id      = id,
             .time    = time,
             .bytes   = bytes,
             .block   = true,
             .take    = [this, origin, copy] { take_block(origin, copy->block, copy->row); }});
         connection.heldBytes += bytes;
         ++heldTotal;
         arm_held_timer();
         return true;
      }

      // The block a message is held to before anything else is done with
      // it, and what the message counts for against maxHeldBytes: a
      // signed message that names a block (its signature is verified in
      // that block's state: routing_base, verify_signature), and a state
      // checksum (ForkDb::on_state_signature needs the block's state).
      // One more message is verified in a block's state and is NOT held:
      // a leave (LeaveMessage), which names its block `head`. For a block
      // this node holds it is dropped, as for any block the node does not
      // have, and the producers' timers do what the leave would have had
      // them do sooner (doc/consensus/leaving.md). The Rust node holds
      // the same three.
      template <typename T>
         requires requires(T& t) { t.block_id; }
      static Checksum256 block_named(const SignedMessage<T>& msg)
      {
         return msg.data->block_id();
      }
      static Checksum256 block_named(const StateChecksumMessage& msg) { return msg.blockId; }
      template <typename T>
      static std::size_t held_size(const SignedMessage<T>& msg)
      {
         return psio::bytes(msg.data).size() + msg.signature.size();
      }
      static std::size_t held_size(const StateChecksumMessage& msg) { return psio::pssz_size(msg); }

      // Whether the node holds a block at all: while it holds none, a
      // routing layer need not look into what it carries
      bool holds_blocks() const { return !_held_ids.empty(); }

      // Whether a message that has just arrived on the connection
      // `origin` waits for a block that this connection holds and this
      // node does not have. What a peer says of a block comes after the
      // block on the same connection. A message that names a block only
      // another connection holds goes its ordinary way, as before the
      // rule: no connection waits for what another holds. (A block the
      // node has may be held as well: a copy that waits behind what its
      // connection holds. And not while what was held is being received:
      // then the message is one that waited, and it goes its ordinary
      // way.)
      template <typename Msg>
      bool waits_for_held_block(peer_id origin, const Msg& msg)
      {
         if constexpr (requires { block_named(msg); })
         {
            if (_taking_held || _held_ids.empty())
               return false;
            const Checksum256 id = block_named(msg);
            if (!_held_ids.contains(id) || chain().get_state(id))
               return false;
            const auto* connection = find_connection(origin);
            return connection && std::ranges::any_of(connection->held, [&](const HeldEntry& entry)
                                                     { return entry.block && entry.id == id; });
         }
         else
            return false;
      }

      // The message waits on the connection it came on, and `receive`
      // receives it again, as the routing layer that calls this received
      // it now, when the block has been taken. The routing layers call
      // this where a message arrives (routing_base: try_recv_impl;
      // shortest_path_routing: an envelope, for this node or for another
      // producer; mock_routing). Whether it was held; if not, it goes its
      // ordinary way.
      template <typename Msg, typename F>
      bool hold_message(peer_id origin, const Msg& msg, F&& receive)
      {
         if constexpr (requires { block_named(msg); })
            return hold_behind_block(origin, block_named(msg), held_size(msg),
                                     std::forward<F>(receive));
         else
            return false;
      }

      // The entry of a message that waits for the held block `id`: `take`
      // receives it. Whether it was held.
      template <typename F>
      bool hold_behind_block(peer_id origin, const Checksum256& id, std::size_t bytes, F&& take)
      {
         if (_taking_held)
            return false;
         auto known = _held_ids.find(id);
         if (known == _held_ids.end())
            return false;
         auto* connection = find_connection(origin);
         if (!connection)
            return false;
         check_held_room(*connection, bytes);
         connection->held.push_back(HeldEntry{.arrival = _held_arrivals++,
                                              .id      = id,
                                              .time    = known->second.time,
                                              .bytes   = bytes,
                                              .block   = false,
                                              .take    = std::forward<F>(take)});
         connection->heldBytes += bytes;
         ++heldTotal;
         arm_held_timer();
         return true;
      }

      // Whether the first entry of a connection is taken now: a block
      // when its time is no longer ahead; a message at once (the block it
      // waited for was before it on this connection, and has been taken).
      bool held_is_due(const HeldEntry& entry)
      {
         return !entry.block || !block_is_ahead(entry.time);
      }

      // Everything that has come due is taken, in the order it arrived.
      // Of a connection only its first entry can be due.
      void take_held()
      {
         // (the node's time here is not idle time of a peer it receives a
         // snapshot from, as in a handler of a message)
         HandlerTime busy{this};
         for (;;)
         {
            peer_connection* next = nullptr;
            for (const auto& peer : _peers)
            {
               if (!peer->held.empty() && held_is_due(peer->held.front()) &&
                   (!next || peer->held.front().arrival < next->held.front().arrival))
                  next = peer.get();
            }
            if (!next)
               break;
            HeldEntry entry = std::move(next->held.front());
            next->held.pop_front();
            next->heldBytes -= entry.bytes;
            const peer_id origin = next->id;
            held_released(entry);
            try
            {
               // (a message that waited is received by the routing layer
               // it came through, which would hold it again)
               _taking_held = true;
               psibase::finally reset{[this] { _taking_held = false; }};
               entry.take();
            }
            catch (std::exception& e)
            {
               // As where the handler of a message throws: the peer is
               // given up, and what else it holds goes with it.
               network().drop_peer(origin, e.what());
            }
         }
         arm_held_timer();
      }

      void arm_held_timer()
      {
         // When the first entry of each connection is due: the earliest
         std::optional<typename Timer::time_point> first;
         for (const auto& peer : _peers)
         {
            if (peer->held.empty())
               continue;
            const auto& entry = peer->held.front();
            const auto due = entry.block ? blockNotAheadFrom<typename Timer::time_point>(entry.time)
                                         : Timer::clock_type::now();
            if (!first || due < *first)
               first = due;
         }
         if (!first || _state == producer_state::shutdown)
         {
            _held_timer.cancel();
            return;
         }
         _held_timer.expires_at(*first);
         _held_timer.async_wait(
             [this](const std::error_code& ec)
             {
                // (after a shutdown nothing is taken any more, also by a
                // wait that had ended before the timer was cancelled)
                if (!ec && _state != producer_state::shutdown)
                   take_held();
             });
      }

      // How much the connections hold: entries and bytes
      std::pair<std::size_t, std::size_t> held() const
      {
         std::pair<std::size_t, std::size_t> result{};
         for (const auto& peer : _peers)
         {
            result.first += peer->held.size();
            result.second += peer->heldBytes;
         }
         return result;
      }

      void recv_block(peer_id                                  origin,
                      const psio::shared_pssz<SignedBlock>&    block,
                      std::shared_ptr<const std::vector<char>> row)
      {
         if (hold_block(origin, block, row))
            return;
         take_block(origin, block, std::move(row));
      }

      // The block passes the door: now, or when its time has come
      void take_block(peer_id                                  origin,
                      const psio::shared_pssz<SignedBlock>&    block,
                      std::shared_ptr<const std::vector<char>> row)
      {
         try
         {
            recv_block_now(origin, block, std::move(row));
         }
         catch (...)
         {
            consensus().take_data_failures();
            throw;
         }
         // Data that did not verify, with blocks that were taken without
         // it, is counted against the connection that brought this block.
         if (auto failures = consensus().take_data_failures())
         {
            auto& connection = get_connection(origin);
            connection.dataFailures += failures;
            if (connection.dataFailures > maxDataFailures)
               throw std::runtime_error(std::string(tooManyDataFailures));
         }
      }

      void recv_block_now(peer_id                                  origin,
                          const psio::shared_pssz<SignedBlock>&    block,
                          std::shared_ptr<const std::vector<char>> row)
      {
         if (auto [state, inserted] = chain().insert(block, std::move(row)); inserted)
         {
            try
            {
               consensus().on_accept_block_header(state);
            }
            catch (...)
            {
               chain().erase(state);
               throw;
            }
            auto& connection = get_connection(origin);
            update_last_received(connection, state->xid());
            switch_fork();
         }
         else if (state)
         {
            // The same block, with a proof of irreversibility that the
            // copy held here lacks (gofractally/psibase#2469)
            const bool proof =
                block->auxConsensusData() && chain().lacksProof(state->blockId());
            if (proof)
               consensus().on_block_proof(state, block);
            auto& connection = get_connection(origin);
            update_last_received(connection, state->xid());
            if (proof)
               switch_fork();
         }
      }

      // This should be called after the head block is updated
      void reset_producers(const BlockInfo& head)
      {
         auto producers = chain().getProducers();
         if (producers.first != active_producers[0] || producers.second != active_producers[1])
         {
            consensus().set_producers(std::move(producers));
            network().on_producer_change();
         }
         // (a leader with no block open: its last start_leader could not
         // open one, and it tries again on the new head)
         if (auto* bc = chain().getBlockContext();
             _state == producer_state::leader &&
             (!bc || bc->current.header.previous != head.blockId))
         {
            stop_leader("Pending block aborted because the head block changed");
            start_leader();
         }
      }

      // This should be called after any operation that might change the head block.
      void switch_fork()
      {
         chain().async_switch_fork(
             [this](const BlockInfo& head)
             {
                {
                   PSIBASE_LOG_CONTEXT_BLOCK(logger, head.header, head.blockId);
                   PSIBASE_LOG(logger, debug) << "New head block";
                }
                reset_producers(head);
                consensus().on_fork_switch(&head.header);
                do_gc();
             },
             [this](BlockHeaderState* state) { consensus().on_accept_block(state); });
      }

      void do_gc()
      {
         consensus().note_term_ahead();
         delta_attest_tick();
         chain().gc([this](const auto& b) { consensus().on_erase_block(b); });
      }

      bool peer_has_block(peer_id peer, const Checksum256& id)
      {
         // If peer_has_block returns true, then the peer's receipt of the block
         // happens before its receipt of any message sent after peer_has_block returns.
         //
         // If peer_has_block returns false, then one of the following will eventually happen:
         // - The block is not in the best chain
         // - post_send_block(peer, id)
         //
         // FIXME: Make sure that state is properly cleaned up

         auto& connection = get_connection(peer);
         if (auto* state = std::get_if<ConnectionStateReady>(&connection.state))
         {
            if (chain().in_best_chain(id) && getBlockNum(id) <= state->last_sent.num())
            {
               return true;
            }
            return chain().is_ancestor(id, state->last_received);
         }
         return false;
      }

      std::optional<Checksum256> validate_message(const StateChecksumMessage& msg)
      {
         // TODO: actual validation
         return msg.blockId;
      }

      void recv(peer_id origin, const StateChecksumMessage& msg)
      {
         if (chain().on_state_signature(msg.blockId, msg.state, msg.signature))
         {
            network().multicast(msg.blockId, msg);
         }
      }

      // Attesting delta sets, the node's part
      // (doc/consensus/delta-set-attestation.md, sections 2 and 3). The
      // rules a block is held to are psibase::deltaAttest; the commits
      // and known sets a block this node makes is offered are held by the
      // fork database (ForkDb::holdDeltaCommit, knowDeltaSet). The twin of
      // rust/node/psinode/src/delta_attest.rs.
      //
      // * delta_set_finished: this node has the set of a checkpoint. A
      //   producer signs its commit, holds it and sends it to the
      //   producers, and sends it again every deltaCommitOfferAgain until
      //   it is in an irreversible block or a reveal has closed its
      //   checkpoint. If its key changes before that, it signs the commit
      //   again with the key it has and sends that at once. Nothing waits
      //   for anything.
      // * DeltaCommitMessage: a producer's commit, held for the blocks
      //   this node makes if it verifies at this node's head (C1); else
      //   dropped. The message is not signed and comes from any peer.
      // * DeltaRevealMessage: the id of a set. A producer that holds the
      //   id of a set which the commits in its head let a block reveal
      //   sends it to the producers (C7), so a leader that does not have
      //   the set has its id, and again every deltaCommitOfferAgain until
      //   a block reveals it. The message is not signed: the id is kept
      //   only if a commit this node has (in its head, or held and so
      //   verified) is to it.
      // * After each block every node forgets what a reveal has closed
      //   (ForkDb::forgetClosedDeltaAttest): what a node holds is bounded
      //   whether it makes blocks or not.
      // * A set is attested when the block that reveals it is
      //   irreversible (C8): logged, and kept as delta_set_attested.
      // How long a producer waits before it offers a commit of its own
      // again that no irreversible block has yet. (A leader that did not
      // have it, was not reached, or whose head did not have this
      // producer's key yet dropped it or never saw it; a single send
      // would leave the checkpoint without this producer for good.) The
      // twin of OFFER_AGAIN.
      static constexpr std::chrono::seconds deltaCommitOfferAgain{4};

      struct DeltaAttestState
      {
         // The newest set that became attested while this node ran, and
         // the block that revealed it
         std::optional<std::pair<BlockNum, DeltaSetRef>> attested;
         // The sets whose id this node has sent to the producers, and
         // when last
         std::vector<std::pair<DeltaSetRef, typename Timer::clock_type::time_point>> told;
         // The checkpoints this node has committed to
         std::vector<BlockNum> committed;
         // The id this node was first told of its own set at each of the
         // newest checkpoints (delta_set_finished)
         std::vector<std::pair<BlockNum, Checksum256>> ownSets;
         // How many times this node was told of its own set at a
         // checkpoint again with another id
         std::uint64_t ownSetsChanged = 0;
         // What the merge thread's slot held when it was read last
         std::optional<std::pair<std::uint32_t, Checksum256>> slotSeen;
         // A commit of this node's own that no irreversible block has yet
         struct OwnCommit
         {
            DeltaCommit commit;
            // The id of the set it is to (the commit is a hash of it)
            Checksum256 id;
            // The claim it is signed under
            Claim claim;
            // When it was offered last
            typename Timer::clock_type::time_point offered;
         };
         // This node's own commits that no irreversible block has yet
         std::vector<OwnCommit> own;
         std::uint64_t          commitsMade = 0;
         // Commits of its own this node signed again because its key
         // changed before the commit was in the chain
         std::uint64_t commitsSignedAgain = 0;
         // Offers of an own commit after the first
         std::uint64_t commitsOfferedAgain = 0;
         std::uint64_t commitsReceived     = 0;
         // Commits that came and were not held: they did not verify at
         // this node's head
         std::uint64_t commitsRefused  = 0;
         std::uint64_t revealsSent     = 0;
         std::uint64_t revealsReceived = 0;
         // Ids that came and were not kept: no commit this node has is to
         // them, or their checkpoint is closed
         std::uint64_t revealsRefused = 0;
      };
      DeltaAttestState deltaAttestState;
      // The slot of this node's merge thread, if it has one: the last
      // checkpoint it finished and its set. Read after each block, never
      // waited for.
      std::shared_ptr<state_delta::Slot> delta_set_slot;

      // The newest set that became attested while this node ran
      const std::optional<std::pair<BlockNum, DeltaSetRef>>& delta_set_attested() const
      {
         return deltaAttestState.attested;
      }
      const DeltaAttestState& delta_attest_state() const { return deltaAttestState; }

      // This node has the set `id` at the checkpoint `through`
      // How many of its own sets' ids a node keeps to tell a changed one by
      static constexpr std::size_t ownDeltaSetsKept = 64;

      void delta_set_finished(BlockNum through, const Checksum256& id)
      {
         chain().knowDeltaSet(DeltaSetRef{.through = through, .id = id});
         // The node's own set at a checkpoint has one id. Told another
         // (its merge made other bytes from the same blocks: a fault of
         // the node, or its files were changed), it stays committed to
         // the first: a producer commits once to a checkpoint. It says
         // so, and does not stop.
         {
            auto& ownSets = deltaAttestState.ownSets;
            auto  known   = std::ranges::find(ownSets, through, &std::pair<BlockNum, Checksum256>::first);
            if (known == ownSets.end())
            {
               ownSets.emplace_back(through, id);
               if (ownSets.size() > ownDeltaSetsKept)
                  ownSets.erase(ownSets.begin(), ownSets.end() - ownDeltaSetsKept);
            }
            else if (known->second != id)
            {
               ++deltaAttestState.ownSetsChanged;
               PSIBASE_LOG(logger, error)
                   << "Delta set: this node made its set at block " << through
                   << " twice with different ids: " << state_delta::hexOf(known->second)
                   << " first, " << state_delta::hexOf(id)
                   << " now. It stays committed to the first";
            }
         }
         if (std::ranges::find(deltaAttestState.committed, through) !=
             deltaAttestState.committed.end())
            return;
         // One commit, with the key this node produces with at its head
         // (during a change of its key, the block takes the one that
         // verifies)
         auto claim = chain().deltaCommitClaimAtHead(self);
         if (!claim)
            return;
         try
         {
            auto commit = chain().makeDeltaCommit(self, *claim, through, id);
            deltaAttestState.committed.push_back(through);
            ++deltaAttestState.commitsMade;
            PSIBASE_LOG(logger, info)
                << "Delta commit: " << self.str() << " commits to its set at block " << through;
            try
            {
               chain().holdDeltaCommit(commit);
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(logger, debug) << "This node's delta commit for block " << through
                                          << " is not held: " << e.what();
            }
            deltaAttestState.own.push_back({commit, id, *claim, Timer::clock_type::now()});
            network().multicast_producers(DeltaCommitMessage{std::move(commit)});
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, debug)
                << "No delta commit for block " << through << ": " << e.what();
         }
      }

      // A producer offers each commit of its own again until the chain's
      // irreversible block has it or a reveal has closed its checkpoint.
      // And it signs one again when the claim the commit is verified
      // with in a block after the head (C1) is no longer the one it
      // signed with: its key changed before the commit was in the chain,
      // and what it signed verifies in no block any more
      // (gofractally/psibase#2496).
      void offer_own_delta_commits_again()
      {
         if (deltaAttestState.own.empty())
            return;
         const auto now = Timer::clock_type::now();
         auto       own = std::move(deltaAttestState.own);
         deltaAttestState.own.clear();
         auto& kept = deltaAttestState.own;
         // The claim a commit of this node is verified with in a block
         // that follows the head
         const auto claimNow = chain().deltaCommitClaimAtHead(self);
         for (auto& mine : own)
         {
            bool settled = false;
            try
            {
               settled = chain().deltaCommitIsSettled(mine.commit.producer, mine.commit.through);
            }
            catch (std::exception&)
            {
            }
            if (settled)
               continue;
            // Its key changed before the commit was in the chain: it
            // signs again under the claim it has, and offers that at
            // once.
            if (claimNow && *claimNow != mine.claim)
            {
               std::optional<DeltaCommit> again;
               try
               {
                  again = chain().makeDeltaCommit(self, *claimNow, mine.commit.through, mine.id);
               }
               catch (std::exception& e)
               {
                  PSIBASE_LOG(logger, debug) << "No delta commit for block " << mine.commit.through
                                             << " under the key this node has now: " << e.what();
               }
               if (again)
               {
                  ++deltaAttestState.commitsSignedAgain;
                  PSIBASE_LOG(logger, info)
                      << "Delta commit: " << self.str() << " signs its commit to its set at block "
                      << again->through << " again, with the key it has now";
                  try
                  {
                     chain().holdDeltaCommit(*again);
                  }
                  catch (std::exception& e)
                  {
                     PSIBASE_LOG(logger, debug) << "This node's delta commit for block "
                                                << again->through << " is not held: " << e.what();
                  }
                  network().multicast_producers(DeltaCommitMessage{*again});
                  kept.push_back({std::move(*again), mine.id, *claimNow, now});
                  continue;
               }
            }
            if (now - mine.offered < deltaCommitOfferAgain)
            {
               kept.push_back(std::move(mine));
               continue;
            }
            // (held again too: a block of this node's own takes it, and
            // one refused before, when its key was not at the head yet,
            // verifies now)
            try
            {
               chain().holdDeltaCommit(mine.commit);
            }
            catch (std::exception&)
            {
            }
            ++deltaAttestState.commitsOfferedAgain;
            network().multicast_producers(DeltaCommitMessage{mine.commit});
            mine.offered = now;
            kept.push_back(std::move(mine));
         }
         // (bounded as the rows are)
         if (kept.size() > deltaAttest::maxOpenCommits)
            kept.erase(kept.begin(), kept.end() - deltaAttest::maxOpenCommits);
      }

      // (what they say is held to the chain by whoever uses it: a commit
      // by the node that holds it and again by the block that takes it,
      // an id by hashing it against the commits in the state)
      bool validate_message(const DeltaCommitMessage&) { return true; }
      bool validate_message(const DeltaRevealMessage&) { return true; }

      void recv(peer_id, const DeltaCommitMessage& msg)
      {
         ++deltaAttestState.commitsReceived;
         try
         {
            chain().holdDeltaCommit(msg.commit);
         }
         catch (std::exception& e)
         {
            ++deltaAttestState.commitsRefused;
            PSIBASE_LOG(logger, debug)
                << "A delta commit of " << msg.commit.producer.str() << " for block "
                << msg.commit.through << " is not held: " << e.what();
         }
      }

      void recv(peer_id, const DeltaRevealMessage& msg)
      {
         ++deltaAttestState.revealsReceived;
         try
         {
            chain().learnDeltaSet(DeltaSetRef{.through = msg.through, .id = msg.id});
         }
         catch (std::exception& e)
         {
            ++deltaAttestState.revealsRefused;
            PSIBASE_LOG(logger, debug) << e.what();
         }
      }

      // After a block was made or taken: what became attested, and the
      // ids the producers can now be told
      void delta_attest_tick()
      {
         // The merge thread removes what an attested set has replaced
         // once this node says the revealing block is irreversible
         state_delta::prune::noteIrreversible(chain().deltaFile(Checksum256{}).parent_path(),
                                              chain().commit_index());
         // The merge thread's slot: read, never waited for
         if (delta_set_slot)
         {
            auto finished = delta_set_slot->last();
            if (finished && finished != deltaAttestState.slotSeen)
            {
               deltaAttestState.slotSeen = finished;
               delta_set_finished(finished->first, finished->second);
            }
         }
         offer_own_delta_commits_again();
         // Every node, whether it makes blocks or not: what a reveal has
         // closed is forgotten
         try
         {
            chain().forgetClosedDeltaAttest();
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, debug) << "delta attest: " << e.what();
         }
         // (and what is held is said: the admin read of the attested set)
         deltaAttest::heldCommits = chain().getDeltaCommitsHeld().size();
         deltaAttest::knownSets   = chain().getDeltaSetsKnown().size();
         for (const auto& [block, set] : chain().takeDeltaSetsAttested())
         {
            PSIBASE_LOG(logger, info)
                << "Delta set attested: the set at block " << set.through << " is "
                << loggers::to_string(set.id) << " (revealed by block " << block
                << ", which is irreversible)";
            if (!deltaAttestState.attested ||
                deltaAttestState.attested->second.through < set.through)
               deltaAttestState.attested.emplace(block, set);
         }
         if (chain().getDeltaSetsKnown().empty())
            return;
         BlockNum revealed = 0;
         try
         {
            if (auto set = chain().deltaAttestAtHead().revealed)
               revealed = set->through;
         }
         catch (std::exception&)
         {
            return;
         }
         std::erase_if(deltaAttestState.told,
                       [&](const auto& told) { return told.first.through <= revealed; });
         std::erase_if(deltaAttestState.committed,
                       [&](BlockNum through) { return through <= revealed; });
         // (told again every deltaCommitOfferAgain until a block reveals
         // it: the one told may not have had the commits that vouch for
         // the id yet)
         const auto               now = Timer::clock_type::now();
         std::vector<DeltaSetRef> candidates;
         for (const auto& set : chain().getDeltaSetsKnown())
         {
            if (set.through > revealed &&
                !std::ranges::any_of(deltaAttestState.told, [&](const auto& told) {
                   return told.first == set && now - told.second < deltaCommitOfferAgain;
                }))
               candidates.push_back(set);
         }
         for (const auto& set : candidates)
         {
            if (chain().deltaSetRevealable(set))
            {
               std::erase_if(deltaAttestState.told,
                             [&](const auto& told) { return told.first == set; });
               deltaAttestState.told.emplace_back(set, now);
               ++deltaAttestState.revealsSent;
               network().multicast_producers(
                   DeltaRevealMessage{.through = set.through, .id = set.id});
            }
         }
      }

      void start_receive_fast_forward(peer_connection& connection, BlockNum num)
      {
         if (auto* state = std::get_if<ConnectionStateReceiveSnapshot>(&connection.state))
         {
            if (num > getBlockNum(state->loader->blockId))
            {
               PSIBASE_LOG(logger, info) << "Receiving snapshot from peer";
               connection.state =
                   ConnectionStateReceiveFastForward{std::move(state->loader->validator)};
            }
         }
         else if (!std::holds_alternative<ConnectionStateReceiveFastForward>(connection.state) &&
                  num > chain().commit_index())
         {
            PSIBASE_LOG(logger, info) << "Receiving snapshot from peer";
            connection.state = ConnectionStateReceiveFastForward{
                std::unique_ptr<LightHeaderState>(new LightHeaderState(chain().light_validate()))};
         }
      }

      void start_receive_snapshot(peer_connection& connection, const Checksum256& blockId)
      {
         // Note: there might not be any block headers if the block producers
         // haven't changed, so we might receive a SnapshotPartMessage immediately.
         start_receive_fast_forward(connection, getBlockNum(blockId));
         if (auto* state = std::get_if<ConnectionStateReceiveFastForward>(&connection.state))
         {
            connection.state = ConnectionStateReceiveSnapshot{std::unique_ptr<SnapshotLoader>(
                new SnapshotLoader(chain().start_snapshot(std::move(state->state), blockId)))};
         }
      }

      void recv(peer_id origin, const BlockHeaderMessage& msg)
      {
         // The signed block the message carries is exactly its packing
         // (L3 of doc/consensus/header-v2.md), before anything is done
         // with it
         // (whether the header is taken or refused: when this returns
         // the peer's idle time starts again, if the node is receiving
         // from it)
         NoteReceiving note{this, origin};
         if (!isExactPssz(msg.block))
            throw std::runtime_error("block header: " + std::string(notExactPssz));
         // The headers on the way to a snapshot do not pass the door of
         // the blocks either: one that is dated ahead of this node's clock
         // is refused, as the snapshot it leads to would be
         // (blockAheadBound). Nothing is held.
         if (block_is_ahead(msg.block->block().header().time().unpack()))
            throw std::runtime_error(std::string(blockAheadRefused));
         auto& connection = get_connection(origin);
         start_receive_fast_forward(connection, msg.block->block().header().blockNum());
         if (auto* state = std::get_if<ConnectionStateReceiveFastForward>(&connection.state))
         {
            chain().push_light_header(*state->state, msg.block, consensus());
         }
      }

      void recv(peer_id origin, const SnapshotPartMessage& msg)
      {
         NoteReceiving note{this, origin};
         auto&         connection = get_connection(origin);
         start_receive_snapshot(connection, msg.blockId);
         if (auto* state = std::get_if<ConnectionStateReceiveSnapshot>(&connection.state))
         {
            check(msg.blockId == state->loader->blockId, "Unexpected snapshot blockId");
            chain().add_to_snapshot(*state->loader, msg.db, msg.lowKey, msg.highKey, msg.rows);
         }
      }

      void adjust_peer_for_snapshot(peer_connection&      connection,
                                    ConnectionStateStart& state,
                                    const ExtendedBlockId&,
                                    const ExtendedBlockId& to)
      {
         if (!state.hello.committed)
         {
            state.hello.xid = to;
         }
      }

      void adjust_peer_for_snapshot(peer_connection&                connection,
                                    ConnectionStateSendFastForward& state,
                                    const ExtendedBlockId&,
                                    const ExtendedBlockId&)
      {
         // Nothing to do. We'll just keep sending headers until we reach the new snapshot.
      }

      void adjust_peer_for_snapshot(peer_connection&             connection,
                                    ConnectionStateSendSnapshot& state,
                                    const ExtendedBlockId&,
                                    const ExtendedBlockId& to)
      {
         // If we're sending a snapshot that is behind the one we loaded, switch back
         // to sending block headers.
         if (to.num() > getBlockNum(state.blockId))
         {
            connection.state = ConnectionStateSendFastForward{getBlockNum(state.blockId)};
         }
      }

      void adjust_peer_for_snapshot(peer_connection&                   connection,
                                    ConnectionStateReceiveFastForward& state,
                                    const ExtendedBlockId&             from,
                                    const ExtendedBlockId&             to)
      {
         if (state.state->prevBlockNum < to.num())
         {
            connection.receivingSince.reset();
            connection.state = ConnectionStateSendFastForward{state.state->prevBlockNum};
            if (!connection.sending)
               async_send_next(connection);
         }
      }

      void adjust_peer_for_snapshot(peer_connection&                connection,
                                    ConnectionStateReceiveSnapshot& state,
                                    const ExtendedBlockId&          from,
                                    const ExtendedBlockId&          to)
      {
         if (to.num() > getBlockNum(state.loader->blockId))
         {
            connection.receivingSince.reset();
            connection.state = ConnectionStateSendFastForward{getBlockNum(state.loader->blockId)};
            if (!connection.sending)
               async_send_next(connection);
         }
      }

      void adjust_peer_for_snapshot(peer_connection&       connection,
                                    ConnectionStateReady&  state,
                                    const ExtendedBlockId& from,
                                    const ExtendedBlockId& to)
      {
         if (state.last_sent != to)
         {
            connection.state = ConnectionStateSendFastForward{from.num()};
            if (!connection.sending)
               async_send_next(connection);
         }
      }

      void recv(peer_id origin, const SnapshotVerifyMessage& msg)
      {
         auto& connection = get_connection(origin);
         // (the time is stopped here, before the snapshot is applied, and
         // starts again when this returns if the node is still receiving
         // from the peer; not if it throws)
         connection.receivingSince.reset();
         NoteReceiving note{this, origin, false};
         if (auto* state = std::get_if<ConnectionStateReceiveSnapshot>(&connection.state))
         {
            check(msg.blockId == state->loader->blockId, "Unexpected snapshot blockId");
            // Check whether the snapshot should be loaded
            if (getBlockNum(msg.blockId) <= chain().commit_index())
            {
               PSIBASE_LOG(logger, info) << "Ignoring snapshot because it is in the past";
               auto id          = ExtendedBlockId{msg.blockId, getBlockNum(msg.blockId)};
               connection.state = ConnectionStateReady{.last_sent = id, .last_received = id};
               if (!connection.sending)
                  async_send_next(connection);
               return;
            }
            else if (auto existing = chain().get_state(msg.blockId))
            {
               // We already have an existing state for the snapshot
               PSIBASE_LOG(logger, info) << "Ignoring snapshot because its state is already known";
               connection.state =
                   ConnectionStateReady{.last_sent = chain().get_common_ancestor(existing->xid()),
                                        .last_received = existing->xid()};
               if (!connection.sending)
                  async_send_next(connection);
               return;
            }

            // A snapshot does not pass the door of the blocks, and it
            // moves the head and the irreversible block: one whose block
            // is ahead of this node's clock is refused (blockAheadBound).
            // The peer offers it again when it connects again.
            if (auto time = chain().snapshot_block_time(*state->loader);
                time && block_is_ahead(*time))
               throw std::runtime_error(std::string(blockAheadRefused));

            auto oldCommit = chain().get_state(chain().get_block_id(chain().commit_index()))->xid();

            if (auto* head =
                    chain().apply_snapshot(std::move(*state->loader), msg.hash, msg.signatures))
            {
               auto id          = head->xid();
               connection.state = ConnectionStateReady{.last_sent = id, .last_received = id};

               {
                  PSIBASE_LOG_CONTEXT_BLOCK(logger, head->info.header, head->info.blockId);
                  PSIBASE_LOG(logger, debug) << "New head block";
               }
               reset_producers(head->info);

               // Propagate the snapshot to all peers
               for (auto& peer : _peers)
               {
                  std::visit([&](auto& state)
                             { adjust_peer_for_snapshot(*peer, state, oldCommit, id); },
                             peer->state);
               }
               //
               do_gc();
               switch_fork();
            }
            else
            {
               PSIBASE_LOG(logger, info) << "Snapshot ignored";
            }
         }
         else
         {
            if (getBlockNum(msg.blockId) > chain().commit_index())
            {
               PSIBASE_LOG(logger, warning) << "Unexpected snapshot ignored";
            }
            else
            {
               PSIBASE_LOG(logger, info) << "Ignoring snapshot because it is in the past";
            }
         }
      }

      // What this node did with the messages of services for the
      // producers (WasmProducerMessage, what a service's sendProds
      // becomes)
      struct ProducerMessageStats
      {
         // Those that came for this node from a producer of the
         // schedule, under its claim there, with a signature that
         // verified
         std::uint64_t received = 0;
         // Those this node sent, one for each producer it went to
         std::uint64_t sent = 0;
         // Producers such a message of this node did not go to: there was
         // no route to them
         std::uint64_t unrouted = 0;
      };
      ProducerMessageStats producer_messages;
      // The producers a service's message did not go to, and what was
      // said of it
      UnroutedProducers _unrouted;

      // The accounts that can commit in a block that follows the head:
      // the producers of the head's schedule and of the one that is
      // coming, in order, each once
      std::vector<AccountNumber> producers_at_head() const
      {
         std::vector<AccountNumber> names;
         for (const auto& set : active_producers)
            if (set)
               for (const auto& [name, claim] : set->activeProducers)
                  names.push_back(name);
         std::ranges::sort(names);
         names.erase(std::unique(names.begin(), names.end()), names.end());
         return names;
      }

      // What a service sent to the producers (socket 0), on the node's
      // thread: signed with each key this node has as a producer, and
      // sent (multicast_producer_message). A node that is not a producer
      // sends nothing.
      void send_producer_data(const std::vector<char>& data)
      {
         auto state = _state;
         // Not held back while this producer may not sign (may_sign_now):
         // what goes out here is a service's data for the other
         // producers (a transaction that is forwarded to them), signed so
         // that they know which producer's node sent it. It is no
         // statement about the chain: nothing a producer signed before
         // can contradict it, no threshold counts it, and the record
         // holds nothing about it. Holding it back would only lose the
         // transactions this node was given during the wait.
         if (state == producer_state::leader || state == producer_state::follower ||
             state == producer_state::candidate)
         {
            for_each_key(
                [&](const Claim& key)
                {
                   multicast_producer_message(
                       WasmProducerMessage{.data = data, .producer = self, .signer = key});
                });
         }
      }

      // A service's message for the producers: one envelope toward every
      // producer of the head's schedule (and of the one that is coming)
      // but this node. A producer there is no route to does not get it:
      // that is counted, said at debug level, and a warning only when
      // the producer has had no route for a while
      // (UnroutedProducers::note). (A relay passes such an envelope on:
      // validate_message below.)
      void multicast_producer_message(const WasmProducerMessage& msg)
      {
         std::vector<AccountNumber> routed;
         std::vector<AccountNumber> unrouted;
         for (auto producer : producers_at_head())
         {
            if (producer == self)
               continue;
            if (network().sendto(producer, msg))
            {
               ++producer_messages.sent;
               routed.push_back(producer);
            }
            else
            {
               ++producer_messages.unrouted;
               unrouted.push_back(producer);
            }
         }
         const auto names = [](const std::vector<AccountNumber>& producers)
         {
            std::string result;
            for (auto producer : producers)
            {
               if (!result.empty())
                  result += ", ";
               result += producer.str();
            }
            return result;
         };
         if (auto warning =
                 _unrouted.note(routed, unrouted, _peers.size(), std::chrono::steady_clock::now()))
         {
            const auto& [overdue, messages] = *warning;
            PSIBASE_LOG(logger, warning)
                << "A service's message for the producers did not go to " << overdue.size()
                << " of them: this node has had no route to " << names(overdue) << " for "
                << UnroutedProducers::warnAfter.count() << " s or longer (" << messages
                << " such messages since this was last said)";
         }
         else if (!unrouted.empty())
         {
            PSIBASE_LOG(logger, debug)
                << "A service's message for the producers did not go to " << unrouted.size()
                << " of them: this node has no route to " << names(unrouted);
         }
      }

      // A service's message for the producers is taken, and carried on
      // by a relay, only from a producer of the head's schedule or of the
      // one that is coming, under the claim that schedule has for it. The
      // signature alone says nothing of who sent it: the claim is the
      // message's own. The network asks this before it looks at the
      // signature (routing_base::verify_signature), where the message
      // arrives and where it is passed on.
      void check_claim(std::type_identity<WasmProducerMessage>,
                       AccountNumber producer,
                       const Claim&  claim) const
      {
         if (auto refused = producerClaimRefusal(active_producers[0].get(),
                                                 active_producers[1].get(), producer, claim))
            throw std::runtime_error(*refused);
      }

      // An envelope with a service's message for the producers is passed
      // on toward its destination as a consensus message is, so that it
      // reaches a producer this node's peer is not connected to: at
      // once, and never to the peer it came from. (It was held to the
      // schedule's claim for its producer, and its signature checked,
      // before this is asked: a relay does not carry what the producer
      // it is for would not take.)
      ForwardNotBack validate_message(const WasmProducerMessage&) { return {true}; }

      void recv(peer_id origin, const WasmProducerMessage& msg)
      {
         ++producer_messages.received;
         // Usage metering (gofractally/psibase#2270): what this message
         // costs the node (handling it, and the trial run and signature
         // checks of a transaction it forwards) is charged to the owner
         // of the connection it arrived on. msg.producer is what the
         // message says about itself and is not used for this.
         std::shared_ptr<UsageRecord> usage;
         if constexpr (requires { network().connectionUsage(origin); })
            usage = network().connectionUsage(origin);
         chain().recvMessage(*prods_socket, msg.data, std::move(usage));
      }

      // An envelope with a leave message is passed on once the next node
      // has been sent the block it names (its signature was verified
      // against that block).
      std::optional<Checksum256> validate_message(const LeaveMessage& msg) { return msg.head; }

      // (The signature was verified against the block msg.head, with
      // msg.producer: a message for a block this node does not have never
      // gets here.) Acted on only in the term in which its signer
      // produced that block, and only by a producer that follows.
      void recv(peer_id, const SignedMessage<LeaveMessage>& signed_msg)
      {
         LeaveMessage msg = signed_msg.data.unpack();
         if (msg.term != current_term || msg.producer == self)
            return;
         auto* state = chain().get_state(msg.head);
         if (!state || state->info.header.producer != msg.producer ||
             state->info.header.term != msg.term)
            return;
         if (_state != producer_state::follower || !active_producers[0] || !is_producer())
            return;
         // (what it does about it, and what it says: cft.hpp, bft.hpp)
         consensus().on_leave(msg);
      }

      // What a leader that stops sends when its head is a block that it
      // produced in its current term: one message for each of its keys,
      // to every producer it has a route to, behind that block. Under BFT
      // only while the producers it has a route to are enough for the
      // view change the leave asks for (bft.hpp, can_send_leave).
      // \pre _state == leader
      void send_leave()
      {
         auto* head = chain().get_head();
         if (head->producer != self || head->term != current_term)
            return;
         if (!consensus().can_send_leave())
            return;
         auto id = chain().get_head_state()->blockId();
         for_each_key(
             [&](const Claim& key)
             {
                try
                {
                   LeaveMessage msg{
                       .term = current_term, .producer = self, .head = id, .signer = key};
                   PSIBASE_LOG(logger, info) << "Stopping: " << msg.to_string();
                   network().multicast_producers(id, network().sign_message(msg));
                }
                catch (std::exception& e)
                {
                   PSIBASE_LOG(logger, warning) << "Failed to send leave: " << e.what();
                }
             });
      }

      // Default implementations
      void                             on_leave(const LeaveMessage&) {}
      bool                             can_send_leave() { return true; }
      void                             note_term_ahead() {}
      std::optional<std::vector<char>> makeBlockData(const BlockHeaderState*) { return {}; }
      void                             on_accept_block_header(const BlockHeaderState*) {}
      void                             on_produce_block(const BlockHeaderState*) {}
      void on_block_proof(const BlockHeaderState*, const psio::shared_pssz<SignedBlock>&) {}
      // Checks of a block's consensus data that failed since the last call
      // (bft.hpp). Without BFT none is made.
      std::uint32_t take_data_failures() { return 0; }
      void                             on_accept_block(const BlockHeaderState*) {}
      void                             post_send_block(peer_id peer, const Checksum256& id)
      {
         network().on_peer_block(peer, id);
      }
      void on_erase_block(const Checksum256&) {}
      void set_producers(auto prods)
      {
         if (prods.first->size() != 0)
            throw std::runtime_error("Consensus algorithm not available");
         active_producers[0] = std::move(prods.first);
         active_producers[1] = std::move(prods.second);
      }
      void     cancel() {}
      void     validate_message() {}
      void     on_key_update() {}
      // Whether `confirm` is a BlockConfirm of `state`'s block by the
      // producers of that block; throws if not.
      void verify_block_confirm(const BlockHeaderState* state, std::span<const char> confirm)
      {
         throw std::runtime_error("BlockConfirm: Unknown consensus algorithm");
      }
      // The check a row of consensus data stored under a block's id is
      // held to (bft.hpp, verifyBlockDataOf). Without BFT no data passes.
      BlockNum verify_block_data(const BlockHeaderState* state, std::span<const char> data)
      {
         throw std::runtime_error("a BlockConfirm of a block that is not under BFT");
      }
      BlockNum light_verify(const LightHeaderState&                   state,
                            const BlockInfo&                          info,
                            const psio::shared_pssz<SignedBlock>& block)
      {
         throw std::runtime_error("light verify: Unknown consensus algorithm");
      }
   };
}  // namespace psibase::net
