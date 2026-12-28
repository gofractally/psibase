#pragma once

#include <array>
#include "test_util.hpp"

template <typename Network, typename Derived>
struct basic_fuzz_routing : psibase::net::message_serializer<Derived>
{
   explicit basic_fuzz_routing(boost::asio::io_context& ctx) : ctx(ctx)
   {
      logger.add_attribute("Channel", boost::log::attributes::constant(std::string("p2p")));
   }
   void on_producer_change() {}
   void on_peer_block(psibase::net::peer_id /*peer*/, const psibase::Checksum256& /*blockid*/) {}
   void send(const auto& message)
   {
      PSIBASE_LOG(logger, debug) << "Send message: " << message.to_string() << std::endl;
      _network->recv(message);
   }
   template <typename Msg, typename F>
   void async_send(psibase::net::peer_id id, const Msg& msg, F&& f)
   {
      if (peer != id)
      {
         throw std::runtime_error("unknown peer");
      }
      send(msg);
      boost::asio::post(ctx, [f]() { f(std::error_code()); });
   }
   template <typename Msg>
   void multicast_producers(const psibase::Checksum256&, const Msg& msg)
   {
      send(msg);
   }
   template <typename Msg>
   void multicast_producers(const Msg& msg)
   {
      send(msg);
   }
   template <typename Msg>
   void multicast(const Msg& msg)
   {
      send(msg);
   }
   template <typename Msg>
   void multicast(const psibase::Checksum256&, const Msg& msg)
   {
      send(msg);
   }
   template <typename Msg>
   bool sendto(psibase::AccountNumber producer, const Msg& msg)
   {
      send(msg);
      return true;
   }
   // make a copy of the argument in case it gets invalidated by
   // vector reallocation.
   void recv(auto message)
   {
      PSIBASE_LOG(logger, debug) << "Receive message: " << message.to_string() << std::endl;
      try
      {
         if constexpr (psibase::net::has_recv<SignedMessage<decltype(message)>, Derived>)
         {
            static_cast<Derived*>(this)->consensus().recv(peer, this->sign_message(message));
         }
         else
         {
            static_cast<Derived*>(this)->consensus().recv(peer, message);
         }
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(logger, warning) << e.what();
      }
   }
   void recv(const psio::shared_pssz<psibase::SignedBlock>& message)
   {
      recv(psibase::net::BlockMessage{message});
   }
   // The consensus gives up the peer outside a handler of one of its
   // messages (routing_base::drop_peer). As where a handler throws above:
   // it is said, and the one peer of the harness stays.
   void drop_peer(psibase::net::peer_id, std::string_view reason)
   {
      PSIBASE_LOG(logger, warning) << reason;
   }
   void init(Network* network)
   {
      _network = network;
      static_cast<Derived*>(this)->consensus().connect(peer);
   }
   boost::asio::io_context&               ctx;
   static constexpr psibase::net::peer_id peer     = 0;
   Network*                               _network = nullptr;
   psibase::loggers::common_logger        logger;
};

struct end_of_test
{
};

struct bufrng
{
   using result_type = unsigned short;
   static constexpr unsigned short min() { return 0; }
   static constexpr unsigned short max() { return 255; }
   unsigned short                  operator()()
   {
      unsigned short result;
      if (end - ptr < 1)
         throw end_of_test();
      std::memcpy(&result, ptr, 1);
      ptr += 1;
      return result;
   }
   unsigned char* ptr;
   unsigned char* end;
};

void expire_one_timer(bufrng& rng);
bool expire_next_timer();
void reset_mock_time(psibase::test::mock_clock::time_point);

template <typename Node>
struct FuzzNode
{
   template <typename Network>
   explicit FuzzNode(Network*                network,
                     psibase::SystemContext* sysContext,
                     psibase::AccountNumber  name)
       : node(ctx, sysContext)
   {
      auto attr = boost::log::attributes::constant(name.str());
      node.chain().getBlockLogger().add_attribute("Host", attr);
      node.chain().getLogger().add_attribute("Host", attr);
      node.consensus().logger.add_attribute("Host", attr);
      node.network().logger.add_attribute("Host", attr);
      node.network()._network = network;
      node.set_producer_id(name);
      node.load_producers();
      node.network().init(network);
      boost::asio::post(
          ctx, [this]() { node.network().recv(psibase::net::HelloRequest{.committed = true}); });
      ctx.poll();
   }
   boost::asio::io_context ctx;
   // An io_context that runs out of work is stopped, and a stopped one runs nothing
   // that is posted to it afterwards. A node's has work for as long as the node
   // lives, as psinode's does. (Without this a node whose last timer fired without
   // being set again, a leader that had been replaced for instance, never ran
   // another timer: it could not produce, and it could not leave its view.)
   boost::asio::executor_work_guard<boost::asio::io_context::executor_type> work{
       ctx.get_executor()};
   Node node;
   auto poll_one() { return ctx.poll_one(); }
};

template <typename Node>
struct NetworkBase
{
   explicit NetworkBase(psibase::SystemContext* ctx) : systemContext(ctx)
   {
      logger.add_attribute("Host", boost::log::attributes::constant(std::string{"main"}));
   }

   void forward_message(auto& rng, const auto& node)
   {
      switch (rng() % 4)
      {
         case 0:
            forward_message(rng, node, blocks);
            break;
         case 1:
            forward_message(rng, node, prepares);
            break;
         case 2:
            forward_message(rng, node, commits);
            break;
         case 3:
            forward_message(rng, node, view_changes);
            break;
      }
   }

   void forward_message(auto& rng, const auto& node, const auto& messages)
   {
      if (!messages.empty())
         node->node.network().recv(messages[messages.size() - rng() % messages.size() - 1]);
   }

   std::size_t choose_block(auto& rng)
   {
      if (blocks.empty())
         return 0;
      // Building blocks is relatively expensive.  256 blocks
      // should be enough to generate any interesting chain topology
      if (blocks.size() > 255)
         throw end_of_test();
      return blocks.size() - rng() % blocks.size() - 1;
   }

   void add_prepare(std::size_t idx)
   {
      if (blocks.empty())
         return;
      if (prepared_blocks.size() < idx + 1)
      {
         prepared_blocks.resize(idx + 1);
      }
      if (!prepared_blocks[idx])
      {
         psibase::BlockInfo info(blocks[idx]->block().header().unpack());
         prepared_blocks[idx] = true;
         prepares.push_back(SignedMessage<PrepareMessage>{PrepareMessage{info.blockId, producer}});
      }
   }

   void add_commit(std::size_t idx)
   {
      if (blocks.empty())
         return;
      if (commited_blocks.size() < idx + 1)
      {
         commited_blocks.resize(idx + 1);
      }
      if (!commited_blocks[idx])
      {
         psibase::BlockInfo info(blocks[idx]->block().header().unpack());
         commited_blocks[idx] = true;
         commits.push_back(SignedMessage<CommitMessage>{CommitMessage{info.blockId, producer}});
      }
   }

   void add_view_change(auto& rng)
   {
      // TODO: make view random
      view_changes.push_back(ViewChangeMessage{++view, producer});
   }

   void build_block(std::size_t idx)
   {
      if (blocks.empty())
         return;
      auto                 block = blocks[idx];
      psibase::BlockInfo   info{block->block().header().unpack()};
      psibase::SignedBlock newBlock;
      newBlock.block.header.previous = info.blockId;
      newBlock.block.header.blockNum = info.header.blockNum + 1;
      newBlock.block.header.time =
          psibase::blockTimeFrom(psibase::TimePointSec{std::chrono::duration_cast<psibase::Seconds>(
              psibase::test::mock_clock::now().time_since_epoch())});
      newBlock.block.header.producer  = producer;
      newBlock.block.header.term      = view;
      newBlock.block.header.commitNum = info.header.commitNum;
      // (every header has the root of the deployment tree, or the block
      // gets no state where it arrives)
      newBlock.block.header.deploymentRoot = info.header.deploymentRoot;
      recv(BlockMessage{newBlock});
   }

   void recv(const psibase::net::BlockMessage& message)
   {
      psibase::BlockInfo info(message.block->block().header().unpack());
      if (blockIds.insert(info.blockId).second)
      {
         blocks.push_back(message.block);
      }
   }

   void recv(const psibase::net::RequestViewMessage& message) {}

   void recv(const psibase::net::SignedMessage<psibase::net::PrepareMessage>& message)
   {
      if (!has_message(message, prepares))
         prepares.push_back(message);
   }

   void recv(const psibase::net::SignedMessage<psibase::net::CommitMessage>& message)
   {
      if (!has_message(message, commits))
         commits.push_back(message);
   }

   void recv(const psibase::net::ViewChangeMessage& message)
   {
      if (!has_message(message, view_changes))
         view_changes.push_back(message);
   }
   void recv(const psibase::net::SignedMessage<psibase::net::ViewChangeMessage>& message)
   {
      recv(message.data.unpack());
   }

   // A block in parts is the block (doc/consensus/block-sections.md, W5)
   void recv(const psibase::net::BlockPartsMessage& message)
   {
      recv(psibase::net::BlockMessage{psibase::net::blockOfParts(message)});
   }
   void recv(const psibase::net::HelloRequest&) {}
   void recv(const psibase::net::WasmProducerMessage&) {}
   void recv(const psibase::net::StateChecksumMessage&) {}

   void recv(const psibase::net::SnapshotPartMessage&) {}
   void recv(const psibase::net::SnapshotVerifyMessage&) {}
   void recv(const psibase::net::BlockHeaderMessage&) {}
   // What producers that attest a delta set tell each other
   // (doc/consensus/delta-set-attestation.md, section 10). The fuzzers
   // check what nodes commit; a commit to a set that does not arrive is
   // offered again and changes no block, so these are dropped as the
   // state checksums are.
   void recv(const psibase::net::DeltaCommitMessage&) {}
   void recv(const psibase::net::DeltaRevealMessage&) {}

   template <typename T>
   static bool has_message(const psibase::net::SignedMessage<T>&              message,
                           const std::vector<psibase::net::SignedMessage<T>>& vec)
   {
      for (const auto& m : vec)
      {
         if (message.data.size() == m.data.size() &&
             std::memcmp(m.data.data(), message.data.data(), m.data.size()) == 0)
            return true;
      }
      return false;
   }
   static bool has_message(const psibase::net::ViewChangeMessage&              message,
                           const std::vector<psibase::net::ViewChangeMessage>& vec)
   {
      return std::find(vec.begin(), vec.end(), message) != vec.end();
   }

   void add_node(std::string_view name)
   {
      nodes.push_back(std::make_unique<FuzzNode<Node>>(
          static_cast<std::remove_cvref_t<decltype(std::declval<Node&>().network()._network)>>(
              this),
          systemContext, psibase::AccountNumber(name)));
   }

   void assert_consistent_commit()
   {
      for (const auto& node1 : nodes)
      {
         auto commit1 = node1->node.chain().commit_index();
         for (const auto& node2 : nodes)
         {
            auto commit2    = node2->node.chain().commit_index();
            auto min_commit = std::min(commit1, commit2);
            if (min_commit > 1)
            {
               assert(node1->node.chain().get_block_id(min_commit) ==
                      node2->node.chain().get_block_id(min_commit));
            }
         }
      }
   }

   void deliver_all()
   {
      auto broadcast = [this](const auto& vec)
      {
         for (std::size_t i = 0; i < vec.size(); ++i)
         {
            for (const auto& node : nodes)
            {
               node->node.network().recv(vec[i]);
               node->ctx.poll();
            }
         }
      };
      for (const auto& node : nodes)
      {
         node->ctx.poll();
      }
      broadcast(blocks);
      broadcast(prepares);
      broadcast(commits);
      broadcast(view_changes);
   }

   // Every message any node has sent, to every node, until none of them answers with
   // a new one. (deliver_all goes through each kind once: a block sent in answer to a
   // view change is not delivered by it.)
   void deliver_pending()
   {
      auto broadcast = [this](const auto& vec, std::size_t& next)
      {
         bool any = false;
         while (next < vec.size())
         {
            // A copy: a node that answers appends to this vector.
            auto message = vec[next++];
            for (const auto& node : nodes)
            {
               node->node.network().recv(message);
               node->ctx.poll();
            }
            any = true;
         }
         return any;
      };
      for (const auto& node : nodes)
      {
         node->ctx.poll();
      }
      while (true)
      {
         bool any = broadcast(blocks, delivered[0]);
         any      = broadcast(prepares, delivered[1]) || any;
         any      = broadcast(commits, delivered[2]) || any;
         any      = broadcast(view_changes, delivered[3]) || any;
         if (!any)
            break;
      }
   }

   bool heads_match() const
   {
      auto expected = nodes[0]->node.chain().get_head_state()->blockId();
      for (const auto& node : nodes)
      {
         if (node->node.chain().get_head_state()->blockId() != expected)
            return false;
      }
      return true;
   }

   // What the algorithm promises once the network behaves: the adversary has said
   // all it will say, every message reaches every node, and time passes. The honest
   // nodes must then come to one head. Right after the messages are delivered they
   // need not be on one yet: the leader of a new view keeps the block it is building
   // and does not adopt a longer chain of an earlier view (ForkDb::async_switch_fork),
   // until its block timer fires and the others follow its block
   // (gofractally/psibase#2374). So timers fire in the order they are due, with
   // everything delivered after each, until the heads agree. A view led by the
   // absent producer passes by its timeout, like any other.
   //
   // \return the number of timers that fired; max_timers + 1 if the heads still differ.
   std::size_t settle(std::size_t max_timers = 256)
   {
      delivered = {};
      deliver_pending();
      std::size_t fired = 0;
      while (!heads_match())
      {
         if (fired == max_timers)
         {
            PSIBASE_LOG(logger, warning) << "The heads differ after " << fired << " timers";
            return max_timers + 1;
         }
         if (!expire_next_timer())
         {
            PSIBASE_LOG(logger, warning)
                << "The heads differ and no timer is pending (" << fired << " fired)";
            return max_timers + 1;
         }
         ++fired;
         deliver_pending();
      }
      PSIBASE_LOG(logger, debug) << "One head after " << fired << " timers";
      return fired;
   }

   void assert_matching_head()
   {
      auto expected = nodes[0]->node.chain().get_head_state()->blockId();
      for (const auto& node : nodes)
      {
         auto  state  = node->node.chain().get_head_state();
         auto& logger = node->node.chain().getLogger();
         PSIBASE_LOG_CONTEXT_BLOCK(logger, state->info.header, state->blockId());
         PSIBASE_LOG(logger, debug) << "final head block";
         assert(node->node.chain().get_head_state()->blockId() == expected);
      }
   }

   std::array<std::size_t, 4>                                         delivered = {};
   std::vector<psio::shared_pssz<psibase::SignedBlock>>               blocks;
   std::set<psibase::Checksum256>                                         blockIds;
   std::vector<psibase::net::SignedMessage<psibase::net::PrepareMessage>> prepares;
   std::vector<psibase::net::SignedMessage<psibase::net::CommitMessage>>  commits;
   std::vector<bool>                                                      prepared_blocks;
   std::vector<bool>                                                      commited_blocks;
   std::vector<psibase::net::ViewChangeMessage>                           view_changes;
   std::vector<std::unique_ptr<FuzzNode<Node>>>                           nodes;
   psibase::AccountNumber                                                 producer{"mallory"};
   psibase::TermNum                                                       view = 0;
   psibase::SystemContext*                                                systemContext;
   psibase::loggers::common_logger                                        logger;
};

struct StaticDatabase
{
   explicit StaticDatabase(const psibase::ConsensusData& init);
   ~StaticDatabase();
   operator psibase::SystemContext*();
};

#ifndef __AFL_FUZZ_TESTCASE_LEN
#include <iostream>

#define __AFL_FUZZ_INIT()              \
   namespace                           \
   {                                   \
      std::size_t   fuzz_len;          \
      unsigned char fuzz_buf[1024000]; \
   }  // namespace
#define __AFL_FUZZ_TESTCASE_LEN ::fuzz_len
#define __AFL_FUZZ_TESTCASE_BUF ::fuzz_buf
#define __AFL_LOOP(x) \
   (fuzz_len = (std::cin.read((char*)::fuzz_buf, sizeof(::fuzz_buf)), std::cin.gcount()))
#endif

void handleArgs(int argc, const char** argv);
