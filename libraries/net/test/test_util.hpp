#pragma once

#include <psibase/bft.hpp>
#include <psibase/blocknet.hpp>
#include <psibase/cft.hpp>
#include <psibase/node.hpp>

#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>

#include <boost/asio/io_context.hpp>
#include <boost/log/core.hpp>
#include <boost/log/sinks/basic_sink_backend.hpp>
#include <boost/log/sinks/sync_frontend.hpp>
#include <boost/smart_ptr/make_shared.hpp>

#include <algorithm>
#include <cstdlib>
#include <filesystem>
#include <functional>
#include <optional>
#include <random>
#include <span>
#include <string>
#include <vector>

#include <catch2/catch_all.hpp>

template <>
struct Catch::StringMaker<psibase::Checksum256>
{
   static std::string convert(const psibase::Checksum256& obj)
   {
      return psibase::loggers::to_string(obj);
   }
};

// How a test prints bytes.
//
// Catch2 prints a range of char one element at a time, and a char of 0x80
// and above as the byte itself. Its console reporter (3.8.1,
// catch_textflow.cpp) takes a byte 0xff in a text for a mark of its own and
// then reads before the beginning of the text: a comparison of bytes that
// fails (or any, with -s) ended in "unexpected exception", or in a signal,
// instead of showing the two values. So bytes are printed here as how many
// they are and in hex, cut when they are many. A printer sees one side of a
// comparison; sameBytesAs has both, and says where they first differ:
//
//    CHECK_THAT(made, sameBytesAs(expected));
//
// Every source of a test program that prints such a value has to see these
// declarations.
namespace printed_bytes
{
   // How many bytes of a value are shown: all of a value of up to 4096
   // bytes (a block, a message, a row), and the first 128 of a longer one
   // (a file: megabytes of hex say nothing). PSIBASE_TEST_BYTES_SHOWN in
   // the environment gives one number for every value; 0 is all of it.
   inline std::size_t shown(std::size_t size)
   {
      static const std::optional<std::size_t> given = []() -> std::optional<std::size_t>
      {
         if (const char* text = std::getenv("PSIBASE_TEST_BYTES_SHOWN"))
            return std::strtoull(text, nullptr, 10);
         return std::nullopt;
      }();
      if (given)
         return *given == 0 ? size : std::min(size, *given);
      return size <= 4096 ? size : 128;
   }

   template <typename R>
   std::span<const unsigned char> of(const R& bytes)
   {
      static_assert(sizeof(*std::data(bytes)) == 1);
      return {reinterpret_cast<const unsigned char*>(std::data(bytes)), std::size(bytes)};
   }

   // (in groups of four bytes: a reporter breaks a line between them)
   inline void hex(std::string& out, std::span<const unsigned char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      for (std::size_t i = 0; i < bytes.size(); ++i)
      {
         if (i != 0 && i % 4 == 0)
            out += ' ';
         out += digits[bytes[i] >> 4];
         out += digits[bytes[i] & 15];
      }
   }

   inline std::string count(std::size_t size)
   {
      return std::to_string(size) + (size == 1 ? " byte" : " bytes");
   }

   inline std::string print(std::span<const unsigned char> bytes)
   {
      const auto length = shown(bytes.size());
      auto       result = count(bytes.size());
      if (length != 0)
      {
         result += ": ";
         hex(result, bytes.first(length));
      }
      if (length != bytes.size())
         result += " ... (the first " + std::to_string(length) + ")";
      return result;
   }

   template <typename T>
   struct Printer
   {
      static std::string convert(const T& bytes) { return print(of(bytes)); }
   };

   class SameBytes final : public Catch::Matchers::MatcherGenericBase
   {
     public:
      explicit SameBytes(std::span<const unsigned char> expected)
          : expected(expected.begin(), expected.end())
      {
      }
      template <typename R>
      bool match(const R& value) const
      {
         const auto                           have = of(value);
         const std::span<const unsigned char> want{expected};
         const auto                           common = std::min(have.size(), want.size());
         std::size_t                          at     = 0;
         while (at != common && have[at] == want[at])
            ++at;
         difference.clear();
         if (at == common && have.size() == want.size())
            return true;
         if (at == common)
            difference = "; the first " + count(common) + " are the same, and " +
                         count(have.size()) + " stand against " + count(want.size());
         else
         {
            // (the bytes from there, a line's worth of each)
            constexpr std::size_t around = 16;
            difference = "; they first differ at index " + std::to_string(at) + ": ";
            hex(difference, have.subspan(at, std::min(around, have.size() - at)));
            difference += " against ";
            hex(difference, want.subspan(at, std::min(around, want.size() - at)));
         }
         return false;
      }
      std::string describe() const override { return "is " + print(expected) + difference; }

     private:
      std::vector<unsigned char> expected;
      // (what the last comparison found: a matcher is asked to compare
      // first and to describe itself after)
      mutable std::string difference;
   };
}  // namespace printed_bytes

template <typename R>
printed_bytes::SameBytes sameBytesAs(const R& expected)
{
   return printed_bytes::SameBytes{printed_bytes::of(expected)};
}

template <>
struct Catch::StringMaker<std::vector<char>> : printed_bytes::Printer<std::vector<char>>
{
};
template <>
struct Catch::StringMaker<std::vector<unsigned char>>
    : printed_bytes::Printer<std::vector<unsigned char>>
{
};
template <>
struct Catch::StringMaker<std::vector<signed char>>
    : printed_bytes::Printer<std::vector<signed char>>
{
};
template <>
struct Catch::StringMaker<std::span<const char>> : printed_bytes::Printer<std::span<const char>>
{
};
template <>
struct Catch::StringMaker<std::span<char>> : printed_bytes::Printer<std::span<char>>
{
};
template <>
struct Catch::StringMaker<std::span<const unsigned char>>
    : printed_bytes::Printer<std::span<const unsigned char>>
{
};
template <>
struct Catch::StringMaker<std::span<unsigned char>>
    : printed_bytes::Printer<std::span<unsigned char>>
{
};

template <typename Derived>
struct null_link
{
   explicit null_link(boost::asio::io_context&) {}
};

using timer_type = psibase::test::mock_timer;

using psibase::net::basic_bft_consensus;
using psibase::net::basic_cft_consensus;
using psibase::net::BlockMessage;
using psibase::net::blocknet;
using psibase::net::CommitMessage;
using psibase::net::PrepareMessage;
using psibase::net::SignedMessage;
using psibase::net::ViewChangeMessage;

template <typename Derived>
using cft_consensus = basic_cft_consensus<blocknet<Derived, timer_type>, timer_type>;

template <typename Derived>
using bft_consensus = basic_bft_consensus<blocknet<Derived, timer_type>, timer_type>;

template <typename Derived>
using any_consensus =
    basic_bft_consensus<basic_cft_consensus<blocknet<Derived, timer_type>, timer_type>, timer_type>;

template <typename Timer, typename Duration, typename F>
void loop(Timer& timer, Duration d, F&& f)
{
   timer.expires_after(d);
   timer.async_wait(
       [&timer, d, f](const std::error_code& e)
       {
          if (!e)
          {
             f();
             loop(timer, d, f);
          }
       });
}

struct TempDir
{
   explicit TempDir(std::string_view name);
   ~TempDir();
   void                  reset();
   std::filesystem::path path;
};

struct WasmMemoryCache
{
   std::vector<psibase::ExecutionMemories> memories;
   void                                               init(psibase::SystemContext& ctx)
   {
      if (!memories.empty())
      {
         ctx.executionMemories = std::move(memories.back());
         memories.pop_back();
      }
   }
   void cleanup(psibase::SystemContext& ctx)
   {
      if (!ctx.executionMemories.empty())
         memories.push_back(std::move(ctx.executionMemories));
   }
   static WasmMemoryCache& instance()
   {
      static WasmMemoryCache result;
      return result;
   }
};

struct TempDatabase
{
   TempDatabase()
       : sharedState{std::make_shared<psibase::SharedState>(
             psibase::SharedDatabase{std::filesystem::temp_directory_path(),
                                     {1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27},
                                     psibase::storage::open_mode::temporary},
             psibase::WasmCache{16})}
   {
   }
   auto getSystemContext() { return sharedState->getSystemContext(); }
   std::shared_ptr<psibase::SharedState> sharedState;
};

template <typename Node>
struct TestNode
{
   // database: the database of a node that was destroyed, to start it
   // again. consensusRecord: where the node keeps what its producer has
   // signed (psinode always has such a file; without one nothing is kept).
   // configure: runs before the node is given its producer name.
   TestNode(boost::asio::io_context&         ctx,
            psibase::AccountNumber           producer,
            std::shared_ptr<psibase::Prover> prover = std::make_shared<psibase::CompoundProver>(),
            TempDatabase                     database        = {},
            const std::filesystem::path&     consensusRecord = {},
            const std::function<void(Node&)>& configure      = {})
       : db(std::move(database)),
         system(db.getSystemContext()),
         node(ctx, system.get(), std::move(prover))
   {
      auto attr = boost::log::attributes::constant(producer.str());
      node.chain().getBlockLogger().add_attribute("Host", attr);
      node.chain().getLogger().add_attribute("Host", attr);
      node.consensus().logger.add_attribute("Host", attr);
      node.network().logger.add_attribute("Host", attr);
      if (!consensusRecord.empty())
      {
         // The wait of a producer without a record is measured on a steady
         // clock, which a test cannot move: here it is the mock clock, as
         // for every timer. (A test of what a step of the timers' clock
         // does gives the node another one.)
         node._record_now = []
         {
            return std::chrono::steady_clock::time_point{
                std::chrono::duration_cast<std::chrono::steady_clock::duration>(
                    psibase::test::mock_clock::now().time_since_epoch())};
         };
         node.open_consensus_record(consensusRecord);
         // (the tests of the wait count its seconds; the time a BFT
         // producer without a record then gives its peers to answer,
         // blocknet.hpp _recall_answer_time, is for the tests about it)
         node._recall_answer_time = std::chrono::milliseconds{0};
         node._recall_sync_time   = std::chrono::milliseconds{0};
      }
      // Before the node can run anything: a node that is the chain's only
      // producer starts its block as soon as it has its name, and a
      // context that a stopped node gave back has no pool (cleanup below).
      WasmMemoryCache::instance().init(*system);
      // (what psinode does with its options before it names the producer)
      if (configure)
         configure(node);
      node.set_producer_id(producer);
      node.load_producers();
   }
   ~TestNode()
   {
      WasmMemoryCache::instance().cleanup(*system);
      db.sharedState->addSystemContext(std::move(system));
   }
   TempDatabase                            db;
   std::unique_ptr<psibase::SystemContext> system;
   Node                                    node;
   // accessors
   auto& chain() { return node.chain(); }
   auto  head() { return std::pair{node.chain().get_head_state(), system.get()}; }
};

struct NetworkPartition
{
   NetworkPartition() = default;
   NetworkPartition(const std::vector<std::string_view>& names)
   {
      for (auto name : names)
      {
         groups.insert({psibase::AccountNumber{name}, 0});
      }
   }
   std::map<psibase::AccountNumber, std::size_t> groups;
   std::optional<std::size_t>                    operator[](psibase::AccountNumber producer) const
   {
      if (auto iter = groups.find(producer); iter != groups.end())
         return iter->second;
      return {};
   }
   // generates a single connected subset of nodes. Each producer is included
   // in the subset with probability p.
   static auto subset(std::uniform_random_bit_generator auto& rng, double p = 0.5)
   {
      return [&rng, p](const std::vector<psibase::AccountNumber>& producers)
      {
         NetworkPartition            result;
         std::bernoulli_distribution dist(p);
         for (auto producer : producers)
         {
            if (dist(rng))
               result.groups.insert({producer, 0});
         }
         return result;
      };
   }
   // Splits the producers into two disjoint connected subsets of approximately equal size.
   static auto split(std::uniform_random_bit_generator auto& rng)
   {
      return [&rng](const std::vector<psibase::AccountNumber>& prods)
      {
         NetworkPartition result;
         std::size_t      count = prods.size() / 2;
         std::size_t      n     = prods.size();
         for (const auto& prod : prods)
         {
            std::uniform_int_distribution<std::size_t> dist(0, n - 1);
            if (dist(rng) < count)
            {
               result.groups.insert({prod, 0});
               --count;
            }
            else
            {
               result.groups.insert({prod, 1});
            }
            --n;
         }
         return result;
      };
   }
   static auto all()
   {
      return [](const std::vector<psibase::AccountNumber>& prods)
      {
         NetworkPartition result;
         for (const auto& prod : prods)
         {
            result.groups.insert({prod, 0});
         }
         return result;
      };
   }
};

std::ostream& operator<<(std::ostream& os, const NetworkPartition&);

template <typename Node>
struct NodeSet
{
   explicit NodeSet(boost::asio::io_context& ctx) : ctx(ctx)
   {
      logger.add_attribute("Host", boost::log::attributes::constant(std::string{"main"}));
   }
   void add(psibase::AccountNumber           producer,
            std::shared_ptr<psibase::Prover> prover = std::make_shared<psibase::CompoundProver>())
   {
      nodes.push_back(std::make_unique<TestNode<Node>>(ctx, producer, std::move(prover)));
   }
   void add(const std::vector<psibase::AccountNumber>& producers,
            std::shared_ptr<psibase::Prover> prover = std::make_shared<psibase::CompoundProver>())
   {
      for (auto producer : producers)
      {
         add(producer, prover);
      }
   }
   void partition(const NetworkPartition& groups, psibase::test::mock_clock::duration latency = {})
   {
      for (std::size_t i = 0; i < nodes.size(); ++i)
      {
         for (std::size_t j = i + 1; j < nodes.size(); ++j)
         {
            auto mask = (std::uint64_t(1) << i) | (std::uint64_t(1) << j);
            auto g1   = groups[nodes[i]->node.producer_name()];
            auto g2   = groups[nodes[j]->node.producer_name()];
            adjust_connection(nodes[i]->node, nodes[j]->node, g1 && g2 && *g1 == *g2, latency);
         }
      }
      PSIBASE_LOG(logger, info) << "connected nodes:" << groups;
   }
   template <std::invocable<std::vector<psibase::AccountNumber>> F>
   void partition(F&& f, psibase::test::mock_clock::duration latency = {})
   {
      std::vector<psibase::AccountNumber> prods;
      for (const auto& node : nodes)
      {
         prods.push_back(node->node.producer_name());
      }
      partition(f(std::move(prods)), latency);
   }
   static void adjust_connection(Node&                               lhs,
                                 Node&                               rhs,
                                 bool                                connect,
                                 psibase::test::mock_clock::duration latency)
   {
      if (lhs.has_peer(&rhs))
      {
         if (!connect)
         {
            lhs.remove_peer(&rhs);
         }
         // TODO: adjust latency
      }
      else if (connect)
      {
         lhs.add_peer(&rhs, latency);
      }
   }
   void connect_all(psibase::test::mock_clock::duration latency = {})
   {
      partition(NetworkPartition::all(), latency);
   }
   Node&                  operator[](std::size_t idx) { return nodes.at(idx)->node; }
   psibase::BlockContext* getBlockContext()
   {
      for (auto& n : nodes)
      {
         if (auto result = n->node.chain().getBlockContext())
            return result;
      }
      return nullptr;
   }
   boost::asio::io_context&                     ctx;
   std::vector<std::unique_ptr<TestNode<Node>>> nodes;
   psibase::loggers::common_logger              logger;
};

template <typename Node>
std::ostream& operator<<(std::ostream& os, const NodeSet<Node>& nodes)
{
   for (const auto& node : nodes.nodes)
   {
      if (!node->node.network()._peers.empty())
         os << ' ' << node->node.consensus().producer_name().str();
   }
   return os;
}

void pushTransaction(psibase::BlockContext* ctx, psibase::Transaction trx);
void setProducers(psibase::BlockContext* ctc, const psibase::ConsensusData& producers);

psibase::Transaction setProducers(const psibase::ConsensusData& producers);
// Makes `service` a verify service whose code is the named wasm file
// (MockTransact::setVerify), in the block being built.
void setVerify(psibase::BlockContext* ctx, std::string_view service, std::string_view wasmFile);

// In hand-scripted elections a..g denote successive slots in the numeric
// leader schedule. Keep the scope local to those scripts, as in the Rust
// simulator. Other tests use the actual account spellings.
struct ScriptedProducers
{
   ScriptedProducers();
   ~ScriptedProducers();
   ScriptedProducers(const ScriptedProducers&)            = delete;
   ScriptedProducers& operator=(const ScriptedProducers&) = delete;
};
psibase::AccountNumber scriptProducer(std::string_view name);
inline psibase::AccountNumber scriptProducer(psibase::AccountNumber id)
{
   return id;
}

std::vector<psibase::AccountNumber> makeAccounts(
    const std::vector<std::string_view>& producer_names);

auto makeBoot(const psibase::ConsensusData& producers, bool enableEcdsa = false)
    -> std::vector<psibase::SignedTransaction>;

template <typename Node>
void boot(Node& node, const psibase::ConsensusData& producers, bool enableEcdsa = false)
{
   psibase::TransactionTrace trace;
   node.push_boot(makeBoot(producers, enableEcdsa), trace);
   if (trace.error)
      throw std::runtime_error(std::move(*trace.error));
}

template <typename C, typename Node>
void boot(Node& node, const std::vector<psibase::AccountNumber>& producers)
{
   C consensus;
   for (auto account : producers)
   {
      consensus.producers.push_back({account});
   }
   boot(node, consensus);
}

template <typename C, typename Node>
void boot(Node& node, const std::vector<std::string_view>& names)
{
   boot<C>(node, makeAccounts(names));
}

template <typename C, typename N>
void setup(NodeSet<N>& nodes, const std::vector<psibase::AccountNumber>& producers)
{
   for (auto prod : producers)
      nodes.add(prod);
   nodes.connect_all();
   boot<C>(nodes[0], producers);
}

template <typename C, typename N>
void setup(NodeSet<N>& nodes, const std::vector<std::string_view>& producer_names)
{
   std::vector<psibase::AccountNumber> producers;
   for (auto prod : producer_names)
      producers.push_back(scriptProducer(prod));
   setup<C>(nodes, producers);
}

template <typename C>
psibase::ConsensusData makeConsensus(std::initializer_list<psibase::AccountNumber> names)
{
   C consensus;
   for (auto account : names)
   {
      consensus.producers.push_back({psibase::AccountNumber{account}});
   }
   return consensus;
}

auto cft(auto... args)
{
   return makeConsensus<psibase::CftConsensus>({scriptProducer(args)...});
}

auto bft(auto... args)
{
   return makeConsensus<psibase::BftConsensus>({scriptProducer(args)...});
}

struct TestBlock
{
   BlockMessage            block;
   psibase::JointConsensus state;
   operator BlockMessage() const { return block; }
   psibase::BlockInfo   info() const { return psibase::BlockInfo{block.block->block().header().unpack()}; }
   psibase::Checksum256 id() const { return info().blockId; }
};

struct BlockArg
{
   BlockArg(const TestBlock& block) : info(block.block.block->block().header().unpack()), state(block.state) {}
   BlockArg(std::pair<const psibase::BlockHeaderState*, psibase::SystemContext*> head)
       : info(head.first->info), state(head.first->readState(head.second))
   {
   }
   operator psibase::BlockInfo() const { return info; }
   BlockArg(const psio::shared_pssz<psibase::SignedBlock>& block) : info(block->block().header().unpack()) {}
   psibase::BlockInfo      info;
   psibase::JointConsensus state;
};

// A block on `info`, whose producers are `state`, with every member given
TestBlock makeBlock(const psibase::BlockInfo&                         info,
                    const psibase::JointConsensus&                    state,
                    std::string_view                                  producer,
                    psibase::TermNum                                  view,
                    std::vector<psibase::SignedTransaction>           trxs,
                    psibase::BlockNum                                 commitNum,
                    const std::optional<psibase::net::BlockConfirm>& auxData = {});
TestBlock makeBlock(const BlockArg& prev, std::string_view producer, psibase::TermNum view);
TestBlock makeBlock(const BlockArg&             prev,
                    std::string_view            producer,
                    psibase::TermNum            view,
                    const psibase::Transaction& trx);
TestBlock makeBlock(const BlockArg&     prev,
                    std::string_view    producer,
                    psibase::TermNum    view,
                    const BlockMessage& irreversible);
TestBlock makeBlock(const BlockArg&                   info,
                    std::string_view                  producer,
                    psibase::TermNum                  view,
                    const psibase::net::BlockConfirm& irreversible);

psibase::net::BlockConfirm makeBlockConfirm(const BlockArg&                      committed,
                                            const std::vector<std::string_view>& prods,
                                            const std::vector<std::string_view>& next_prods);

// Another block of the same producer, view and height as `block`, with a
// greater id (the block that fork choice prefers of the two)
TestBlock makeSibling(const TestBlock& block);
// Another block of the same producer, view and height as `block`, dated
// `secondsLater` after it. Its id is another; which of the two is greater
// is not said.
TestBlock makeOtherBlock(const TestBlock& block, int secondsLater = 1);

SignedMessage<PrepareMessage> makePrepare(const BlockMessage& block, std::string_view producer);
SignedMessage<CommitMessage>  makeCommit(const BlockMessage& block, std::string_view producer);
ViewChangeMessage             makeViewChange(std::string_view producer, psibase::TermNum view);
ViewChangeMessage             makeViewChange(std::string_view                        producer,
                                             psibase::TermNum                        view,
                                             const psibase::BlockInfo&               prepared,
                                             std::initializer_list<std::string_view> preparers);

void runFor(boost::asio::io_context& ctx, psibase::test::mock_clock::duration total_time);

template <typename Node>
struct SingleNode : private ScriptedProducers
{
   SingleNode(const std::vector<psibase::AccountNumber>& producers) { start(producers); }
   SingleNode(const std::vector<std::string_view>& producers) { start(makeAccounts(producers)); }
   void start(const std::vector<psibase::AccountNumber>& producers)
   {
      nodes.add(makeAccounts({"a", "main"}));
      nodes.partition(NetworkPartition::all());
      boot<psibase::BftConsensus>(nodes[0], producers);
      runFor(ctx, std::chrono::seconds(1));
   }
   boost::asio::io_context ctx;
   NodeSet<Node>           nodes{ctx};

   void addClient()
   {
      nodes.add(psibase::AccountNumber{"client"});
      NodeSet<Node>::adjust_connection(nodes[0], nodes[2], true, {});
   }
   void send(auto&& message)
   {
      nodes[1].sendto(nodes[0].producer_name(), message);
      // A context that ran out of work is stopped, and a node that is not
      // a producer has no timer that keeps it from running out
      ctx.restart();
      ctx.poll();
   };
   void send(TestBlock& message) { send(message.block); };
   void send0(auto&& message) { nodes[1].sendto(nodes[0].producer_name(), message); }
   void send0(TestBlock& message) { send0(message.block); }
   void poll()
   {
      ctx.restart();
      ctx.poll();
   }
   auto head() { return nodes[0].chain().get_head_state()->info; }
   auto clientHead() { return nodes[2].chain().get_head_state()->info; }
   auto headState() { return nodes.nodes[0]->head(); }
};

// What the nodes log while this is alive: each record's message
struct Logged
{
   struct Backend : boost::log::sinks::basic_formatted_sink_backend<char>
   {
      std::vector<std::string> lines;
      void consume(const boost::log::record_view&, const string_type& message)
      {
         lines.push_back(message);
      }
   };
   using Sink = boost::log::sinks::synchronous_sink<Backend>;
   boost::shared_ptr<Backend> backend = boost::make_shared<Backend>();
   boost::shared_ptr<Sink>    sink    = boost::make_shared<Sink>(backend);
   Logged() { boost::log::core::get()->add_sink(sink); }
   ~Logged() { boost::log::core::get()->remove_sink(sink); }
   Logged(const Logged&)            = delete;
   Logged& operator=(const Logged&) = delete;
   // How many records have `text` in them
   std::size_t count(std::string_view text) const
   {
      return std::ranges::count_if(backend->lines, [&](const std::string& line)
                                   { return line.find(text) != std::string::npos; });
   }
};

#define TEST_START(logger)                                                              \
   psibase::loggers::common_logger logger;                                              \
   logger.add_attribute("Host", boost::log::attributes::constant(std::string{"main"})); \
   auto seed = psibase::test::global_random::make_seed();                               \
   INFO("rng-seed: " << seed);                                                          \
   psibase::test::global_random::seed(seed);                                            \
   psibase::test::mock_clock::reset();

extern std::optional<std::size_t> dataIndex;

#define GENERATE_INDEX(container) \
   (::dataIndex ? *::dataIndex : GENERATE(range(std::size_t(0), (container).size())))
