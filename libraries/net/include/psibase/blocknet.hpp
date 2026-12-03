#pragma once

#include <psibase/ConsensusRecord.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/Socket.hpp>
#include <psibase/net_base.hpp>
#include <psio/reflect.hpp>
#include <psibase/finally.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <cassert>
#include <chrono>
#include <cstdint>
#include <deque>
#include <filesystem>
#include <random>
#include <functional>
#include <format>
#include <memory>
#include <optional>
#include <set>
#include <variant>
#include <vector>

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

      std::string to_string() const { return "wasm prod: producer=" + producer.str(); }
   };
   PSIO_REFLECT(WasmProducerMessage, data, producer, signer)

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
            prods_socket(std::make_shared<ProducerMulticastSocket>(this))
      {
         logger.add_attribute("Channel",
                              boost::log::attributes::constant(std::string("consensus")));
      }

      struct peer_connection
      {
         explicit peer_connection(peer_id id) : id(id) {}
         ~peer_connection() {}
         peer_id id;
         bool    closed  = false;
         bool    sending = false;

         ConnectionState state;
      };

      struct ProducerMulticastSocket : Socket
      {
         ProducerMulticastSocket(blocknet* self) : self(self) {}
         blocknet* self;
         void      send(Writer&, std::span<const char> data, std::uint32_t flags) override
         {
            boost::asio::post(
                self->_ioctx,
                [this, data = std::vector(data.begin(), data.end())]
                {
                   auto state = self->_state;
                   if (state == producer_state::leader || state == producer_state::follower ||
                       state == producer_state::candidate)
                   {
                      self->for_each_key(
                          [&](const Claim& key)
                          {
                             self->network().multicast_producers(WasmProducerMessage{
                                 .data = data, .producer = self->self, .signer = key});
                          });
                   }
                });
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
      //   minutes and is then made a producer has its record by then and
      //   signs at once.
      // - It does not look at whether the node is caught up either, on
      //   purpose: a node that is still syncing when the wait ends starts
      //   its record then, and signs when it reaches the head. That is
      //   right because the time has passed either way.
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
      static constexpr std::chrono::seconds missing_record_wait_min{300};
      static constexpr std::chrono::seconds missing_record_wait_max{600};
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
      // Set by push_boot while it hands the chain it has just made to the
      // record: the one case without a wait.
      bool _booting_chain = false;

      producer_state _state = producer_state::unknown;
      // Counts the total number of times block production has been stopped.
      // This is used to allow the timer callback to know when the block
      // that it is trying to produce has been aborted.
      std::uint64_t _leader_cancel = 0;

      boost::asio::io_context&  _ioctx;
      Timer                     _block_timer;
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
                                        StateChecksumMessage,
                                        BlockHeaderMessage,
                                        SnapshotPartMessage,
                                        SnapshotVerifyMessage,
                                        WasmProducerMessage>;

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
         if ((*pos)->sending)
         {
            (*pos)->closed = true;
         }
         else
         {
            _peers.erase(pos);
         }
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
             ConnectionStateStart{.hello = chain().get_head_state()->xid(), .hello_sent = false};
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
         chain().onCommit(
             [this](BlockHeaderState* state)
             {
                if (chain().should_make_snapshot(state))
                {
                   auto fn       = chain().snapshot_builder(state);
                   auto checksum = fn();
                   if (auto sig = chain().on_state_checksum(state->blockId(), checksum, self))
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
            PSIBASE_LOG(logger, error)
                << "Cannot match the consensus record to the chain, nothing is signed: "
                << e.what();
            return false;
         }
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
         else if (_booting_chain)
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
            if (now >= until)
            {
               PSIBASE_LOG(logger, info)
                   << "No consensus record for " << self.str()
                   << " on this chain. This node has had the name for "
                   << std::chrono::duration_cast<std::chrono::seconds>(now - _name_taken).count()
                   << " s, longer than the wait of a producer without a record ("
                   << std::chrono::duration_cast<std::chrono::seconds>(*_record_wait).count()
                   << " s): it starts a record now";
               save_consensus_record();
            }
            else
            {
               _abstain_until = until;
               auto left      = until - now;
               auto end       = std::chrono::floor<std::chrono::seconds>(
                   std::chrono::system_clock::now() +
                   std::chrono::duration_cast<std::chrono::system_clock::duration>(left));
               PSIBASE_LOG(logger, warning)
                   << "No consensus record for " << self.str()
                   << " on this chain: what it signed before, if anything, is not known. It "
                      "signs nothing for another "
                   << std::chrono::duration_cast<std::chrono::seconds>(left).count()
                   << " s, until about " << std::format("{:%FT%TZ}", end) << " ("
                   << std::chrono::duration_cast<std::chrono::seconds>(*_record_wait).count()
                   << " s after it took the name), and then starts a record. If this producer "
                      "has signed nothing that is still undecided and the node was started "
                      "with this name, restart it with "
                   << skip_record_wait_option << " to end the wait";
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
         auto next = std::clamp<record_clock::duration>(left, std::chrono::milliseconds(1),
                                                        std::chrono::seconds(1));
         _record_timer.expires_after(std::chrono::duration_cast<typename Timer::duration>(next));
         _record_timer.async_wait(
             [this](const std::error_code& ec)
             {
                if (ec)
                   return;
                // (The wait can also have been found over by something
                // that wanted to sign, save_consensus_record: what follows
                // the wait is done here in both cases.)
                if (_abstain_until && _record_now() < *_abstain_until)
                   wait_for_record();
                else
                   consensus().on_record_wait_over();
             });
      }

      // The wait is over: the record is started now, whether or not the
      // name is a producer, so that a later start finds it. A producer
      // then takes part as one that had been away: a BFT producer
      // announces its view (bft.hpp); a CFT producer waits for its
      // election timer like any follower.
      void on_record_wait_over() { save_consensus_record(); }

      // Reads back the record of `self` and applies it, if the node has a
      // chain. Without one (an empty database) the file cannot be matched
      // to a chain yet, nothing is signed, and nothing is written: see
      // match_consensus_record.
      void load_consensus_record()
      {
         _saved_record.reset();
         _abstain_until.reset();
         _record_timer.cancel();
         _record_applied = false;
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
         if (_abstain_until)
         {
            if (_record_now() < *_abstain_until)
               return false;
            _abstain_until.reset();
            PSIBASE_LOG(logger, info)
                << "The wait is over: starting a consensus record for " << self.str();
         }
         ConsensusRecord record{.producer = self, .term = current_term};
         consensus().fill_consensus_record(record);
         if (_saved_record)
         {
            // Nothing recorded is ever taken back
            record.term = std::max(record.term, _saved_record->term);
            if (*_saved_record == record)
               return true;
         }
         try
         {
            _consensus_record->store(record);
            _saved_record = std::move(record);
            return true;
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, error)
                << "Cannot record consensus state, nothing is signed: " << e.what();
            return false;
         }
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
      // \post pending block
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
         auto block_start = std::max(head_time + _block_interval,
                                     floor2(Timer::clock_type::now(), _block_interval));
         _block_timer.expires_at(block_start + _block_interval);
         auto commit_index = chain().commit_index();
         chain().start_block(TimePointSec{duration_cast<Seconds>(block_start.time_since_epoch())},
                             self, current_term, commit_index);
         // A new block: what was deferred in the last one is offered again.
         retry_deferred_transactions();
         _block_timer.async_wait(
             [this, saved_leader_cancel = _leader_cancel](const std::error_code& ec)
             {
                if (_leader_cancel == saved_leader_cancel)
                {
                   // A block is a signed consensus message like the others
                   // (in BFT a second block of a view at one height is what
                   // a prepare must never be given for). Nothing is produced
                   // by a producer that may not sign.
                   if (!save_consensus_record())
                   {
                      stand_down();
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
             });
         schedule_process_transactions();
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
            chain().start_block(
                TimePointSec{duration_cast<Seconds>(block_start.time_since_epoch())}, self,
                current_term, commit_index);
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
                  _booting_chain = true;
                  match_consensus_record();
                  _booting_chain = false;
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
         if (_state == producer_state::leader)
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
      void async_shutdown()
      {
         // TODO: if we are the current leader, finish the
         // current block and try to hand off leadership before
         // shutting down.
         stop_leader();
         drop_deferred_transactions();
         _state = producer_state::shutdown;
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
            auto next_block = chain().get(next_block_id);

            network().async_send(peer.id, BlockMessage{*next_block}, send_handler(peer));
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

      void recv(peer_id origin, const BlockMessage& request)
      {
         if (auto [state, inserted] = chain().insert(request.block); inserted)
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
            auto& connection = get_connection(origin);
            update_last_received(connection, state->xid());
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
         if (_state == producer_state::leader &&
             chain().getBlockContext()->current.header.previous != head.blockId)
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
         auto& connection = get_connection(origin);
         start_receive_fast_forward(connection, msg.block->block().header().blockNum());
         if (auto* state = std::get_if<ConnectionStateReceiveFastForward>(&connection.state))
         {
            chain().push_light_header(*state->state, msg.block, consensus());
         }
      }

      void recv(peer_id origin, const SnapshotPartMessage& msg)
      {
         auto& connection = get_connection(origin);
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

      void recv(peer_id origin, const WasmProducerMessage& msg)
      {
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

      // Default implementations
      std::optional<std::vector<char>> makeBlockData(const BlockHeaderState*) { return {}; }
      void                             on_accept_block_header(const BlockHeaderState*) {}
      void                             on_produce_block(const BlockHeaderState*) {}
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
      BlockNum light_verify(const LightHeaderState&                   state,
                            const BlockInfo&                          info,
                            const psio::shared_pssz<SignedBlock>& block)
      {
         throw std::runtime_error("light verify: Unknown consensus algorithm");
      }
   };
}  // namespace psibase::net
