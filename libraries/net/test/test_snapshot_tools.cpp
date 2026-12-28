// The snapshot tools (programs/snapshot: `psibase create-snapshot` and
// `psibase load-snapshot`) on the directory of a node, with what names the
// state delta of the snapshot's head (doc/consensus/state-deltas.md,
// section 6a, rules 7, 9 and 10).
//
// A state does not hold what names the delta of its head. The producers
// sign it as a member of the state's checksum (headDelta), a node keeps it
// in the block's entry in its fork database, and a snapshot file carries
// it in its footer. So the tool that writes a file reads it from the
// entry, and the tool that loads one writes it to the entry of the head.
//
// The chain is made in this process: one producer with a key, in a
// database directory that stays. A block has a snapshot scheduled, the
// node signs the checksum of its state, and the node is stopped. The
// tools are then run on the directory as `psibase` runs them: wasm
// programs in a psitest process.
//
// One case is of a chain whose producer has no key: its state signature is
// the empty one and no other (doc/consensus/header-v2.md, L4), by the
// cases of doc/consensus/vectors/claim-without-service.json.
//
// The last two cases are of a chain of four BFT producers, each with a key
// of its own, whose producers change once more after the chain has
// started. One is of the count of the producers that signed a state
// against the threshold (psibase/SnapshotThreshold.hpp: two of four), in
// the tool that writes a file and in the tool that loads one. The other is
// of the headers of the second change in the tool that loads a file
// (programs/snapshot/LightValidator.hpp; header-v2.md, L5 and L6).
//
// The tools are built by the wasm part of the build
// (share/psibase/wasm/psibase-*-snapshot.wasm under the build directory),
// like the services this program's chains run.

#include <psibase/KvMerkle.hpp>
#include <psibase/OpenSSLProver.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/SnapshotOwnRows.hpp>
#include <psibase/bft.hpp>
#include <psibase/cft.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/verifier.hpp>

#include <psio/to_hex.hpp>

#include <boost/asio/io_context.hpp>

#include <rapidjson/document.h>

#include <catch2/catch_all.hpp>

#include <sys/wait.h>
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <sstream>
#include <string>
#include <string_view>
#include <vector>

#include "test_util.hpp"

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;
   using bft_node = node<null_link, mock_routing, bft_consensus, ForkDb>;

   const storage::database_config sizes{1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27};

   // The database of a directory, for a node of this process. (The
   // directory stays when the node is gone.)
   TempDatabase databaseIn(const std::filesystem::path& dir)
   {
      TempDatabase result;
      result.sharedState = std::make_shared<SharedState>(SharedDatabase{dir, sizes}, WasmCache{16});
      return result;
   }

   // What the stopped node left of a snapshot
   struct Made
   {
      Checksum256                           id;
      BlockNum                              num = 0;
      snapshot::StateChecksum               checksum;
      std::vector<snapshot::StateSignature> signatures;
      // the head when the node stopped
      BlockNum head = 0;
   };

   // A chain of one producer, with `key` or without a key, in `dir`. One
   // block has a snapshot scheduled; the chain goes on after it, and the
   // node is stopped. `inBlock` is given that block while it is built.
   Made makeChain(const std::filesystem::path&              dir,
                  const std::shared_ptr<OpenSSLProver>&     key,
                  bool                                      deltas,
                  const std::function<void(BlockContext&)>& inBlock = {})
   {
      Made                    result;
      boost::asio::io_context ctx;
      auto                    prover = std::make_shared<CompoundProver>();
      if (key)
         prover->add(key);
      const Claim claim = key ? claimOf(key->key()) : Claim{};
      {
         TestNode<cft_node> a{ctx,
                              AccountNumber{"a"},
                              prover,
                              databaseIn(dir),
                              std::filesystem::path{},
                              [&](cft_node& node) { node.chain().stateDeltas = deltas; }};
         auto&              chain = a.node.chain();
         boot(a.node, ConsensusData{CftConsensus{{Producer{AccountNumber{"a"}, claim}}}}, !!key);
         runFor(ctx, 5s);
         REQUIRE(chain.commit_index() >= 3);
         // The block being built has a snapshot scheduled. (On a chain of
         // psibase's services `transact` writes this row; the test's
         // `transact` has no action for it.)
         {
            auto* block = chain.getBlockContext();
            REQUIRE(block != nullptr);
            result.num = block->current.header.blockNum;
            ScheduledSnapshotRow row{result.num};
            block->db.kvPut(ScheduledSnapshotRow::db, row.key(), row);
            if (inBlock)
               inBlock(*block);
         }
         // Until the node has signed the checksum of that block's state
         bool signed_ = false;
         for (int i = 0; i < 100 && !signed_; ++i)
         {
            runFor(ctx, 100ms);
            if (chain.commit_index() < result.num)
               continue;
            result.id = chain.get_block_id(result.num);
            auto row  = chain.get_snapshot_info(result.id);
            signed_   = row.state && !row.state->signatures.empty();
            if (signed_)
            {
               result.checksum   = row.state->state;
               result.signatures = row.state->signatures;
            }
         }
         REQUIRE(signed_);
         REQUIRE(result.signatures.size() == 1);
         CHECK(result.signatures[0].account == AccountNumber{"a"});
         CHECK(result.signatures[0].claim == claim);
         // (a producer without a key signs with the empty signature)
         CHECK(result.signatures[0].rawData.empty() == !key);
         CHECK(result.checksum.headDelta.has_value() == deltas);
         // The snapshot is not of the head: the chain goes on
         const auto at = chain.commit_index();
         runFor(ctx, 5s);
         REQUIRE(chain.commit_index() >= at + 3);
         result.head = chain.get_head_state()->blockNum();
         a.node._record_timer.cancel();
         ctx.restart();
         ctx.poll();
         ctx.restart();
      }
      return result;
   }

   std::string psitestExecutable()
   {
      if (const char* exe = std::getenv("PSITEST_EXECUTABLE"))
         return exe;
      return PSIBASE_PSITEST_EXECUTABLE;
   }

   struct Ran
   {
      int         status;
      std::string said;
   };

   // A program (wasm, or wasm as text) in a psitest process. Its exit
   // status and what it wrote (both streams).
   Ran program(const std::filesystem::path&    scratch,
               const std::filesystem::path&    wasm,
               const std::vector<std::string>& args)
   {
      static int runs = 0;
      const auto err  = scratch / ("run-" + std::to_string(++runs) + ".said");
      REQUIRE(std::filesystem::exists(wasm));
      std::string command = "env -u PSITEST_TIMEOUT -u PSITEST_DEBUG_MODULE '" +
                            psitestExecutable() + "' '" + wasm.string() + "'";
      for (const auto& arg : args)
         command += " '" + arg + "'";
      command += " < /dev/null > '" + err.string() + "' 2>&1";
      const int         result = std::system(command.c_str());
      std::ifstream     in{err, std::ios::binary};
      std::stringstream said;
      said << in.rdbuf();
      return {WIFEXITED(result) ? WEXITSTATUS(result) : -1, said.str()};
   }

   // `psibase NAME ARGS...`: the tool's wasm
   Ran tool(const std::filesystem::path&    scratch,
            std::string_view                name,
            const std::vector<std::string>& args)
   {
      return program(scratch,
                     std::filesystem::path{PSIBASE_SNAPSHOT_TOOLS_DIR} /
                         ("psibase-" + std::string{name} + ".wasm"),
                     args);
   }

   // A program for the tester, as text. It asks that `place` be left as it
   // is found if the program fails (or does not ask), opens a chain there,
   // which makes the database, and ends as `end` says.
   std::string placeModule(const std::filesystem::path& place, bool asks, std::string_view end)
   {
      static const char digits[] = "0123456789abcdef";
      const std::string path     = place.string();
      std::string       data;
      for (unsigned char c : path)
      {
         data += '\\';
         data += digits[c >> 4];
         data += digits[c & 15];
      }
      const auto  len = std::to_string(path.size());
      std::string wat = R"((module
  (import "psibase" "removeOnFailure" (func $undo (param i32 i32)))
  (import "psibase" "openChain" (func $open (param i32 i32 i32 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 1)
  ;; TesterDatabaseConfig: four sizes of 2^27
  (data (i32.const 512) "\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00")
)";
      wat += "  (data (i32.const 1024) \"" + data + "\")\n  (func (export \"_start\")\n";
      if (asks)
         wat += "    (call $undo (i32.const 1024) (i32.const " + len + "))\n";
      // (oflags: creat; rights: read and write)
      wat += "    (drop (call $open (i32.const 1024) (i32.const " + len +
             ") (i32.const 1) (i64.const 66) (i32.const 512)))\n";
      wat += "    " + std::string{end} + "))\n";
      return wat;
   }

   std::vector<char> bytesOf(const std::filesystem::path& file)
   {
      std::ifstream in{file, std::ios::binary};
      return {std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }

   // The tester opens a directory for writing with a session of the local
   // services: on a new directory it first installs the package XDefault
   // of the installation, and then calls x-http, which calls x-admin
   // and x-peers, which open their tables through x-db. A build tree has
   // the services and may not have the packages (they need the user
   // interfaces), so the directory a file is loaded into gets these four
   // here, as the rows the tester itself writes. A directory with
   // any local service is left to its owner by the tester, so the tool
   // runs the same with and without the packages.
   void withLocalServices(const std::filesystem::path& dir)
   {
      SharedDatabase database{dir, sizes};
      auto           writer = database.createWriter();
      for (auto [account, file] :
           {std::pair{"x-http", "XHttp.wasm"}, std::pair{"x-admin", "XAdmin.wasm"},
            std::pair{"x-peers", "XPeers.wasm"}, std::pair{"x-db", "XDb.wasm"}})
      {
         REQUIRE(std::filesystem::exists(file));
         // (the module is stored as code: in a stream, with its length)
         const auto codeByHashRow = codeRowOfModule(bytesOf(file), 0, 0);
         CodeRow    codeRow{
                .codeNum  = AccountNumber{account},
                .flags    = CodeRow::isPrivileged,
                .codeHash = codeByHashRow.codeHash,
         };
         database.kvPutSubjective(*writer, DbId::nativeSubjective, psio::to_key(codeRow.key()),
                                  psio::to_pssz(codeRow));
         database.kvPutSubjective(*writer, DbId::nativeSubjective,
                                  psio::to_key(codeByHashRow.key()), psio::to_pssz(codeByHashRow));
      }
   }

   // `psibase load-snapshot TARGET FILE`
   Ran load(const std::filesystem::path& scratch,
            const std::filesystem::path& target,
            const std::string&           file)
   {
      withLocalServices(target);
      return tool(scratch, "load-snapshot", {target.string(), file});
   }

   void write(const std::filesystem::path& file, const std::vector<char>& bytes)
   {
      std::ofstream out{file, std::ios::binary | std::ios::trunc};
      out.write(bytes.data(), bytes.size());
      REQUIRE(out.good());
   }

   // A snapshot file: the header (8 bytes), then rows, each the number of
   // its database, the size of its key, the key, the size of its value,
   // the value (numbers: u32, little-endian). The footer's rows are the
   // last ones, under the number ffffffff.
   struct FileRow
   {
      std::uint32_t     db;
      std::vector<char> key;
      std::vector<char> value;
      // where the row begins in the file
      std::size_t at;
   };

   std::uint32_t le32(const std::vector<char>& bytes, std::size_t at)
   {
      REQUIRE(at + 4 <= bytes.size());
      std::uint32_t value;
      std::memcpy(&value, bytes.data() + at, 4);
      return value;
   }

   void putLe32(std::vector<char>& out, std::uint32_t value)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(value >> (8 * i)));
   }

   std::vector<FileRow> rowsOf(const std::vector<char>& file)
   {
      std::vector<FileRow> result;
      std::size_t          at = 8;
      while (at < file.size())
      {
         FileRow row{.db = le32(file, at), .at = at};
         auto    keySize = le32(file, at + 4);
         REQUIRE(at + 8 + keySize <= file.size());
         row.key.assign(file.begin() + at + 8, file.begin() + at + 8 + keySize);
         at += 8 + keySize;
         auto valueSize = le32(file, at);
         REQUIRE(at + 4 + valueSize <= file.size());
         row.value.assign(file.begin() + at + 4, file.begin() + at + 4 + valueSize);
         at += 4 + valueSize;
         result.push_back(std::move(row));
      }
      return result;
   }

   struct Footer
   {
      std::optional<std::vector<char>>       checksumBytes;
      std::optional<snapshot::StateChecksum> checksum;
      std::vector<snapshot::StateSignature>  signatures;
      // where the footer begins in the file
      std::size_t at = 0;
   };

   Footer footerOf(const std::vector<char>& file)
   {
      Footer result;
      result.at = file.size();
      for (const auto& row : rowsOf(file))
      {
         if (row.db != snapshot::SnapshotFooter::id)
            continue;
         result.at = std::min(result.at, row.at);
         if (std::ranges::equal(row.key, snapshot::StateChecksum{}.key()))
         {
            result.checksumBytes = row.value;
            result.checksum      = psio::from_pssz<snapshot::StateChecksum>(row.value);
         }
         else
            result.signatures.push_back(psio::from_pssz<snapshot::StateSignature>(row.value));
      }
      return result;
   }

   // The file with another footer
   std::vector<char> withFooter(const std::vector<char>&                      file,
                                const std::optional<snapshot::StateChecksum>& checksum,
                                const std::vector<snapshot::StateSignature>&  signatures)
   {
      auto              old = footerOf(file);
      std::vector<char> result{file.begin(), file.begin() + old.at};
      auto              put = [&](std::span<const char> key, const std::vector<char>& value)
      {
         putLe32(result, snapshot::SnapshotFooter::id);
         putLe32(result, key.size());
         result.insert(result.end(), key.begin(), key.end());
         putLe32(result, value.size());
         result.insert(result.end(), value.begin(), value.end());
      };
      if (checksum)
         put(checksum->key(), psio::to_pssz(*checksum));
      for (const auto& signature : signatures)
         put(signature.key(), psio::to_pssz(signature));
      return result;
   }

   // What the entry of `id` in the fork database of a stopped directory
   // has as the reference of the block's delta
   std::optional<StateDeltaRef> storedReference(const std::filesystem::path& dir,
                                                const Checksum256&           id)
   {
      SharedDatabase database{dir, sizes, storage::open_mode::read_only};
      auto           writer = database.createWriter();
      return database.getDeltaRef(*writer, id);
   }

   std::string hexOf(const Checksum256& id)
   {
      return psio::to_hex(id.begin(), id.end());
   }

   // The names of what is in a directory, in order
   std::vector<std::string> entriesOf(const std::filesystem::path& dir)
   {
      std::vector<std::string> result;
      for (const auto& entry : std::filesystem::directory_iterator{dir})
         result.push_back(entry.path().filename().string());
      std::sort(result.begin(), result.end());
      return result;
   }

   // Whether the directory's database has the code row of a local service
   bool hasLocalService(const std::filesystem::path& dir, std::string_view account)
   {
      SharedDatabase database{dir, sizes, storage::open_mode::read_only};
      auto           writer = database.createWriter();
      CodeRow        row{.codeNum = AccountNumber{account}};
      return database.kvGetSubjective(*writer, DbId::nativeSubjective, psio::to_key(row.key()))
          .has_value();
   }

   // The four producers of the BFT chain
   constexpr std::string_view four[] = {"a", "b", "c", "d"};

   std::vector<std::shared_ptr<OpenSSLProver>> keysOfFour()
   {
      std::vector<std::shared_ptr<OpenSSLProver>> result;
      for (std::size_t i = 0; i < std::size(four); ++i)
         result.push_back(std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1)));
      return result;
   }

   // A chain of four BFT producers, each with its key. The database of `a`
   // is in `dir`; the others' are temporary. When the chain runs, the
   // producers are given the reverse order: a second change of consensus,
   // of the producers alone. When that has ended, the four sign the
   // checksum of the state of one block, the chain goes on and the nodes
   // are stopped. What `a` left of the snapshot.
   Made makeChainOfFour(const std::filesystem::path&                       dir,
                        const std::vector<std::shared_ptr<OpenSSLProver>>& keys)
   {
      Made                    result;
      boost::asio::io_context ctx;
      {
         NodeSet<bft_node>     nodes{ctx};
         std::vector<Producer> first;
         for (std::size_t i = 0; i < std::size(four); ++i)
         {
            auto prover = std::make_shared<CompoundProver>();
            prover->add(keys[i]);
            nodes.nodes.push_back(std::make_unique<TestNode<bft_node>>(
                ctx, AccountNumber{four[i]}, prover, i == 0 ? databaseIn(dir) : TempDatabase{},
                std::filesystem::path{}, [](bft_node& node) { node.chain().stateDeltas = true; }));
            first.push_back(Producer{AccountNumber{four[i]}, claimOf(keys[i]->key())});
         }
         nodes.connect_all();
         boot(nodes[0], ConsensusData{BftConsensus{first}}, true);
         runFor(ctx, 15s);
         auto& chain = nodes[0].chain();
         REQUIRE(chain.commit_index() >= 3);
         // The second change
         auto second = first;
         std::ranges::reverse(second);
         const ConsensusData next{BftConsensus{second}};
         {
            auto* block = nodes.getBlockContext();
            REQUIRE(block != nullptr);
            setProducers(block, next);
         }
         bool ended = false;
         for (int i = 0; i < 600 && !ended; ++i)
         {
            runFor(ctx, 100ms);
            ended = std::ranges::all_of(nodes.nodes,
                                        [&](auto& n)
                                        {
                                           const auto* head = n->node.chain().get_head_state();
                                           return !head->nextProducers &&
                                                  head->producers->consensus.data == next;
                                        });
         }
         REQUIRE(ended);
         // The state of one block is signed by the four, as a node does it
         // for a block that has a snapshot scheduled (blocknet's onCommit
         // and its StateChecksumMessage): each producer's node computes
         // the checksum of the state and signs it, and `a` takes the
         // others' signatures as they come. (A scheduled snapshot is a
         // row of the state, which `transact` writes on a chain of
         // psibase's services. The test's `transact` has no action for
         // it, and a row put into the block one node builds is not in
         // the state of the others.) The block is an irreversible one
         // after the change, where the four are at the same block.
         runFor(ctx, 5s);
         bool agreed = false;
         for (int i = 0; i < 100 && !agreed; ++i)
         {
            runFor(ctx, 100ms);
            result.num = chain.commit_index();
            result.id  = chain.get_block_id(result.num);
            agreed     = std::ranges::all_of(nodes.nodes,
                                             [&](auto& n)
                                             {
                                            auto& other = n->node.chain();
                                            return other.commit_index() == result.num &&
                                                   other.get_block_id(result.num) == result.id &&
                                                   other.get_state(result.id) != nullptr;
                                             });
         }
         REQUIRE(agreed);
         std::vector<snapshot::StateSignature> signatures;
         for (std::size_t i = 0; i < std::size(four); ++i)
         {
            auto& signer = nodes[i].chain();
            auto* state  = signer.get_state(result.id);
            REQUIRE(state != nullptr);
            const auto checksum = signer.snapshot_builder(state)();
            if (i == 0)
               result.checksum = checksum;
            else
               REQUIRE(checksum == result.checksum);
            auto signature = signer.on_state_checksum(result.id, checksum, AccountNumber{four[i]});
            REQUIRE(signature.has_value());
            signatures.push_back(std::move(*signature));
         }
         for (std::size_t i = 1; i < std::size(four); ++i)
            CHECK(chain.on_state_signature(result.id, result.checksum, signatures[i]));
         {
            auto row = chain.get_snapshot_info(result.id);
            REQUIRE(row.state.has_value());
            REQUIRE(row.state->state == result.checksum);
            result.signatures = row.state->signatures;
         }
         REQUIRE(result.signatures.size() == std::size(four));
         CHECK(result.checksum.headDelta.has_value());
         // The snapshot is not of the head: the chain goes on
         const auto at = chain.commit_index();
         runFor(ctx, 10s);
         REQUIRE(chain.commit_index() >= at + 3);
         result.head = chain.get_head_state()->blockNum();
         for (auto& n : nodes.nodes)
            n->node._record_timer.cancel();
         ctx.restart();
         ctx.poll();
         ctx.restart();
      }
      return result;
   }

   // The headers of the blocks a snapshot file carries, in the file's
   // order: the rows of the block log
   std::vector<BlockHeader> headersOf(const std::vector<char>& file)
   {
      std::vector<BlockHeader> result;
      for (const auto& row : rowsOf(file))
         if (row.db == static_cast<std::uint32_t>(DbId::blockLog))
            result.push_back(psio::from_pssz<Block>(row.value).header);
      return result;
   }

   // The file with the header of block `num` changed, in its row of the
   // block log. The block has another id then: the file's row of the
   // block's data (database 65), if it has one, is under the key of the
   // new id and names it, unless `dataStays`. The blocks the file has
   // after it, as far as they follow one another, are made to build on
   // it (each has another id then too, and its data goes with it), unless
   // `linkStays`: then the next block names the id the block had. Every
   // other byte of the file as it is.
   std::vector<char> withHeader(const std::vector<char>&                 file,
                                BlockNum                                 num,
                                const std::function<void(BlockHeader&)>& change,
                                bool                                     dataStays = false,
                                bool                                     linkStays = false)
   {
      std::vector<char>          result{file.begin(), file.begin() + 8};
      int                        changed = 0;
      std::optional<Checksum256> was, is;
      // (the blocks after it that were made to build on it: the id each
      // had, the id it has)
      std::vector<std::pair<Checksum256, Checksum256>> moved;
      BlockNum                                         last = num;
      for (const auto& row : rowsOf(file))
      {
         auto key   = row.key;
         auto value = row.value;
         if (row.db == static_cast<std::uint32_t>(DbId::blockLog))
         {
            auto block = psio::from_pssz<Block>(row.value);
            if (block.header.blockNum == num)
            {
               was = BlockInfo{block.header}.blockId;
               change(block.header);
               is    = BlockInfo{block.header}.blockId;
               value = psio::to_pssz(block);
               ++changed;
            }
            else if (was && *was != *is && !linkStays && block.header.blockNum == last + 1 &&
                     block.header.previous == (moved.empty() ? *was : moved.back().first))
            {
               const auto had        = BlockInfo{block.header}.blockId;
               block.header.previous = moved.empty() ? *is : moved.back().second;
               moved.emplace_back(had, BlockInfo{block.header}.blockId);
               value = psio::to_pssz(block);
               last  = block.header.blockNum;
            }
         }
         else if (row.db == static_cast<std::uint32_t>(DbId::nativeSubjective) && was &&
                  *was != *is && !dataStays &&
                  std::ranges::equal(row.key, psio::to_key(blockDataKey(*was))))
         {
            auto data    = psio::from_pssz<BlockDataRow>(row.value);
            data.blockId = *is;
            const auto k = psio::to_key(blockDataKey(*is));
            key.assign(k.begin(), k.end());
            value = psio::to_pssz(data);
         }
         else if (row.db == static_cast<std::uint32_t>(DbId::nativeSubjective))
         {
            for (const auto& [had, has] : moved)
               if (std::ranges::equal(row.key, psio::to_key(blockDataKey(had))))
               {
                  auto data    = psio::from_pssz<BlockDataRow>(row.value);
                  data.blockId = has;
                  const auto k = psio::to_key(blockDataKey(has));
                  key.assign(k.begin(), k.end());
                  value = psio::to_pssz(data);
               }
         }
         putLe32(result, row.db);
         putLe32(result, key.size());
         result.insert(result.end(), key.begin(), key.end());
         putLe32(result, value.size());
         result.insert(result.end(), value.begin(), value.end());
      }
      REQUIRE(changed == 1);
      return result;
   }

   // The file with the data of the block `id` (its row of database 65)
   // replaced by `data`; a file that has no such row gets one, where the
   // key puts it among the rows of 65 (before the footer if it is the
   // last). Every other byte of the file as it is.
   std::vector<char> withData(const std::vector<char>& file,
                              const Checksum256&       id,
                              const std::vector<char>& data)
   {
      std::vector<char> result{file.begin(), file.begin() + 8};
      int               changed = 0;
      const auto        own     = static_cast<std::uint32_t>(DbId::nativeSubjective);
      const auto        k       = psio::to_key(blockDataKey(id));
      const auto        mine    = psio::to_pssz(BlockDataRow{id, data});
      auto put = [&](std::uint32_t db, std::span<const char> key, std::span<const char> value)
      {
         putLe32(result, db);
         putLe32(result, key.size());
         result.insert(result.end(), key.begin(), key.end());
         putLe32(result, value.size());
         result.insert(result.end(), value.begin(), value.end());
      };
      for (const auto& row : rowsOf(file))
      {
         if (row.db == own && std::ranges::equal(row.key, k))
         {
            put(row.db, row.key, mine);
            ++changed;
            continue;
         }
         if (!changed &&
             ((row.db == own && std::ranges::lexicographical_compare(k, row.key)) ||
              row.db == snapshot::SnapshotFooter::id))
         {
            put(own, k, mine);
            ++changed;
         }
         put(row.db, row.key, row.value);
      }
      REQUIRE(changed == 1);
      return result;
   }

   // `file` with the headers of the blocks `nums` added to its block
   // log, each where its number puts it, as `whole` (a file of the same
   // chain made with the block log) has them. Every other byte of the
   // file as it is.
   std::vector<char> withBlocksOf(const std::vector<char>&     file,
                                  const std::vector<char>&     whole,
                                  const std::vector<BlockNum>& nums)
   {
      const auto            log = static_cast<std::uint32_t>(DbId::blockLog);
      std::vector<FileRow>  add;
      for (const auto& row : rowsOf(whole))
         if (row.db == log)
         {
            const auto header = psio::from_pssz<Block>(row.value).header;
            if (std::ranges::find(nums, header.blockNum) != nums.end())
               add.push_back(FileRow{log, row.key, psio::to_pssz(Block{header}), 0});
         }
      REQUIRE(add.size() == nums.size());
      auto numOf = [](const FileRow& row)
      { return psio::from_pssz<Block>(row.value).header.blockNum; };
      std::vector<char> result{file.begin(), file.begin() + 8};
      auto              put = [&](const FileRow& row)
      {
         putLe32(result, row.db);
         putLe32(result, row.key.size());
         result.insert(result.end(), row.key.begin(), row.key.end());
         putLe32(result, row.value.size());
         result.insert(result.end(), row.value.begin(), row.value.end());
      };
      std::size_t next   = 0;
      bool        inLog  = false;
      bool        logged = false;
      for (const auto& row : rowsOf(file))
      {
         if (row.db == log)
         {
            inLog = logged = true;
            while (next < add.size() && numOf(add[next]) < numOf(row))
               put(add[next++]);
            REQUIRE((next == add.size() || numOf(add[next]) != numOf(row)));
         }
         else if (inLog)
         {
            inLog = false;
            while (next < add.size())
               put(add[next++]);
         }
         put(row);
      }
      REQUIRE(logged);
      REQUIRE(next == add.size());
      return result;
   }

   // `bytes` as a file is not loaded: into a directory of its own, which
   // has the local services before. The tool says `text`, and nothing is
   // left as a head there. What the tool said.
   std::string refused(const std::filesystem::path& scratch,
                       const std::string&           name,
                       const std::vector<char>&     bytes,
                       const std::string&           text)
   {
      using Catch::Matchers::ContainsSubstring;
      INFO(name);
      const auto target = scratch / name;
      const auto file   = (scratch / (name + ".snapshot")).string();
      write(file, bytes);
      withLocalServices(target);
      const auto before   = entriesOf(target);
      auto [status, said] = tool(scratch, "load-snapshot", {target.string(), file});
      INFO(said);
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring(text));
      CHECK(said.find("Snapshot successfully loaded") == std::string::npos);
      CHECK(entriesOf(target) == before);
      CHECK(hasLocalService(target, "x-http"));
      SharedDatabase database{target, sizes, storage::open_mode::read_only};
      CHECK(database.headBlockNum() == 0);
      return said;
   }

   // `bytes` as a file, loaded into a directory of its own
   Ran loaded(const std::filesystem::path& scratch,
              const std::string&           name,
              const std::vector<char>&     bytes)
   {
      const auto file = (scratch / (name + ".snapshot")).string();
      write(file, bytes);
      return load(scratch, scratch / name, file);
   }

   // The directory's row of the snapshot of block `id`, with these
   // signatures of its state
   void setSignatures(const std::filesystem::path&                 dir,
                      const Checksum256&                           id,
                      const std::vector<snapshot::StateSignature>& signatures)
   {
      SharedDatabase database{dir, sizes};
      auto           writer = database.createWriter();
      const auto     key    = psio::to_key(snapshotKey(id));
      auto           row    = database.kvGetSubjective(*writer, SnapshotRow::db, key);
      REQUIRE(row.has_value());
      auto snapshot = psio::from_pssz<SnapshotRow>(*row);
      REQUIRE(snapshot.state.has_value());
      snapshot.state->signatures = signatures;
      database.kvPutSubjective(*writer, SnapshotRow::db, key, psio::to_pssz(snapshot));
   }

   // The rows of a database, in key order
   using Rows = std::map<std::vector<char>, std::vector<char>>;

   std::vector<char> chars(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // The bytes of a key, as a list
   std::vector<char> keyBytes(const auto& key)
   {
      const auto bytes = psio::to_key(key);
      return {bytes.begin(), bytes.end()};
   }

   // The root a state checksum has for a database with these rows; 32
   // zero bytes for a database without a row
   Checksum256 rootOf(const Rows& rows)
   {
      KvMerkle merkle;
      for (const auto& [key, value] : rows)
         merkle.push(KvMerkle::Item{key, value});
      return std::move(merkle).root();
   }

   // The rows a database has in the head state of a stopped directory
   Rows headRows(const std::filesystem::path& dir, DbId id)
   {
      Rows              result;
      SharedDatabase    database{dir, sizes, storage::open_mode::read_only};
      Database          db{database, database.getHead()};
      auto              session = db.startRead();
      std::vector<char> from;
      while (auto found = db.kvGreaterEqualRaw(id, from, 0))
      {
         from.assign(found->key.begin(), found->key.end());
         result[from].assign(found->value.begin(), found->value.end());
         from.push_back(0);
      }
      return result;
   }

   // The block the head state of a stopped directory is the state of
   Checksum256 headOf(const std::filesystem::path& dir)
   {
      SharedDatabase database{dir, sizes, storage::open_mode::read_only};
      Database       db{database, database.getHead()};
      auto           session = db.startRead();
      auto           status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      REQUIRE(status->head.has_value());
      return status->head->blockId;
   }

   // The checksum of the head state of a stopped directory, with what
   // the directory has as the reference of the head's delta
   snapshot::StateChecksum headChecksum(const std::filesystem::path& dir)
   {
      const auto     id        = headOf(dir);
      const auto     reference = storedReference(dir, id);
      SharedDatabase database{dir, sizes, storage::open_mode::read_only};
      auto           result = BuildStateChecksum{database.getHead(), database}();
      result.headDelta      = reference;
      return result;
   }

   // One more row in a database of the head state of a stopped directory,
   // as the state of the same block (the reference of its delta stays)
   void putInHead(const std::filesystem::path& dir,
                  DbId                         id,
                  const std::vector<char>&     key,
                  const std::vector<char>&     value)
   {
      SharedDatabase database{dir, sizes};
      auto           writer = database.createWriter();
      Database       db{database, database.getHead()};
      auto           session = db.startWrite(writer);
      auto           status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      REQUIRE(status->head.has_value());
      db.kvPutRaw(id, key, value);
      auto revision = session.writeRevision(status->head->blockId);
      database.setHead(*writer, revision);
   }

   // A snapshot file of these rows, after the 8 bytes of the header of
   // `file`
   std::vector<char> fileOf(const std::vector<char>& file, const std::vector<FileRow>& rows)
   {
      std::vector<char> result{file.begin(), file.begin() + 8};
      for (const auto& row : rows)
      {
         putLe32(result, row.db);
         putLe32(result, row.key.size());
         result.insert(result.end(), row.key.begin(), row.key.end());
         putLe32(result, row.value.size());
         result.insert(result.end(), row.value.begin(), row.value.end());
      }
      return result;
   }
}  // namespace

// THE MARK OF THE CASES OF THIS FILE THAT ARE KNOWN TO FAIL (doc/consensus/cpp-follows.md, "Test
// cases marked as known to fail"). The tools run in the tester of the build. The Rust tester
// runs the code a claim names by its id; the C++ tools hand it a claim's 8 bytes as an account,
// and it answers "the claim names code this chain does not hold". The tester written in C++
// runs the account of that number, as the tools ask (by reading: no build with that tester has
// run these cases on this tree). So the cases fail in a build with the Rust tester alone, and
// the tag is there in such a build alone (PSIBASE_TESTER_IS_RUST, CMakeLists.txt): in a build
// with the other tester it would turn their pass into a failure. It goes by the build's
// tester, whatever PSITEST_EXECUTABLE names when the program is run.
#ifdef PSIBASE_TESTER_IS_RUST
#define KNOWN_TO_FAIL_ON_THE_RUST_TESTER "[!shouldfail]"
#else
#define KNOWN_TO_FAIL_ON_THE_RUST_TESTER ""
#endif

// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("the snapshot tools carry the reference of the head's delta",
          "[snapshot-tools]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto key  = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   const auto made = makeChain(dir.path / "a", key, true);
   INFO("the snapshot is of block " << made.num << ", the head is block " << made.head);
   REQUIRE(made.num >= 3);
   REQUIRE(made.head > made.num);
   REQUIRE(made.checksum.headDelta.has_value());
   REQUIRE(!made.checksum.eventsRoots.has_value());
   // The member is what the node kept of the block: the entry of the
   // block is still in the stopped directory, with the reference.
   CHECK(storedReference(dir.path / "a", made.id) == made.checksum.headDelta);

   // The file of the node's directory: its footer has the checksum the
   // producer signed, member for member and byte for byte (107 bytes:
   // section 6a, rule 5), under the producer's signature.
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes  = bytesOf(file);
   const auto footer = footerOf(bytes);
   REQUIRE(footer.checksum.has_value());
   CHECK(*footer.checksum == made.checksum);
   CHECK(footer.checksum->headDelta == made.checksum.headDelta);
   CHECK(*footer.checksumBytes == psio::to_pssz(made.checksum));
   CHECK(footer.checksumBytes->size() == 107);
   REQUIRE(footer.signatures.size() == 1);
   CHECK(footer.signatures[0].account == made.signatures[0].account);
   CHECK(footer.signatures[0].claim == made.signatures[0].claim);
   CHECK(footer.signatures[0].rawData == made.signatures[0].rawData);

   // The file is loaded into a new directory. The head's entry there has
   // the reference the file's checksum names.
   const auto loaded = dir.path / "b";
   {
      auto [status, said] = load(dir.path, loaded, file);
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
      CHECK_THAT(said, ContainsSubstring("Head: " + hexOf(made.id)));
   }
   CHECK(storedReference(loaded, made.id) == made.checksum.headDelta);

   // The file of the loaded directory is the file it was loaded from.
   {
      const auto again    = (dir.path / "b.snapshot").string();
      auto [status, said] = tool(dir.path, "create-snapshot", {loaded.string(), again});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(bytesOf(again), sameBytesAs(bytes));
   }

   // A producer started from the loaded directory produces the next
   // block, and names the delta of the snapshot's block in it (rule 10).
   {
      boost::asio::io_context ctx;
      auto                    prover = std::make_shared<CompoundProver>();
      prover->add(key);
      {
         TestNode<cft_node> b{ctx,
                              AccountNumber{"a"},
                              prover,
                              databaseIn(loaded),
                              std::filesystem::path{},
                              [](cft_node& node) { node.chain().stateDeltas = true; }};
         auto&              chain = b.node.chain();
         REQUIRE(chain.get_head_state()->blockId() == made.id);
         runFor(ctx, 5s);
         CHECK(chain.commit_index() >= made.num + 3);
         auto next = chain.get_block_by_num(made.num + 1);
         REQUIRE(next.has_value());
         auto header = (*next)->block().header().unpack();
         CHECK(header.previous == made.id);
         CHECK(header.previousDelta == made.checksum.headDelta);
         b.node._record_timer.cancel();
         ctx.restart();
         ctx.poll();
         ctx.restart();
      }
   }

   // What the loader refuses, each into a directory of its own. Nothing
   // is left as a head there.
   int  n = 0;
   auto refuse =
       [&](const std::string& what, const std::optional<snapshot::StateChecksum>& checksum,
           const std::vector<snapshot::StateSignature>& signatures, const std::string& text)
   {
      INFO(what);
      const auto name   = "refused-" + std::to_string(++n);
      const auto target = dir.path / name;
      const auto other  = (dir.path / (name + ".snapshot")).string();
      write(other, withFooter(bytes, checksum, signatures));
      // (the directory is there before the load, with the local services:
      // what the failed load adds to it is removed, and what was in it
      // stays)
      withLocalServices(target);
      const auto before   = entriesOf(target);
      auto [status, said] = tool(dir.path, "load-snapshot", {target.string(), other});
      INFO(said);
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring(text));
      CHECK(said.find("Snapshot successfully loaded") == std::string::npos);
      CHECK(entriesOf(target) == before);
      CHECK(hasLocalService(target, "x-http"));
      SharedDatabase database{target, sizes, storage::open_mode::read_only};
      CHECK(database.headBlockNum() == 0);
   };
   auto sign = [&](const snapshot::StateChecksum& checksum)
   {
      snapshot::StateSignatureInfo info{checksum};
      return std::vector<snapshot::StateSignature>{
          {AccountNumber{"a"}, claimOf(key->key()), key->prove(info, claimOf(key->key()))}};
   };
   // (the control: the same footer written by this test is loaded)
   {
      const auto target = dir.path / "control";
      const auto other  = (dir.path / "control.snapshot").string();
      const auto same   = withFooter(bytes, footer.checksum, footer.signatures);
      CHECK_THAT(same, sameBytesAs(bytes));
      write(other, same);
      auto [status, said] = load(dir.path, target, other);
      INFO(said);
      CHECK(status == 0);
   }
   // Another delta, or none, under the signature of the true checksum:
   // the member is under the signature
   {
      auto other = made.checksum;
      other.headDelta->size += 1;
      refuse("another size of the delta", other, footer.signatures,
             "Snapshot is not signed by the block producers");
      other = made.checksum;
      other.headDelta->id[0] ^= 1;
      refuse("another id of the delta", other, footer.signatures,
             "Snapshot is not signed by the block producers");
      other = made.checksum;
      other.headDelta.reset();
      refuse("no delta named", other, footer.signatures,
             "Snapshot is not signed by the block producers");
   }
   // No delta named, and the producer's signature of that checksum (a
   // node signs none: section 6a, rule 3)
   {
      auto none = made.checksum;
      none.headDelta.reset();
      refuse("no delta named, signed", none, sign(none),
             "Snapshot does not name the state delta of its head");
   }
   // No checksum
   refuse("no checksum", std::nullopt, footer.signatures, "Snapshot does not include a checksum");
   // A checksum that is not in its one form: the roots of three events
   // databases without a row are written out
   {
      auto other        = made.checksum;
      other.eventsRoots = snapshot::EventsRoots{};
      REQUIRE(!other.isCanonical());
      refuse("not the one form", other, sign(other), "Snapshot checksum is not in its one form");
   }
   // A root the rows do not have
   {
      auto other = made.checksum;
      other.serviceRoot[0] ^= 1;
      refuse("another root", other, sign(other), "Snapshot checksum failed");
   }
}

// The events databases of index threads 1 to 3 (17, 18 and 19) in a
// snapshot file (rust/node/psinode-native/INDEX-THREADS.md, "Snapshots and
// the signed state checksum"; the Rust tools are
// rust/node/psinode/src/create_snapshot.rs and load_snapshot.rs).
//
// The checksum producers sign covers the three, so a file carries their
// rows: after the rows of every database with a lower number and before
// the node's own rows, a database without a row writing nothing. The
// loader empties the three, takes the file's rows, and holds the roots of
// what it read to the signed checksum.
//
// The chain here has no index service. The rows are written to a block as
// the producer builds it, so they are in the state its checksum is signed
// of: the tools read and write rows, whatever wrote them. That a block's
// index requests make such rows is the test of the join
// (libraries/psibase/native/tests/IndexBlockVectorsTests.cpp).
//
// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("the snapshot tools carry the events databases of index threads 1 to 3",
          "[snapshot-tools][events]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools-events"};
   std::filesystem::create_directories(dir.path);
   const auto key = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   // Two rows for thread 1. For thread 3 a row under the key of a row of
   // the table of failed events (account 0), a long row and a row without
   // a value. None for thread 2.
   const std::vector<char> failedEventKey = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                                             0, 0, 0, 0, 5, 0, 0, 0, 2};
   const Rows              first = {{chars("first"), chars("one")}, {chars("second"), chars("two")}};
   const Rows              third = {{failedEventKey, chars("a failed event")},
                                    {chars("long"), std::vector<char>(300, 'x')},
                                    {chars("empty"), {}}};
   auto                    write = [&](BlockContext& block)
   {
      for (const auto& [k, v] : first)
         block.db.kvPutRaw(DbId::events1, k, v);
      for (const auto& [k, v] : third)
         block.db.kvPutRaw(DbId::events3, k, v);
   };
   const auto made = makeChain(dir.path / "a", key, true, write);
   INFO("the snapshot is of block " << made.num << ", the head is block " << made.head);
   REQUIRE(made.head > made.num);
   // What the producer signed has the three roots
   REQUIRE(made.checksum.eventsRoots.has_value());
   CHECK(made.checksum.isCanonical());
   CHECK(made.checksum.eventsRoots->events1 == rootOf(first));
   CHECK(made.checksum.eventsRoots->events2 == Checksum256{});
   CHECK(made.checksum.eventsRoots->events3 == rootOf(third));
   REQUIRE(made.checksum.headDelta.has_value());

   // The file of the node's directory
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes  = bytesOf(file);
   const auto rows   = rowsOf(bytes);
   const auto footer = footerOf(bytes);
   // Its footer has the checksum the producer signed, byte for byte: 203
   // bytes with the three roots and what names the head's delta
   REQUIRE(footer.checksum.has_value());
   CHECK(*footer.checksum == made.checksum);
   CHECK(*footer.checksumBytes == psio::to_pssz(made.checksum));
   CHECK(footer.checksumBytes->size() == 203);
   REQUIRE(footer.signatures.size() == 1);
   CHECK(footer.signatures[0].rawData == made.signatures[0].rawData);
   // Its rows of 17 and 19 are the state's, in key order; it has none of
   // 18, and none of 1 (the history index, each node's own). The
   // databases come in rising numbers, so the three are after the block
   // proofs (4) and before the node's own rows (65) and the footer.
   const auto first17 = static_cast<std::uint32_t>(DbId::events1);
   {
      std::vector<std::uint32_t>                                     order;
      std::vector<std::pair<std::vector<char>, std::vector<char>>> in[3];
      for (const auto& row : rows)
      {
         if (order.empty() || order.back() != row.db)
            order.push_back(row.db);
         if (row.db >= first17 && row.db < first17 + 3)
            in[row.db - first17].push_back({row.key, row.value});
      }
      CHECK(std::ranges::is_sorted(order));
      CHECK(std::ranges::adjacent_find(order) == order.end());
      CHECK(std::ranges::count(order, static_cast<std::uint32_t>(DbId::writeOnly)) == 0);
      CHECK(std::ranges::count(order, static_cast<std::uint32_t>(DbId::native)) == 1);
      CHECK(order.back() == snapshot::SnapshotFooter::id);
      auto same = [](const auto& a, const auto& b)
      { return a.first == b.first && a.second == b.second; };
      CHECK(std::ranges::equal(in[0], first, same));
      CHECK(in[1].empty());
      CHECK(std::ranges::equal(in[2], third, same));
   }

   // The file is loaded into a new directory: its head state has the
   // rows, and the checksum of that state is the signed one.
   const auto loadedDir = dir.path / "b";
   {
      auto [status, said] = load(dir.path, loadedDir, file);
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
      CHECK_THAT(said, ContainsSubstring("Head: " + hexOf(made.id)));
   }
   CHECK(headOf(loadedDir) == made.id);
   CHECK(headRows(loadedDir, DbId::events1) == first);
   CHECK(headRows(loadedDir, DbId::events2).empty());
   CHECK(headRows(loadedDir, DbId::events3) == third);
   CHECK(headChecksum(loadedDir) == made.checksum);

   // The file of the loaded directory is the file it was loaded from.
   {
      const auto again    = (dir.path / "b.snapshot").string();
      auto [status, said] = tool(dir.path, "create-snapshot", {loadedDir.string(), again});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(bytesOf(again), sameBytesAs(bytes));
   }

   // The loader empties the three databases before it takes the file's
   // rows. A directory whose head state has a row the file does not have
   // (in the database of thread 2, and one more in that of thread 1) is
   // given the file: the rows are the file's and no other.
   {
      const auto target = dir.path / "c";
      {
         auto [status, said] = load(dir.path, target, file);
         INFO(said);
         REQUIRE(status == 0);
      }
      putInHead(target, DbId::events2, chars("stale"), chars("row"));
      putInHead(target, DbId::events1, chars("more"), chars("than the file has"));
      REQUIRE(headRows(target, DbId::events2).size() == 1);
      REQUIRE(headRows(target, DbId::events1).size() == first.size() + 1);
      REQUIRE(headChecksum(target) != made.checksum);
      auto [status, said] = tool(dir.path, "load-snapshot", {target.string(), file});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
      CHECK(headRows(target, DbId::events1) == first);
      CHECK(headRows(target, DbId::events2).empty());
      CHECK(headRows(target, DbId::events3) == third);
      CHECK(headChecksum(target) == made.checksum);
   }

   // A producer started from the loaded directory goes on from the
   // snapshot's block, and its state keeps the rows.
   {
      boost::asio::io_context ctx;
      auto                    prover = std::make_shared<CompoundProver>();
      prover->add(key);
      {
         TestNode<cft_node> b{ctx,
                              AccountNumber{"a"},
                              prover,
                              databaseIn(loadedDir),
                              std::filesystem::path{},
                              [](cft_node& node) { node.chain().stateDeltas = true; }};
         auto&              chain = b.node.chain();
         REQUIRE(chain.get_head_state()->blockId() == made.id);
         runFor(ctx, 5s);
         CHECK(chain.commit_index() >= made.num + 3);
         b.node._record_timer.cancel();
         ctx.restart();
         ctx.poll();
         ctx.restart();
      }
      CHECK(headOf(loadedDir) != made.id);
      CHECK(headRows(loadedDir, DbId::events1) == first);
      CHECK(headRows(loadedDir, DbId::events2).empty());
      CHECK(headRows(loadedDir, DbId::events3) == third);
   }

   // What the loader refuses, each into a directory of its own, with
   // nothing left as a head there.
   auto sign = [&](const snapshot::StateChecksum& checksum)
   {
      snapshot::StateSignatureInfo info{checksum};
      return std::vector<snapshot::StateSignature>{
          {AccountNumber{"a"}, claimOf(key->key()), key->prove(info, claimOf(key->key()))}};
   };
   auto isEvents = [&](const FileRow& row) { return row.db >= first17 && row.db < first17 + 3; };
   auto at       = [&](std::uint32_t db)
   {
      auto pos = std::ranges::find_if(rows, [&](const FileRow& row) { return row.db == db; });
      REQUIRE(pos != rows.end());
      return static_cast<std::size_t>(pos - rows.begin());
   };
   // (the control: the same rows written by this test are the file)
   REQUIRE_THAT(fileOf(bytes, rows), sameBytesAs(bytes));
   // One bit of a value of a row of 17
   {
      auto other = rows;
      other[at(first17)].value[0] ^= 1;
      refused(dir.path, "events-bit", fileOf(bytes, other), "Snapshot checksum failed");
   }
   // One bit of a key of a row of 19
   {
      auto other = rows;
      other[at(first17 + 2) + 1].key.back() ^= 1;
      refused(dir.path, "events-key", fileOf(bytes, other), "Snapshot checksum failed");
   }
   // A row less
   {
      auto other = rows;
      other.erase(other.begin() + at(first17 + 2));
      refused(dir.path, "events-row-less", fileOf(bytes, other), "Snapshot checksum failed");
   }
   // A row more: in the database that has none, and in one that has rows
   {
      auto other = rows;
      other.insert(other.begin() + at(first17 + 2),
                   FileRow{.db = first17 + 1, .key = chars("extra"), .value = chars("row")});
      refused(dir.path, "events-row-in-18", fileOf(bytes, other), "Snapshot checksum failed");
      other = rows;
      other.insert(other.begin() + at(first17 + 2),
                   FileRow{.db = first17, .key = chars("zz"), .value = chars("row")});
      refused(dir.path, "events-row-more", fileOf(bytes, other), "Snapshot checksum failed");
   }
   // No row of the three, under the signed checksum
   std::vector<FileRow> without;
   for (const auto& row : rows)
      if (!isEvents(row))
         without.push_back(row);
   REQUIRE(without.size() + first.size() + third.size() == rows.size());
   refused(dir.path, "events-none", fileOf(bytes, without), "Snapshot checksum failed");
   // No row of the three and a checksum without the three roots: under
   // the producer's signature of the true checksum it is not signed. (The
   // member is under the signature.)
   {
      auto other = made.checksum;
      other.eventsRoots.reset();
      refused(dir.path, "events-member-cut",
              withFooter(fileOf(bytes, without), other, footer.signatures),
              "Snapshot is not signed by the block producers");
      // (the control: the producer's signature of that checksum, and the
      // state without the rows is loaded: what is signed is what loads)
      auto [status, said] = loaded(dir.path, "events-other-state",
                                   withFooter(fileOf(bytes, without), other, sign(other)));
      INFO(said);
      CHECK(status == 0);
      CHECK(headRows(dir.path / "events-other-state", DbId::events1).empty());
      CHECK(headRows(dir.path / "events-other-state", DbId::events3).empty());
   }
   // The rows there and a checksum without the three roots, signed
   {
      auto other = made.checksum;
      other.eventsRoots.reset();
      refused(dir.path, "events-not-signed-for", withFooter(bytes, other, sign(other)),
              "Snapshot checksum failed");
   }
   // The rows of a database not in key order
   {
      auto other = rows;
      std::swap(other[at(first17)], other[at(first17) + 1]);
      refused(dir.path, "events-key-order", fileOf(bytes, other),
              "Keys must be inserted in increasing order");
   }
   // The databases not in rising numbers: 19 before 17
   {
      std::vector<FileRow> other;
      for (const auto& row : rows)
      {
         if (row.db == first17)
            continue;
         if (row.db > first17 + 2 && (other.empty() || other.back().db <= first17 + 2))
            for (const auto& moved : rows)
               if (moved.db == first17)
                  other.push_back(moved);
         other.push_back(row);
      }
      REQUIRE(other.size() == rows.size());
      refused(dir.path, "events-db-order", fileOf(bytes, other), "Databases are in the wrong order");
   }
   // A database beside the three: 16 and 20 are no index thread's
   for (std::uint32_t db : {first17 - 1, first17 + 3})
   {
      auto other = rows;
      other.insert(other.begin() + (db < first17 ? at(first17) : at(first17 + 2) + third.size()),
                   FileRow{.db = db, .key = chars("row"), .value = chars("value")});
      refused(dir.path, "events-db-" + std::to_string(db), fileOf(bytes, other),
              "Unexpected database id: " + std::to_string(db));
   }

   // The node's own rows (65) come after the three. A file has such rows
   // where the node keeps what was committed of a block of a change of
   // consensus (a BFT chain's); this chain keeps none, so a row is put
   // there for each block the file has of the block log, and the file is
   // made again. (Last in this case: it writes to the node's directory.)
   {
      const auto own      = static_cast<std::uint32_t>(DbId::nativeSubjective);
      const auto blockLog = static_cast<std::uint32_t>(DbId::blockLog);
      REQUIRE(std::ranges::count_if(rows, [&](const FileRow& row) { return row.db == own; }) == 0);
      {
         SharedDatabase database{dir.path / "a", sizes};
         auto           writer = database.createWriter();
         std::size_t    put    = 0;
         for (const auto& row : rows)
         {
            if (row.db != blockLog)
               continue;
            const auto id = BlockInfo{psio::from_pssz<Block>(row.value).header}.blockId;
            // (the row a node keeps of a block, without signatures of a
            // commit: the loader reads it as that)
            database.kvPutSubjective(*writer, DbId::nativeSubjective,
                                     psio::to_key(blockDataKey(id)),
                                     psio::to_pssz(BlockDataRow{.blockId = id}));
            ++put;
         }
         REQUIRE(put > 0);
      }
      const auto withOwn = (dir.path / "a-own.snapshot").string();
      {
         auto [status, said] =
             tool(dir.path, "create-snapshot", {(dir.path / "a").string(), withOwn});
         INFO(said);
         REQUIRE(status == 0);
      }
      const auto                 ownBytes = bytesOf(withOwn);
      std::vector<std::uint32_t> order;
      for (const auto& row : rowsOf(ownBytes))
         if (order.empty() || order.back() != row.db)
            order.push_back(row.db);
      CHECK(std::ranges::count(order, own) == 1);
      CHECK(std::ranges::is_sorted(order));
      const auto place = [&](std::uint32_t db)
      { return std::ranges::find(order, db) - order.begin(); };
      REQUIRE(place(own) < static_cast<std::ptrdiff_t>(order.size()));
      CHECK(place(first17) < place(own));
      CHECK(place(first17 + 2) < place(own));
      CHECK(place(own) + 1 == place(snapshot::SnapshotFooter::id));
      // and the file is taken: the rows of the three, the signed checksum
      const auto ownDir = dir.path / "own";
      {
         auto [status, said] = load(dir.path, ownDir, withOwn);
         INFO(said);
         REQUIRE(status == 0);
      }
      CHECK(headRows(ownDir, DbId::events1) == first);
      CHECK(headRows(ownDir, DbId::events2).empty());
      CHECK(headRows(ownDir, DbId::events3) == third);
      CHECK(headChecksum(ownDir) == made.checksum);
   }
}

// Each of the three alone. The roots are in what is signed and the rows
// are in the file when one of the three databases has a row, whichever it
// is: 18 alone, or 19 alone, as much as 17.
//
// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("the snapshot tools carry an events database that alone has rows",
          "[snapshot-tools][events]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   TEST_START(logger);
   TempDir dir{"snapshot-tools-events-one"};
   std::filesystem::create_directories(dir.path);
   const auto key     = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   const Rows only    = {{chars("a"), chars("row")}, {chars("b"), chars("another")}};
   const DbId dbs[]   = {DbId::events1, DbId::events2, DbId::events3};
   const auto first17 = static_cast<std::uint32_t>(DbId::events1);
   for (std::size_t i = 0; i < 3; ++i)
   {
      INFO("rows in database " << static_cast<std::uint32_t>(dbs[i]) << " alone");
      const auto name  = std::to_string(i);
      auto       write = [&](BlockContext& block)
      {
         for (const auto& [k, v] : only)
            block.db.kvPutRaw(dbs[i], k, v);
      };
      const auto made = makeChain(dir.path / ("a" + name), key, true, write);
      REQUIRE(made.checksum.eventsRoots.has_value());
      const Checksum256 roots[] = {made.checksum.eventsRoots->events1,
                                   made.checksum.eventsRoots->events2,
                                   made.checksum.eventsRoots->events3};
      for (std::size_t j = 0; j < 3; ++j)
         CHECK(roots[j] == (j == i ? rootOf(only) : Checksum256{}));

      // The file: the signed checksum, and the rows under that database's
      // number and under no other of the three
      const auto file = (dir.path / ("a" + name + ".snapshot")).string();
      {
         auto [status, said] =
             tool(dir.path, "create-snapshot", {(dir.path / ("a" + name)).string(), file});
         INFO(said);
         REQUIRE(status == 0);
      }
      const auto bytes  = bytesOf(file);
      const auto footer = footerOf(bytes);
      REQUIRE(footer.checksum.has_value());
      CHECK(*footer.checksum == made.checksum);
      Rows in[3];
      for (const auto& row : rowsOf(bytes))
         if (row.db >= first17 && row.db < first17 + 3)
            in[row.db - first17][row.key] = row.value;
      for (std::size_t j = 0; j < 3; ++j)
         CHECK(in[j] == (j == i ? only : Rows{}));

      // Loaded: the head state has the rows there and the signed checksum
      const auto loadedDir = dir.path / ("b" + name);
      {
         auto [status, said] = load(dir.path, loadedDir, file);
         INFO(said);
         REQUIRE(status == 0);
      }
      CHECK(headOf(loadedDir) == made.id);
      for (std::size_t j = 0; j < 3; ++j)
         CHECK(headRows(loadedDir, dbs[j]) == (j == i ? only : Rows{}));
      CHECK(headChecksum(loadedDir) == made.checksum);
   }
}

// A load that fails leaves nothing of its own in the place it was given:
// a directory it made is removed, and from a directory that was there,
// what it added. The twin of
// a_failed_load_leaves_the_place_of_the_database_as_it_was_found in
// rust/node/psinode/tests/snapshot.rs.
//
// A directory without a database is given its local services by the
// tester, from the packages of the installation, before the tool reads its
// file. Where the build has no packages the load of such a directory fails
// there, and where it has them at the file: the place is left the same
// way, and the test holds it to that either way. The case of a directory
// that has the services is the same on every machine: it fails at the
// file.
// The node's own database (65) is under no signature and no checksum of a
// snapshot, and it also holds the code of the node's local services, what
// the node is to run, and its settings. A file brings one kind of row
// there and no other: the data of a block (BlockDataRow) under the key of
// a block the log holds at a number the file names, with a value that is
// exactly the packing of a row of that block's id. Any other row refuses
// the whole file, by the key; and the writer puts no other row in a file
// (gofractally/psibase#2284). A row that passes is stored only if its
// data is verified with the file's headers (gofractally/psibase#2502; the
// cases of that are with the change of consensus, in the case of L5 and
// L6 below).
//
// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("a snapshot file brings no row of the node's own database but the data of its blocks",
          "[snapshot-tools][own-rows]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools-own-rows"};
   std::filesystem::create_directories(dir.path);
   const auto key  = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   const auto made = makeChain(dir.path / "a", key, true);
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes    = bytesOf(file);
   const auto rows     = rowsOf(bytes);
   const auto own      = static_cast<std::uint32_t>(DbId::nativeSubjective);
   const auto blockLog = static_cast<std::uint32_t>(DbId::blockLog);
   // This chain keeps no data of a block (a BFT chain's node does), so
   // its file has no row of 65
   REQUIRE(std::ranges::count_if(rows, [&](const FileRow& row) { return row.db == own; }) == 0);
   // The blocks the file has of the block log. The block of the snapshot
   // is not one of them.
   std::vector<Checksum256> ids;
   for (const auto& row : rows)
      if (row.db == blockLog)
         ids.push_back(BlockInfo{psio::from_pssz<Block>(row.value).header}.blockId);
   REQUIRE(!ids.empty());
   REQUIRE(std::ranges::find(ids, made.id) == ids.end());
   const auto id        = ids.front();
   const auto trueKey   = keyBytes(blockDataKey(id));
   const auto trueValue = psio::to_pssz(BlockDataRow{.blockId = id});
   const auto withData  = psio::to_pssz(BlockDataRow{.blockId = id, .auxConsensusData = chars("abc")});

   using OwnRows = std::vector<std::pair<std::vector<char>, std::vector<char>>>;
   // The file with these rows of 65: after every other row, before the
   // footer
   auto with = [&](const OwnRows& extra)
   {
      std::vector<FileRow> result;
      bool                 put = false;
      for (const auto& row : rows)
      {
         if (row.db == snapshot::SnapshotFooter::id && !put)
         {
            for (const auto& [k, v] : extra)
               result.push_back(FileRow{.db = own, .key = k, .value = v});
            put = true;
         }
         result.push_back(row);
      }
      REQUIRE(put);
      return fileOf(bytes, result);
   };
   // The bytes of a key as the tools print them
   auto hex = [](const std::vector<char>& bytes)
   {
      static const char digits[] = "0123456789ABCDEF";
      std::string       result;
      for (unsigned char c : bytes)
      {
         result += digits[c >> 4];
         result += digits[c & 15];
      }
      return result;
   };
   // What a stopped directory has under a key of its own database
   auto ownRow = [](const std::filesystem::path& where, const std::vector<char>& k)
   {
      SharedDatabase database{where, sizes, storage::open_mode::read_only};
      auto           writer = database.createWriter();
      return database.kvGetSubjective(*writer, DbId::nativeSubjective, k);
   };
   const std::string text =
       "the snapshot holds a row of the node's own database that is not the data of one of its "
       "blocks: key ";
   // The file with these rows is refused by the key of `bad`, and the
   // directory has nothing under any of the keys
   auto no = [&](const std::string& name, const OwnRows& extra, const std::vector<char>& bad)
   {
      refused(dir.path, "own-" + name, with(extra), text + hex(bad) + "\n");
      INFO(name);
      for (const auto& [k, v] : extra)
         CHECK(!ownRow(dir.path / ("own-" + name), k).has_value());
   };
   auto one = [&](const std::string& name, const std::vector<char>& k, const std::vector<char>& v)
   { no(name, {{k, v}}, k); };

   // --- rows that are not the data of a block ---
   const auto code = chars("not a module, and no node may come to hold it");
   CodeRow    codeRow{.codeNum  = AccountNumber{"x-evil"},
                      .flags    = CodeRow::isPrivileged,
                      .codeHash = sha256(code.data(), code.size())};
   one("code", keyBytes(codeRow.key()), psio::to_pssz(codeRow));
   CodeByHashRow codeByHashRow{.codeHash = codeRow.codeHash, .code = {code.begin(), code.end()}};
   one("code-by-hash", keyBytes(codeByHashRow.key()), psio::to_pssz(codeByHashRow));
   RunRow runRow{};
   runRow.id = 1;
   one("run", keyBytes(runRow.key()), psio::to_pssz(runRow));
   // A row under a key the directory HAS is checked all the same: the
   // code row of a local service (every directory the tester opens has
   // x-http). The directory's own is as it was.
   {
      CodeRow    there{.codeNum = AccountNumber{"x-http"}};
      const auto k = keyBytes(there.key());
      there.flags    = CodeRow::isPrivileged;
      there.codeHash = codeRow.codeHash;
      refused(dir.path, "own-code-there", with({{k, psio::to_pssz(there)}}), text + hex(k) + "\n");
      const auto kept = ownRow(dir.path / "own-code-there", k);
      REQUIRE(kept.has_value());
      CHECK(psio::from_pssz<CodeRow>(*kept).codeHash != codeRow.codeHash);
   }

   // --- the data of a block the file does not have ---
   // (the block of the snapshot: a block of this chain)
   one("block-not-in-file", keyBytes(blockDataKey(made.id)),
       psio::to_pssz(BlockDataRow{.blockId = made.id}));
   {
      auto other = id;
      other[31] ^= 1;
      one("block-of-no-chain", keyBytes(blockDataKey(other)),
          psio::to_pssz(BlockDataRow{.blockId = other}));
   }

   // --- the key of a block of the file, the value not that block's row ---
   one("other-id", trueKey, psio::to_pssz(BlockDataRow{.blockId = made.id}));
   one("no-value", trueKey, {});
   {
      // a byte after the row. (After a row WITH data a byte more is a
      // byte more of the data: the row of other data, taken below.)
      auto longer = trueValue;
      longer.push_back(0);
      one("left-over", trueKey, longer);
   }
   // Bytes that read as the row of this block with this data and are not
   // its packing: a fixed part with a member more than the row has, which
   // a reader that does not know it skips.
   std::vector<char> more;
   {
      // The packing of the row with data: the size of the fixed part
      // (36), the id, the place of the data (36), the data (01 and its
      // bytes).
      REQUIRE(withData.size() == 44);
      REQUIRE(le32(withData, 0) == 36);
      REQUIRE(le32(withData, 36) == 36);
      putLe32(more, 40);
      more.insert(more.end(), withData.begin() + 4, withData.begin() + 36);
      putLe32(more, 40);
      putLe32(more, 44);
      more.insert(more.end(), withData.begin() + 40, withData.end());
      more.push_back(0);
      REQUIRE(psio::validate_pssz<BlockDataRow>(more).ok());
      {
         const auto row = psio::from_pssz<BlockDataRow>(more);
         REQUIRE(row.blockId == id);
         REQUIRE(row.auxConsensusData == chars("abc"));
      }
      REQUIRE(!isExactPssz<BlockDataRow>(more));
      one("member-more", trueKey, more);
      // ... and the data one byte further on than packing puts it
      std::vector<char> gap{withData.begin(), withData.begin() + 36};
      putLe32(gap, 37);
      gap.push_back(0);
      gap.insert(gap.end(), withData.begin() + 40, withData.end());
      REQUIRE(!isExactPssz<BlockDataRow>(gap));
      one("gap", trueKey, gap);
   }

   // --- a key that is not exactly a block's ---
   {
      auto longer = trueKey;
      longer.push_back(0);
      one("key-longer", longer, trueValue);
      auto shorter = trueKey;
      shorter.pop_back();
      one("key-shorter", shorter, trueValue);
   }

   // --- a true row does not carry another in ---
   no("true-then-code", {{trueKey, trueValue}, {keyBytes(codeRow.key()), psio::to_pssz(codeRow)}},
      keyBytes(codeRow.key()));

   // --- the true rows pass, and are not stored ---
   // A row that passes is stored only if its data is verified with the
   // headers (gofractally/psibase#2502): as the data of the block that
   // ends a change of consensus, or as a confirm of a block of a change
   // that is pending. This chain's file has no such header, so the file
   // is loaded and the directory has no row.
   // without data, as a node keeps the row of a block nothing was
   // committed of
   {
      auto [status, said] = loaded(dir.path, "own-true", with({{trueKey, trueValue}}));
      INFO(said);
      REQUIRE(status == 0);
      CHECK(!ownRow(dir.path / "own-true", trueKey).has_value());
      CHECK(headChecksum(dir.path / "own-true") == made.checksum);
   }
   // with data
   {
      auto [status, said] = loaded(dir.path, "own-true-data", with({{trueKey, withData}}));
      INFO(said);
      REQUIRE(status == 0);
      CHECK(!ownRow(dir.path / "own-true-data", trueKey).has_value());
   }
   // a byte after the row with data is the row of that block with a byte
   // more of data
   {
      auto longer = withData;
      longer.push_back(0);
      REQUIRE(isExactPssz<BlockDataRow>(longer));
      REQUIRE(psio::from_pssz<BlockDataRow>(longer).auxConsensusData ==
              std::vector<char>{'a', 'b', 'c', 0});
      auto [status, said] = loaded(dir.path, "own-true-data-longer", with({{trueKey, longer}}));
      INFO(said);
      REQUIRE(status == 0);
      CHECK(!ownRow(dir.path / "own-true-data-longer", trueKey).has_value());
   }
   // one for each block the file has
   {
      OwnRows all;
      for (const auto& each : ids)
         all.push_back({keyBytes(blockDataKey(each)), psio::to_pssz(BlockDataRow{.blockId = each})});
      std::ranges::sort(all);
      auto [status, said] = loaded(dir.path, "own-true-all", with(all));
      INFO(said);
      REQUIRE(status == 0);
      for (const auto& [k, v] : all)
         CHECK(!ownRow(dir.path / "own-true-all", k).has_value());
   }

   // --- a directory that has the row ---
   // The node's own row of the block stays, and the file's row is checked
   // all the same. The directory `own-true` gets data of its own.
   {
      const auto target = dir.path / "own-true";
      const auto mine   = psio::to_pssz(BlockDataRow{.blockId = id, .auxConsensusData = chars("mine")});
      {
         SharedDatabase database{target, sizes};
         auto           writer = database.createWriter();
         database.kvPutSubjective(*writer, DbId::nativeSubjective, trueKey, mine);
      }
      const auto head = headOf(target);
      // a row that is not the block's: refused, and the directory is as
      // it was
      {
         const auto before = entriesOf(target);
         auto [status, said] =
             loaded(dir.path, "own-true", with({{trueKey, psio::to_pssz(BlockDataRow{.blockId = made.id})}}));
         INFO(said);
         CHECK(status == 1);
         CHECK_THAT(said, ContainsSubstring(text + hex(trueKey) + "\n"));
         CHECK(said.find("Snapshot successfully loaded") == std::string::npos);
         CHECK(entriesOf(target) == before);
         CHECK(ownRow(target, trueKey) == mine);
         CHECK(headOf(target) == head);
      }
      // a true row: it passes, and the directory's own is kept
      {
         auto [status, said] = loaded(dir.path, "own-true", with({{trueKey, withData}}));
         INFO(said);
         REQUIRE(status == 0);
         CHECK(ownRow(target, trueKey) == mine);
         CHECK(headOf(target) == head);
         CHECK(headChecksum(target) == made.checksum);
      }
   }

   // --- the writer ---
   // (Last in this case: these write to the node's directory.)
   // A row under a longer key is no block's data: no row of 65 is written
   // for it.
   {
      auto longer = trueKey;
      longer.push_back(0);
      {
         SharedDatabase database{dir.path / "a", sizes};
         auto           writer = database.createWriter();
         database.kvPutSubjective(*writer, DbId::nativeSubjective, longer, trueValue);
      }
      const auto again = (dir.path / "a-longer.snapshot").string();
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), again});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(bytesOf(again), sameBytesAs(bytes));
   }
   // The true row: written, under its key, as it is
   {
      {
         SharedDatabase database{dir.path / "a", sizes};
         auto           writer = database.createWriter();
         database.kvPutSubjective(*writer, DbId::nativeSubjective, trueKey, withData);
      }
      const auto again = (dir.path / "a-true.snapshot").string();
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), again});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(bytesOf(again), sameBytesAs(with({{trueKey, withData}})));
   }
   // A row under the key of a block's data that is not that block's data:
   // no file is made of the directory
   for (const auto& [name, value] :
        {std::pair{std::string{"other-id"}, psio::to_pssz(BlockDataRow{.blockId = made.id})},
         std::pair{std::string{"left-over"}, [&] {
                      auto longer = trueValue;
                      longer.push_back(0);
                      return longer;
                   }()},
         std::pair{std::string{"member-more"}, more}})
   {
      INFO(name);
      {
         SharedDatabase database{dir.path / "a", sizes};
         auto           writer = database.createWriter();
         database.kvPutSubjective(*writer, DbId::nativeSubjective, trueKey, value);
      }
      const auto again = dir.path / ("a-" + name + ".snapshot");
      auto [status, said] =
          tool(dir.path, "create-snapshot", {(dir.path / "a").string(), again.string()});
      INFO(said);
      CHECK(status != 0);
      CHECK_THAT(said, ContainsSubstring("the node's own database has, under the key of a block's "
                                         "data, a row that is not the data of that block: key " +
                                         hex(trueKey)));
      // What the tool had written when it stopped is no snapshot file
      if (std::filesystem::exists(again))
      {
         auto [loadStatus, loadSaid] = load(dir.path, dir.path / ("a-" + name), again.string());
         INFO(loadSaid);
         CHECK(loadStatus == 1);
         CHECK(loadSaid.find("Snapshot successfully loaded") == std::string::npos);
      }
   }
}

// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("a load that fails leaves the place of the database as it found it",
          "[snapshot-tools]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto key  = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   const auto made = makeChain(dir.path / "a", key, true);
   const auto file = dir.path / "a.snapshot";
   {
      auto [status, said] =
          tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file.string()});
      INFO(said);
      REQUIRE(status == 0);
   }
   // A file the loader refuses when it has read all of it: a root the
   // rows do not have, under the producer's signature of that checksum
   const auto refused = (dir.path / "refused.snapshot").string();
   {
      auto other = made.checksum;
      other.serviceRoot[0] ^= 1;
      snapshot::StateSignatureInfo info{other};
      write(refused, withFooter(bytesOf(file), other,
                                {{AccountNumber{"a"}, claimOf(key->key()),
                                  key->prove(info, claimOf(key->key()))}}));
   }
   const std::string loaded = "Snapshot successfully loaded";
   // No directory before: none after
   {
      const auto absent   = dir.path / "absent";
      auto [status, said] = tool(dir.path, "load-snapshot", {absent.string(), refused});
      INFO(said);
      CHECK(status != 0);
      CHECK(said.find(loaded) == std::string::npos);
      CHECK(!std::filesystem::exists(absent));
   }
   // An empty directory before: there after, and empty
   {
      const auto empty = dir.path / "empty";
      std::filesystem::create_directory(empty);
      auto [status, said] = tool(dir.path, "load-snapshot", {empty.string(), refused});
      INFO(said);
      CHECK(status != 0);
      CHECK(said.find(loaded) == std::string::npos);
      CHECK(std::filesystem::is_directory(empty));
      CHECK(entriesOf(empty).empty());
   }
   // A file that is not there, and no directory before: none after
   {
      const auto absent   = dir.path / "absent-too";
      auto [status, said] = tool(dir.path, "load-snapshot",
                                 {absent.string(), (dir.path / "no-such.snapshot").string()});
      INFO(said);
      CHECK(status != 0);
      CHECK(!std::filesystem::exists(absent));
   }
   // A directory with a database before (the local services, no head) and
   // a file of this test's beside it: both are there after, the database
   // as it was, and nothing else
   {
      const auto there = dir.path / "there";
      withLocalServices(there);
      write(there / "kept.txt", {'k', 'e', 'p', 't'});
      const auto before   = entriesOf(there);
      auto [status, said] = tool(dir.path, "load-snapshot", {there.string(), refused});
      INFO(said);
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("Snapshot checksum failed"));
      CHECK(entriesOf(there) == before);
      CHECK(bytesOf(there / "kept.txt") == std::vector<char>{'k', 'e', 'p', 't'});
      CHECK(hasLocalService(there, "x-http"));
      {
         SharedDatabase database{there, sizes, storage::open_mode::read_only};
         CHECK(database.headBlockNum() == 0);
      }
      // A good file is then loaded into the same directory, and what the
      // load adds stays
      auto [again, saidAgain] = tool(dir.path, "load-snapshot", {there.string(), file.string()});
      INFO(saidAgain);
      CHECK(again == 0);
      CHECK_THAT(saidAgain, ContainsSubstring(loaded));
      CHECK(std::filesystem::exists(there / "kept.txt"));
      SharedDatabase database{there, sizes, storage::open_mode::read_only};
      CHECK(database.headBlockNum() == made.num);
   }
}

// The tester's part of it (psibase.removeOnFailure), with programs that do
// nothing but ask, open a chain at the place and end: what a program made
// stays when it ends with success, and goes when it does not; a tester that
// was not asked removes nothing.
TEST_CASE("a program that asked leaves nothing of its own at a place when it fails",
          "[snapshot-tools][tester]")
{
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   int  n   = 0;
   auto run = [&](const std::filesystem::path& place, bool asks, std::string_view end)
   {
      const auto module = dir.path / ("place-" + std::to_string(++n) + ".wat");
      const auto text   = placeModule(place, asks, end);
      write(module, {text.begin(), text.end()});
      return program(dir.path, module, {});
   };
   const std::string_view fails = "(call $exit (i32.const 3))";
   // It returns: the directory it made stays, with the database
   {
      const auto place    = dir.path / "returns";
      auto [status, said] = run(place, true, "");
      INFO(said);
      CHECK(status == 0);
      REQUIRE(std::filesystem::is_directory(place));
      CHECK(!entriesOf(place).empty());
   }
   // It ends itself with 0: the same
   {
      const auto place    = dir.path / "exits-0";
      auto [status, said] = run(place, true, "(call $exit (i32.const 0))");
      INFO(said);
      CHECK(status == 0);
      REQUIRE(std::filesystem::is_directory(place));
      CHECK(!entriesOf(place).empty());
   }
   // It ends itself with 3: its status is that, and the directory is gone
   {
      const auto place    = dir.path / "exits-3";
      auto [status, said] = run(place, true, fails);
      INFO(said);
      CHECK(status == 3);
      CHECK(!std::filesystem::exists(place));
   }
   // It traps
   {
      const auto place    = dir.path / "traps";
      auto [status, said] = run(place, true, "unreachable");
      INFO(said);
      CHECK(status != 0);
      CHECK(!std::filesystem::exists(place));
   }
   // A directory that was there, with a file: there after, with the file
   // and nothing else
   {
      const auto place = dir.path / "was-there";
      std::filesystem::create_directory(place);
      write(place / "kept.txt", {'k', 'e', 'p', 't'});
      auto [status, said] = run(place, true, fails);
      INFO(said);
      CHECK(status == 3);
      CHECK(entriesOf(place) == std::vector<std::string>{"kept.txt"});
      CHECK(bytesOf(place / "kept.txt") == std::vector<char>{'k', 'e', 'p', 't'});
   }
   // Not asked: nothing is removed
   {
      const auto place    = dir.path / "not-asked";
      auto [status, said] = run(place, false, fails);
      INFO(said);
      CHECK(status == 3);
      REQUIRE(std::filesystem::is_directory(place));
      CHECK(!entriesOf(place).empty());
   }
}

TEST_CASE("no snapshot file is made of a block whose delta the directory does not name",
          "[snapshot-tools]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto key = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   // A node that makes no deltas (no node does that; a tool that runs
   // blocks can): its entries have no reference, and the checksum it
   // signs names no delta.
   const auto made = makeChain(dir.path / "a", key, false);
   REQUIRE(made.num >= 3);
   REQUIRE(!made.checksum.headDelta.has_value());
   CHECK(!storedReference(dir.path / "a", made.id).has_value());
   const auto file = dir.path / "a.snapshot";
   auto [status, said] =
       tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file.string()});
   INFO(said);
   CHECK(status == 1);
   CHECK_THAT(said,
              ContainsSubstring("This database has no reference of the state delta of block " +
                                hexOf(made.id)));
   // (the tool opens its file after it has chosen the snapshot)
   CHECK(!std::filesystem::exists(file));
}

// The state before a chain's first block has the number 1, and there is no
// delta of it for a file to name. No node signs a checksum of that state;
// a directory can still say that its snapshot is of block 1 (a tool that
// writes states can leave one), and no file is made of that one either:
// no node takes a file that names no delta (section 6a, rules 7 and 9).
TEST_CASE("no snapshot file is made of block 1", "[snapshot-tools]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto key  = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   const auto made = makeChain(dir.path / "a", key, true);
   const auto file = dir.path / "a.snapshot";
   // (the control: the directory as the node left it gives a file)
   {
      auto [status, said] =
          tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file.string()});
      INFO(said);
      REQUIRE(status == 0);
      REQUIRE(std::filesystem::exists(file));
      std::filesystem::remove(file);
   }
   // The directory's snapshot is made one of block 1: the state and the
   // producer's signature as they are, under an id whose number is 1, in
   // the snapshot's row and in the fork database. That entry has no
   // reference of a delta.
   Checksum256 one = made.id;
   one[0] = one[1] = one[2] = 0;
   one[3]                   = 1;
   {
      SharedDatabase database{dir.path / "a", sizes};
      auto           writer = database.createWriter();
      auto           state  = database.getRevision(*writer, made.id);
      REQUIRE(state != nullptr);
      {
         Database db{database, state};
         auto     session = db.startWrite(writer);
         db.writeRevision(session, one);
      }
      const auto was = psio::to_key(snapshotKey(made.id));
      auto       row = database.kvGetSubjective(*writer, SnapshotRow::db, was);
      REQUIRE(row.has_value());
      auto snapshot = psio::from_pssz<SnapshotRow>(*row);
      REQUIRE(snapshot.state.has_value());
      REQUIRE(snapshot.state->signatures.size() == 1);
      snapshot.id = one;
      database.kvRemoveSubjective(*writer, SnapshotRow::db, was);
      database.kvPutSubjective(*writer, SnapshotRow::db, psio::to_key(snapshot.key()),
                               psio::to_pssz(snapshot));
   }
   CHECK(!storedReference(dir.path / "a", one).has_value());
   auto [status, said] =
       tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file.string()});
   INFO(said);
   CHECK(status == 1);
   CHECK_THAT(said,
              ContainsSubstring("No snapshot is made of block 1: it is before the chain's first "
                                "block, so there is no state delta for the file to name, and a "
                                "node takes no snapshot that names none"));
   CHECK(!std::filesystem::exists(file));
}

// doc/consensus/header-v2.md, L4, in a snapshot file: the state signature
// of a producer without a key is the empty one, and no other bytes. The
// file of such a chain loads; the same file with bytes where the signature
// is does not.
TEST_CASE("a snapshot file of a chain whose producer has no key", "[snapshot-tools][no-service]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   // The cases
   rapidjson::Document doc;
   {
      std::ifstream in{PSIBASE_CLAIM_WITHOUT_SERVICE_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
   }
   const std::string why{doc["why"].GetString()};
   CHECK(why == noServiceProof);
   struct Case
   {
      std::vector<char> proof;
      bool              accepted;
   };
   std::vector<Case> cases;
   for (const auto& c : doc["cases"].GetArray())
   {
      if (std::string_view{c["where"].GetString()} != "a state signature of a snapshot")
         continue;
      std::string_view text{c["proof"].GetString(), c["proof"].GetStringLength()};
      std::string_view outcome{c["outcome"].GetString()};
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      auto nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> proof;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         proof.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      cases.push_back({std::move(proof), outcome == "accepted"});
   }
   REQUIRE(cases.size() == 3);

   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto made = makeChain(dir.path / "a", nullptr, true);
   REQUIRE(made.checksum.headDelta.has_value());
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes  = bytesOf(file);
   const auto footer = footerOf(bytes);
   REQUIRE(footer.checksum.has_value());
   CHECK(*footer.checksum == made.checksum);
   REQUIRE(footer.signatures.size() == 1);
   CHECK(footer.signatures[0].account == AccountNumber{"a"});
   CHECK(footer.signatures[0].claim == Claim{});
   CHECK(footer.signatures[0].rawData.empty());

   int accepted = 0, refused = 0;
   for (const auto& c : cases)
   {
      INFO("a proof of " << c.proof.size() << " bytes");
      const auto name       = "proof-" + std::to_string(accepted + refused);
      const auto target     = dir.path / name;
      const auto other      = (dir.path / (name + ".snapshot")).string();
      auto       signatures = footer.signatures;
      signatures[0].rawData = c.proof;
      const auto changed    = withFooter(bytes, footer.checksum, signatures);
      // (the case that is accepted is the file as the tool made it)
      CHECK((changed == bytes) == c.proof.empty());
      write(other, changed);
      auto [status, said] = load(dir.path, target, other);
      INFO(said);
      if (c.accepted)
      {
         ++accepted;
         CHECK(c.proof.empty());
         CHECK(status == 0);
         CHECK_THAT(said, ContainsSubstring("Verified signature"));
         CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
         CHECK(said.find("Signature verification failed") == std::string::npos);
         CHECK(storedReference(target, made.id) == made.checksum.headDelta);
      }
      else
      {
         ++refused;
         CHECK(status == 1);
         CHECK_THAT(said, ContainsSubstring("Signature verification failed: " + why));
         CHECK_THAT(said, ContainsSubstring("Snapshot is not signed by the block producers"));
         CHECK(said.find("Snapshot successfully loaded") == std::string::npos);
         SharedDatabase database{target, sizes, storage::open_mode::read_only};
         CHECK(database.headBlockNum() == 0);
      }
   }
   CHECK(accepted == 1);
   CHECK(refused == 2);
}

// A SNAPSHOT FILE IS HELD TO THE DEPLOYMENT ROOT, AND REFUSED IN THE PLAIN
// WORDS (doc/consensus/deployment-directory.md). A file one of whose
// headers has no root, and a file whose state has another tree than the
// one its head's header names, are each refused in the words of the check
// itself, before a signature is looked at. They are not the words of the
// store's failure ("deployment tree: ..."), which a node has for a state
// of its own store: a file is somebody else's, and the program that loads
// one says what is wrong with it and ends. The twin of
// a_file_is_held_to_the_deployment_root_and_refused_in_the_plain_words in
// rust/node/psinode/tests/light_records.rs. (The file as the tool made it
// is loaded: the case above.)
TEST_CASE("a snapshot file is held to the deployment root", "[snapshot-tools][no-service]")
{
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto made = makeChain(dir.path / "a", nullptr, true);
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes  = bytesOf(file);
   const auto footer = footerOf(bytes);
   REQUIRE(footer.checksum.has_value());
   const auto rows = rowsOf(bytes);
   REQUIRE_THAT(fileOf(bytes, rows), sameBytesAs(bytes));
   const auto native = static_cast<std::uint32_t>(DbId::native);
   const auto log    = static_cast<std::uint32_t>(DbId::blockLog);

   // The file of these rows under the checksum of the rows themselves: a
   // file's own checksum is no hindrance to whoever makes the file, and
   // the producer of this chain has no key, so its empty signature is its
   // signature of any state. What refuses such a file is the check.
   const auto fileWith = [&](const std::vector<FileRow>& changed)
   {
      KvMerkle merkle;
      for (const auto& row : changed)
         if (row.db == native)
            merkle.push(KvMerkle::Item{row.key, row.value});
      auto checksum       = *footer.checksum;
      checksum.nativeRoot = std::move(merkle).root();
      return std::pair{withFooter(fileOf(bytes, changed), checksum, footer.signatures), checksum};
   };
   // (the control: the rows as they are give the file as it is)
   {
      const auto [same, checksum] = fileWith(rows);
      REQUIRE(checksum == *footer.checksum);
      REQUIRE_THAT(same, sameBytesAs(bytes));
   }
   const auto at = [&](std::uint32_t db, const std::vector<char>& key)
   {
      const auto pos = std::ranges::find_if(
          rows, [&](const FileRow& row) { return row.db == db && row.key == key; });
      REQUIRE(pos != rows.end());
      return static_cast<std::size_t>(pos - rows.begin());
   };
   const std::string noRoot    = "the header has no deploymentRoot";
   const std::string disagrees = "deployment directory disagrees with head commitment";

   // The state's head, and the root row of its tree: the row names the
   // root of the head's header
   const auto statusAt = at(native, keyBytes(statusKey()));
   const auto status   = psio::from_pssz<StatusRow>(rows[statusAt].value);
   REQUIRE(status.head.has_value());
   REQUIRE(status.head->blockId == made.id);
   REQUIRE(status.head->header.deploymentRoot.has_value());
   const auto rootAt = at(native, std::vector<char>{0, static_cast<char>(deploymentTable), 0});
   REQUIRE(rows[rootAt].value.size() == 41);
   CHECK(std::ranges::equal(
       std::span{rows[rootAt].value}.subspan(9), std::span{*status.head->header.deploymentRoot},
       [](char a, std::uint8_t b) { return static_cast<std::uint8_t>(a) == b; }));

   // A header of the block log without the root: each block of a file
   // that carries the whole block log, the head's own among them
   const auto whole = (dir.path / "whole.snapshot").string();
   {
      auto [ran, said] =
          tool(dir.path, "create-snapshot", {"--blocks", (dir.path / "a").string(), whole});
      INFO(said);
      REQUIRE(ran == 0);
   }
   const auto wholeBytes = bytesOf(whole);
   const auto headers    = headersOf(wholeBytes);
   REQUIRE(headers.size() >= 2);
   bool headInLog = false;
   for (const auto& header : headers)
   {
      REQUIRE(header.deploymentRoot.has_value());
      headInLog = headInLog || header.blockNum == status.head->header.blockNum;
      // (the chain's first block is held to the chain's id before its
      // header is read for anything else: with another header it is
      // another block)
      const bool first = header.blockNum == headers.front().blockNum;
      refused(dir.path, "no-root-" + std::to_string(header.blockNum),
              withHeader(wholeBytes, header.blockNum,
                         [](BlockHeader& changed) { changed.deploymentRoot.reset(); }),
              first ? "Snapshot chainId is inconsistent with block log" : noRoot);
   }
   REQUIRE(headInLog);

   // The state has another tree than its head's header names: another
   // hash under the root row, and no root row
   {
      auto other = rows;
      other[rootAt].value[40] ^= 1;
      refused(dir.path, "root-other", fileWith(other).first, disagrees);
   }
   {
      auto other = rows;
      other.erase(other.begin() + rootAt);
      refused(dir.path, "root-none", fileWith(other).first, disagrees);
   }
   // A root row that is no link: a byte short, and more bits of an
   // account than an account has
   {
      auto other = rows;
      other[rootAt].value.pop_back();
      refused(dir.path, "root-short", fileWith(other).first, "invalid deployment link length");
   }
   {
      auto other             = rows;
      other[rootAt].value[8] = 65;
      refused(dir.path, "root-bits", fileWith(other).first, "invalid deployment prefix");
   }

   // The head with another header, under the id that header has: in the
   // status row of a file that does not carry the head's block
   REQUIRE(std::ranges::none_of(headersOf(bytes), [&](const BlockHeader& header)
                                { return header.blockNum == status.head->header.blockNum; }));
   const auto withHead = [&](const std::function<void(BlockHeader&)>& change)
   {
      auto changed = status;
      change(changed.head->header);
      changed.head->blockId = BlockInfo{changed.head->header}.blockId;
      auto       other      = rows;
      const auto value      = psio::to_pssz(changed);
      other[statusAt].value = std::vector<char>{value.begin(), value.end()};
      return fileWith(other).first;
   };
   // (the control: the head's header as it is, written back the same
   // way, is the file)
   CHECK_THAT(withHead([](BlockHeader&) {}), sameBytesAs(bytes));
   // The head's header names a root the state's tree does not have
   refused(dir.path, "head-other",
           withHead([](BlockHeader& header) { (*header.deploymentRoot)[0] ^= 1; }), disagrees);
   // The head's header has no root: the check is the state's own, of a
   // header no row of the block log shows
   refused(dir.path, "head-no-root",
           withHead([](BlockHeader& header) { header.deploymentRoot.reset(); }), noRoot);
}

// How many producers have signed a state is a count of producers, not of
// signatures: of a BFT set of n, (n + 2) / 3 (psibase/SnapshotThreshold.hpp;
// doc/consensus/vectors/snapshot-signature-threshold.json), two of four. A
// node keeps the signatures in the order they arrived, and a row or a file
// can have one producer's twice. The tool that writes a file and the tool
// that loads one count each producer once, as the node does
// (ForkDb::verifySnapshotSignatures), so no file is written that is not
// loaded.
//
// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("the snapshot tools count the producers that signed a state",
          "[snapshot-tools][four]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto keys = keysOfFour();
   const auto made = makeChainOfFour(dir.path / "a", keys);
   INFO("the snapshot is of block " << made.num << ", the head is block " << made.head);
   REQUIRE(made.head > made.num);
   REQUIRE(made.checksum.headDelta.has_value());
   // Each of the four signed, with its key
   REQUIRE(made.signatures.size() == 4);
   auto of = [&](std::size_t i)
   {
      auto pos = std::ranges::find(made.signatures, AccountNumber{four[i]},
                                   &snapshot::StateSignature::account);
      REQUIRE(pos != made.signatures.end());
      CHECK(pos->claim == claimOf(keys[i]->key()));
      CHECK(!pos->rawData.empty());
      return *pos;
   };
   const auto a = of(0), b = of(1), c = of(2), d = of(3);
   auto       same = [](const std::vector<snapshot::StateSignature>& lhs,
                        const std::vector<snapshot::StateSignature>& rhs)
   {
      return std::ranges::equal(
          lhs, rhs, [](const auto& l, const auto& r)
          { return l.account == r.account && l.claim == r.claim && l.rawData == r.rawData; });
   };

   // The file of the directory as the nodes left it: the four signatures
   // in the order of the row. It is loaded.
   const auto source = (dir.path / "a").string();
   const auto file   = dir.path / "a.snapshot";
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {source, file.string()});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes  = bytesOf(file);
   const auto footer = footerOf(bytes);
   REQUIRE(footer.checksum.has_value());
   CHECK(*footer.checksum == made.checksum);
   CHECK(same(footer.signatures, made.signatures));
   {
      auto [status, said] = load(dir.path, dir.path / "b", file.string());
      INFO(said);
      CHECK(status == 0);
      CHECK_THAT(said, ContainsSubstring("Verified signature"));
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
      CHECK_THAT(said, ContainsSubstring("Head: " + hexOf(made.id)));
      CHECK(storedReference(dir.path / "b", made.id) == made.checksum.headDelta);
   }

   // The tool that loads a file. One producer is not enough, and is not
   // more when its signature is there twice.
   for (const auto& [name, signatures] :
        {std::pair{"load-once", std::vector{a}}, std::pair{"load-twice", std::vector{a, a}},
         std::pair{"load-three-times", std::vector{c, c, c}}})
   {
      auto said = refused(dir.path, name, withFooter(bytes, footer.checksum, signatures),
                          "Not enough block producer signatures on snapshot");
      INFO(said);
      CHECK_THAT(said, ContainsSubstring("Good signature from " + signatures[0].account.str()));
      CHECK(said.find("Verified signature") == std::string::npos);
   }
   // Two producers are enough, in either order and with one of them twice
   for (const auto& [name, signatures] :
        {std::pair{"load-two", std::vector{a, b}}, std::pair{"load-two-other", std::vector{d, b}},
         std::pair{"load-two-and-again", std::vector{a, a, b}}})
   {
      INFO(name);
      auto [status, said] = loaded(dir.path, name, withFooter(bytes, footer.checksum, signatures));
      INFO(said);
      CHECK(status == 0);
      CHECK_THAT(said, ContainsSubstring("Verified signature"));
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
   }

   // The tool that writes a file, on the directory with other signatures
   // in the snapshot's row. No file of a state one producer signed, twice
   // or not: no loader takes it.
   for (const auto& signatures : {std::vector{a}, std::vector{a, a}, std::vector{c, c, c}})
   {
      INFO(signatures.size() << " signature(s) of " << signatures[0].account.str());
      setSignatures(dir.path / "a", made.id, signatures);
      const auto other    = dir.path / "none.snapshot";
      auto [status, said] = tool(dir.path, "create-snapshot", {source, other.string()});
      INFO(said);
      CHECK(status == 1);
      CHECK_THAT(said, ContainsSubstring("No verified snapshot available"));
      CHECK(!std::filesystem::exists(other));
   }
   // A file of a state two producers signed, with the signatures the row
   // has: the file that was loaded above
   {
      const std::vector signatures{a, a, b};
      setSignatures(dir.path / "a", made.id, signatures);
      const auto other    = dir.path / "two.snapshot";
      auto [status, said] = tool(dir.path, "create-snapshot", {source, other.string()});
      INFO(said);
      REQUIRE(status == 0);
      CHECK_THAT(bytesOf(other), sameBytesAs(withFooter(bytes, footer.checksum, signatures)));
   }
}

// doc/consensus/header-v2.md, L5 and L6, where a snapshot file is loaded.
// A file carries the headers of the chain's changes of consensus, and the
// tool takes them through its validator
// (programs/snapshot/LightValidator.hpp), which holds each header that
// announces a change to both rules, L6 first.
//
// The chain's second change is of the producers alone (their order), and
// its file is loaded: the headers of the change, with the proof that the
// change became irreversible under both sets. The same file is not loaded
// when the header that announces the change announces one of the verify
// services with it, or a claim under a service the consensus does not list
// (L5), or when a header that follows it, while the change is pending,
// announces a change (L6).
//
// KNOWN TO FAIL, gofractally/psibase#3275: the C++ snapshot tools name a claim's checker by
// its account; the Rust tester reads that number as the id of code, and the chain holds none.
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("the loader of a snapshot file holds the headers of a change of consensus to L5 and L6",
          "[snapshot-tools][four]" KNOWN_TO_FAIL_ON_THE_RUST_TESTER)
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   TempDir dir{"snapshot-tools"};
   std::filesystem::create_directories(dir.path);
   const auto keys = keysOfFour();
   const auto made = makeChainOfFour(dir.path / "a", keys);
   const auto file = (dir.path / "a.snapshot").string();
   {
      auto [status, said] = tool(dir.path, "create-snapshot", {(dir.path / "a").string(), file});
      INFO(said);
      REQUIRE(status == 0);
   }
   const auto bytes   = bytesOf(file);
   const auto headers = headersOf(bytes);
   // The headers the file has: of the chain's first block, which announces
   // the four, and of the second change: the block that announces the
   // other order, and what follows it until the change has ended.
   std::vector<std::size_t> announce;
   for (std::size_t i = 0; i < headers.size(); ++i)
      if (headers[i].newConsensus)
         announce.push_back(i);
   REQUIRE(announce.size() == 2);
   REQUIRE(announce[0] == 0);
   CHECK(headers[0].blockNum == 2);
   REQUIRE(announce[1] + 1 < headers.size());
   const auto& start   = headers[announce[1]];
   const auto& pending = headers[announce[1] + 1];
   const auto& end     = headers.back();
   INFO("the second change is announced by block " << start.blockNum << " and ends with block "
                                                   << end.blockNum << "; the snapshot is of block "
                                                   << made.num);
   CHECK(end.commitNum >= start.blockNum);
   CHECK(end.blockNum < made.num);
   for (std::size_t i = announce[1] + 1; i + 1 < headers.size(); ++i)
      CHECK(headers[i].commitNum < start.blockNum);
   const Consensus first  = *headers[0].newConsensus;
   const Consensus second = *start.newConsensus;
   CHECK(consensusChange::producersDiffer(first, second));
   CHECK(!consensusChange::servicesDiffer(first, second));
   REQUIRE(!first.services.empty());

   // (a header written again by this test is the bytes it was)
   CHECK_THAT(withHeader(bytes, start.blockNum, [](BlockHeader&) {}), sameBytesAs(bytes));
   CHECK_THAT(withHeader(bytes, pending.blockNum, [](BlockHeader&) {}), sameBytesAs(bytes));
   // The file is loaded
   {
      auto [status, said] = load(dir.path, dir.path / "b", file);
      INFO(said);
      CHECK(status == 0);
      CHECK_THAT(said, ContainsSubstring("Verified signature"));
      CHECK_THAT(said, ContainsSubstring("Snapshot successfully loaded"));
      CHECK_THAT(said, ContainsSubstring("Head: " + hexOf(made.id)));
   }

   // The rows of the data of blocks the file has, and what a directory
   // has of them when the file is loaded: the data of a block is kept
   // only if it passes the check the data of the end of a change gets
   // (gofractally/psibase#2502). That is the data of the block that ends
   // the second change, and of the block that announces it if the file
   // has it (a confirm of that block by the producers before and after).
   // The first block's is not (no producers before it), nor is any that
   // does not pass.
   {
      auto ownRow = [](const std::filesystem::path& where, const std::vector<char>& k)
      {
         SharedDatabase database{where, sizes, storage::open_mode::read_only};
         auto           writer = database.createWriter();
         return database.kvGetSubjective(*writer, DbId::nativeSubjective, k);
      };
      auto keyOfData = [](const Checksum256& id)
      {
         const auto k = psio::to_key(blockDataKey(id));
         return std::vector<char>{k.begin(), k.end()};
      };
      std::map<BlockNum, std::vector<char>> data;
      for (const auto& row : rowsOf(bytes))
         if (row.db == static_cast<std::uint32_t>(DbId::nativeSubjective))
            for (const auto& header : headers)
               if (std::ranges::equal(row.key, keyOfData(BlockInfo{header}.blockId)))
                  data[header.blockNum] = row.value;
      INFO("the file has the data of " << data.size() << " blocks");
      for (const auto& [num, value] : data)
      {
         INFO("the data of block " << num);
         const auto has = ownRow(dir.path / "b", keyOfData(BlockInfo{
                                                     *std::ranges::find(headers, num,
                                                                        &BlockHeader::blockNum)}
                                                     .blockId));
         CHECK(has.has_value() == (num >= start.blockNum));
         if (has)
            CHECK(*has == value);
      }
      REQUIRE(data.contains(end.blockNum));
      // The writer gives the data of the block that ends a change and of
      // no other
      REQUIRE(!data.contains(start.blockNum));
      const auto startId = BlockInfo{start}.blockId;
      const auto endId   = BlockInfo{end}.blockId;
      // The node the file was made of has the data of the block that
      // announces the change: a confirm of that block by both sets
      const auto row17 = ownRow(dir.path / "a", keyOfData(startId));
      REQUIRE(row17.has_value());
      const auto trueAux = psio::from_pssz<BlockDataRow>(*row17).auxConsensusData.value();
      const auto true17  = psio::from_pssz<BlockConfirm>(trueAux);
      REQUIRE(true17.blockNum == start.blockNum);
      REQUIRE(true17.nextCommits.has_value());
      REQUIRE(!true17.commits.empty());
      REQUIRE(!true17.commits[0].signature.empty());
      // (what the file has for the block that ends the change: a confirm
      // by both sets too, of a block that is not one of the change's
      // when the block that announces it is pushed)
      const auto endAux = psio::from_pssz<BlockDataRow>(data[end.blockNum]).auxConsensusData.value();
      REQUIRE(psio::from_pssz<BlockConfirm>(endAux).blockNum > start.blockNum);
      // That confirm as the data of the block that announces the change
      // (a header of a change that is pending when it is pushed): it
      // holds, and the directory has the row
      {
         const auto ran = loaded(dir.path, "data-true", withData(bytes, startId, trueAux));
         INFO(ran.said);
         CHECK(ran.status == 0);
         CHECK(ownRow(dir.path / "data-true", keyOfData(startId)) ==
               std::optional{psio::to_pssz(BlockDataRow{startId, trueAux})});
         CHECK(ownRow(dir.path / "data-true", keyOfData(endId)) == std::optional{data[end.blockNum]});
      }
      // The data of the block that announces the change, made up: the
      // file is loaded, and the directory has no row of it; the data of
      // the block that ends the change is there as it was
      auto noNext = true17;
      noNext.nextCommits.reset();
      auto flipped = true17;
      flipped.commits[0].signature.back() ^= 1;
      auto flippedNext = true17;
      flippedNext.nextCommits->back().signature.back() ^= 1;
      const std::vector<std::pair<std::string, std::vector<char>>> madeUp = {
          {"bytes", {'b', 'y', 't', 'e', 's'}},
          {"nobody",
           psio::to_pssz(BlockConfirm{start.blockNum, {}, std::vector<ProducerConfirm>{}})},
          {"no-next", psio::to_pssz(noNext)},
          {"flipped", psio::to_pssz(flipped)},
          {"flipped-next", psio::to_pssz(flippedNext)},
          // (a true confirm, of a block that is not one of the change's
          // when the header is pushed)
          {"the-ends", endAux},
      };
      for (const auto& [name, aux] : madeUp)
      {
         INFO("the data of block " << start.blockNum << " made up: " << name);
         const auto ran = loaded(dir.path, "data-" + name, withData(bytes, startId, aux));
         INFO(ran.said);
         CHECK(ran.status == 0);
         CHECK(!ownRow(dir.path / ("data-" + name), keyOfData(startId)).has_value());
         CHECK(ownRow(dir.path / ("data-" + name), keyOfData(endId)) ==
               std::optional{data[end.blockNum]});
      }
      // The data of the block that ends the change, made up: refused, as
      // it was
      refused(dir.path, "data-end",
              withData(bytes, endId,
                       psio::to_pssz(BlockConfirm{start.blockNum, {},
                                                  std::vector<ProducerConfirm>{}})),
              "Not enough confirmations");
      // The block the data of the end names is from the block the end
      // commits to the end itself, as for a block that arrives. A block
      // after it:
      refused(dir.path, "data-end-after",
              withData(bytes, endId,
                       psio::to_pssz(BlockConfirm{end.blockNum + 1, {},
                                                  std::vector<ProducerConfirm>{}})),
              "blockNum out of range");
      // The true confirm of the block that announces the change, as the
      // data of the end: a confirm of a block of the change by both sets.
      // If the end commits a later block it is of a block before the
      // range; if the end commits that block, it is what proves the end.
      INFO("the end commits block " << end.commitNum);
      if (end.commitNum > start.blockNum)
      {
         refused(dir.path, "data-end-before", withData(bytes, endId, trueAux),
                 "blockNum out of range");
      }
      else
      {
         const auto ran = loaded(dir.path, "data-end-before", withData(bytes, endId, trueAux));
         INFO(ran.said);
         CHECK(ran.status == 0);
         CHECK(ownRow(dir.path / "data-end-before", keyOfData(endId)) ==
               std::optional{psio::to_pssz(BlockDataRow{endId, trueAux})});
      }
      // The same confirm with a header that ends the change by committing
      // the block AFTER the one that announces it: a true confirm of a
      // block of the change, of a block before the one the end commits.
      // (The header is of this test's making; nothing but the range
      // tells the loader so: the end of a change under BFT is held to
      // its data, and no block of the file follows it.)
      if (start.blockNum + 1 <= end.blockNum)
      {
         auto later      = end;
         later.commitNum = start.blockNum + 1;
         refused(dir.path, "data-end-commits-later",
                 withData(withHeader(bytes, end.blockNum,
                                     [&](BlockHeader& header) { header.commitNum = later.commitNum; }),
                          BlockInfo{later}.blockId, trueAux),
                 "blockNum out of range");
      }
      std::cout << "MEASURE the four-chain: the second change is announced by block "
                << start.blockNum << " and ended by block " << end.blockNum << ", which commits block "
                << end.commitNum << std::endl;
   }

   // L5: the header announces the other order and another configuration
   // of the verify services' code
   refused(dir.path, "both",
           withHeader(bytes, start.blockNum, [](BlockHeader& header)
                      { header.newConsensus->wasmConfig.numExecutionMemories += 1; }),
           consensusChange::changesBoth);
   // ... or the other order and one verify service fewer
   refused(dir.path, "both-fewer",
           withHeader(bytes, start.blockNum,
                      [](BlockHeader& header) { header.newConsensus->services.clear(); }),
           consensusChange::changesBoth);
   // L5: a producer's claim under a service the consensus does not list
   refused(dir.path, "claim",
           withHeader(bytes, start.blockNum,
                      [](BlockHeader& header)
                      {
                         std::visit([](auto& c)
                                    { c.producers[0].auth.verifier = sha256("nobody", 6); },
                                    header.newConsensus->data);
                      }),
           consensusChange::claimWithoutService);
   // L6: a header announces while the change is pending, whatever it
   // announces: the pending consensus again, or the current one
   refused(dir.path, "pending-again",
           withHeader(bytes, pending.blockNum,
                      [&](BlockHeader& header) { header.newConsensus = second; }),
           consensusChange::changePending);
   refused(dir.path, "pending-current",
           withHeader(bytes, pending.blockNum,
                      [&](BlockHeader& header) { header.newConsensus = first; }),
           consensusChange::changePending);
   // The blocks a file gives are a chain where they follow one another
   // (gofractally/psibase#2502). The file above has no two such blocks
   // (the first block, and of the second change the block that announces
   // it and the one that ends it). So the headers of more blocks are put
   // into its block log, from a file of the same chain made with the
   // whole log: the block after the one that announces, the two before
   // the snapshot's block, and the snapshot's block.
   {
      const auto whole = (dir.path / "a-blocks.snapshot").string();
      auto [status, said] =
          tool(dir.path, "create-snapshot", {"--blocks", (dir.path / "a").string(), whole});
      INFO(said);
      REQUIRE(status == 0);
      const auto all  = bytesOf(whole);
      const auto logs = headersOf(all);
      REQUIRE(logs.size() >= 3);
      INFO("the file with the block log has blocks " << logs.front().blockNum << " to "
                                                     << logs.back().blockNum);
      REQUIRE(logs.back().blockNum == made.num);
      REQUIRE(start.blockNum + 1 < end.blockNum);
      REQUIRE(end.blockNum + 3 < made.num);
      const auto before = made.num - 1;
      const auto more =
          withBlocksOf(bytes, all, {start.blockNum + 1, before - 1, before, made.num});
      {
         const auto ran = loaded(dir.path, "more-blocks", more);
         INFO(ran.said);
         CHECK(ran.status == 0);
         CHECK_THAT(ran.said, ContainsSubstring("Head: " + hexOf(made.id)));
      }
      auto       other = [](BlockHeader& header) { header.producer = AccountNumber{"nobody"}; };
      const auto text  = [](BlockNum num)
      {
         return "a header of the snapshot does not link to the block after it: block " +
                std::to_string(num) + "\n";
      };
      // A made-up block in the place of one the next block of the file
      // builds on is refused, whatever it announces
      refused(dir.path, "link-middle", withHeader(more, start.blockNum, other, false, true),
              text(start.blockNum));
      // ... and so is the block that announces the change with what L5
      // refuses, where the next block was not made to build on it
      refused(dir.path, "link-before-l5",
              withHeader(more, start.blockNum,
                         [](BlockHeader& header) { header.newConsensus->services.clear(); },
                         false, true),
              text(start.blockNum));
      // (made to build on it, and the block that ends the change on that
      // one, the same header is refused for what it announces)
      refused(dir.path, "linked-l5",
              withHeader(more, start.blockNum,
                         [](BlockHeader& header) { header.newConsensus->services.clear(); }),
              consensusChange::changesBoth);
      // The block before the snapshot's is the one the snapshot's block
      // builds on
      refused(dir.path, "link-before-head", withHeader(more, before, other, false, true),
              text(before));
      // ... also where it was made to build on a made-up block before it
      refused(dir.path, "link-two-before-head", withHeader(more, before - 1, other),
              text(before));
      // ... and a block at the number of the snapshot's block is that
      // block
      refused(dir.path, "link-at-head", withHeader(more, made.num, other, false, true),
              text(made.num));
      // gofractally/psibase#2505: the file made with the whole block log
      // has the rows of the data of blocks that the file without has (the
      // writer walks the changes of producers for both): the same rows in
      // the same order, the row of the block that ends the second change
      // among them. It has every block once. And it is loaded: the block
      // that ends the change comes with what proves it.
      {
         using OwnRows = std::vector<std::pair<std::vector<char>, std::vector<char>>>;
         auto ownOf    = [](const std::vector<char>& from)
         {
            OwnRows rows;
            for (const auto& row : rowsOf(from))
               if (row.db == static_cast<std::uint32_t>(DbId::nativeSubjective))
                  rows.emplace_back(row.key, row.value);
            return rows;
         };
         const auto own = ownOf(all);
         INFO("the file with the block log has " << own.size()
                                                 << " rows of the node's own database");
         CHECK(!own.empty());
         CHECK(own == ownOf(bytes));
         const auto        endKeyBytes = psio::to_key(blockDataKey(BlockInfo{end}.blockId));
         std::vector<char> endKey{endKeyBytes.begin(), endKeyBytes.end()};
         const auto        endRow =
             std::ranges::find(own, endKey, [](const auto& row) { return row.first; });
         REQUIRE(endRow != own.end());
         REQUIRE(logs.front().blockNum == 2);
         for (std::size_t i = 1; i < logs.size(); ++i)
            CHECK(logs[i].blockNum == logs[i - 1].blockNum + 1);
         auto [loadStatus, loadSaid] = load(dir.path, dir.path / "whole", whole);
         INFO(loadSaid);
         CHECK(loadStatus == 0);
         CHECK_THAT(loadSaid, ContainsSubstring("Verified signature"));
         CHECK_THAT(loadSaid, ContainsSubstring("Snapshot successfully loaded"));
         CHECK_THAT(loadSaid, ContainsSubstring("Head: " + hexOf(made.id)));
         if (loadStatus == 0)
         {
            SharedDatabase database{dir.path / "whole", sizes, storage::open_mode::read_only};
            auto           writer = database.createWriter();
            const auto has = database.kvGetSubjective(*writer, DbId::nativeSubjective, endKey);
            CHECK(has == endRow->second);
         }
      }
   }
   // (The block these two change is one whose data the file has, when the
   // change ends with the block after the one that announces it. The
   // header changed and the data left under the id the block had: the
   // file has a row of the node's own database that is of none of its
   // blocks, and is refused for that before a header is looked at.)
   {
      const auto was = psio::to_key(blockDataKey(BlockInfo{pending}.blockId));
      const bool has = std::ranges::any_of(
          rowsOf(bytes), [&](const FileRow& row)
          {
             return row.db == static_cast<std::uint32_t>(DbId::nativeSubjective) &&
                    std::ranges::equal(row.key, was);
          });
      CHECK(has == (pending.blockNum == end.blockNum));
      if (has)
         refused(dir.path, "pending-data-left",
                 withHeader(bytes, pending.blockNum,
                            [&](BlockHeader& header) { header.newConsensus = second; }, true),
                 "the snapshot holds a row of the node's own database that is not the data of "
                 "one of its blocks: key " +
                     psio::to_hex(was.begin(), was.end()) + "\n");
   }
}

// The rows of the node's own database (65) a snapshot file may bring: the
// rule the two tools share (psibase/SnapshotOwnRows.hpp), held to the cases
// both nodes read (doc/consensus/vectors/snapshot-own-rows.json; the Rust
// node: rust/node/psinode/tests/snapshot_own_rows_vector.rs, which also
// writes the file). The whole files with such rows are in the cases above.
TEST_CASE("the rows of the node's own database a snapshot file may bring: the vectors",
          "[snapshot-tools][own-rows-vector]")
{
   rapidjson::Document doc;
   {
      std::ifstream in{PSIBASE_SNAPSHOT_OWN_ROWS_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
   }
   // What the loader says of a file it refuses for such a row
   CHECK(std::string_view{doc["refusal"].GetString(), doc["refusal"].GetStringLength()} ==
         psibase::snapshot::notBlockData);
   auto unhex = [](const rapidjson::Value& text)
   {
      const std::string_view digits{text.GetString(), text.GetStringLength()};
      // (upper-case, as the tools print a key)
      REQUIRE(digits.size() % 2 == 0);
      REQUIRE(digits.find_first_not_of("0123456789ABCDEF") == std::string_view::npos);
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'A' + 10; };
      std::vector<char> bytes;
      for (std::size_t i = 0; i < digits.size(); i += 2)
         bytes.push_back(static_cast<char>(digit(digits[i]) * 16 + digit(digits[i + 1])));
      return bytes;
   };
   std::size_t taken   = 0;
   std::size_t refused = 0;
   for (const auto& c : doc["cases"].GetArray())
   {
      INFO(c["name"].GetString());
      std::set<psibase::Checksum256> blocks;
      for (const auto& text : c["logIds"].GetArray())
      {
         const auto bytes = unhex(text);
         psibase::Checksum256 id;
         REQUIRE(bytes.size() == id.size());
         std::memcpy(id.data(), bytes.data(), id.size());
         blocks.insert(id);
      }
      const auto key      = unhex(c["key"]);
      const auto value    = unhex(c["value"]);
      const bool expected = c["taken"].GetBool();
      CHECK(psibase::snapshot::isBlockDataOf(blocks, key, value) == expected);
      // With no block in the log nothing is taken
      CHECK(!psibase::snapshot::isBlockDataOf({}, key, value));
      ++(expected ? taken : refused);
   }
   // (the file cannot lose its cases unseen)
   CHECK(taken == 4);
   CHECK(refused == 17);
}
