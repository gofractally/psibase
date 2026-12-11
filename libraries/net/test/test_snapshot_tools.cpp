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
// The last case is of a chain whose producer has no key: its state
// signature is the empty one and no other (doc/consensus/header-v2.md,
// L4), by the cases of doc/consensus/vectors/claim-without-service.json.
//
// The tools are built by the wasm part of the build
// (share/psibase/wasm/psibase-*-snapshot.wasm under the build directory),
// like the services this program's chains run.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/SnapshotHeader.hpp>
#include <psibase/cft.hpp>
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
#include <memory>
#include <optional>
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
   // node is stopped.
   Made makeChain(const std::filesystem::path&          dir,
                  const std::shared_ptr<OpenSSLProver>& key,
                  bool                                  deltas)
   {
      Made                    result;
      boost::asio::io_context ctx;
      auto                    prover = std::make_shared<CompoundProver>();
      if (key)
         prover->add(key);
      const Claim claim = key ? key->get() : Claim{};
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
   // of the installation, and then calls x-http, which calls x-admin,
   // x-basic and x-peers, which open their tables through x-db. A build
   // tree has the services and may not have the packages (they need the
   // user interfaces), so the directory a file is loaded into gets these
   // five here, as the rows the tester itself writes. A directory with
   // any local service is left to its owner by the tester, so the tool
   // runs the same with and without the packages.
   void withLocalServices(const std::filesystem::path& dir)
   {
      SharedDatabase database{dir, sizes};
      auto           writer = database.createWriter();
      for (auto [account, file] :
           {std::pair{"x-http", "XHttp.wasm"}, std::pair{"x-admin", "XAdmin.wasm"},
            std::pair{"x-basic", "XBasic.wasm"}, std::pair{"x-peers", "XPeers.wasm"},
            std::pair{"x-db", "XDb.wasm"}})
      {
         REQUIRE(std::filesystem::exists(file));
         const auto code = bytesOf(file);
         CodeRow    codeRow{
                .codeNum  = AccountNumber{account},
                .flags    = CodeRow::isPrivileged,
                .codeHash = sha256(code.data(), code.size()),
         };
         database.kvPutSubjective(*writer, DbId::nativeSubjective, psio::to_key(codeRow.key()),
                                  psio::to_pssz(codeRow));
         CodeByHashRow codeByHashRow{
             .codeHash = codeRow.codeHash,
             .code     = {code.begin(), code.end()},
         };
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
}  // namespace

TEST_CASE("the snapshot tools carry the reference of the head's delta", "[snapshot-tools]")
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
      CHECK(bytesOf(again) == bytes);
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
          {AccountNumber{"a"}, key->get(), key->prove(info, key->get())}};
   };
   // (the control: the same footer written by this test is loaded)
   {
      const auto target = dir.path / "control";
      const auto other  = (dir.path / "control.snapshot").string();
      const auto same   = withFooter(bytes, footer.checksum, footer.signatures);
      CHECK(same == bytes);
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
TEST_CASE("a load that fails leaves the place of the database as it found it", "[snapshot-tools]")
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
                                {{AccountNumber{"a"}, key->get(), key->prove(info, key->get())}}));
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
