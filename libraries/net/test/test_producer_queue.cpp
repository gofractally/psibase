// A PRODUCER'S QUEUE AND A TRANSACTION THAT CARRIES SUBJECTIVE DATA
// (blocknet.hpp, process_transactions; ForkDb::pushTransaction).
//
// A producer sets a transaction's subjective data itself, when it runs
// the transaction in the block it makes. A transaction that comes from
// the queue with such data already in it is not the producer's to take:
// the push refuses it (BlockContext::pushTransaction, "Subjective data
// should be set by the block producer"). That refusal is of the
// transaction, which anyone can send, and is no failure of the producer:
// the transaction is not taken, and the loop over the queue goes on to
// the next. The Rust node answers it so (push_transaction_deferring,
// rust/node/psinode-native/src/fork_db.rs).
//
// The loop is driven here as test_block_ahead.cpp drives it: the
// transaction is put where the loop takes its next one from, and the
// loop is scheduled and run.

#include <psibase/cft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <string>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;

   // A transaction of no action, which the transact of this chain takes
   // (MockTransact); `n` tells one from another
   SignedTransaction plain(std::uint32_t n)
   {
      Transaction transaction;
      transaction.tapos.expiration = TimePointSec{Seconds(n)};
      return SignedTransaction{.transaction = psio::shared_pssz<Transaction>{transaction}};
   }
}  // namespace

TEST_CASE("a queued transaction that carries subjective data is not taken, and the queue goes on",
          "[producer-queue]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   // One producer, so that it leads and has a block open
   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 20s);
   auto& a    = *nodes.nodes.front();
   auto& node = a.node.consensus();
   REQUIRE(a.chain().getBlockContext() != nullptr);
   // How many transactions the open block holds
   const auto held = [&]() -> std::size_t
   {
      auto* open = a.chain().getBlockContext();
      REQUIRE(open != nullptr);
      return open->current.transactions.size();
   };
   // The loop is given `trx` as its next transaction and run until it
   // has nothing to do: what left it, if anything did
   const auto offer = [&](SignedTransaction trx) -> std::string
   {
      node._held_transaction = std::move(trx);
      node.schedule_process_transactions();
      ctx.restart();
      try
      {
         ctx.poll();
      }
      catch (const std::exception& e)
      {
         return std::string{"left the node's event loop: "} + e.what();
      }
      return {};
   };
   const auto before = held();

   // A transaction with no such data is taken into the open block
   CHECK(offer(plain(1)) == "");
   CHECK(held() == before + 1);
   CHECK(!node._trx_loop_running);

   // ONE THAT CARRIES SUBJECTIVE DATA IS NOT TAKEN. Nothing leaves the
   // loop: an error that leaves it leaves the node's event loop, and the
   // node program ends on that.
   auto carrying = plain(2);
   carrying.subjectiveData.emplace();
   CHECK(offer(carrying) == "");
   CHECK(held() == before + 1);
   // The loop went on to its end. (Left marked as running, it is never
   // scheduled again, and this producer takes no transaction more.)
   CHECK(!node._trx_loop_running);
   CHECK(!node._held_transaction.has_value());

   // THE QUEUE GOES ON: the next transaction is taken
   CHECK(offer(plain(3)) == "");
   CHECK(held() == before + 2);
   CHECK(!node._trx_loop_running);

   // and the producer goes on making blocks
   const auto head = a.chain().get_head_state()->info.header.blockNum;
   runFor(ctx, 3s);
   CHECK(a.chain().get_head_state()->info.header.blockNum >= head + 2);
}
