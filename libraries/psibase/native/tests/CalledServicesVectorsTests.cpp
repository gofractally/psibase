// doc/consensus/vectors/called-services.json: what a privileged service is
// told by getCalledServices (doc/consensus/service-count.md, "What a
// privileged service is told"), as cases both nodes run. The Rust node
// reads the same file (called_services_are_as_the_vectors_say in
// rust/node/psinode-native/tests/native_functions.rs); this holds the C++
// node to it, in the same way:
//
// Each case is one execution on a chain that holds the file's accounts,
// and the one service that asks in it is told the file's bytes, or is
// refused in the file's words. So are code named by its hash and an index
// service, in the two texts of the file.
//
// The services are the two modules of the Rust test, assembled from the
// same text: psizam-called-services-probe.wat and psizam-idle-service.wat.
// (The last case has a third, the conformance service's committed module,
// as the Rust test it follows has.)
//
// Where the C++ answer differs from the file, the C++ is wrong.

#include <catch2/catch_all.hpp>

#include <rapidjson/document.h>
#include <psibase/BlockContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/pssz.hpp>
#include <psizam/utils.hpp>

#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   using Json = rapidjson::Value;

   // The methods of the probe other than 0, by which it does nothing: it
   // runs its script; it runs its script and then asks; it runs its script
   // and returns what its last call returned.
   constexpr std::uint64_t probeRuns    = 1;
   constexpr std::uint64_t probeAsks    = 2;
   constexpr std::uint64_t probeHandsOn = 3;
   // The flag value of `call` that asks code by its hash
   constexpr std::uint64_t runModeVerify = 3;

   rapidjson::Document load()
   {
      const std::string path = PSIBASE_CALLED_SERVICES_VECTORS;
      INFO(path);
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      REQUIRE(doc.IsObject());
      return doc;
   }

   const Json& member(const Json& object, const char* name)
   {
      REQUIRE(object.IsObject());
      INFO(name);
      REQUIRE(object.HasMember(name));
      return object[name];
   }

   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // An account's number: 16 hexadecimal digits, the most significant first
   std::uint64_t number(const Json& v)
   {
      const auto digits = text(v);
      REQUIRE(digits.size() == 16);
      return std::stoull(digits, nullptr, 16);
   }

   std::vector<char> unhex(const std::string& digits)
   {
      REQUIRE(digits.size() % 2 == 0);
      std::vector<char> result;
      for (std::size_t i = 0; i < digits.size(); i += 2)
         result.push_back(static_cast<char>(std::stoul(digits.substr(i, 2), nullptr, 16)));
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

   template <typename T>
   void put(std::vector<char>& out, T value)
   {
      char bytes[sizeof(T)];
      std::memcpy(bytes, &value, sizeof(T));
      out.insert(out.end(), bytes, bytes + sizeof(T));
   }

   // One call of the probe's script: the service, the method, the flags
   // (8 bytes each), the size of the arguments (4 bytes), the arguments.
   // A call of code by its hash is `service` 0 with the 32 bytes of the
   // hash before the arguments (doc/consensus/claims-build.md, H.5).
   std::vector<char> probeCall(std::uint64_t         service,
                               std::uint64_t         method,
                               std::uint64_t         flags,
                               std::span<const char> args)
   {
      std::vector<char> call;
      put(call, service);
      put(call, method);
      put(call, flags);
      put(call, static_cast<std::uint32_t>(args.size()));
      call.insert(call.end(), args.begin(), args.end());
      return call;
   }

   // The calls a service makes, as the probe's script. A service that is
   // to make calls in its turn is handed them as its own script.
   std::vector<char> script(const Json& calls, const Checksum256& idle)
   {
      std::vector<char> made;
      REQUIRE(calls.IsArray());
      for (const auto& call : calls.GetArray())
      {
         const auto        flags = member(call, "flags").GetUint64();
         std::vector<char> one;
         if (call.HasMember("code"))
         {
            REQUIRE(text(call["code"]) == "idle");
            REQUIRE(flags == runModeVerify);
            one = probeCall(0, 0, flags, {reinterpret_cast<const char*>(idle.data()), idle.size()});
         }
         else
         {
            std::vector<char> inner;
            if (call.HasMember("calls"))
               inner = script(call["calls"], idle);
            const auto method = call.HasMember("asks") ? probeAsks
                                : inner.empty()        ? std::uint64_t{0}
                                                       : probeRuns;
            one               = probeCall(number(member(call, "service")), method, flags, inner);
         }
         made.insert(made.end(), one.begin(), one.end());
      }
      return made;
   }

   // THE BYTES THE PROBE WAS TOLD, from what it returned, and that the
   // three forms of the destination rule told it the same (the rule of
   // kvGetStorageUsage and of every answer of the node,
   // doc/consensus/host-api.md, section 3).
   std::vector<char> toldTheProbe(const std::vector<char>& returned)
   {
      REQUIRE(returned.size() >= 48);
      auto word = [&](std::size_t at)
      {
         std::int64_t value;
         std::memcpy(&value, returned.data() + at, 8);
         return value;
      };
      // With room for all of it: the size, and that many bytes
      const auto size = static_cast<std::size_t>(word(0));
      REQUIRE(size >= 8);
      REQUIRE(size <= 1024);
      REQUIRE(returned.size() >= 48 + size);
      const std::vector<char> told(returned.begin() + 48, returned.begin() + 48 + size);
      // With room for 8 bytes: the whole size all the same, the first 8
      // bytes, and the bytes after them as they were
      CHECK(static_cast<std::size_t>(word(8)) == size);
      CHECK(std::vector<char>(returned.begin() + 24, returned.begin() + 32) ==
            std::vector<char>(told.begin(), told.begin() + 8));
      CHECK(std::vector<char>(returned.begin() + 32, returned.begin() + 48) ==
            std::vector<char>(16, static_cast<char>(0xee)));
      // With no destination: the size above the place its psibase_alloc
      // gave, which was asked for exactly that many bytes (they are the
      // last it gave room for)
      CHECK(static_cast<std::size_t>(word(16) >> 32) == size);
      const auto at = static_cast<std::size_t>(word(16) & 0xffff'ffff) - 1024;
      REQUIRE(at <= returned.size());
      CHECK(std::vector<char>(returned.begin() + at, returned.end()) == told);
      return told;
   }

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<HeldKey>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   // What one action ended with: what it returned, or the text it failed
   // with
   struct Ended
   {
      std::vector<char>          returned;
      std::optional<std::string> error;
   };

   // A chain that holds the accounts of the vectors, on a node that
   // produces its blocks
   struct Chain
   {
      TempDirectory  directory;
      SharedDatabase database{directory.path / "db",
                              {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WasmCache      cache{16};
      SystemContext  system{database,
                           cache,
                            {},
                           std::make_shared<WatchdogManager>(),
                           std::make_shared<Sockets>(database)};
      WriterPtr      writer = database.createWriter();

      // A block on the head, `f` in it, and the block made the head
      template <typename F>
      void inBlock(F&& f)
      {
         BlockContext block{system, database.getHead(), writer, true};
         block.start();
         f(block);
         auto [revision, id] = block.writeRevision(NullProver{}, Claim{});
         database.setHead(*writer, revision);
      }

      // The first block: `transact`, which a chain starts with and which
      // does nothing here
      explicit Chain(GenesisService transact)
      {
         GenesisActionData genesis;
         genesis.services.push_back(std::move(transact));
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(genesis)});
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         inBlock(
             [&](BlockContext& block)
             {
                TransactionTrace trace;
                block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, false,
                                      true);
                INFO("genesis: " << trace.error.value_or(""));
                REQUIRE(!trace.error);
             });
      }

      // Gives an account stored code by the node's own hand, as the Rust
      // test does: a code row with these flags, and the row of the code
      void giveCode(BlockContext&        block,
                    AccountNumber        account,
                    std::uint64_t        flags,
                    const CodeByHashRow& code)
      {
         CodeRow row{.codeNum   = account,
                     .flags     = flags,
                     .codeHash  = code.codeHash,
                     .vmType    = code.vmType,
                     .vmVersion = code.vmVersion};
         block.db.kvPut(CodeRow::db, row.key(), row);
         block.db.kvPut(CodeByHashRow::db, code.key(), code);
      }

      // Sets how many services a transaction may enter, by the node's own
      // hand
      void putServicesLimit(std::uint32_t limit)
      {
         inBlock(
             [&](BlockContext& block)
             {
                auto config = block.db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
                config.maxServicesPerTransaction = limit;
                block.db.kvPut(ConfigRow::db, ConfigRow::key(), config);
             });
      }

      // One action in this mode, in a block that is not kept
      Ended act(DbMode mode, const Action& action)
      {
         BlockContext block{system, database.getHead(), writer, true};
         block.start();
         SignedTransaction  none;
         TransactionTrace   trace;
         TransactionContext context{block, none, trace, mode};
         auto               session = block.db.startWrite(writer);
         ActionTrace        atrace;
         Ended              ended;
         try
         {
            context.execNonTrxAction(0, action, atrace);
            ended.returned = atrace.rawRetval;
         }
         catch (const std::exception& e)
         {
            ended.error = e.what();
         }
         return ended;
      }
   };

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();
}  // namespace

TEST_CASE("What getCalledServices tells a service is what the vectors say", "[called-services]")
{
   REQUIRE(registered);
   const auto vectors = load();
   const auto probe   = psizam::read_wasm(PSIBASE_PSIZAM_CALLED_SERVICES_PROBE_WASM);
   const auto idle    = psizam::read_wasm(PSIBASE_PSIZAM_IDLE_SERVICE_WASM);

   const auto probeCode = codeRowOfModule(probe, 0, 0);
   const auto idleCode  = codeRowOfModule(idle, 0, 0);
   const auto probeHash = probeCode.codeHash;
   const auto idleHash  = idleCode.codeHash;
   Chain      chain{genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 0, idle)};
   chain.inBlock(
       [&](BlockContext& block)
       {
          for (const auto& account : member(vectors, "accounts").GetArray())
          {
             std::uint64_t flags = 0;
             for (const auto& flag : member(account, "flags").GetArray())
             {
                const auto name = text(flag);
                INFO(name);
                if (name == "isPrivileged")
                   flags |= CodeRow::isPrivileged;
                else if (name == "allowSubjectiveMode")
                   flags |= CodeRow::allowSubjectiveMode;
                else if (name == "allowCallbackMode")
                   flags |= CodeRow::allowCallbackMode;
                else
                   FAIL("a flag this test does not know");
             }
             const auto code = text(member(account, "code"));
             INFO(code);
             REQUIRE((code == "probe" || code == "idle"));
             chain.giveCode(block, AccountNumber{number(member(account, "number"))}, flags,
                            code == "probe" ? probeCode : idleCode);
          }
       });
   chain.putServicesLimit(member(vectors, "maxServicesPerTransaction").GetUint());

   std::size_t answered = 0, refused = 0;
   for (const auto& item : member(vectors, "cases").GetArray())
   {
      const auto name = text(member(item, "name"));
      INFO(name);
      const AccountNumber root{number(member(item, "root"))};
      const auto&         calls = member(item, "calls");
      // The service that asks: the root, or the service of the root's
      // last call, whose answer the root hands on
      std::uint64_t method = probeAsks;
      if (!member(item, "rootAsks").GetBool())
      {
         REQUIRE(calls.Size() > 0);
         const auto& last = calls[calls.Size() - 1];
         REQUIRE(last.HasMember("asks"));
         REQUIRE(last["asks"].GetBool());
         method = probeHandsOn;
      }
      const auto ended =
          chain.act(DbMode::transaction(), Action{.sender  = root,
                                                  .service = root,
                                                  .method  = MethodNumber{method},
                                                  .rawData = script(calls, idleHash)});
      if (item.HasMember("answer"))
      {
         ++answered;
         INFO("failed with: " << ended.error.value_or("(nothing: it ended)"));
         CHECK(!ended.error);
         if (!ended.error)
            CHECK(hex(toldTheProbe(ended.returned)) == text(item["answer"]));
      }
      else
      {
         ++refused;
         CHECK(ended.error == text(member(item, "refused")));
      }
   }
   CHECK(answered == 12);
   CHECK(refused == 2);

   // The two texts. Code named by its hash has no flag: the probe's code
   // as the code of a claim. An index service: the first case's root,
   // which has the privilege.
   const auto& texts = member(vectors, "texts");
   {
      INFO("code named by its hash");
      const auto ended =
          chain.act(DbMode::verify(), actionByHash(probeHash, MethodNumber{probeAsks}, {}));
      CHECK(ended.error == text(member(texts, "noPrivilege")));
   }
   {
      INFO("an index service");
      const AccountNumber privileged{number(member(member(vectors, "cases")[0], "root"))};
      const auto          ended = chain.act(DbMode::index(1), Action{.sender  = privileged,
                                                                     .service = privileged,
                                                                     .method = MethodNumber{probeAsks},
                                                                     .rawData = {}});
      CHECK(ended.error == text(member(texts, "indexService")));
   }
}

// The twin of the Rust node's test
// a_privileged_service_is_told_the_names_its_execution_has_called
// (rust/node/psinode-native/tests/native_functions.rs): A SERVICE WITH THE
// PRIVILEGE IS TOLD THE NAMES ITS EXECUTION HAS CALLED SO FAR. The
// accounts the execution has counted in its own run mode, each once, the
// lowest number first. Not what was called in another run mode, and not
// the code a service asked by its hash. An execution starts with none of
// the names of the one before. No other code is told: a service without
// the privilege, code named by its hash (which has no flag, whose code it
// is), an index service.
//
// And of a service's call in the run mode `verify`
// (doc/consensus/claims-build.md, 3.5), which this test makes on the way:
// the service that asked goes on after it with its own instance as it
// was; a refusal of the node inside the asked code ends the run of the
// service that asked; code that is itself verify code may not ask.
TEST_CASE("A privileged service is told the names its execution has called", "[called-services]")
{
   REQUIRE(registered);
   const std::string refused   = "getCalledServices requires privileges";
   const auto        probe     = psizam::read_wasm(PSIBASE_PSIZAM_CALLED_SERVICES_PROBE_WASM);
   const auto        idle      = psizam::read_wasm(PSIBASE_PSIZAM_IDLE_SERVICE_WASM);
   const auto        probeCode = codeRowOfModule(probe, 0, 0);
   const auto        idleCode  = codeRowOfModule(idle, 0, 0);
   Chain chain{genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 0, idle)};
   // The probe with the privilege and without it. Three accounts that do
   // nothing when called: `twice` is below `low` as a number and above it
   // byte by byte (ff 00 against 00 01). One that may be called in the
   // other run mode.
   const AccountNumber privileged{0x1'0000'0000}, plain{0x2'0000'0000};
   const AccountNumber high{0xff00'0000'0000'0001}, low{0x0100}, twice{0x00ff};
   const AccountNumber otherMode{0x0300};
   chain.inBlock(
       [&](BlockContext& block)
       {
          chain.giveCode(block, privileged, CodeRow::isPrivileged, probeCode);
          chain.giveCode(block, plain, 0, probeCode);
          for (auto account : {high, low, twice})
             chain.giveCode(block, account, 0, idleCode);
          chain.giveCode(block, otherMode, CodeRow::allowSubjectiveMode, idleCode);
       });
   auto bytesOf = [](const Checksum256& hash) {
      return std::vector<char>{hash.begin(), hash.end()};
   };
   auto join = [](std::initializer_list<std::vector<char>> parts)
   {
      std::vector<char> all;
      for (const auto& part : parts)
         all.insert(all.end(), part.begin(), part.end());
      return all;
   };
   auto probeAsksAs = [](AccountNumber service, std::vector<char> script)
   {
      return Action{.sender  = service,
                    .service = service,
                    .method  = MethodNumber{probeAsks},
                    .rawData = std::move(script)};
   };
   auto namesIn = [](const std::vector<char>& told)
   {
      REQUIRE(told.size() % 8 == 0);
      std::vector<std::uint64_t> names(told.size() / 8);
      if (!told.empty())
         std::memcpy(names.data(), told.data(), told.size());
      return names;
   };
   {
      // Two executions of one context
      BlockContext block{chain.system, chain.database.getHead(), chain.writer, true};
      block.start();
      SignedTransaction  none;
      TransactionTrace   trace;
      TransactionContext context{block, none, trace, DbMode::transaction()};
      auto               session = block.db.startWrite(chain.writer);
      auto               told    = [&](std::vector<char> script)
      {
         ActionTrace atrace;
         context.execNonTrxAction(0, probeAsksAs(privileged, std::move(script)), atrace);
         return namesIn(toldTheProbe(atrace.rawRetval));
      };
      // The probe calls a high number, a low one, itself, one twice, one
      // in the RPC run mode and one code by its hash, and asks
      const auto script =
          join({probeCall(high.value, 0, 0, {}), probeCall(low.value, 0, 0, {}),
                probeCall(privileged.value, 0, 0, {}), probeCall(twice.value, 0, 0, {}),
                probeCall(twice.value, 0, 0, {}), probeCall(otherMode.value, 0, 1, {}),
                probeCall(0, 0, runModeVerify, bytesOf(idleCode.codeHash))});
      CHECK(told(script) ==
            std::vector<std::uint64_t>{twice.value, low.value, privileged.value, high.value});
      // The next execution has called itself and no more
      CHECK(told({}) == std::vector<std::uint64_t>{privileged.value});
   }
   // A service without the privilege
   CHECK(chain.act(DbMode::transaction(), probeAsksAs(plain, {})).error == refused);
   // Code named by its hash has no flag, whose code it is: the code of a
   // claim, and code that a service with the privilege asks. (The second
   // is the node's refusal inside the asked code: it ends the run of the
   // service that asked, and is no answer to it.)
   const auto byHash = bytesOf(probeCode.codeHash);
   CHECK(chain.act(DbMode::verify(), actionByHash(probeCode.codeHash, MethodNumber{probeAsks}, {}))
             .error == refused);
   CHECK(chain
             .act(DbMode::transaction(),
                  probeAsksAs(privileged, probeCall(0, probeAsks, runModeVerify, byHash)))
             .error == refused);
   // An index service, which is refused every call but its own
   CHECK(chain.act(DbMode::index(1), probeAsksAs(privileged, {})).error ==
         std::string{"an index service cannot call getCalledServices"});
   // Verify code of either kind calls verify code with no flag: the code
   // of a claim that asks with the flag value 3 is refused, and so is code
   // a service asked that asks in its turn.
   const std::string noChange = "Can only change run mode in a transaction";
   const auto        asksIdle = probeCall(0, 0, runModeVerify, bytesOf(idleCode.codeHash));
   CHECK(chain
             .act(DbMode::verify(),
                  actionByHash(probeCode.codeHash, MethodNumber{probeRuns}, asksIdle))
             .error == noChange);
   CHECK(chain
             .act(DbMode::transaction(),
                  probeAsksAs(privileged,
                              probeCall(0, probeRuns, runModeVerify, join({byHash, asksIdle}))))
             .error == noChange);
   // Code no row holds cannot be asked: the node's refusal, which ends the
   // run of the service that asked
   {
      Checksum256 unknown;
      unknown.fill(0x5a);
      CHECK(chain
                .act(DbMode::transaction(),
                     probeAsksAs(privileged, probeCall(0, 0, runModeVerify, bytesOf(unknown))))
                .error.has_value());
   }
}

namespace
{
   // The idle service with a memory that begins with `pages` pages, and
   // the same module in every other byte. Its memory section is one
   // memory, with no maximum, of one page (05 03 01 00 01); the sections
   // before it are stepped over by their sizes, each one byte in a module
   // this small.
   std::vector<std::uint8_t> idleOfPages(std::vector<std::uint8_t> module, std::uint8_t pages)
   {
      REQUIRE(pages < 0x80);
      std::size_t at = 8;
      while (at + 2 <= module.size() && module[at] != 5)
      {
         REQUIRE(module[at + 1] < 0x80);
         at += 2 + module[at + 1];
      }
      REQUIRE(at + 5 <= module.size());
      REQUIRE(std::vector<std::uint8_t>(module.begin() + at, module.begin() + at + 5) ==
              std::vector<std::uint8_t>{5, 3, 1, 0, 1});
      module[at + 4] = pages;
      return module;
   }
}  // namespace

// A SERVICE'S QUESTION RUNS UNDER THE LIMITS FOR PROOFS, AND WHERE A CHAIN
// WROTE NONE THEY ARE THE DEFAULT OF THEIR TABLE: 8 PAGES
// (doc/consensus/claims-build.md, 4.1, "The limits for proofs"; the Rust
// node's wasm_config_of, by which its exec_verify_call reads them). Code
// whose memory begins with a ninth page is not run for a service that
// asks on such a chain: the question ends as on a chain whose row says
// the same 8 pages, with the node's refusal, which ends the run of the
// service that asked. A chain's row is what holds where there is one:
// under a row of 9 pages that code is run, and code of 10 pages is not.
// The Rust node's test of the same, with the same words of the refusal:
// the_limits_for_proofs_allow_8_pages_where_a_chain_wrote_none
// (rust/node/psinode-native/tests/native_functions.rs), "THE CODE A
// SERVICE ASKS ABOUT".
//
// The refusal is of the question's limits and of nothing else of the
// code: the same code called with no flag runs, under the limits of
// transactions, and the question that follows ends as the one before.
TEST_CASE("A service's question is held to 8 pages where a chain wrote no limits for proofs",
          "[called-services][limits]")
{
   REQUIRE(registered);
   const auto probe     = psizam::read_wasm(PSIBASE_PSIZAM_CALLED_SERVICES_PROBE_WASM);
   const auto idle      = psizam::read_wasm(PSIBASE_PSIZAM_IDLE_SERVICE_WASM);
   const auto probeCode = codeRowOfModule(probe, 0, 0);
   // The service that asks, which has no privilege and needs none, and
   // the accounts whose code's memory begins with 8, 9 and 10 pages
   const AccountNumber asker{0x1'0000'0000};
   const auto          account = [](std::uint8_t pages) { return AccountNumber{0x0100u + pages}; };
   const auto          codeOf  = [&](std::uint8_t pages)
   { return codeRowOfModule(idleOfPages(idle, pages), 0, 0); };
   REQUIRE(codeOf(1).codeHash == codeRowOfModule(idle, 0, 0).codeHash);
   REQUIRE(codeOf(8).codeHash != codeOf(9).codeHash);
   const auto stored = [](Database& db)
   { return db.kvGet<WasmConfigRow>(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable)); };
   // A chain that holds them. Its limits for proofs: none, as a chain
   // that wrote none has none, or a row of that many pages, put by the
   // node's own hand
   const auto chainOf = [&](std::optional<std::uint32_t> maxPages)
   {
      auto chain = std::make_unique<Chain>(
          genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 0, idle));
      chain->inBlock(
          [&](BlockContext& block)
          {
             chain->giveCode(block, asker, 0, probeCode);
             for (std::uint8_t pages : {8, 9, 10})
                chain->giveCode(block, account(pages), 0, codeOf(pages));
             REQUIRE(!stored(block.db));
             if (maxPages)
             {
                auto limits                = WasmConfigRow::defaultFor(proofWasmConfigTable);
                limits.vmOptions.max_pages = *maxPages;
                block.db.kvPut(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable), limits);
             }
          });
      // (what the head holds, after the block)
      BlockContext head{chain->system, chain->database.getHead(), chain->writer, true};
      const auto   row = stored(head.db);
      REQUIRE(row.has_value() == maxPages.has_value());
      if (row)
         REQUIRE(row->vmOptions.max_pages == *maxPages);
      return chain;
   };
   // What the run of the service that asks ends with: the words it
   // failed with, or that it ended
   const std::string answered = "(it ended)";
   const auto        runs     = [&](Chain& chain, std::vector<char> script)
   {
      return chain
          .act(DbMode::transaction(), Action{.sender  = asker,
                                             .service = asker,
                                             .method  = MethodNumber{probeRuns},
                                             .rawData = std::move(script)})
          .error.value_or(answered);
   };
   // ... when it asks the code of that many pages by its hash ...
   const auto asks = [&](Chain& chain, std::uint8_t pages)
   {
      const auto hash = codeOf(pages).codeHash;
      return runs(chain, probeCall(0, 0, runModeVerify,
                                   {reinterpret_cast<const char*>(hash.data()), hash.size()}));
   };
   // ... and when it calls the account of that code with no flag
   const auto calls = [&](Chain& chain, std::uint8_t pages)
   { return runs(chain, probeCall(account(pages).value, 0, 0, {})); };
   const auto over = [](std::uint32_t pages, std::uint32_t limit)
   {
      return "native WASM exceeds max_pages: " + std::to_string(pages) + " is more than " +
             std::to_string(limit);
   };

   {
      INFO("a chain that wrote no limits for proofs");
      const auto chain = chainOf(std::nullopt);
      CHECK(asks(*chain, 8) == answered);
      CHECK(asks(*chain, 9) == over(9, 8));
      CHECK(asks(*chain, 10) == over(10, 8));
      // The code itself runs, under the limits of transactions, and the
      // question after that run ends as the one before it
      CHECK(calls(*chain, 9) == answered);
      CHECK(asks(*chain, 9) == over(9, 8));
      CHECK(asks(*chain, 8) == answered);
   }
   {
      INFO("a chain whose row says the 8 pages");
      const auto chain = chainOf(8);
      CHECK(asks(*chain, 8) == answered);
      CHECK(asks(*chain, 9) == over(9, 8));
      CHECK(calls(*chain, 9) == answered);
      CHECK(asks(*chain, 9) == over(9, 8));
   }
   {
      INFO("a chain whose row says 9 pages");
      const auto chain = chainOf(9);
      CHECK(asks(*chain, 9) == answered);
      CHECK(asks(*chain, 10) == over(10, 9));
      CHECK(calls(*chain, 10) == answered);
      CHECK(asks(*chain, 10) == over(10, 9));
   }
}

namespace
{
   // A script of the conformance service (rust/node/conformance), op by
   // op: the 8 bytes every script begins with, then the number of each
   // operation, 4 bytes, the least significant first. The three that make
   // the section calls take no argument.
   constexpr std::uint32_t opCheckoutSubjective = 22;
   constexpr std::uint32_t opCommitSubjective   = 23;
   constexpr std::uint32_t opAbortSubjective    = 24;
   std::vector<char>       conformanceScript(std::initializer_list<std::uint32_t> ops)
   {
      std::vector<char> made{'P', 'S', 'I', 'C', 'O', 'N', 'F', 2};
      for (const auto op : ops)
         put(made, op);
      return made;
   }
}  // namespace

// THE CODE A SERVICE ASKS IS REFUSED THE THREE SECTION CALLS
// (doc/consensus/claims-build.md, 3.2 and 3.5). Code a service asks with
// `call` and the flag value 3 is verify code, whoever asked: a caller with
// the privilege, in a transaction or in a node's own run, gives it nothing
// of its own. So checkoutSubjective, commitSubjective and abortSubjective
// are refused it as they are refused the run of a claim, in the same words
// and with the same cause, and the refusal is the node's: it ends the run
// of the service that asked.
//
// The Rust node's test of the same, which this follows in its three rows
// of those calls and in its three modes of the service that asks:
// the_code_a_service_asks_is_held_to_what_verify_code_may_ask
// (rust/node/psinode-native/tests/native_functions.rs). As there, the
// asked code is the conformance service's module, which runs the script it
// is handed, and it is admitted as verify code by limits for proofs of 512
// pages, put by the node's own hand.
//
// The refusal hangs on the mode of the question and on nothing else of the
// code: with no section call the same question is answered, and the same
// code called with no flag, under the account whose code it is, is told
// what any service is told of the three calls.
TEST_CASE("The code a service asks is refused the three section calls",
          "[called-services][sections]")
{
   REQUIRE(registered);
   const std::string noSections  = "subjective sections are disabled during proof verification";
   const auto        probe       = psizam::read_wasm(PSIBASE_PSIZAM_CALLED_SERVICES_PROBE_WASM);
   const auto        idle        = psizam::read_wasm(PSIBASE_PSIZAM_IDLE_SERVICE_WASM);
   const auto        conformance = psizam::read_wasm(PSIBASE_CONFORMANCE_WASM);
   const auto        probeCode   = codeRowOfModule(probe, 0, 0);
   const auto        askedCode   = codeRowOfModule(conformance, 0, 1);
   Chain chain{genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 0, idle)};
   // The service that asks, which has the privilege, and the account whose
   // code the asked code also is
   const AccountNumber asker{0x1'0000'0000}, holder{0x0100};
   chain.inBlock(
       [&](BlockContext& block)
       {
          chain.giveCode(block, asker, CodeRow::isPrivileged, probeCode);
          chain.giveCode(block, holder, 0, askedCode);
          auto limits                = WasmConfigRow::defaultFor(proofWasmConfigTable);
          limits.vmOptions.max_pages = 512;
          block.db.kvPut(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable), limits);
       });
   // What the run of the service that asks ends with, in this mode: that
   // it ended, or the words it failed with and the node's cause for them
   const std::string answered = "(it ended)";
   const auto        said     = [](const std::string& words, Cause cause)
   { return words + " (cause " + std::to_string(static_cast<std::uint32_t>(cause)) + ")"; };
   const auto runs = [&](DbMode mode, std::vector<char> script) -> std::string
   {
      BlockContext block{chain.system, chain.database.getHead(), chain.writer, true};
      block.start();
      SignedTransaction  none;
      TransactionTrace   trace;
      TransactionContext context{block, none, trace, mode};
      auto               session = block.db.startWrite(chain.writer);
      ActionTrace        atrace;
      try
      {
         context.execNonTrxAction(0,
                                  Action{.sender  = asker,
                                         .service = asker,
                                         .method  = MethodNumber{probeRuns},
                                         .rawData = std::move(script)},
                                  atrace);
         return answered;
      }
      catch (const Failure& failure)
      {
         return said(failure.what(), failure.cause);
      }
      catch (const std::exception& e)
      {
         return std::string{e.what()} + " (no cause)";
      }
   };
   const auto run = MethodNumber{"run"}.value;
   // ... when it asks the code by its hash to run these operations ...
   const auto asks = [&](DbMode mode, std::initializer_list<std::uint32_t> ops)
   {
      std::vector<char> data{askedCode.codeHash.begin(), askedCode.codeHash.end()};
      const auto        inner = conformanceScript(ops);
      data.insert(data.end(), inner.begin(), inner.end());
      return runs(mode, probeCall(0, run, runModeVerify, data));
   };
   // ... and when it calls the account of that code with no flag
   const auto calls = [&](DbMode mode, std::initializer_list<std::uint32_t> ops)
   { return runs(mode, probeCall(holder.value, run, 0, conformanceScript(ops))); };

   const auto refused = said(noSections, Cause::refused);
   struct Mode
   {
      const char* name;
      DbMode      mode;
   };
   for (const auto& [name, mode] :
        {Mode{"a transaction", DbMode::transaction()}, Mode{"a query", DbMode::rpc()},
         Mode{"a callback", DbMode::callback()}})
   {
      INFO("the service that asks runs in " << name);
      CHECK(asks(mode, {opCheckoutSubjective}) == refused);
      CHECK(asks(mode, {opCommitSubjective}) == refused);
      CHECK(asks(mode, {opAbortSubjective}) == refused);
      // (and the asked code is run at all: with no section call the
      // question is answered)
      CHECK(asks(mode, {}) == answered);
   }
   // The same code under its account, called with no flag in a
   // transaction: what any service is told
   CHECK(calls(DbMode::transaction(), {}) == answered);
   CHECK(calls(DbMode::transaction(), {opCheckoutSubjective}) == answered);
   CHECK(calls(DbMode::transaction(), {opCommitSubjective}) ==
         said("commitSubjective requires checkoutSubjective", Cause::refused));
   CHECK(calls(DbMode::transaction(), {opAbortSubjective}) ==
         said("abortSubjective requires checkoutSubjective", Cause::refused));
   // ... and the question after those calls ends as the ones before
   CHECK(asks(DbMode::transaction(), {opCheckoutSubjective}) == refused);
}
