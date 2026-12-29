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
//
// Where the C++ answer differs from the file, the C++ is wrong.

#include <catch2/catch_all.hpp>

#include <rapidjson/document.h>
#include <psibase/BlockContext.hpp>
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
