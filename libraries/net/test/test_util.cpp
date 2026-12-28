#include "test_util.hpp"

#include <psibase/Actor.hpp>
#include <psibase/nativeTables.hpp>

#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/Db.hpp>
#include <services/system/Producers.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>

#include <algorithm>
#include <array>
#include <filesystem>
#include <fstream>
#include <iterator>

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace SystemService;

std::filesystem::path randomDirName(std::string_view name)
{
   std::random_device rng;
   for (int tries = 0; tries < 5; ++tries)
   {
      auto suffix = rng() % 1000000;
      auto tmp =
          std::filesystem::temp_directory_path() / (std::string(name) + std::to_string(suffix));
      if (!std::filesystem::exists(tmp))
         return tmp;
   }
   throw std::runtime_error("Failed to find unique temp directory");
}

TempDir::TempDir(std::string_view name) : path(randomDirName(name)) {}
TempDir::~TempDir()
{
   reset();
}

void TempDir::reset()
{
   if (!path.empty())
   {
      std::filesystem::remove_all(path);
      path.clear();
   }
}

std::vector<char> readWholeFile(const std::filesystem::path& name)
{
   std::ifstream     in(name);
   std::vector<char> result;
   std::copy(std::istreambuf_iterator<char>(in.rdbuf()), std::istreambuf_iterator<char>(),
             std::back_inserter(result));
   return result;
}

void pushTransaction(BlockContext* ctx, Transaction trx)
{
   SignedTransaction strx{.transaction = psio::shared_pssz<Transaction>{trx}};
   TransactionTrace  trace;
   ctx->pushTransaction(std::move(strx), trace, std::nullopt);
}

namespace
{
   thread_local unsigned scriptedDepth = 0;
}

ScriptedProducers::ScriptedProducers()
{
   ++scriptedDepth;
}
ScriptedProducers::~ScriptedProducers()
{
   --scriptedDepth;
}

AccountNumber scriptProducer(std::string_view name)
{
   if (scriptedDepth && name.size() == 1 && name.front() >= 'a' && name.front() <= 'g')
   {
      // Assign roles once. Keep the order in which each script sends
      // votes, including deliberate repetitions and inversions.
      static const auto roles = []
      {
         std::array<AccountNumber, 7> ids;
         for (std::size_t i = 0; i < ids.size(); ++i)
            ids[i] = AccountNumber{std::string_view{"abcdefg"}.substr(i, 1)};
         std::sort(ids.begin(), ids.end());
         return ids;
      }();
      return roles[name.front() - 'a'];
   }
   return AccountNumber{name};
}

std::vector<psibase::AccountNumber> makeAccounts(
    const std::vector<std::string_view>& producer_names)
{
   std::vector<psibase::AccountNumber> result;
   for (auto prod : producer_names)
      result.push_back(scriptProducer(prod));
   return result;
}

auto makeBoot(const ConsensusData& producers, bool ec) -> std::vector<SignedTransaction>
{
   std::vector<SignedTransaction> result;
   // (each module is compressed here: code is stored as a stream)
   std::vector<GenesisService> services = {genesisServiceOfModule(
       Transact::service, Transact::serviceFlags, 0, readWholeFile("MockTransact.wasm"))};
   if (ec)
   {
      services.push_back(genesisServiceOfModule(VerifyK1::service, VerifyK1::serviceFlags, 0,
                                                readWholeFile("VerifyK1.wasm")));
      services.push_back(genesisServiceOfModule(VerifyR1::service, VerifyR1::serviceFlags, 0,
                                                readWholeFile("VerifyR1.wasm")));
   }
   result.push_back({psio::shared_pssz<Transaction>{Transaction{
       //
       .actions = {
           //
           Action{.sender  = AccountNumber{"psibase"},  // ignored
                  .service = AccountNumber{"psibase"},  // ignored
                  .method  = MethodNumber{"boot"},
                  // (a debug chain: the services import writeConsole)
                  .rawData = psio::to_pssz(
                      GenesisActionData{.services = services, .debug = true})}}}}});
   result.push_back({psio::shared_pssz<Transaction>{
       Transaction{.tapos   = {.expiration = TimePointSec{Seconds(2)}},
                   .actions = {transactor<Producers>(Producers::service, Producers::service)
                                   .setConsensus(producers)}}}});

   return result;
}

static Tapos getTapos(const BlockInfo& info)
{
   Tapos result;
   result.expiration = std::chrono::time_point_cast<Seconds>(info.header.time) + Seconds(2);
   result.refBlockIndex = (info.header.blockNum) & 0x7f;
   return result;
}

static Tapos getTapos(psibase::BlockContext* ctx)
{
   Tapos result;
   result.expiration = std::chrono::time_point_cast<Seconds>(ctx->current.header.time) + Seconds(1);
   result.refBlockIndex = (ctx->current.header.blockNum - 1) & 0x7f;
   return result;
}

Transaction setProducers(const psibase::ConsensusData& producers)
{
   return Transaction{
       .tapos   = {},
       .actions = {
           transactor<Producers>(Producers::service, Producers::service).setConsensus(producers)}};
}

void setProducers(psibase::BlockContext* ctx, const psibase::ConsensusData& producers)
{
   pushTransaction(
       ctx, Transaction{.tapos   = getTapos(ctx),
                        .actions = {transactor<Producers>(Producers::service, Producers::service)
                                        .setConsensus(producers)}});
}

void setVerify(psibase::BlockContext* ctx, std::string_view service, std::string_view wasmFile)
{
   pushTransaction(
       ctx, Transaction{.tapos   = getTapos(ctx),
                        .actions = {Action{
                            .sender  = Transact::service,
                            .service = Transact::service,
                            .method  = MethodNumber{"setVerify"},
                            .rawData = psio::to_pssz(std::tuple{
                                AccountNumber{service},
                                readWholeFile(std::string(wasmFile))})}}});
}

Checksum256 bootCodeHash(std::string_view wasmFile)
{
   const auto module = readWholeFile(std::string(wasmFile));
   const auto stated = compressCode(module, true);
   return sha256(stated.code.data(), stated.code.size());
}

Checksum256 setVerifyCodeHash(std::string_view wasmFile)
{
   const auto module = readWholeFile(std::string(wasmFile));
   const auto stated = notCompressed(module);
   return sha256(stated.code.data(), stated.code.size());
}

Claim claimOf(const HeldKey& key, const Checksum256& code)
{
   return Claim{code, key.rawData};
}

Claim claimOf(const HeldKey& key)
{
   if (key.service == VerifyK1::service)
      return claimOf(key, bootCodeHash("VerifyK1.wasm"));
   if (key.service == VerifyR1::service)
      return claimOf(key, bootCodeHash("VerifyR1.wasm"));
   throw std::runtime_error("makeBoot installs no code that checks keys of " + key.service.str());
}

SignedTransaction signTransaction(const BlockInfo& prevBlock, const Transaction& trx)
{
   Transaction withTapos = trx;
   withTapos.tapos       = getTapos(prevBlock);
   return SignedTransaction{psio::shared_pssz<Transaction>{withTapos}};
}

std::vector<SignedTransaction> signTransactions(const BlockInfo&                prevBlock,
                                                const std::vector<Transaction>& trxs)
{
   std::vector<SignedTransaction> result;
   for (auto& trx : trxs)
   {
      result.push_back(signTransaction(prevBlock, trx));
   }
   return result;
}

TestBlock makeBlock(const BlockInfo&                   info,
                    const JointConsensus&              state,
                    std::string_view                   producer,
                    TermNum                            view,
                    std::vector<SignedTransaction>     trxs,
                    BlockNum                           commitNum,
                    const std::optional<BlockConfirm>& auxData)
{
   SignedBlock    newBlock;
   JointConsensus newState{state};
   newBlock.block.header.previous  = info.blockId;
   newBlock.block.header.blockNum  = info.header.blockNum + 1;
   newBlock.block.header.time      = blockTimeFrom(info.header.time + Seconds(1));
   newBlock.block.header.producer  = scriptProducer(producer);
   newBlock.block.header.term      = view;
   newBlock.block.header.commitNum = commitNum;
   if (newState.next && newState.next->blockNum <= info.header.commitNum)
   {
      newState.current = std::move(newState.next->consensus);
      newState.next.reset();
   }
   for (auto& trx : trxs)
   {
      for (auto act : trx.transaction->actions())
      {
         if (act.service() == Producers::service && act.method() == MethodNumber{"setConsensus"})
         {
            constexpr auto setConsensus =
                *psio::reflect<Producers>::index_of_method("setConsensus");
            std::span<const char> args = act.rawData();
            check(psio::validate_method_args<Producers, setConsensus>(args).ok(),
                  "invalid arguments of setConsensus");
            auto params = psio::method_args_view<Producers, setConsensus>(args);
            newBlock.block.header.newConsensus =
                Consensus{params.template get<0>().unpack(), newState.current.services,
                          newState.current.wasmConfig};
            check(!newState.next, "Joint consensus is already running");
            newState.next = {*newBlock.block.header.newConsensus, newBlock.block.header.blockNum};
         }
      }
      // Subjective data in the block provided by the producer is used during replay rather than actually executing
      // rpc calls.
      //
      // Therefore, for any rpc calls made by the system during tx execution, subjective data must be provided here.
      trx.subjectiveData.emplace();
   }
   newBlock.block.header.consensusState  = sha256(newState);
   // The three sections and their hashes (doc/consensus/block-sections.md)
   {
      BlockHashes hashes{newBlock.block.header.previous};
      newBlock.block.proofs.emplace();
      for (auto& trx : trxs)
      {
         hashes.push(trx);
         newBlock.block.transactions.push_back(std::move(trx.transaction));
         newBlock.block.subjectiveData.push_back(std::move(*trx.subjectiveData));
         newBlock.block.proofs->push_back(std::move(trx.proofs));
      }
      newBlock.block.proofHash      = hashes.proofHash();
      newBlock.block.header.trxHash = hashes.trxHash();
   }
   newBlock.block.header.eventMerkleRoot = Checksum256{};
   // No transaction of a block made here puts or removes a code row or a
   // row of code entries, so the deployment tree is the one the block
   // before left (doc/consensus/deployment-directory.md)
   newBlock.block.header.deploymentRoot = info.header.deploymentRoot;
   if (auxData)
   {
      newBlock.auxConsensusData = psio::to_pssz(*auxData);
   }
   return {BlockMessage{newBlock}, newState};
}

TestBlock makeBlock(const BlockArg& info, std::string_view producer, TermNum view)
{
   return makeBlock(info.info, info.state, producer, view, {}, info.info.header.commitNum);
}

TestBlock makeBlock(const BlockArg&    info,
                    std::string_view   producer,
                    TermNum            view,
                    const Transaction& trx)
{
   return makeBlock(info.info, info.state, producer, view, signTransactions(info, {trx}),
                    info.info.header.commitNum);
}

TestBlock makeBlock(const BlockArg&     info,
                    std::string_view    producer,
                    TermNum             view,
                    const BlockMessage& irreversible)
{
   return makeBlock(info.info, info.state, producer, view, {},
                    irreversible.block->block().header().blockNum());
}

TestBlock makeBlock(const BlockArg&     info,
                    std::string_view    producer,
                    TermNum             view,
                    const BlockConfirm& irreversible)
{
   return makeBlock(info.info, info.state, producer, view, {}, irreversible.blockNum, irreversible);
}

TestBlock makeSibling(const TestBlock& block)
{
   auto id = block.id();
   // A node holds back a block dated more than blockAheadBound after its
   // clock, and the clock of these tests stands where the chain started:
   // a sibling dated further on than that would wait and not be taken.
   // Which second gives a greater id is the luck of the hash, so a block
   // whose own id is high may have no such sibling.
   const int within = static_cast<int>(blockAheadBound.count()) - 10;
   for (int i = 1; i < within; ++i)
   {
      TestBlock result = makeOtherBlock(block, i);
      if (result.id() > id)
         return result;
   }
   throw std::runtime_error(
       "no sibling with a greater id is dated near enough to be taken at once: use "
       "makeOtherBlock where the greater id is not what the test is about");
}

TestSiblings makeSiblings(const TestBlock& block)
{
   TestBlock other = makeOtherBlock(block, 1);
   if (other.id() > block.id())
      return {block, other};
   return {other, block};
}

TestBlock makeOtherBlock(const TestBlock& block, int secondsLater)
{
   SignedBlock copy = block.block.block->unpack();
   // The time is not what makes a block valid here, and it is the one
   // field that nothing else depends on.
   copy.block.header.time =
       psibase::blockTimeFrom(copy.block.header.time + psibase::Seconds(secondsLater));
   return TestBlock{BlockMessage{copy}, block.state};
}

std::vector<ProducerConfirm> makeProducerConfirms(const std::vector<std::string_view>& names)
{
   std::vector<ProducerConfirm> result;
   for (auto name : names)
   {
      result.push_back(ProducerConfirm{scriptProducer(name)});
   }
   return result;
}

BlockConfirm makeBlockConfirm(const BlockArg&                      committed,
                              const std::vector<std::string_view>& prods,
                              const std::vector<std::string_view>& next_prods)
{
   return {committed.info.header.blockNum, makeProducerConfirms(prods),
           makeProducerConfirms(next_prods)};
}

template <NeedsSignature T>
auto sign(T&& message)
{
   return SignedMessage<std::remove_cvref_t<T>>{std::forward<T>(message)};
}

SignedMessage<PrepareMessage> makePrepare(const BlockMessage& block, std::string_view producer)
{
   BlockInfo info{block.block->block().header().unpack()};
   return sign(PrepareMessage{info.blockId, scriptProducer(producer)});
}

SignedMessage<CommitMessage> makeCommit(const BlockMessage& block, std::string_view producer)
{
   BlockInfo info{block.block->block().header().unpack()};
   return sign(CommitMessage{info.blockId, scriptProducer(producer)});
}

ViewChangeMessage makeViewChange(std::string_view producer, TermNum view)
{
   return ViewChangeMessage{view, scriptProducer(producer)};
}

ViewChangeMessage makeViewChange(std::string_view                        producer,
                                 TermNum                                 view,
                                 const BlockInfo&                        prepared,
                                 std::initializer_list<std::string_view> preparers)
{
   ViewChangeMessage result{
       view, scriptProducer(producer), {}, prepared.blockId, prepared.header.term};
   for (auto p : preparers)
   {
      result.prepares.push_back({scriptProducer(p), {}});
   }
   return result;
}

void runFor(boost::asio::io_context& ctx, mock_clock::duration total_time)
{
   ctx.poll();
   ctx.restart();
   auto end = mock_clock::now() + total_time;
   while (mock_clock::advance(end))
   {
      ctx.poll();
      ctx.restart();
   }
}

void printAccounts(std::ostream& os, const std::vector<AccountNumber>& producers)
{
   bool first = true;
   for (AccountNumber producer : producers)
   {
      if (first)
         first = false;
      else
         os << ' ';
      os << producer.str();
   }
}

std::ostream& operator<<(std::ostream& os, const NetworkPartition& obj)
{
   std::map<std::size_t, std::vector<AccountNumber>> groups;
   for (auto [producer, group] : obj.groups)
   {
      groups[group].push_back(producer);
   }
   for (auto iter = groups.begin(), end = groups.end(); iter != end;)
   {
      if (iter->second.size() > 1)
         ++iter;
      else
         iter = groups.erase(iter);
   }
   if (groups.size() == 1)
   {
      os << " ";
      printAccounts(os, groups.begin()->second);
   }
   else
   {
      for (const auto& [_, group] : groups)
      {
         os << " {";
         printAccounts(os, group);
         os << "}";
      }
   }
   return os;
}
