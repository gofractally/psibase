// Which indexEvent calls a node refuses, held to the vectors both nodes run:
// rust/node/psinode-native/tests/data/index-refusal-vectors.txt, written by
// the Rust node's test index_refusal_vectors
// (rust/node/psinode-native/tests/index_threads.rs). The file's head says
// what a line is and what of it is consensus: the set of refused calls is,
// the texts and the order of the checks are not. The definition is in
// rust/node/psinode-native/INDEX-THREADS.md, "Index requests".
//
// And the three host functions of index requests (indexEvent, indexSetRoot,
// indexGasStated) as a service calls them: psizam-index-service.wat is the
// transaction service of the chain here. And how such a service reads an
// events database: as the block before left it, and no erased row of the
// table of failed events. And, on a chain that runs its index requests at
// the join, the root in the header of each block.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/package.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <psizam/utils.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <memory>
#include <optional>
#include <ratio>
#include <span>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   // What psizam-index-service.wat has in its memory for a test to point at
   constexpr std::uint32_t keyAt   = 128;
   constexpr std::uint32_t valueAt = 256;
   const std::string_view  fixtureKey =
       "the key of an index request: sixty-four bytes of it, and no more";
   const std::string_view fixtureValue = "the value of an index request";
   // Its memory is one page
   constexpr std::uint32_t memoryBytes = 65536;

   template <typename T>
   void put(std::vector<char>& out, T value)
   {
      char bytes[sizeof(value)];
      std::memcpy(bytes, &value, sizeof(value));
      out.insert(out.end(), bytes, bytes + sizeof(value));
   }

   // The commands of the fixture
   std::vector<char> command(char kind)
   {
      return {'I', 'D', 'X', '!', kind};
   }
   std::vector<char> event(std::uint64_t gas,
                           std::uint32_t thread,
                           AccountNumber service,
                           std::uint32_t keyPtr,
                           std::uint32_t keyLen,
                           std::uint32_t valuePtr,
                           std::uint32_t valueLen,
                           std::uint32_t flags)
   {
      auto result = command('e');
      put(result, gas);
      put(result, thread);
      put(result, service.value);
      put(result, keyPtr);
      put(result, keyLen);
      put(result, valuePtr);
      put(result, valueLen);
      put(result, flags);
      return result;
   }
   // A request with the fixture's key and value
   std::vector<char> event(std::uint64_t gas, std::uint32_t thread, AccountNumber service)
   {
      return event(gas, thread, service, keyAt, fixtureKey.size(), valueAt, fixtureValue.size(), 0);
   }
   std::vector<char> gasStated()
   {
      return command('g');
   }
   // getSequence (gofractally/psibase#2580)
   std::vector<char> sequence()
   {
      return command('s');
   }
   // getSequence `count` times; the result of the last is kept
   std::vector<char> sequences(std::uint32_t count)
   {
      auto result = command('n');
      put(result, count);
      return result;
   }
   std::vector<char> setRoot(std::uint32_t ptr, std::uint32_t len)
   {
      auto result = command('r');
      put(result, ptr);
      put(result, len);
      return result;
   }
   std::vector<char> aborts()
   {
      return command('a');
   }
   // The key the commands after it use
   std::vector<char> key(std::span<const char> bytes)
   {
      auto result = command('k');
      put(result, static_cast<std::uint32_t>(bytes.size()));
      result.insert(result.end(), bytes.begin(), bytes.end());
      return result;
   }
   // kvOpen with the key as the prefix; the reads after it are through it
   std::vector<char> open(DbId db, KvMode mode)
   {
      auto result = command('o');
      put(result, static_cast<std::uint32_t>(db));
      put(result, static_cast<std::uint32_t>(mode));
      return result;
   }
   // The reads: what each keeps is the size of the value found
   std::vector<char> get()
   {
      return command('K');
   }
   // kvScan of one row from the key (the lower bound) to `upper`
   constexpr std::uint32_t scanReverse = 1;
   std::vector<char>       scan(std::uint32_t flags, std::span<const char> upper)
   {
      auto result = command('S');
      put(result, flags);
      put(result, static_cast<std::uint32_t>(upper.size()));
      result.insert(result.end(), upper.begin(), upper.end());
      return result;
   }
   std::vector<char> join(std::vector<char> a, const std::vector<char>& b)
   {
      a.insert(a.end(), b.begin(), b.end());
      return a;
   }
   // The first key after every key that begins with `prefix`; no bytes (the
   // end of the handle's keys) if there is none
   std::vector<char> afterPrefix(std::span<const char> prefix)
   {
      std::vector<char> result(prefix.begin(), prefix.end());
      while (!result.empty() && static_cast<unsigned char>(result.back()) == 0xff)
         result.pop_back();
      if (!result.empty())
         ++result.back();
      return result;
   }
   // The searches a service makes with one-row scans, as the SDKs do.
   // The first row at or after `from` whose key begins with the first
   // `matchSize` bytes of it
   std::vector<char> greaterEqual(std::span<const char> from, std::uint32_t matchSize)
   {
      return join(key(from), scan(0, afterPrefix(from.first(matchSize))));
   }
   // The last row before `before` whose key begins with the first
   // `matchSize` bytes of it
   std::vector<char> lessThan(std::span<const char> before, std::uint32_t matchSize)
   {
      return join(key(before.first(matchSize)), scan(scanReverse, before));
   }
   // The last row whose key begins with `prefix`
   std::vector<char> maxOf(std::span<const char> prefix)
   {
      return join(key(prefix), scan(scanReverse, afterPrefix(prefix)));
   }
   // (what a read keeps when it finds nothing)
   constexpr std::uint64_t nothing = 0xffff'ffff;

   // A key as the bytes of a row's key
   template <typename T>
   std::vector<char> keyOf(const T& value)
   {
      const auto bytes = psio::to_key(value);
      return std::vector<char>(bytes.begin(), bytes.end());
   }

   SignedTransaction transaction(std::initializer_list<std::vector<char>> commands)
   {
      std::vector<char> data;
      for (const auto& command : commands)
         data.insert(data.end(), command.begin(), command.end());
      Transaction transaction;
      transaction.actions.push_back(Action{.rawData = std::move(data)});
      SignedTransaction result;
      result.transaction = psio::shared_pssz<Transaction>{transaction};
      return result;
   }

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<HeldKey>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   // A chain whose transaction service is the fixture, with `flags`.
   // `indexes`: its blocks are blocks of a chain whose node runs the index
   // requests, at the join.
   struct Chain
   {
      bool                        indexes = false;
      TempDirectory               directory;
      SharedDatabase              database{directory.path / "db",
                                           {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WasmCache                   cache{16};
      SystemContext               system{database,
                           cache,
                                         {},
                           std::make_shared<WatchdogManager>(),
                           std::make_shared<Sockets>(database)};
      WriterPtr                   writer = database.createWriter();
      std::optional<BlockContext> block;

      // (`afterBoot`: the block after the boot's is begun, as a test wants
      // it nearly always; without it the chain stands in the boot's block,
      // block 2, with the boot applied)
      explicit Chain(std::uint64_t flags     = CodeRow::isPrivileged,
                     bool          indexes   = false,
                     bool          afterBoot = true)
          : indexes{indexes}
      {
         if (indexes)
            system.indexPartition = std::make_shared<IndexPartition>(
                [this](bool metered)
                {
                   auto context = std::make_unique<SystemContext>(
                       SystemContext{database, metered ? WasmCache::metered(16, nullptr) : cache,
                                     {}, std::make_shared<WatchdogManager>(),
                                     std::make_shared<Sockets>(database)});
                   context->trace = false;
                   return context;
                });
         auto              code = psizam::read_wasm(PSIBASE_PSIZAM_INDEX_SERVICE_WASM);
         GenesisActionData genesis;
         genesis.services.push_back(
             genesisServiceOfModule(transactionServiceNum, flags, 0, code));
         startBlock();
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(genesis)});
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         TransactionTrace trace;
         block->pushTransaction(std::move(signedTransaction), trace, std::nullopt, true, true);
         REQUIRE(!trace.error);
         if (afterBoot)
            nextBlock();
      }

      void startBlock()
      {
         block.emplace(system, database.getHead(), writer, true);
         block->keepUiEvents = indexes;
         block->start();
         block->callStartBlock();
      }

      // The block is the head; the next one begins on it
      void nextBlock()
      {
         auto [revision, id] = block->writeRevision(NullProver{}, Claim{});
         database.setHead(*writer, revision);
         block.reset();
         startBlock();
      }

      // The same, and the block that was made
      Block endBlock()
      {
         auto [revision, id] = block->writeRevision(NullProver{}, Claim{});
         auto made           = block->current;
         database.setHead(*writer, revision);
         block.reset();
         startBlock();
         return made;
      }

      struct Ran
      {
         // What the fixture kept: the results of its commands
         std::vector<std::uint64_t> results;
         // What the transaction failed with, if it did
         std::optional<std::string> error;
         bool                       postponed = false;
      };

      static std::vector<std::uint64_t> results(const TransactionTrace& trace)
      {
         std::vector<std::uint64_t> result;
         if (trace.actionTraces.empty())
            return result;
         const auto& bytes = trace.actionTraces.front().rawRetval;
         for (std::size_t at = 0; at + 8 <= bytes.size(); at += 8)
         {
            std::uint64_t value;
            std::memcpy(&value, bytes.data() + at, 8);
            result.push_back(value);
         }
         return result;
      }

      // The transaction as a block takes it (`commit`), or as a node tries
      // it and keeps nothing
      Ran push(std::initializer_list<std::vector<char>> commands, bool commit = true)
      {
         TransactionTrace trace;
         Ran              ran;
         try
         {
            block->pushTransaction(transaction(commands), trace, std::nullopt, true, commit);
         }
         catch (const TransactionDeferred& e)
         {
            ran.postponed = true;
            ran.error     = e.what();
         }
         catch (const std::exception& e)
         {
            ran.error = e.what();
         }
         ran.results = results(trace);
         return ran;
      }

      // The fixture run with the transaction in another mode: not as a
      // transaction of a block
      Ran runAs(DbMode mode, std::initializer_list<std::vector<char>> commands)
      {
         auto               signedTransaction = transaction(commands);
         TransactionTrace   trace;
         TransactionContext context{*block, signedTransaction, trace, mode};
         Ran                ran;
         try
         {
            context.execTransaction();
         }
         catch (const std::exception& e)
         {
            ran.error = e.what();
         }
         ran.results = results(trace);
         return ran;
      }

      // The fixture as the code of a claim: the run that checks a proof
      // names the code by its hash and hands it the proof, which holds the
      // commands here (doc/consensus/claims-build.md, H.5). Code named so
      // has no account and no flag.
      Ran checksProof(std::initializer_list<std::vector<char>> commands)
      {
         std::vector<char> proof;
         for (const auto& command : commands)
            proof.insert(proof.end(), command.begin(), command.end());
         const auto code = block->db.kvGet<CodeRow>(CodeRow::db, codeKey(transactionServiceNum));
         REQUIRE(code.has_value());
         SignedTransaction  none;
         TransactionTrace   trace;
         TransactionContext context{*block, none, trace, DbMode::verify()};
         Ran                ran;
         try
         {
            context.execVerifyProof(Checksum256{}, Claim{.verifier = code->codeHash, .rawData = {}},
                                    std::move(proof));
         }
         catch (const std::exception& e)
         {
            ran.error = e.what();
         }
         ran.results = results(trace);
         return ran;
      }

      // A CodeRow as a privileged service leaves it, for the next block on
      void setFlags(AccountNumber service, std::uint64_t flags)
      {
         CodeRow row{.codeNum = service, .flags = flags, .vmType = 0, .vmVersion = 0};
         row.codeHash.fill(1);
         block->db.kvPut(CodeRow::db, row.key(), row);
      }
   };

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();

   std::vector<std::string> fields(const std::string& line)
   {
      std::vector<std::string> result{""};
      for (char c : line)
         if (c == '\t')
            result.emplace_back();
         else
            result.back() += c;
      return result;
   }

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (unsigned char c : bytes)
      {
         result += digits[c >> 4];
         result += digits[c & 15];
      }
      return result;
   }

   bool contains(const std::optional<std::string>& error, std::string_view text)
   {
      return error && error->find(text) != std::string::npos;
   }

   std::vector<char> chars(std::string_view text)
   {
      return {text.begin(), text.end()};
   }
}  // namespace

TEST_CASE("The indexEvent calls a node refuses are those of the vectors", "[index-refusal]")
{
   REQUIRE(registered);
   std::vector<std::string> lines;
   {
      std::ifstream file(PSIBASE_INDEX_REFUSAL_VECTORS);
      REQUIRE(file);
      for (std::string line; std::getline(file, line);)
         lines.push_back(line);
   }

   // The target of a call: an account whose CodeRow in the state of the
   // parent block has the line's flags ("-": no row).
   std::vector<std::string> known;
   for (const auto& line : lines)
      if (line.starts_with("call\t"))
      {
         auto flags = fields(line).at(2);
         if (std::find(known.begin(), known.end(), flags) == known.end())
            known.push_back(flags);
      }
   REQUIRE(known.size() <= 26);
   auto target = [&](const std::string& flags)
   {
      if (flags == "-")
         return AccountNumber{"idxvnone"};
      auto          at = std::find(known.begin(), known.end(), flags) - known.begin();
      AccountNumber account{std::string("idxv") + static_cast<char>('a' + at)};
      REQUIRE(account != AccountNumber{});
      return account;
   };

   Chain chain;
   // A block that leaves the rows
   for (const auto& flags : known)
      if (flags != "-")
         chain.setFlags(target(flags), std::stoull(flags));
   chain.nextBlock();
   auto&               bc = *chain.block;
   const AccountNumber emitter{"transact"};

   // The lines that are about the host functions as a service calls them
   // ("span", "stated") are run in transactions of a block of a chain of
   // their own: its transact is psizam-index-service.wat, one page of memory
   Chain               host;
   const AccountNumber indexed{"service"};

   std::size_t calls = 0, refused = 0, postponed = 0, codes = 0;
   std::size_t spans = 0, stated = 0, numbered = 0;
   for (std::size_t at = 0; at < lines.size(); ++at)
   {
      const auto& line = lines[at];
      if (line.empty() || line.starts_with("#"))
         continue;
      INFO("line " << at + 1 << ": " << line);
      // (the Rust node's text of a refusal, after the fields)
      std::string text;
      auto        f = fields(line);
      if (auto comment = line.find("\t# "); comment != std::string::npos)
      {
         text = line.substr(comment + 3);
         f    = fields(line.substr(0, comment));
      }
      if (f[0] == "call")
      {
         REQUIRE(f.size() == 15);
         auto       n = [&](std::size_t i) { return static_cast<std::uint32_t>(std::stoul(f[i])); };
         const auto thread = n(1), keyLen = n(4), valueLen = n(5), flags = n(6);
         const auto gas    = std::stoull(f[3]);
         const auto events = n(7), eventsTrx = n(8), cannotFail = n(9), cannotFailTrx = n(10);
         const auto perTrx = n(11), perBlock = n(12);
         REQUIRE(eventsTrx <= events);
         REQUIRE(cannotFailTrx <= cannotFail);
         REQUIRE(cannotFail <= events);
         REQUIRE(cannotFailTrx <= eventsTrx);
         const auto              service = target(f[2]);
         const std::vector<char> key(keyLen, 7);
         const std::vector<char> value(valueLen, 9);
         auto                    run = [&](bool producing) -> std::pair<std::string, std::string>
         {
            bc.maxCannotFailPerBlock       = perBlock;
            bc.maxCannotFailPerTransaction = perTrx;
            bc.indexCountsForTest(events, eventsTrx, cannotFail, cannotFailTrx);
            bc.deferUncompiledCode = producing;
            bc.deferral.reset();
            const auto kept =
                thread < bc.indexRequests.size() ? bc.indexRequests[thread].size() : 0;
            try
            {
               if (auto refusal = indexRequestRefusal(thread, gas, keyLen, valueLen, flags))
                  return {"refuse", *refusal};
               const bool tombstone = flags & indexTombstone;
               auto       number    = bc.emitIndexEvent(
                   emitter, gas, thread, service, key,
                   tombstone ? std::nullopt : std::optional<std::span<const char>>{value});
               // An accepted call has the next number, and is kept for its
               // thread as it was made
               CHECK(number == events);
               CHECK(bc.indexEventCount == events + 1);
               CHECK(bc.cannotFailCount == cannotFail + (thread == cannotFailIndexThread));
               REQUIRE(bc.indexRequests[thread].size() == kept + 1);
               CHECK(bc.indexRequests[thread].back() ==
                     IndexRequest{.eventNum = events,
                                  .trxNum   = bc.transactionsApplied,
                                  .emitter  = emitter,
                                  .service  = service,
                                  .gas      = gas,
                                  .key      = key,
                                  .value    = tombstone ? std::nullopt : std::optional{value}});
               return {"accept", ""};
            }
            catch (const TransactionDeferred& e)
            {
               // (what exec tells a postponed transaction by)
               CHECK(bc.deferral == std::optional<std::string>{e.what()});
               return {"postpone", e.what()};
            }
            catch (const std::exception& e)
            {
               return {"refuse", e.what()};
            }
         };
         const auto [applies, error] = run(false);
         // A refused call leaves the counts and the requests as they were
         if (applies != "accept")
         {
            CHECK(bc.indexEventCount == events);
            CHECK(bc.cannotFailCount == cannotFail);
         }
         const auto [produces, why] = run(true);
         CHECK(applies == f[13]);
         CHECK(produces == f[14]);
         CHECK((applies != "accept" || produces == "accept"));
         // Not consensus, but the texts are the Rust node's here
         CHECK(error == text);
         ++calls;
         refused += applies == "refuse";
         postponed += produces == "postpone";
      }
      else if (f[0] == "code")
      {
         REQUIRE(f.size() == 4);
         if (f[1] == "row")
         {
            const auto flags = std::stoull(f[2]);
            CodeRow    row{.codeNum = AccountNumber{"idxvec"}, .flags = flags};
            row.codeHash.fill(1);
            const auto bytes = psio::to_pssz(row);
            CHECK(hex(bytes) == f[3]);
            CHECK(psio::from_pssz<CodeRow>(bytes).flags == flags);
         }
         else if (f[1] == "running")
         {
            const auto mask = std::stoull(f[3]);
            REQUIRE((f[2] == "chain" || f[2] == "local"));
            CHECK(mask ==
                  (f[2] == "chain" ? CodeRow::chainServiceFlags : CodeRow::localServiceFlags));
            CHECK((mask & CodeRow::indexCannotFail) == 0);
         }
         else
         {
            REQUIRE(f[1] == "name");
            ServiceInfo info{.flags = {f[2]}};
            CHECK(info.parseFlags() == std::stoull(f[3]));
            CHECK(info.parseFlags() == CodeRow::indexCannotFail);
         }
         ++codes;
      }
      else if (f[0] == "span")
      {
         // The spans of the call, CONSENSUS: the key's and the value's are
         // held to the caller's memory always, a tombstone's value too.
         // Fields: the caller's memory in bytes, the key's pointer and
         // length, the value's pointer and length, flags, applies. (The
         // text after them is the Rust engine's; this node's engine has
         // its own for the same trap.)
         REQUIRE(f.size() == 8);
         auto n = [&](std::size_t i) { return static_cast<std::uint32_t>(std::stoul(f[i])); };
         REQUIRE(n(1) == memoryBytes);
         auto&      in     = *host.block;
         const auto before = in.indexEventCount;
         const auto kept   = in.indexRequests[2].size();
         const auto ran    = host.push({event(1000, 2, indexed, n(2), n(3), n(4), n(5), n(6))});
         INFO(ran.error.value_or(""));
         CHECK(std::string(ran.error ? "refuse" : "accept") == f[7]);
         CHECK(!ran.postponed);
         // A refused call leaves no request
         CHECK(in.indexEventCount == before + (ran.error ? 0 : 1));
         CHECK(in.indexRequests[2].size() == kept + (ran.error ? 0 : 1));
         ++spans;
      }
      else if (f[0] == "stated")
      {
         // What indexGasStated says, CONSENSUS (the transaction's service
         // reads it): the sum of the gas the transaction's requests have
         // stated, and the sum stops at the top of 64 bits. Fields: the gas
         // of two requests of one transaction (thread 3), what
         // indexGasStated says after them.
         REQUIRE(f.size() == 4);
         const auto ran = host.push({event(std::stoull(f[1]), 3, indexed),
                                     event(std::stoull(f[2]), 3, indexed), gasStated()});
         INFO(ran.error.value_or(""));
         REQUIRE(!ran.error);
         REQUIRE(ran.results.size() == 3);
         CHECK(ran.results[2] == std::stoull(f[3]));
         ++stated;
      }
      else if (f[0] == "trx")
      {
         // The number a request carries in the node (IndexRequest::trxNum),
         // NOT consensus: the count of transactions the block has applied
         // before the one that makes the request; the start-of-block call
         // counts, and block 2 has none. Fields: the block, the numbers of
         // the block's requests in order: in block 3 the start call's and
         // two transactions', in block 2 two transactions' after the boot
         // (which makes none).
         //
         // The Rust test's transact makes a request in the start call too.
         // This fixture's makes one only when a transaction asks, so the
         // start call's own number is not made here: what is held is that
         // the call was counted (the count stands at 1 after it, so a
         // request of it carried 0, the line's first number) and the
         // numbers of the two transactions.
         REQUIRE(f.size() == 3);
         const auto                 block = std::stoul(f[1]);
         std::vector<std::uint32_t> numbers;
         for (std::size_t from = 0; from <= f[2].size();)
         {
            const auto to = std::min(f[2].find(',', from), f[2].size());
            numbers.push_back(static_cast<std::uint32_t>(std::stoul(f[2].substr(from, to - from))));
            from = to + 1;
         }
         REQUIRE((block == 2 || block == 3));
         REQUIRE(numbers.size() == (block == 3 ? 3 : 2));
         if (block == 3)
            CHECK(numbers.front() == 0);
         Chain numbering{CodeRow::isPrivileged, false, block == 3};
         auto& in = *numbering.block;
         REQUIRE(in.current.header.blockNum == block);
         // (block 3: the start call; block 2: the boot)
         CHECK(in.transactionsApplied == 1);
         for (std::size_t i = 0; i < 2; ++i)
         {
            const auto ran = numbering.push({event(1000, 2, indexed)});
            INFO(ran.error.value_or(""));
            REQUIRE(!ran.error);
            REQUIRE(in.indexRequests[2].size() == i + 1);
            CHECK(in.indexRequests[2][i].trxNum == numbers[numbers.size() - 2 + i]);
         }
         ++numbered;
      }
      else
         FAIL("a line of a kind this test does not know");
   }
   // (the file has every rule: see its sections)
   CHECK(calls >= 140);
   CHECK(refused >= 60);
   CHECK(postponed >= 10);
   CHECK(codes == 7);
   CHECK(spans >= 4);
   CHECK(stated >= 5);
   CHECK(numbered == 2);
}

TEST_CASE("A transaction's index requests are numbered and kept for their threads",
          "[index-requests]")
{
   REQUIRE(registered);
   Chain               chain;
   auto&               bc = *chain.block;
   const AccountNumber first{"first"}, second{"second"};
   // (the block's start-of-block transaction is the first it applied)
   REQUIRE(bc.transactionsApplied == 1);

   // Two requests and what the transaction is billed for them
   auto ran = chain.push({event(1000, 2, first),
                          event(2000, 3, second, keyAt, 5, valueAt, 7, indexTombstone),
                          gasStated()});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{0, 1, 3000});
   CHECK(bc.indexEventCount == 2);
   CHECK(bc.cannotFailCount == 0);
   CHECK(bc.transactionsApplied == 2);
   REQUIRE(bc.indexRequests[2].size() == 1);
   CHECK(bc.indexRequests[2][0] == IndexRequest{.eventNum = 0,
                                                .trxNum   = 1,
                                                .emitter  = transactionServiceNum,
                                                .service  = first,
                                                .gas      = 1000,
                                                .key      = chars(fixtureKey),
                                                .value    = chars(fixtureValue)});
   // A tombstone has no value: what its value argument points at is not
   // read. (The argument is held to the caller's memory all the same: see
   // the case of the spans.)
   REQUIRE(bc.indexRequests[3].size() == 1);
   CHECK(bc.indexRequests[3][0] == IndexRequest{.eventNum = 1,
                                                .trxNum   = 1,
                                                .emitter  = transactionServiceNum,
                                                .service  = second,
                                                .gas      = 2000,
                                                .key      = chars(fixtureKey.substr(0, 5)),
                                                .value    = std::nullopt});
   CHECK(bc.indexRequests[0].empty());
   CHECK(bc.indexRequests[1].empty());

   // The next transaction's go on from there, and its bill is its own
   ran = chain.push({gasStated(), event(5, 2, second), gasStated()});
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{0, 2, 5});
   CHECK(bc.indexEventCount == 3);
   CHECK(bc.transactionsApplied == 3);
   REQUIRE(bc.indexRequests[2].size() == 2);
   CHECK(bc.indexRequests[2][1].eventNum == 2);
   CHECK(bc.indexRequests[2][1].trxNum == 2);

   // A transaction that fails leaves none, and its numbers are the next
   // one's
   ran = chain.push({event(7, 2, first), event(7, 3, first), aborts()});
   CHECK(contains(ran.error, "index fixture abort"));
   CHECK(bc.indexEventCount == 3);
   CHECK(bc.transactionsApplied == 3);
   CHECK(bc.indexRequests[2].size() == 2);
   CHECK(bc.indexRequests[3].size() == 1);
   // Nor does one a node tries and does not put in the block
   ran = chain.push({event(7, 2, first), event(7, 3, first)}, false);
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{3, 4});
   CHECK(bc.indexEventCount == 3);
   CHECK(bc.transactionsApplied == 3);
   CHECK(bc.indexRequests[2].size() == 2);
   CHECK(bc.indexRequests[3].size() == 1);
   ran = chain.push({event(9, 3, first)});
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{3});
   CHECK(bc.indexRequests[3].size() == 2);
   CHECK(bc.indexRequests[3][1].trxNum == 3);

   // A block begins with none
   chain.nextBlock();
   auto& next = *chain.block;
   CHECK(next.indexEventCount == 0);
   CHECK(next.transactionsApplied == 1);
   for (const auto& requests : next.indexRequests)
      CHECK(requests.empty());
   ran = chain.push({event(1, 2, first)});
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{0});
}

TEST_CASE("A refused index request fails its transaction", "[index-requests]")
{
   REQUIRE(registered);
   Chain               chain;
   auto&               bc = *chain.block;
   const AccountNumber service{"service"};

   // What a call must be whatever the block holds
   auto ran = chain.push({event(1000, 0, service)});
   CHECK(contains(ran.error, "index thread 0 takes no index requests"));
   ran = chain.push({event(1000, 2, service, keyAt, maxIndexKey + 1, valueAt, 4, 0)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 2, service, keyAt, maxIndexKey, valueAt, 4, 0)});
   CHECK(!ran.error);
   // What the block and the target allow: this service is not one that
   // cannot fail
   ran = chain.push({event(0, cannotFailIndexThread, service)});
   CHECK(contains(ran.error,
                  "only an index service that cannot fail is indexed on the thread of "
                  "the services that cannot fail"));

   // The key and the value are the caller's memory. A key that is not in
   // it, or a value: the call traps.
   const auto before = bc.indexEventCount;
   ran               = chain.push({event(1000, 2, service, memoryBytes - 2, 4, valueAt, 4, 0)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 2, service, keyAt, 4, memoryBytes - 2, 4, 0)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 2, service, keyAt, 4, 0xffff'fff0u, 0x20, 0)});
   CHECK(ran.error.has_value());
   // One byte past the end, and the same for a tombstone, whose value is
   // not read: the Rust node holds every span argument of a call to the
   // memory as the arguments are loaded (to-selah/0141; the `span` lines
   // rust-d9 adds to index-refusal-vectors.txt say these four).
   ran = chain.push({event(1000, 2, service, keyAt, 4, memoryBytes, 1, 0)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 2, service, keyAt, 4, memoryBytes, 1, indexTombstone)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 2, service, keyAt, 4, memoryBytes + 100, 7, indexTombstone)});
   CHECK(ran.error.has_value());
   CHECK(bc.indexEventCount == before);
   // An empty span is in the memory wherever it points
   ran = chain.push({event(1000, 2, service, keyAt, 4, 70000, 0, 0)});
   CHECK(!ran.error);
   REQUIRE(!bc.indexRequests[2].empty());
   CHECK(bc.indexRequests[2].back().value == std::optional{std::vector<char>{}});
   ran = chain.push({event(1000, 2, service, keyAt, 4, 70000, 0, indexTombstone)});
   CHECK(!ran.error);
   CHECK(bc.indexRequests[2].back().value == std::nullopt);
   CHECK(bc.indexEventCount == before + 2);
   // The spans are held to the memory before the numbers are looked at,
   // as in the Rust node: with a thread that takes no requests and spans
   // outside the memory the call is refused, and not for the thread. (The
   // order is not consensus; that the call is refused is.)
   ran = chain.push({event(1000, 0, service, memoryBytes, 4, memoryBytes, 4, 0)});
   CHECK(ran.error.has_value());
   CHECK(!contains(ran.error, "index thread 0 takes no index requests"));
   // The whole key and the whole value at the end of memory are taken
   ran = chain.push({event(1000, 2, service, memoryBytes - 4, 4, memoryBytes - 8, 8, 0)});
   CHECK(!ran.error);
   REQUIRE(!bc.indexRequests[2].empty());
   CHECK(bc.indexRequests[2].back().key == std::vector<char>(4, 0));
   CHECK(bc.indexRequests[2].back().value == std::vector<char>(8, 0));
}

TEST_CASE("Index requests are a transaction's", "[index-requests]")
{
   REQUIRE(registered);
   Chain               chain;
   auto&               bc = *chain.block;
   const AccountNumber service{"service"};

   // A query and a callback make none
   for (auto mode : {DbMode::rpc(), DbMode::callback()})
   {
      auto ran = chain.runAs(mode, {event(1000, 2, service)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "index requests can only be made by a transaction"));
      ran = chain.runAs(mode, {gasStated()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "the gas of index requests is a transaction's"));
   }
   CHECK(bc.indexEventCount == 0);
   // Nor does the checking of a proof (the code of a claim runs there,
   // named by its hash)
   {
      Chain verifying{CodeRow::isPrivileged | CodeRow::isVerify};
      auto  ran = verifying.checksProof({event(1000, 2, service)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "index requests can only be made by a transaction"));
      ran = verifying.checksProof({gasStated()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "the gas of index requests is a transaction's"));
      CHECK(verifying.block->indexEventCount == 0);
      // (A transaction is not run in that mode at all: its actions name
      // accounts, and code is entered there by its hash alone.)
      ran = verifying.runAs(DbMode::verify(), {gasStated()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "an action that names code by its hash has service 0"));
   }
   // Code on an index thread makes none either: an index service may
   // call neither function (psibase/indexGas.hpp)
   {
      auto ran = chain.runAs(DbMode::index(2), {event(1000, 2, service)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "an index service cannot call indexEvent"));
      ran = chain.runAs(DbMode::index(2), {gasStated()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, "an index service cannot call indexGasStated"));
   }
   // A transaction as a node tries it does
   {
      auto ran = chain.runAs(DbMode::speculative(), {event(1000, 2, service), gasStated()});
      INFO(ran.error.value_or(""));
      CHECK(!ran.error);
      CHECK(ran.results == std::vector<std::uint64_t>{0, 1000});
   }

   // A root is reported by an index service that cannot fail, while it
   // indexes: not by a transaction, and not on a thread of the others.
   auto ran = chain.push({setRoot(keyAt, 32)});
   CHECK(contains(ran.error, "a root is reported on an index thread only"));
   ran = chain.runAs(DbMode::index(2), {setRoot(keyAt, 32)});
   CHECK(contains(ran.error, "only an index service that cannot fail reports a root"));
   bc.indexCannotFail = true;
   ran                = chain.runAs(DbMode::index(1), {setRoot(keyAt, 31)});
   CHECK(contains(ran.error, "a root is 32 bytes"));
   ran = chain.runAs(DbMode::index(1), {setRoot(memoryBytes - 31, 32)});
   CHECK(ran.error.has_value());
   // The chain has no root service: a root reported is not the block's
   ran = chain.runAs(DbMode::index(1), {setRoot(keyAt, 32)});
   INFO(ran.error.value_or(""));
   CHECK(!ran.error);
   CHECK(!bc.indexRoot);
   // It is the block's when the chain's root service reports it
   bc.indexRootService = AccountNumber{"other"};
   ran                 = chain.runAs(DbMode::index(1), {setRoot(keyAt, 32)});
   CHECK(!ran.error);
   CHECK(!bc.indexRoot);
   bc.indexRootService = transactionServiceNum;
   ran                 = chain.runAs(DbMode::index(1), {setRoot(keyAt, 32)});
   CHECK(!ran.error);
   REQUIRE(bc.indexRoot.has_value());
   CHECK(std::string_view(reinterpret_cast<const char*>(bc.indexRoot->data()), 32) ==
         fixtureKey.substr(0, 32));
   bc.indexCannotFail = false;
}

TEST_CASE("The gas of a transaction's index requests is told to a privileged service",
          "[index-requests]")
{
   REQUIRE(registered);
   Chain chain{0};
   auto  ran = chain.push({event(1000, 2, AccountNumber{"service"})});
   INFO(ran.error.value_or(""));
   CHECK(!ran.error);
   ran = chain.push({gasStated()});
   CHECK(contains(ran.error, "indexGasStated requires privileges"));
}

TEST_CASE("What a service is to the index is what it was when the block began", "[index-requests]")
{
   REQUIRE(registered);
   Chain               chain;
   const AccountNumber trusted{"trusted"}, late{"late"};
   chain.setFlags(trusted, CodeRow::indexCannotFail);
   // The limits and the root service are the chain's, from the next block on
   chain.block->db.kvPut(IndexConfigRow::db, indexConfigKey(),
                         IndexConfigRow{.maxCannotFailEventsPerTransaction = 2,
                                        .maxCannotFailEventsPerBlock       = 3,
                                        .eventRootService                  = trusted});
   CHECK(chain.block->maxCannotFailPerTransaction ==
         IndexConfigRow::defaultCannotFailEventsPerTransaction);
   CHECK(chain.block->maxCannotFailPerBlock == IndexConfigRow::defaultCannotFailEventsPerBlock);
   CHECK(!chain.block->indexRootService);
   // In the block that wrote its row it is not yet one that cannot fail
   auto ran = chain.push({event(0, cannotFailIndexThread, trusted)});
   CHECK(contains(ran.error,
                  "only an index service that cannot fail is indexed on the thread of "
                  "the services that cannot fail"));
   ran = chain.push({event(1000, 2, trusted)});
   CHECK(!ran.error);
   chain.nextBlock();

   auto& bc = *chain.block;
   CHECK(bc.maxCannotFailPerTransaction == 2);
   CHECK(bc.maxCannotFailPerBlock == 3);
   CHECK(bc.indexRootService == std::optional{trusted});
   // A row written now is the next block's; the answer for a service the
   // block has asked about does not change in the block either.
   chain.setFlags(late, CodeRow::indexCannotFail);
   chain.setFlags(trusted, 0);
   ran = chain.push({event(0, cannotFailIndexThread, late)});
   CHECK(ran.error.has_value());
   ran = chain.push({event(1000, 3, trusted)});
   CHECK(contains(ran.error,
                  "an index service that cannot fail is indexed on the thread of the "
                  "services that cannot fail only"));
   ran = chain.push({event(0, cannotFailIndexThread, trusted), gasStated()});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   CHECK(ran.results == std::vector<std::uint64_t>{0, 0});
   CHECK(bc.cannotFailCount == 1);
   REQUIRE(bc.indexRequests[1].size() == 1);
   CHECK(bc.indexRequests[1][0].service == trusted);
   // The thread takes no gas
   ran = chain.push({event(1, cannotFailIndexThread, trusted)});
   CHECK(ran.error.has_value());

   // The transaction's limit: a third request in one transaction
   ran = chain.push({event(0, cannotFailIndexThread, trusted),
                     event(0, cannotFailIndexThread, trusted),
                     event(0, cannotFailIndexThread, trusted)});
   CHECK(contains(ran.error, "transaction exceeds maxCannotFailEventsPerTransaction (2)"));
   CHECK(bc.cannotFailCount == 1);
   CHECK(bc.indexRequests[1].size() == 1);
   // The block's: two more fill it, and the next is refused where the
   // block is applied and put off where it is built
   ran = chain.push(
       {event(0, cannotFailIndexThread, trusted), event(0, cannotFailIndexThread, trusted)});
   REQUIRE(!ran.error);
   CHECK(bc.cannotFailCount == 3);
   ran = chain.push({event(0, cannotFailIndexThread, trusted)});
   CHECK(contains(ran.error, "block exceeds maxCannotFailEventsPerBlock (3)"));
   CHECK(!ran.postponed);
   bc.deferUncompiledCode = true;
   ran                    = chain.push({event(0, cannotFailIndexThread, trusted)});
   CHECK(ran.postponed);
   CHECK(contains(ran.error,
                  "the block has no room for the transaction's index requests to the "
                  "services that cannot fail"));
   bc.deferUncompiledCode = false;
   CHECK(bc.cannotFailCount == 3);
   CHECK(bc.indexEventCount == 3);
   // The other threads are not held to it
   ran = chain.push({event(1000, 2, AccountNumber{"service"})});
   CHECK(!ran.error);

   // In the block after, `late` is one and `trusted` is not
   chain.nextBlock();
   ran = chain.push({event(0, cannotFailIndexThread, late)});
   CHECK(!ran.error);
   ran = chain.push({event(1000, 3, trusted)});
   CHECK(!ran.error);
   ran = chain.push({event(0, cannotFailIndexThread, trusted)});
   CHECK(ran.error.has_value());
}

TEST_CASE("A service reads an events database as the block before left it, and no erased row",
          "[index-requests][events-db]")
{
   REQUIRE(registered);
   Chain           chain;
   const BlockTime t0{seconds32(1'700'000'000)};
   constexpr auto  minute = std::chrono::minutes{1};
   // Three rows of the table of failed events of thread 3, of two blocks
   // half an hour apart; each with a value of its own size, so that the
   // size a read keeps says which row it found
   auto failed = [](BlockNum block, std::uint32_t event, BlockTime time, std::size_t keySize)
   {
      return FailedIndexEventRow{.blockNum  = block,
                                 .blockTime = time,
                                 .eventNum  = event,
                                 .service   = AccountNumber{"idx"},
                                 .emitter   = AccountNumber{"emitter"},
                                 .key       = std::vector<char>(keySize, 'k'),
                                 .value     = std::nullopt,
                                 .gas       = 1000};
   };
   const auto a      = failed(5, 0, t0, 1);
   const auto b      = failed(5, 1, t0, 2);
   const auto c      = failed(9, 0, blockTimeFrom(t0 + 30 * minute), 3);
   auto       sizeOf = [](const FailedIndexEventRow& row)
   { return std::uint64_t{psio::to_pssz(row).size()}; };
   const auto sizeA = sizeOf(a), sizeB = sizeOf(b), sizeC = sizeOf(c);
   REQUIRE(sizeB == sizeA + 1);
   REQUIRE(sizeC == sizeA + 2);
   // A row below the table (no service has one there; a read must not
   // depend on that) and a service's row above it
   const std::vector<char> below(4, '\0');
   auto                    above = keyOf(AccountNumber{"alice"});
   above.push_back('x');
   constexpr std::uint64_t sizeBelow = 1, sizeAbove = 6;
   const auto              table  = keyOf(failedIndexEventPrefix());
   const auto              keyA   = keyOf(a.rowKey());
   const auto              keyB   = keyOf(b.rowKey());
   const auto              keyC   = keyOf(c.rowKey());
   // (the keys of block 5 begin with this)
   const std::vector<char> block5(keyA.begin(), keyA.begin() + table.size() + 4);
   REQUIRE(table.size() == 11);
   REQUIRE(keyA.size() == 19);
   for (const auto& row : {a, b, c})
      chain.block->db.kvPut(DbId::events3, row.rowKey(), row);
   chain.block->db.kvPutRaw(DbId::events3, below, chars("b"));
   chain.block->db.kvPutRaw(DbId::events3, above, chars("above!"));
   chain.nextBlock();

   // The same reads in a block of each time: by key, from below (the table
   // and the whole database), the last of a range, and from above (within
   // the table, within a block of it, and from the row above the table)
   auto reads = [&](BlockTime now, DbMode mode)
   {
      chain.block->current.header.time = now;
      auto ran = chain.runAs(mode, {key({}),      open(DbId::events3, KvMode::read),
                                    key(keyA),    get(),
                                    key(keyC),    get(),
                                    greaterEqual(table, 11), greaterEqual(table, 0), maxOf(table),
                                    lessThan(table, 0),
                                    lessThan(keyC, 11),      lessThan(keyC, 0),
                                    lessThan(keyB, 15),
                                    maxOf(block5),
                                    lessThan(above, 0)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(!ran.error);
      return ran.results;
   };
   using Sizes = std::vector<std::uint64_t>;
   for (auto mode : {DbMode::transaction(), DbMode::speculative(), DbMode::rpc(), DbMode::callback()})
   {
      // An hour after the rows of block 5, to the second: every row is
      // read
      CHECK(reads(blockTimeFrom(t0 + 60 * minute), mode) ==
            Sizes{sizeA, sizeC, sizeA, sizeA, sizeC, sizeBelow, sizeB, sizeB, sizeA, sizeB, sizeC});
      // One second more (the least a block's time can be later by): the
      // two rows of block 5 are erased. No read
      // returns one, whether or not the store still holds it: a read from
      // below goes past them, a read from above that comes to one finds
      // what is below the table, or nothing if it asked within the table
      CHECK(reads(blockTimeFrom(t0 + 60 * minute + Seconds{1}), mode) ==
            Sizes{nothing, sizeC, sizeC, sizeC, sizeC, sizeBelow, nothing, sizeBelow, nothing,
                  nothing, sizeC});
      // And when all three are
      CHECK(reads(blockTimeFrom(t0 + 91 * minute), mode) ==
            Sizes{nothing, nothing, nothing, sizeAbove, nothing, sizeBelow, nothing, sizeBelow,
                  nothing, nothing, sizeBelow});
   }
   // The store holds all of them still: what is erased is not yet removed
   // (the blocks of the index thread remove; IndexEventVectorsTests)
   CHECK(chain.block->db.kvGetRaw(DbId::events3, keyA).has_value());

   // Each of the three is read, and no service writes one: not the
   // transaction service with every flag
   chain.block->current.header.time = t0;
   for (auto db : {DbId::events1, DbId::events2, DbId::events3})
   {
      INFO("db " << static_cast<std::uint32_t>(db));
      auto ran = chain.push({key({}), open(db, KvMode::read), greaterEqual(table, 11)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(!ran.error);
      CHECK(ran.results == Sizes{db == DbId::events3 ? sizeA : nothing});
      for (auto mode : {KvMode::write, KvMode::readWrite})
      {
         ran = chain.push({key({}), open(db, mode)});
         CHECK(contains(ran.error, "an events database is written by its index thread only"));
         ran = chain.runAs(DbMode::callback(), {key({}), open(db, mode)});
         CHECK(contains(ran.error, "an events database is written by its index thread only"));
      }
   }
   // The checking of a proof reads none: code named by its hash has no
   // flag there, and opens no database by its number (the mode's own
   // refusal of an events database is behind this one)
   {
      Chain verifying{CodeRow::isPrivileged | CodeRow::isVerify};
      for (auto db : {DbId::events1, DbId::events2, DbId::events3})
      {
         auto ran = verifying.checksProof({key({}), open(db, KvMode::read)});
         INFO(ran.error.value_or("(no error)"));
         CHECK(contains(ran.error, "service may not open databases"));
      }
   }
}

namespace
{
   // The module at `path` as the code of `service`, written to the open
   // block as the node writes
   void putService(Chain& chain, AccountNumber service, std::uint64_t flags, const char* path)
   {
      auto       code   = psizam::read_wasm(path);
      const auto byHash = codeRowOfModule(code, 0, 1);
      CodeRow    row{.codeNum   = service,
                     .flags     = flags,
                     .codeHash  = byHash.codeHash,
                     .vmType    = 0,
                     .vmVersion = 1};
      chain.block->db.kvPut(CodeRow::db, row.key(), row);
      chain.block->db.kvPut(CodeByHashRow::db, byHash.key(), byHash);
   }
   // The fixture that counts its calls (psizam-index-root-service.wat)
   void putCountingService(Chain& chain, AccountNumber service, std::uint64_t flags)
   {
      putService(chain, service, flags, PSIBASE_PSIZAM_INDEX_ROOT_SERVICE_WASM);
   }
}  // namespace

// The root in the header (INDEX-THREADS.md, "The root in the header"), on
// a chain whose blocks are indexed at the join: the last root the chain's
// root service reported in the block, 32 zero bytes if it reported none,
// and nothing carried from the block before. The root service here counts
// the calls its instance has had (psizam-index-root-service.wat): from the
// second on it reports 32 bytes of the count, and the third fails after it
// has reported.
TEST_CASE("The header has the root the chain's root service last reported in the block",
          "[index-requests][join][root]")
{
   REQUIRE(registered);
   Chain               chain{CodeRow::isPrivileged, true};
   const AccountNumber root{"idxroot"};
   const Checksum256   zeros{};
   auto                rootOf = [](std::uint8_t byte)
   {
      Checksum256 result;
      result.fill(byte);
      return result;
   };
   // What the state says the root of the block before is
   auto inStatus = [&]
   {
      auto status = chain.block->db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      REQUIRE(status->head.has_value());
      return status->head->header.eventMerkleRoot;
   };
   auto rootOfBlock = [&] { return chain.endBlock().header.eventMerkleRoot; };
   // A root written to the status row in the open block, as a privileged
   // service may write it (before there was a root service, that was the
   // header's root)
   auto writeToStatus = [&](const Checksum256& value)
   {
      auto status = chain.block->db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      status->current.eventMerkleRoot = value;
      chain.block->db.kvPut(StatusRow::db, status->key(), *status);
   };
   // The status row of the state the last block left (the block that is
   // open has put its own header in the row it reads)
   auto stateAfter = [&]
   {
      Database db{chain.database, chain.database.getHead()};
      auto     session = db.startRead();
      auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      REQUIRE(status->head.has_value());
      return *status;
   };
   auto events = [&](std::uint32_t count)
   {
      for (std::uint32_t i = 0; i < count; ++i)
      {
         auto ran = chain.push({event(0, cannotFailIndexThread, root)});
         INFO(ran.error.value_or(""));
         REQUIRE(!ran.error);
      }
   };
   // The service and its code, and the row that names it the chain's root
   // service, written as the node: they hold from the next block on
   putCountingService(chain, root, CodeRow::indexCannotFail);
   chain.block->db.kvPut(IndexConfigRow::db, indexConfigKey(),
                         IndexConfigRow{.eventRootService = root});
   // The block that wrote the row has no root service yet
   CHECK(!chain.block->indexRootService);
   CHECK(rootOfBlock() == zeros);
   CHECK(chain.block->indexRootService == std::optional{root});
   // A block without an event: the end of the block is the first call of
   // the service's instance, which reports nothing
   CHECK(rootOfBlock() == zeros);
   // One event: the end of the block is the second call
   events(1);
   CHECK(rootOfBlock() == rootOf(2));
   CHECK(inStatus() == rootOf(2));
   // (the state has it twice: in the header of the head, and in the
   // header the row shows until the next block begins)
   CHECK(stateAfter().head->header.eventMerkleRoot == rootOf(2));
   CHECK(stateAfter().current.eventMerkleRoot == rootOf(2));
   // Nothing is carried over: a block in which nothing is reported has
   // zeros, whatever the block before had
   CHECK(rootOfBlock() == zeros);
   CHECK(inStatus() == zeros);
   // and whatever a service wrote to the status row: on a chain with a
   // root service the header's root is that service's and no other
   writeToStatus(rootOf(9));
   CHECK(rootOfBlock() == zeros);
   CHECK(stateAfter().current.eventMerkleRoot == zeros);
   writeToStatus(rootOf(9));
   events(1);
   CHECK(rootOfBlock() == rootOf(2));
   // Two events: the end of the block is the third call, which reports
   // and fails. The root is the one from before it
   events(2);
   CHECK(rootOfBlock() == rootOf(2));
   // Three events: the third reports and fails, and the end of the block
   // is the first call of a new instance. A failure of a service that
   // cannot fail is no part of the block: it has no record
   events(3);
   {
      auto made = chain.endBlock();
      CHECK(made.header.eventMerkleRoot == rootOf(2));
      CHECK(!made.failedEvents);
   }
   // The root is thread 1's, whatever the threads after it do: here
   // thread 2 has a request too (of a service that is not there, so it
   // fails and the block has a record: two requests, the second failed)
   events(1);
   {
      auto ran = chain.push({event(1000, 2, AccountNumber{"nobody"})});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      auto made = chain.endBlock();
      CHECK(made.header.eventMerkleRoot == rootOf(2));
      REQUIRE(made.failedEvents.has_value());
      auto record = unpackIndexRecord(*made.failedEvents);
      REQUIRE(record.has_value());
      CHECK(record->count == 2);
      CHECK(record->failed == std::vector<std::uint64_t>{2});
   }
   // A chain that names no root service any more: the block that removes
   // the name still has the service (the row is read as the block before
   // left it) and its root. From the next block on the header has the
   // root of the status row, as before there were index threads: the
   // root of the header the block began with, zeros, whatever the
   // service that was the root service reports
   chain.block->db.kvPut(IndexConfigRow::db, indexConfigKey(), IndexConfigRow{});
   events(1);
   CHECK(rootOfBlock() == rootOf(2));
   CHECK(!chain.block->indexRootService);
   CHECK(rootOfBlock() == zeros);
   events(2);
   CHECK(rootOfBlock() == zeros);
   CHECK(inStatus() == zeros);
   CHECK(stateAfter().current.eventMerkleRoot == zeros);
   // or what a service wrote to the row in the block, as before
   writeToStatus(rootOf(9));
   CHECK(rootOfBlock() == rootOf(9));
   CHECK(stateAfter().current.eventMerkleRoot == rootOf(9));
   CHECK(rootOfBlock() == zeros);
}

// The index requests of a block are run on the state the block is built
// on (INDEX-THREADS.md, "The prior block's database"): the code of an
// index service is the code the block before left. A service that gets
// its code in a block has none for the block's own requests, which fail;
// from the next block on it is indexed.
TEST_CASE("An index service's code is what the block before left", "[index-requests][join][base]")
{
   REQUIRE(registered);
   Chain               chain{CodeRow::isPrivileged, true};
   const AccountNumber late{"late"};
   auto                oneEvent = [&]
   {
      auto ran = chain.push({event(1'000'000, 2, late)});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      return chain.endBlock();
   };
   putCountingService(chain, late, 0);
   {
      auto made = oneEvent();
      REQUIRE(made.failedEvents.has_value());
      auto record = unpackIndexRecord(*made.failedEvents);
      REQUIRE(record.has_value());
      CHECK(record->count == 1);
      CHECK(record->failed == std::vector<std::uint64_t>{1});
   }
   // (the first call of an instance of the fixture reports nothing and
   // ends; every block has a new instance)
   CHECK(!oneEvent().failedEvents);
   CHECK(!oneEvent().failedEvents);
}

// getSequence (gofractally/psibase#2580, "Interface"): the number of the
// block in the high half, a byte for the database root, and in the low 24
// bits how many calls the block answered before this one. The cases are the
// issue's shared cases, which the Rust node's tests hold too; the fixture is
// the chain's transaction service, so the block-start call is its own and
// takes no number here: every case is still written against what the block
// has given so far, as the issue asks.
namespace
{
   // The high half is the block's time in whole seconds
   constexpr std::uint64_t sequenceOf(std::uint64_t seconds, std::uint64_t root, std::uint64_t count)
   {
      return (seconds << 32) | (root << 24) | count;
   }
   std::uint64_t secondsOf(const psibase::BlockContext& block)
   {
      return static_cast<std::uint32_t>(std::chrono::duration_cast<psibase::Seconds>(
                                            block.current.header.time.time_since_epoch())
                                            .count());
   }
   const std::string_view sequenceRefused  = "getSequence can only be called by a transaction";
   const std::string_view sequenceOverflow = "getSequence: the block has no more sequence numbers";
   // (gofractally/psibase#2655)
   const std::string_view sequencePastShare =
       "getSequence: this transaction has no more sequence numbers";
}  // namespace

TEST_CASE("A sequence number is the block's second, the root and the block's count so far", "[sequence]")
{
   REQUIRE(registered);
   // Not privileged: any service may call it
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   const std::uint64_t n = chain.block->sequenceCount;

   // One action calls twice
   auto ran = chain.push({sequence(), sequence()});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 2);
   CHECK(ran.results[0] == sequenceOf(b, 0, n));
   CHECK(ran.results[1] == sequenceOf(b, 0, n + 1));
   CHECK(chain.block->sequenceCount == n + 2);

   // The next transaction goes on from there
   ran = chain.push({sequence()});
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b, 0, n + 2));

   // The next block: its own number, and the count begins again (after
   // whatever its block-start transaction called)
   chain.nextBlock();
   // A later whole second: no value of this block can equal one of the last
   const std::uint64_t next = secondsOf(*chain.block);
   REQUIRE(next > b);
   const std::uint64_t m = chain.block->sequenceCount;
   CHECK(m < n + 3);
   ran = chain.push({sequence()});
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b + 1, 0, m));
}

TEST_CASE("A transaction that is not in the block takes no sequence number", "[sequence]")
{
   REQUIRE(registered);
   // What the block gives T1 and T3 when T2, between them, calls three
   // times and fails; and what it gives them on a node that never ran T2
   // (a chain made the same way, which is what a node that applies the
   // block has: T2 is not in it).
   auto values = [](bool withFailed)
   {
      Chain                      chain{0};
      const std::uint64_t        b = secondsOf(*chain.block);
      const std::uint64_t        n = chain.block->sequenceCount;
      std::vector<std::uint64_t> given;
      auto                       ran = chain.push({sequence()});
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(b, 0, n));
      given.push_back(ran.results[0]);
      if (withFailed)
      {
         ran = chain.push({sequence(), sequence(), sequence(), aborts()});
         CHECK(contains(ran.error, "index fixture abort"));
         CHECK(chain.block->sequenceCount == n + 1);
      }
      ran = chain.push({sequence()});
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(b, 0, n + 1));
      given.push_back(ran.results[0]);
      return given;
   };
   const auto produced = values(true);
   const auto applied  = values(false);
   CHECK(produced == applied);

   // A transaction a node tries and does not keep is given numbers and
   // leaves the count where it was
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   const std::uint64_t n = chain.block->sequenceCount;
   auto                ran = chain.push({sequence(), sequence()}, false);
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 2);
   CHECK(ran.results[1] == sequenceOf(b, 0, n + 1));
   CHECK(chain.block->sequenceCount == n);
}

TEST_CASE("Sequence numbers are a transaction's", "[sequence]")
{
   REQUIRE(registered);
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   const std::uint64_t n = chain.block->sequenceCount;

   // A query and a subjective callback get none
   for (auto mode : {DbMode::rpc(), DbMode::callback()})
   {
      auto ran = chain.runAs(mode, {sequence()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, sequenceRefused));
   }
   // Nor does the checking of a proof
   {
      Chain verifying{CodeRow::isVerify};
      auto  ran = verifying.checksProof({sequence()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, sequenceRefused));
      // By the mode, not by the flag: a verify service that a transaction
      // calls is given one like any other
      const std::uint64_t vb = secondsOf(*verifying.block);
      const std::uint64_t vn = verifying.block->sequenceCount;
      ran                    = verifying.push({sequence()});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(vb, 0, vn));
   }
   CHECK(chain.block->sequenceCount == n);
   // A trial is given one
   {
      auto ran = chain.runAs(DbMode::speculative(), {sequence()});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(b, 0, n));
   }
}

TEST_CASE("A block has 2^24 sequence numbers and no more", "[sequence]")
{
   REQUIRE(registered);
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   // All but the last are given
   chain.block->sequenceCount = maxSequenceCount;
   auto ran                   = chain.push({sequence()});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b, 0, 0xffffff));
   // The call after it fails its transaction, and the transaction after
   // that one too: nothing is deferred to the next block
   for (int i = 0; i < 2; ++i)
   {
      ran = chain.push({sequence()});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, sequenceOverflow));
      CHECK(!ran.postponed);
      CHECK(chain.block->sequenceCount == std::uint32_t{maxSequenceCount} + 1);
   }
   // The next block has its own
   chain.nextBlock();
   const std::uint64_t m = chain.block->sequenceCount;
   ran                   = chain.push({sequence()});
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b + 1, 0, m));
}

// A share (gofractally/psibase#2655): the count of a block is every
// caller's, so one execution is given 1,024 numbers and no more. The cases
// are the Rust node's (a_transaction_takes_no_more_than_its_share_of_
// sequence_numbers), and what its commit says of an index request, of the
// end of a block and of the order of the two refusals.
TEST_CASE("A transaction takes no more than its share of sequence numbers", "[sequence]")
{
   REQUIRE(registered);
   // The rule's numbers, as the Rust node's test has them
   CHECK(sequenceShare == 1024);
   CHECK((std::uint32_t{maxSequenceCount} + 1) / sequenceShare == 16384);
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   const std::uint64_t n = chain.block->sequenceCount;

   // 1,024 calls: each is answered
   auto ran = chain.push({sequences(1024)});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b, 0, n + 1023));
   CHECK(chain.block->sequenceCount == n + 1024);

   // 1,025: the call after the share fails the transaction, in these
   // words. It is not in the block, so it takes nothing of the block's
   // count, and nothing is put off to the next block
   ran = chain.push({sequences(1025)});
   INFO(ran.error.value_or("(no error)"));
   CHECK(contains(ran.error, sequencePastShare));
   CHECK(!ran.postponed);
   CHECK(ran.results.empty());
   CHECK(chain.block->sequenceCount == n + 1024);

   // It failed alone: the next transaction of the block begins at 0, after
   // one that took its whole share and one that failed
   ran = chain.push({sequences(1024)});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b, 0, n + 2047));
   CHECK(chain.block->sequenceCount == n + 2048);

   // The share is of the calls answered, however they are made: one alone
   // and 1,023 in a row are 1,024
   ran = chain.push({sequence(), sequences(1023)});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 2);
   CHECK(ran.results[0] == sequenceOf(b, 0, n + 2048));
   CHECK(ran.results[1] == sequenceOf(b, 0, n + 3071));
   ran = chain.push({sequence(), sequences(1024)});
   INFO(ran.error.value_or("(no error)"));
   CHECK(contains(ran.error, sequencePastShare));
   CHECK(chain.block->sequenceCount == n + 3072);

   // A block is not a share: the next block's transactions have their own
   chain.nextBlock();
   const std::uint64_t m = chain.block->sequenceCount;
   ran                   = chain.push({sequences(1024)});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b + 1, 0, m + 1023));
}

TEST_CASE("A trial run of a transaction has the share the transaction has", "[sequence]")
{
   REQUIRE(registered);
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);

   // The run mode of a trial
   {
      const std::uint64_t n   = chain.block->sequenceCount;
      auto                ran = chain.runAs(DbMode::speculative(), {sequences(1024)});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(b, 0, n + 1023));
   }
   for (int i = 0; i < 2; ++i)
   {
      // (twice: a trial that failed leaves the next one its whole share)
      const std::uint64_t n   = chain.block->sequenceCount;
      auto                ran = chain.runAs(DbMode::speculative(), {sequences(1025)});
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, sequencePastShare));
      // No run was answered more than its share
      CHECK(chain.block->sequenceCount == n + 1024);
   }
   // A transaction a node tries and does not keep
   {
      const std::uint64_t n   = chain.block->sequenceCount;
      auto                ran = chain.push({sequences(1024)}, false);
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 1);
      CHECK(ran.results[0] == sequenceOf(b, 0, n + 1023));
      CHECK(chain.block->sequenceCount == n);
      ran = chain.push({sequences(1025)}, false);
      INFO(ran.error.value_or("(no error)"));
      CHECK(contains(ran.error, sequencePastShare));
      CHECK(chain.block->sequenceCount == n);
   }
}

TEST_CASE("The share of sequence numbers is looked at before the block's count", "[sequence]")
{
   REQUIRE(registered);
   Chain               chain{0};
   const std::uint64_t b = secondsOf(*chain.block);
   // The block has 1,024 numbers left, so the 1,025th call of a transaction
   // is past its share and past the block's last number at once: it fails
   // by its share
   const std::uint32_t start  = std::uint32_t{maxSequenceCount} + 1 - 1024;
   chain.block->sequenceCount = start;
   auto ran                   = chain.push({sequences(1025)});
   INFO(ran.error.value_or("(no error)"));
   CHECK(contains(ran.error, sequencePastShare));
   CHECK(!contains(ran.error, sequenceOverflow));
   CHECK(chain.block->sequenceCount == start);
   // The share alone is no failure there: 1,024 are answered, the last of
   // them the block's last number
   ran = chain.push({sequences(1024)});
   INFO(ran.error.value_or(""));
   REQUIRE(!ran.error);
   REQUIRE(ran.results.size() == 1);
   CHECK(ran.results[0] == sequenceOf(b, 0, 0xffffff));
   // And the block's count alone fails as before: the first call of the
   // next transaction, which has taken nothing of its share
   ran = chain.push({sequence()});
   INFO(ran.error.value_or("(no error)"));
   CHECK(contains(ran.error, sequenceOverflow));
   CHECK(!contains(ran.error, sequencePastShare));
}

// On an index thread the context is a service's for the whole block
// (INDEX-THREADS.md, "Instances"), and each of its calls is an execution:
// an index request, and for the chain's root service the end of the block.
// The root service here (psizam-index-sequence-service.wat) takes 1,024
// numbers in every call and reports the count of its calls as the root
// when it was given them all; its fourth call asks for 1,025.
TEST_CASE("An index request and the end of a block each have a share of sequence numbers",
          "[sequence][join][root]")
{
   REQUIRE(registered);
   Chain               chain{CodeRow::isPrivileged, true};
   const AccountNumber root{"idxseq"};
   const Checksum256   zeros{};
   auto                rootOf = [](std::uint8_t byte)
   {
      Checksum256 result;
      result.fill(byte);
      return result;
   };
   auto events = [&](std::uint32_t count)
   {
      for (std::uint32_t i = 0; i < count; ++i)
      {
         auto ran = chain.push({event(0, cannotFailIndexThread, root)});
         INFO(ran.error.value_or(""));
         REQUIRE(!ran.error);
      }
   };
   // The service and the row that names it the chain's root service hold
   // from the next block on
   putService(chain, root, CodeRow::indexCannotFail, PSIBASE_PSIZAM_INDEX_SEQUENCE_SERVICE_WASM);
   chain.block->db.kvPut(IndexConfigRow::db, indexConfigKey(),
                         IndexConfigRow{.eventRootService = root});
   CHECK(chain.endBlock().header.eventMerkleRoot == zeros);
   CHECK(chain.block->indexRootService == std::optional{root});
   // A block without an event: the end of the block is the first call of
   // the service's instance, and is given its 1,024
   CHECK(chain.endBlock().header.eventMerkleRoot == rootOf(1));
   // One event: the request takes 1,024 and the end of the block, the
   // second call in the same context, 1,024 more
   events(1);
   CHECK(chain.endBlock().header.eventMerkleRoot == rootOf(2));
   // Two events: three calls, 3,072 numbers of the thread's count
   events(2);
   CHECK(chain.endBlock().header.eventMerkleRoot == rootOf(3));
   // Three events: the end of the block is the fourth call, which asks
   // for 1,025. It fails at the last, before it reports: the root is the
   // third call's
   events(3);
   CHECK(chain.endBlock().header.eventMerkleRoot == rootOf(3));
   // Four events: the fourth request is the one that asks for 1,025 and
   // fails (a failure of a service that cannot fail has no record). The
   // end of the block is then the first call of a new instance, given its
   // 1,024 like any other
   events(4);
   {
      auto made = chain.endBlock();
      CHECK(made.header.eventMerkleRoot == rootOf(1));
      CHECK(!made.failedEvents);
   }
}

TEST_CASE("On an index thread a sequence number has the thread's root and the indexed block's second",
          "[sequence]")
{
   REQUIRE(registered);
   Chain chain{0};
   // What IndexPartition::runRequests sets for the thread's block context
   chain.block->current.header.time = psibase::BlockTime{psibase::seconds32(77)};
   chain.block->sequenceCount       = 0;
   for (std::uint8_t thread : {std::uint8_t{1}, std::uint8_t{2}, std::uint8_t{3}})
   {
      const std::uint64_t n   = chain.block->sequenceCount;
      auto                ran = chain.runAs(DbMode::index(thread), {sequence(), sequence()});
      INFO(ran.error.value_or(""));
      REQUIRE(!ran.error);
      REQUIRE(ran.results.size() == 2);
      CHECK(ran.results[0] == sequenceOf(77, thread, n));
      CHECK(ran.results[1] == sequenceOf(77, thread, n + 1));
   }
}

// The rule a sequence number's uniqueness rests on (issues 2580, 2581): a
// block's time is a whole number of seconds, and later than its parent's.
// So two blocks never share a second, and the count that begins again in
// every block never meets the same high half twice. The type counts whole
// seconds in 32 unsigned bits, so a part of a second cannot be given to a
// block at all (it was refused here before the type changed); what is left
// to refuse is a time that is not later, and a time the type cannot hold.
static_assert(std::is_same_v<psibase::BlockTime::duration::period, std::ratio<1>>);
static_assert(std::is_same_v<psibase::BlockTime::rep, std::uint32_t>);

TEST_CASE("A block's time is a whole second later than its parent's", "[sequence]")
{
   REQUIRE(registered);
   Chain chain{0};
   // The block under way becomes the head; the cases start blocks on it
   auto [revision, id] = chain.block->writeRevision(NullProver{}, Claim{});
   const auto head     = chain.block->current.header.time;
   chain.database.setHead(*chain.writer, revision);
   chain.block.reset();

   auto start = [&](psibase::BlockTime time) -> std::optional<std::string>
   {
      psibase::BlockContext block{chain.system, chain.database.getHead(), chain.writer, true};
      try
      {
         block.start(time);
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return std::nullopt;
   };

   // A second that is not later than the parent's: refused as before
   for (auto back : {psibase::Seconds{0}, psibase::Seconds{1}})
   {
      auto error = start(psibase::blockTimeFrom(head - back));
      REQUIRE(error);
      CHECK(contains(error, "block is in the past"));
   }
   // The next second, and a later one
   CHECK(!start(psibase::blockTimeFrom(head + psibase::Seconds{1})));
   CHECK(!start(psibase::blockTimeFrom(head + psibase::Seconds{3600})));

   // A time counted in 64 bits becomes a block's time only if the type can
   // hold it: before 1970 and after 2106 it is refused, never wrapped. (The
   // last of these would wrap to the second after the head's.)
   const std::int64_t wrap = std::int64_t{1} << 32;
   for (std::int64_t seconds : {std::int64_t{-1}, wrap, wrap + psibase::secondsOf(head) + 1})
   {
      std::optional<std::string> error;
      try
      {
         psibase::blockTimeFromSeconds(seconds);
      }
      catch (std::exception& e)
      {
         error = e.what();
      }
      INFO(seconds);
      CHECK(contains(error, "a block's time must be within 1970 to 2106"));
   }
   CHECK(psibase::blockTimeFromSeconds(wrap - 1) ==
         psibase::BlockTime{psibase::seconds32(0xffff'ffffu)});
   CHECK(psibase::secondsOf(psibase::blockTimeFromSeconds(wrap - 1)) == wrap - 1);

   chain.startBlock();
}

// A database of another version (mail 0439: no version is stored, and none
// is checked): the first row a node reads when it opens a database is the
// status row, and if that row cannot be read the node says what it is and
// what it means. (That a row written before issue 2581 cannot be read, by
// any of PSIO's readers: psibase-common-tests, block_time.cpp.)
TEST_CASE("A status row that cannot be read refuses the database, in these words", "[status]")
{
   REQUIRE(registered);
   Chain chain{0};
   // The row as this node wrote it
   {
      auto status = readStatusAtOpen(chain.block->db);
      REQUIRE(status);
      CHECK(status->current.blockNum == chain.block->current.header.blockNum);
      CHECK_NOTHROW(checkStatusAtOpen(chain.database));
   }
   // The row cut short, in the block under way (which is never written)
   const auto key   = psio::encode(psio::key{}, statusKey());
   const auto whole = chain.block->db.kvGetRaw(StatusRow::db, key);
   REQUIRE(whole);
   const std::vector<char> cut(whole->begin(), whole->begin() + whole->size() / 2);
   chain.block->db.kvPutRaw(StatusRow::db, key, cut);
   std::string said;
   try
   {
      (void)readStatusAtOpen(chain.block->db);
   }
   catch (std::exception& e)
   {
      said = e.what();
   }
   INFO(said);
   CHECK(said.starts_with("the status row of this database cannot be read (pssz: "));
   CHECK(said.ends_with("): it was not written by a node of this version"));
   chain.block.reset();
}

// The end of the range (in 2106). The status row of a written block names
// the second after it, so the last second the type holds is no block's
// time: the last block a chain can have is at 2^32 - 2, and after it no
// block is made. Refused with the text of the range, never given 1970.
// A context that makes no block is not refused.
TEST_CASE("The last second a block's time can hold is no block's time", "[sequence]")
{
   REQUIRE(registered);
   Chain                    chain{0};
   const psibase::BlockTime last{psibase::seconds32(0xffff'ffffu)};
   const psibase::BlockTime lastBlock{psibase::seconds32(0xffff'fffeu)};
   const std::string_view   range = "a block's time must be within 1970 to 2106";

   auto start = [&](std::optional<psibase::BlockTime> time) -> std::optional<std::string>
   {
      psibase::BlockContext block{chain.system, chain.database.getHead(), chain.writer, true};
      try
      {
         block.start(time);
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return std::nullopt;
   };
   // The block under way becomes the head, and on it:
   {
      auto [revision, id] = chain.block->writeRevision(NullProver{}, Claim{});
      chain.database.setHead(*chain.writer, revision);
      chain.block.reset();
   }
   // a block at the last second is refused as it starts,
   CHECK(contains(start(last), range));
   // and one at the second before it is taken: it becomes the head
   {
      chain.block.emplace(chain.system, chain.database.getHead(), chain.writer, true);
      chain.block->start(lastBlock);
      chain.block->callStartBlock();
      auto [revision, id] = chain.block->writeRevision(NullProver{}, Claim{});
      chain.database.setHead(*chain.writer, revision);
      chain.block.reset();
   }
   // The row names the last second as the time of the block under way
   {
      psibase::Database db{chain.database, chain.database.getHead()};
      auto              session = db.startRead();
      auto              status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status);
      REQUIRE(status->head);
      CHECK(status->head->header.time == lastBlock);
      CHECK(status->current.time == last);
   }
   // No block follows: the time a block gets when none is given is the
   // second after the head's, which is the last second;
   CHECK(contains(start(std::nullopt), range));
   CHECK(contains(start(last), range));
   // and no other time is later than the head's
   CHECK(contains(start(lastBlock), "block is in the past"));
   CHECK(contains(start(psibase::BlockTime{}), "block is in the past"));
   // The chain has ended and can still be read: a context that makes no
   // block (a query's) starts, at the last second
   {
      psibase::BlockContext reading{chain.system, chain.database.getHead()};
      CHECK_NOTHROW(reading.start());
      CHECK(reading.current.header.time == last);
   }
}
