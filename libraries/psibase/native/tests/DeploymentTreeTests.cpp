// The deployment tree (doc/consensus/deployment-directory.md): the leaf,
// the tree and its rows of native table 33, the form of such a row in a
// state delta, and the end of a block as a node makes it
// (BlockContext::writeRevision).
//
// What the node has is held to two things that are not its code: the
// vectors (doc/consensus/vectors/deployment-tree.json, which the Rust node
// and library run too), and a model written here from the document's
// words alone: the leaf of 4.2 to 4.4 from an account's two rows, and the
// tree of 5.1 to 5.3 built whole from the set of leaves, top down. The
// node changes its tree one account at a time, bottom up; the model never
// does.
//
// The rows are written to a block's state as a transaction's writes are:
// in a nested write session of the block's database, kept or abandoned.
// The write checks of a service's put (NativeFunctions.cpp) are not on
// that road: their own tests hold them.

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/crypto.hpp>
#include <psibase/deploymentTree.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/stateDelta.hpp>

#include <rapidjson/document.h>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <bit>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   using Bytes = std::vector<char>;
   // Rows by key, both in hex: the order of the keys is the order of
   // their bytes
   using RowMap = std::map<std::string, std::string>;

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       text;
      for (char byte : bytes)
      {
         text.push_back(digits[static_cast<unsigned char>(byte) >> 4]);
         text.push_back(digits[static_cast<unsigned char>(byte) & 15]);
      }
      return text;
   }
   std::string hex(const Checksum256& hash)
   {
      return hex(std::span<const char>{reinterpret_cast<const char*>(hash.data()), hash.size()});
   }
   Bytes unhex(std::string_view text)
   {
      auto  digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      Bytes bytes;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         bytes.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return bytes;
   }
   Checksum256 hashOfHex(std::string_view text)
   {
      const auto  bytes = unhex(text);
      Checksum256 hash{};
      REQUIRE(bytes.size() == hash.size());
      std::copy(bytes.begin(), bytes.end(), reinterpret_cast<char*>(hash.data()));
      return hash;
   }
   Checksum256 filled(unsigned char byte)
   {
      Checksum256 hash;
      hash.fill(byte);
      return hash;
   }
   void append(Bytes& out, const Checksum256& hash)
   {
      out.insert(out.end(), hash.begin(), hash.end());
   }
   void appendBigEndian(Bytes& out, std::uint64_t value)
   {
      for (int i = 0; i < 8; ++i)
         out.push_back(static_cast<char>(value >> (56 - 8 * i)));
   }

   // ---- the model: a leaf (4.2 to 4.4) ----

   // What a state holds for one account: its code row's hash, vm type and
   // vm version, and its entries
   struct AccountRows
   {
      std::optional<std::tuple<Checksum256, std::uint8_t, std::uint8_t>> code;
      std::vector<std::pair<std::uint8_t, Checksum256>>                  entries;
   };

   // The bytes hashed for the account's leaf and the leaf's row; nothing
   // where the account has no leaf
   std::optional<std::pair<Bytes, Bytes>> leafOf(std::uint64_t account, const AccountRows& rows)
   {
      // (a number whose primary is 0 is no account: 0 to 255)
      if (account >> 8 == 0)
         return std::nullopt;
      const Checksum256 zeros{};
      Checksum256       site{}, code{};
      char              vm[2] = {0, 0};
      Bytes             further;
      if (rows.code && std::get<0>(*rows.code) != zeros)
      {
         code  = std::get<0>(*rows.code);
         vm[0] = static_cast<char>(std::get<1>(*rows.code));
         vm[1] = static_cast<char>(std::get<2>(*rows.code));
      }
      for (const auto& [kind, hash] : rows.entries)
      {
         if (kind == 1)
            site = hash;
         else
         {
            further.push_back(static_cast<char>(kind));
            append(further, hash);
         }
      }
      if (site == zeros && code == zeros && further.empty())
         return std::nullopt;
      Bytes row;
      append(row, site);
      append(row, code);
      row.push_back(vm[0]);
      row.push_back(vm[1]);
      row.insert(row.end(), further.begin(), further.end());
      Bytes hashed{0x40};
      for (int i = 0; i < 8; ++i)
         hashed.push_back(static_cast<char>(account >> (8 * i)));
      hashed.insert(hashed.end(), row.begin(), row.end());
      return std::pair{hashed, row};
   }

   // ---- the model: the tree (5.1 to 5.3) ----

   Bytes nodeKey(std::uint8_t len, std::uint64_t prefix)
   {
      Bytes key{0, 33, 1, static_cast<char>(len)};
      appendBigEndian(key, prefix);
      return key;
   }
   const Bytes rootRowKey{0, 33, 0};

   struct Named
   {
      std::uint64_t prefix;
      std::uint8_t  len;
      Checksum256   hash;
   };
   Bytes link(const Named& node)
   {
      Bytes bytes;
      appendBigEndian(bytes, node.prefix);
      bytes.push_back(static_cast<char>(node.len));
      append(bytes, node.hash);
      return bytes;
   }

   // By account: the leaf's hash and its row
   using Leaves = std::map<std::uint64_t, std::pair<Checksum256, Bytes>>;

   struct Model
   {
      Checksum256 root;
      RowMap      rows;
   };

   // The node over leaves that are in rising order of account: the leaf
   // itself, or the fork at the highest bit in which two of them differ,
   // the leaves with that bit clear on its left
   Named nodeOver(std::span<const std::pair<std::uint64_t, Checksum256>> leaves, RowMap& rows)
   {
      if (leaves.size() == 1)
         return {leaves[0].first, 64, leaves[0].second};
      const auto len =
          static_cast<std::uint8_t>(std::countl_zero(leaves.front().first ^ leaves.back().first));
      const auto bit   = static_cast<std::uint8_t>(63 - len);
      const auto split = std::ranges::find_if(
          leaves, [&](const auto& leaf) { return (leaf.first >> bit & 1) != 0; });
      const auto left =
          nodeOver(leaves.first(static_cast<std::size_t>(split - leaves.begin())), rows);
      const auto right =
          nodeOver(leaves.subspan(static_cast<std::size_t>(split - leaves.begin())), rows);
      Bytes hashed{0x41, static_cast<char>(bit)};
      append(hashed, left.hash);
      append(hashed, right.hash);
      const std::uint64_t prefix =
          len == 0 ? 0 : leaves.front().first & (~std::uint64_t{0} << (64 - len));
      auto       row   = link(left);
      const auto other = link(right);
      row.insert(row.end(), other.begin(), other.end());
      rows[hex(nodeKey(len, prefix))] = hex(row);
      return {prefix, len, sha256(hashed.data(), hashed.size())};
   }

   Model treeOf(const Leaves& leaves)
   {
      Model model;
      if (leaves.empty())
      {
         const char byte = 0x42;
         model.root      = sha256(&byte, 1);
         return model;
      }
      std::vector<std::pair<std::uint64_t, Checksum256>> named;
      for (const auto& [account, leaf] : leaves)
      {
         model.rows[hex(nodeKey(64, account))] = hex(leaf.second);
         named.emplace_back(account, leaf.first);
      }
      const auto top              = nodeOver(named, model.rows);
      model.rows[hex(rootRowKey)] = hex(link(top));
      model.root                  = top.hash;
      return model;
   }

   // ---- the vectors ----

   using Json = rapidjson::Value;

   rapidjson::Document load()
   {
      const std::string path = PSIBASE_DEPLOYMENT_TREE_VECTORS;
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
   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // One case of `leaves`: an account, its two rows, and what the file
   // says of its leaf (nothing: it has none)
   struct Form
   {
      std::string   name;
      std::uint64_t account = 0;
      AccountRows   rows;
      bool          hasLeaf = false;
      std::string   row, hashed, hash, key;
   };
   std::vector<Form> formsOf(const rapidjson::Document& file)
   {
      std::vector<Form> forms;
      for (const auto& item : file["leaves"].GetArray())
      {
         Form form;
         form.name    = text(item["name"]);
         form.account = std::stoull(text(item["account"]));
         if (!item["codeRow"].IsNull())
         {
            const auto& code = item["codeRow"];
            form.rows.code   = {hashOfHex(text(code["codeHash"])),
                                static_cast<std::uint8_t>(code["vmType"].GetUint()),
                                static_cast<std::uint8_t>(code["vmVersion"].GetUint())};
         }
         for (const auto& entry : item["entries"].GetArray())
            form.rows.entries.emplace_back(static_cast<std::uint8_t>(entry["kind"].GetUint()),
                                           hashOfHex(text(entry["hash"])));
         form.hasLeaf = item["hasLeaf"].GetBool();
         if (form.hasLeaf)
         {
            form.row    = text(item["row"]);
            form.hashed = text(item["hashed"]);
            form.hash   = text(item["hash"]);
            form.key    = text(item["key"]);
         }
         else
         {
            REQUIRE(item["row"].IsNull());
            REQUIRE(item["hash"].IsNull());
         }
         forms.push_back(std::move(form));
      }
      return forms;
   }

   // The two rows of the node's own types
   CodeRow codeRowOf(std::uint64_t account, const AccountRows& rows)
   {
      // (the flags are whatever they are: no part of a leaf is made of
      // them)
      return CodeRow{.codeNum   = AccountNumber{account},
                     .flags     = CodeRow::isPrivileged,
                     .codeHash  = std::get<0>(*rows.code),
                     .vmType    = std::get<1>(*rows.code),
                     .vmVersion = std::get<2>(*rows.code)};
   }
   CodeEntriesRow entriesRowOf(std::uint64_t account, const AccountRows& rows)
   {
      CodeEntriesRow row{.account = AccountNumber{account}};
      for (const auto& [kind, hash] : rows.entries)
         row.entries.push_back(CodeEntry{kind, hash});
      return row;
   }
   std::optional<deployment::Leaf> nodeLeafOf(std::uint64_t account, const AccountRows& rows)
   {
      std::optional<CodeRow>        code;
      std::optional<CodeEntriesRow> entries;
      if (rows.code)
         code = codeRowOf(account, rows);
      if (!rows.entries.empty())
         entries = entriesRowOf(account, rows);
      return deployment::Leaf::ofRows(AccountNumber{account}, code ? &*code : nullptr,
                                      entries ? &*entries : nullptr);
   }

   // ---- rows of the tree in memory ----

   // Every write goes through the check of a row's form in a state delta:
   // the rows the tree writes pass it
   struct Memory : deployment::Rows
   {
      std::optional<Bytes> read(std::span<const char> key) override
      {
         auto row = rows.find(hex(key));
         if (row == rows.end())
            return std::nullopt;
         return unhex(row->second);
      }
      void write(std::span<const char> key, std::optional<std::span<const char>> value) override
      {
         deployment::validate(key, value);
         if (value)
            rows[hex(key)] = hex(*value);
         else
            rows.erase(hex(key));
      }
      RowMap rows;
   };

   template <typename F>
   std::string refusal(F&& f)
   {
      try
      {
         f();
      }
      catch (const deployment::Refusal& e)
      {
         return e.what();
      }
      return "(not refused)";
   }
   template <typename F>
   std::string storeFailure(F&& f)
   {
      try
      {
         f();
      }
      catch (const StoreFailure& e)
      {
         return e.what();
      }
      return "(no failure of the store)";
   }

   // ---- a node ----

   // (module
   //   (memory 1)
   //   (func (export "start") (param i64))
   //   (func (export "called") (param i64 i64 i64 i32 i32)))
   const unsigned char transactWasm[] = {0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
                                         // types: (i64) -> (), (i64, i64, i64, i32, i32) -> ()
                                         0x01, 0x0d, 0x02, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x05, 0x7e,
                                         0x7e, 0x7e, 0x7f, 0x7f, 0x00,
                                         // functions: of type 0 and of type 1
                                         0x03, 0x03, 0x02, 0x00, 0x01,
                                         // memory: one page
                                         0x05, 0x03, 0x01, 0x00, 0x01,
                                         // exports: "start" is function 0, "called" is function 1
                                         0x07, 0x12, 0x02, 0x05, 's', 't', 'a', 'r', 't', 0x00,
                                         0x00, 0x06, 'c', 'a', 'l', 'l', 'e', 'd', 0x00, 0x01,
                                         // code: two empty bodies
                                         0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b};

   const storage::database_config sizes{1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27};

   // Every row of one table of `native` in a state
   RowMap tableOf(Database& db, std::uint8_t table)
   {
      RowMap rows;
      Bytes  from{0, static_cast<char>(table)};
      while (auto next = db.kvGreaterEqualRaw(DbId::native, from, 2))
      {
         from.assign(next->key.begin(), next->key.end());
         rows[hex(from)] = hex(std::span<const char>{next->value.data(), next->value.size()});
         from.push_back(0);
      }
      return rows;
   }

   // What the rows of a state say of each account that has a code row or
   // a row of code entries
   std::map<std::uint64_t, AccountRows> accountsOf(Database& db)
   {
      std::map<std::uint64_t, AccountRows> accounts;
      auto                                 accountOf = [](const Bytes& key)
      {
         std::uint64_t account = 0;
         for (std::size_t i = 3; i < 11; ++i)
            account = account << 8 | static_cast<unsigned char>(key[i]);
         return account;
      };
      for (const auto& [key, value] : tableOf(db, 2))
      {
         const auto bytes = unhex(key);
         if (bytes.size() != 11 || bytes[2] != 0)
            continue;
         const auto raw = unhex(value);
         const auto row = psio::from_pssz<CodeRow>(std::span<const char>{raw});
         REQUIRE(row.codeNum.value == accountOf(bytes));
         accounts[accountOf(bytes)].code = {row.codeHash, row.vmType, row.vmVersion};
      }
      for (const auto& [key, value] : tableOf(db, 34))
      {
         const auto bytes = unhex(key);
         const auto raw   = unhex(value);
         REQUIRE(!codeEntriesRowRefusal(bytes, raw).has_value());
         const auto row = psio::from_pssz<CodeEntriesRow>(std::span<const char>{raw});
         for (const auto& entry : row.entries)
            accounts[accountOf(bytes)].entries.emplace_back(entry.kind, entry.hash);
      }
      return accounts;
   }

   Leaves leavesOf(const std::map<std::uint64_t, AccountRows>& accounts)
   {
      Leaves leaves;
      for (const auto& [account, rows] : accounts)
         if (auto leaf = leafOf(account, rows))
            leaves[account] = {sha256(leaf->first.data(), leaf->first.size()), leaf->second};
      return leaves;
   }

   // A transaction of a block, as far as the tree is asked: writes to the
   // block's state. False: the transaction is undone.
   using Writes = std::function<bool(Database&)>;

   void putCode(Database&          db,
                std::uint64_t      account,
                const Checksum256& hash,
                std::uint8_t       vmType,
                std::uint8_t       vmVersion)
   {
      const CodeRow row{.codeNum   = AccountNumber{account},
                        .codeHash  = hash,
                        .vmType    = vmType,
                        .vmVersion = vmVersion};
      db.kvPut(CodeRow::db, row.key(), row);
   }
   void removeCode(Database& db, std::uint64_t account)
   {
      db.kvRemove(CodeRow::db, codeKey(AccountNumber{account}));
   }
   // (no entry: the row is removed, as whoever removes an account's last
   // entry removes its row)
   void putEntries(Database&                                         db,
                   std::uint64_t                                     account,
                   std::vector<std::pair<std::uint8_t, Checksum256>> entries)
   {
      if (entries.empty())
      {
         db.kvRemove(CodeEntriesRow::db, codeEntriesKey(AccountNumber{account}));
         return;
      }
      const auto row = entriesRowOf(account, AccountRows{.entries = std::move(entries)});
      db.kvPut(CodeEntriesRow::db, row.key(), row);
   }

   struct Node
   {
      Node()
          : database{directory.path / "db", sizes},
            system{database,
                   cache,
                   {},
                   std::make_shared<WatchdogManager>(),
                   std::make_shared<Sockets>(database)},
            writer{database.createWriter()}
      {
      }

      // Makes the next block: the chain's first block has its one
      // service, every block the writes of `transactions`, each in a
      // nested session that is kept or abandoned.
      Block produce(std::vector<Writes> transactions = {})
      {
         BlockContext bc{system, database.getHead(), writer, true};
         bc.makeDelta     = true;
         bc.previousDelta = previousDelta;
         bc.start();
         if (first)
         {
            GenesisActionData data;
            data.services.push_back(genesisServiceOfModule(
                transactionServiceNum, CodeRow::isPrivileged, 1,
                std::span<const char>{reinterpret_cast<const char*>(transactWasm),
                                      sizeof(transactWasm)}));
            Transaction transaction;
            transaction.actions.push_back(Action{.rawData = psio::to_pssz(data)});
            SignedTransaction trx;
            trx.transaction = psio::shared_pssz<Transaction>{transaction};
            TransactionTrace trace;
            bc.pushTransaction(std::move(trx), trace, std::nullopt, false, true);
            REQUIRE_FALSE(trace.error.has_value());
         }
         for (auto& transaction : transactions)
         {
            auto session = bc.db.startWrite(writer);
            if (transaction(bc.db))
               session.commit();
         }
         auto [revision, id] = bc.writeRevision(FixedProver{{}}, Claim{});
         database.setHead(*writer, revision);
         first         = false;
         previousDelta = bc.deltaRef;
         delta         = bc.delta;
         headId        = id;
         return bc.current;
      }

      // Takes a block another node made
      Checksum256 apply(Block block)
      {
         BlockContext bc{system, database.getHead(), writer, false};
         bc.makeDelta     = true;
         bc.previousDelta = previousDelta;
         bc.start(std::move(block));
         // (with no check of its transactions' proofs: none of them
         // changes a claim gas pair)
         bc.execAllInBlock(std::nullopt);
         auto [revision, id] = bc.writeRevision(FixedProver{{}}, Claim{});
         database.setHead(*writer, revision);
         first         = false;
         previousDelta = bc.deltaRef;
         delta         = bc.delta;
         headId        = id;
         return id;
      }

      // A row of the head's state written between blocks, outside any
      // block (no value: removed): damage, as nothing of a node writes it
      void plant(std::span<const char> key, std::optional<std::span<const char>> value)
      {
         BlockContext bc{system, database.getHead(), writer, true};
         if (value)
            bc.db.kvPutRaw(DbId::native, key, *value);
         else
            bc.db.kvRemoveRaw(DbId::native, key);
         database.setHead(*writer, bc.session.writeRevision(headId));
      }

      template <typename F>
      auto read(F&& f)
      {
         Database db{database, database.getHead()};
         auto     session = db.startRead();
         return f(db);
      }
      RowMap tree()
      {
         return read([](Database& db) { return tableOf(db, 33); });
      }
      BlockInfo head()
      {
         return read([](Database& db)
                     { return *db.kvGet<StatusRow>(StatusRow::db, statusKey())->head; });
      }

      TempDirectory                directory;
      SharedDatabase               database;
      WasmCache                    cache{16};
      SystemContext                system;
      WriterPtr                    writer;
      bool                         first = true;
      std::optional<StateDeltaRef> previousDelta;
      std::vector<unsigned char>   delta;
      Checksum256                  headId = {};
   };

   // The block a node just made or took, and the state it left, against
   // the rule: the header's root is the root of the tree of the state's
   // code rows and rows of code entries, the head of the state has that
   // header, and table 33 holds that tree's rows and no other. The root.
   Checksum256 held(Node& node, const Block& block)
   {
      const auto leaves   = node.read([](Database& db) { return leavesOf(accountsOf(db)); });
      const auto expected = treeOf(leaves);
      REQUIRE(block.header.deploymentRoot.has_value());
      CHECK(hex(*block.header.deploymentRoot) == hex(expected.root));
      const auto head = node.head();
      CHECK(head.blockId == node.headId);
      REQUIRE(head.header.deploymentRoot.has_value());
      CHECK(hex(*head.header.deploymentRoot) == hex(expected.root));
      CHECK(node.tree() == expected.rows);
      // (the state is the state of its head, as a node that opens its
      // store asks)
      node.read(
          [&](Database& db)
          {
             deployment::checkHead(db, head);
             deployment::checkOwnHead(db, head);
             return 0;
          });
      return expected.root;
   }

   // What the ends of blocks did since `before`
   deployment::Work since(const deployment::Work& before)
   {
      const auto now = deployment::work();
      return {now.candidates - before.candidates, now.rowReads - before.rowReads,
              now.treeReads - before.treeReads, now.treeWrites - before.treeWrites};
   }

   // The records a state delta has of the rows of table 33, by key
   std::map<std::string, std::string> treeRecords(const std::vector<unsigned char>& delta)
   {
      std::map<std::string, std::string> records;
      state_delta::Reader                reader{delta};
      while (auto record = reader.next())
      {
         const std::span<const char> key{reinterpret_cast<const char*>(record->key.data()),
                                         record->key.size()};
         if (record->database != state_delta::dbNative || key.size() < 2 || key[0] != 0 ||
             key[1] != 33)
            continue;
         records[hex(key)] = record->kind == state_delta::Kind::put      ? "put"
                             : record->kind == state_delta::Kind::remove ? "remove"
                                                                         : "part";
      }
      return records;
   }
}  // namespace

TEST_CASE("deployment tree: a leaf is as the vectors say", "[deployment-tree]")
{
   const auto file  = load();
   const auto forms = formsOf(file);
   REQUIRE(forms.size() == 18);
   CHECK(text(file["empty"]) == hex(deployment::noLeafRoot()));
   std::size_t leaves = 0;
   for (const auto& form : forms)
   {
      INFO(form.name);
      const auto leaf = nodeLeafOf(form.account, form.rows);
      // The model reads the document as the file does
      const auto model = leafOf(form.account, form.rows);
      REQUIRE(model.has_value() == form.hasLeaf);
      REQUIRE(leaf.has_value() == form.hasLeaf);
      if (!form.hasLeaf)
         continue;
      ++leaves;
      CHECK(hex(model->first) == form.hashed);
      CHECK(hex(model->second) == form.row);
      CHECK(hex(leaf->row()) == form.row);
      CHECK(hex(leaf->hash()) == form.hash);
      CHECK(hex(sha256(model->first.data(), model->first.size())) == form.hash);
      const deployment::Link named{.prefix = form.account, .len = 64, .hash = leaf->hash()};
      CHECK(hex(named.key()) == form.key);
      // The row reads back as the leaf it was written from, and its key
      // and bytes are a row a state delta may carry
      const auto row = leaf->row();
      CHECK(deployment::Leaf::ofRow(form.account, row) == *leaf);
      CHECK_NOTHROW(deployment::validate(named.key(), std::span<const char>{row}));
   }
   // (no row; a code row with no hash; the numbers 0, 1 and 255)
   CHECK(leaves == 13);
   // A leaf takes nothing of the code row's flags
   {
      const auto& form  = forms.front();
      auto        row   = codeRowOf(form.account, form.rows);
      const auto  plain = deployment::Leaf::ofRows(row.codeNum, &row, nullptr);
      row.flags         = CodeRow::allFlags;
      CHECK(deployment::Leaf::ofRows(row.codeNum, &row, nullptr) == plain);
   }
}

TEST_CASE("deployment tree: the trees are as the vectors say", "[deployment-tree]")
{
   const auto file      = load();
   const auto forms     = formsOf(file);
   auto       leafNamed = [&](const std::string& name)
   {
      const auto form = std::ranges::find(forms, name, &Form::name);
      REQUIRE(form != forms.end());
      const auto row = unhex(form->row);
      return deployment::Leaf::ofRow(form->account, row);
   };
   const auto& trees = file["trees"].GetArray();
   REQUIRE(trees.Size() == 6);
   for (const auto& item : trees)
   {
      const auto name = text(item["name"]);
      INFO(name);
      std::vector<deployment::Leaf> leaves;
      for (const auto& leaf : item["leaves"].GetArray())
         leaves.push_back(leafNamed(text(leaf)));
      RowMap rows;
      for (const auto& row : item["rows"].GetArray())
         rows[text(row["key"])] = text(row["value"]);
      const auto root = hashOfHex(text(item["root"]));
      // The model builds the file's tree from the file's leaves
      {
         Leaves named;
         for (const auto& leaf : leaves)
            named[leaf.account] = {leaf.hash(), leaf.row()};
         const auto model = treeOf(named);
         CHECK(hex(model.root) == hex(root));
         CHECK(model.rows == rows);
      }
      for (bool falling : {false, true})
      {
         INFO((falling ? "in falling order" : "in rising order"));
         auto order = leaves;
         if (falling)
            std::ranges::reverse(order);
         Memory           memory;
         deployment::Tree tree{memory};
         for (const auto& leaf : order)
            tree.update(leaf.account, &leaf);
         tree.finish(deployment::noLeafRoot());
         CHECK(hex(tree.root()) == hex(root));
         CHECK(memory.rows == rows);
         // A leaf that is as it was writes nothing
         const auto written = tree.writes;
         for (const auto& leaf : order)
            tree.update(leaf.account, &leaf);
         tree.finish(root);
         CHECK(tree.writes == written);
         CHECK(memory.rows == rows);
         // With every leaf gone again no row is left
         for (const auto& leaf : order)
            tree.update(leaf.account, nullptr);
         tree.finish(root);
         CHECK(hex(tree.root()) == hex(deployment::noLeafRoot()));
         CHECK(memory.rows.empty());
      }
   }
}

// The tree is changed one account at a time, and after every change it is
// the tree the model builds whole from the leaves there are: whatever the
// order, whether a leaf comes, changes or goes. The accounts lie close
// (they part at low bits, under shared forks) and far (they part at the
// highest bit).
TEST_CASE("deployment tree: every change leaves the tree of the leaves there are",
          "[deployment-tree]")
{
   std::vector<std::uint64_t> accounts;
   for (std::uint64_t high : {std::uint64_t{0}, std::uint64_t{1} << 63, std::uint64_t{0x5a} << 40})
      for (std::uint64_t low : {0x100, 0x101, 0x102, 0x180, 0x1ff, 0x200, 0x8000, 0x8001})
         accounts.push_back(high | static_cast<std::uint64_t>(low));
   Memory        memory;
   Leaves        leaves;
   Checksum256   root   = deployment::noLeafRoot();
   std::uint64_t random = 0x9e3779b97f4a7c15;
   std::size_t   came = 0, changed = 0, went = 0, same = 0;
   for (int step = 0; step < 4000; ++step)
   {
      random = random * 6364136223846793005ull + 1442695040888963407ull;
      const auto                      account = accounts[(random >> 33) % accounts.size()];
      const auto                      what    = (random >> 20) % 4;
      std::optional<deployment::Leaf> leaf;
      if (what != 0)
      {
         // One of three leaves an account can have; the third has an
         // entry of a further kind
         leaf = deployment::Leaf{
             .account = account, .code = filled(static_cast<unsigned char>(what)), .vm = {0, 1}};
         if (what == 3)
            leaf->further.emplace_back(7, filled(0x77));
      }
      const bool was = leaves.contains(account);
      if (leaf)
      {
         const bool asItWas = was && leaves[account].first == leaf->hash();
         ++(asItWas ? same : was ? changed : came);
         leaves[account] = {leaf->hash(), leaf->row()};
      }
      else
      {
         ++(was ? went : same);
         leaves.erase(account);
      }
      // (a tree is opened for each change, as the end of a block opens
      // one: it holds nothing over from the last)
      deployment::Tree tree{memory};
      REQUIRE(hex(tree.root()) == hex(root));
      tree.update(account, leaf ? &*leaf : nullptr);
      tree.finish(root);
      root             = tree.root();
      const auto model = treeOf(leaves);
      REQUIRE(hex(root) == hex(model.root));
      REQUIRE(memory.rows == model.rows);
      // N leaves, N - 1 forks and the root row; no leaf, no row
      REQUIRE(memory.rows.size() == (leaves.empty() ? 0 : 2 * leaves.size()));
      // At most 64 forks are read and written for one account
      REQUIRE(tree.reads <= 1 + 64);
      REQUIRE(tree.writes <= 1 + 64 + 1);
   }
   // (every kind of change was made, many times)
   CHECK(came > 100);
   CHECK(changed > 100);
   CHECK(went > 100);
   CHECK(same > 100);
}

// A row of table 33 in a state delta is held to its form: the rows the
// tree writes pass (every write of these tests goes through the check), a
// leaf's row with entries of further kinds among them, and a row one rule
// away from them does not. The twin of a_row_of_a_delta_is_held_to_its_form
// in rust/node/psinode-native/src/deployments.rs.
TEST_CASE("deployment tree: a row of a state delta is held to its form", "[deployment-tree]")
{
   const deployment::Leaf extended{.account = 0x700,
                                   .site    = filled(1),
                                   .code    = filled(2),
                                   .vm      = {0, 1},
                                   .further = {{2, filled(3)}, {7, filled(4)}}};
   auto                   leafKey = [](std::uint64_t account)
   {
      const auto key = deployment::Link{.prefix = account, .len = 64}.key();
      return Bytes(key.begin(), key.end());
   };
   const auto key = leafKey(0x700);
   const auto row = extended.row();
   REQUIRE(row.size() == 132);
   auto said = [](const Bytes& key, std::optional<Bytes> value)
   {
      return refusal(
          [&]
          {
             deployment::validate(
                 key, value ? std::optional<std::span<const char>>{*value} : std::nullopt);
          });
   };
   CHECK(said(key, row) == "(not refused)");
   CHECK(said(key, std::nullopt) == "(not refused)");
   CHECK(said(key, Bytes(row.begin(), row.begin() + 131)) == "invalid deployment leaf length");
   CHECK(said(key, Bytes(row.begin(), row.begin() + 65)) == "invalid deployment leaf length");
   {
      auto falling = row;
      falling[99]  = 2;
      CHECK(said(key, falling) == "deployment leaf's further kinds do not rise from 2");
      auto siteTwice = row;
      siteTwice[66]  = 1;
      CHECK(said(key, siteTwice) == "deployment leaf's further kinds do not rise from 2");
      auto noHash = row;
      std::fill(noHash.begin() + 67, noHash.begin() + 99, 0);
      CHECK(said(key, noHash) == "deployment leaf has a further entry with no hash");
      // (a vm where there is no code; and nothing at all)
      auto noCode = row;
      std::fill(noCode.begin() + 32, noCode.begin() + 64, 0);
      CHECK(said(key, noCode) == "deployment leaf has a vm and no code");
      CHECK(said(key, Bytes(66, 0)) == "empty deployment leaf");
   }
   // A leaf of a number whose primary is 0, which is no account; 256 is
   // the first that is one. And a key that is not a node's.
   for (std::uint64_t number : {0, 1, 255})
      CHECK(said(leafKey(number), row) == "deployment leaf of no account");
   CHECK(said(leafKey(256), row) == "(not refused)");
   CHECK(said(Bytes(key.begin(), key.begin() + 11), row) == "invalid deployment key");
   {
      // (a length above 64; a prefix with a bit below its length; and the
      // same two of a removal, which is held to its key)
      auto longer = key;
      longer[3]   = 65;
      CHECK(said(longer, row) == "invalid deployment key");
      CHECK(said(longer, std::nullopt) == "invalid deployment key");
      auto below = key;
      below[3]   = 50;
      CHECK(said(below, std::nullopt) == "invalid deployment prefix");
      auto other = key;
      other[1]   = 34;
      CHECK(said(other, std::nullopt) == "invalid deployment key");
   }
   // A fork under a key that is not its children's parent
   Memory memory;
   {
      deployment::Tree tree{memory};
      for (std::uint64_t account : {0x100, 0x300})
      {
         const deployment::Leaf leaf{.account = account, .site = filled(9)};
         tree.update(account, &leaf);
      }
      tree.finish(deployment::noLeafRoot());
   }
   const auto fork =
       std::ranges::find_if(memory.rows, [](const auto& row)
                            { return row.first.size() == 24 && unhex(row.first)[3] < 64; });
   REQUIRE(fork != memory.rows.end());
   const auto forkKey = unhex(fork->first);
   const auto forkRow = unhex(fork->second);
   CHECK(said(forkKey, forkRow) == "(not refused)");
   auto elsewhere = forkKey;
   elsewhere[3] -= 1;
   CHECK(said(elsewhere, forkRow) == "deployment branch at wrong prefix");
   CHECK(said(forkKey, Bytes(forkRow.begin(), forkRow.begin() + 81)) ==
         "invalid deployment branch length");
   {
      // (the two links the other way round: the left prefix is the
      // smaller)
      Bytes swapped(forkRow.begin() + 41, forkRow.end());
      swapped.insert(swapped.end(), forkRow.begin(), forkRow.begin() + 41);
      CHECK(said(forkKey, swapped) == "invalid deployment fork");
   }
   // The root row is one link
   CHECK(said(rootRowKey, Bytes(forkRow.begin(), forkRow.begin() + 41)) == "(not refused)");
   CHECK(said(rootRowKey, Bytes(forkRow.begin(), forkRow.begin() + 40)) ==
         "invalid deployment link length");
   CHECK(said(rootRowKey, std::nullopt) == "(not refused)");
   {
      auto link = Bytes(forkRow.begin(), forkRow.begin() + 41);
      link[8]   = 65;
      CHECK(said(rootRowKey, link) == "invalid deployment prefix");
   }
}

TEST_CASE("deployment tree: the account of a code row or of a row of code entries is looked at",
          "[deployment-tree]")
{
   const AccountNumber account{0x1122334455667788};
   const auto          code    = psio::encode(psio::key{}, codeKey(account));
   const auto          entries = psio::encode(psio::key{}, codeEntriesKey(account));
   CHECK(deployment::candidate(DbId::native, code) == std::optional{account.value});
   CHECK(deployment::candidate(DbId::native, entries) == std::optional{account.value});
   // Not another database, another table, another index, or a key that
   // is longer or shorter
   CHECK(!deployment::candidate(DbId::service, code));
   CHECK(!deployment::candidate(DbId::nativeSubjective, code));
   for (int table : {1, 3, 33, 35})
   {
      auto key = code;
      key[1]   = static_cast<char>(table);
      CHECK(!deployment::candidate(DbId::native, key));
   }
   {
      auto key = code;
      key[2]   = 1;
      CHECK(!deployment::candidate(DbId::native, key));
      key = code;
      key.push_back(0);
      CHECK(!deployment::candidate(DbId::native, key));
      key = code;
      key.pop_back();
      CHECK(!deployment::candidate(DbId::native, key));
      CHECK(!deployment::candidate(DbId::native, Bytes{}));
   }
}

// EACH CASE OF THE VECTORS ENDS ITS BLOCK, AND THE ROOT IS THE VECTORS'.
// The twin of
// every_form_of_code_row_and_entries_row_ends_its_block_with_the_root_of_the_vectors
// in rust/node/psinode-native/tests/deployment_root.rs, block for block;
// here the rows are written to the block's state as a transaction's
// writes are, and no second node takes the blocks (the last case of this
// file has a node that takes a block).
TEST_CASE("deployment tree: every form of the two rows ends its block with the root of the vectors",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   const auto file    = load();
   const auto forms   = formsOf(file);
   auto       account = [&](std::string_view name)
   {
      const auto form = std::ranges::find(forms, name, &Form::name);
      REQUIRE(form != forms.end());
      return form->account;
   };
   Node node;

   // The first block's root is of the tree after the first block's
   // writes: the leaf of `transact`.
   const auto first      = node.produce();
   const auto alone      = held(node, first);
   const auto firstTable = node.tree();
   const auto own        = node.read([](Database& db) { return leavesOf(accountsOf(db)); });
   REQUIRE(own.size() == 1);
   CHECK(own.begin()->first == transactionServiceNum.value);
   CHECK(hex(alone) == hex(own.begin()->second.first));
   CHECK(firstTable.size() == 2);

   // The writes that give each case of the vectors its rows. The cases
   // of the numbers that are no account are not written: the write
   // checks refuse their rows.
   const Writes written = [&](Database& db)
   {
      for (const auto& form : forms)
      {
         if (form.account >> 8 == 0)
            continue;
         if (form.rows.code)
            putCode(db, form.account, std::get<0>(*form.rows.code), std::get<1>(*form.rows.code),
                    std::get<2>(*form.rows.code));
         if (!form.rows.entries.empty())
            putEntries(db, form.account, form.rows.entries);
      }
      return true;
   };
   const auto third    = node.produce({written});
   const auto all      = held(node, third);
   const auto allTable = node.tree();
   // Each leaf's row is the file's, and an account the file gives no
   // leaf has none.
   Leaves withFile = own;
   for (const auto& form : forms)
   {
      INFO(form.name);
      const auto row = allTable.find(hex(nodeKey(64, form.account)));
      if (form.hasLeaf)
      {
         REQUIRE(row != allTable.end());
         CHECK(row->second == form.row);
         withFile[form.account] = {hashOfHex(form.hash), unhex(form.row)};
      }
      else
         CHECK(row == allTable.end());
   }
   // The root is the root of the file's leaves and the first block's.
   CHECK(hex(all) == hex(treeOf(withFile).root));
   CHECK(hex(all) != hex(alone));

   // Block 4. A code row removed where there is a row of entries (the
   // leaf stays, without code); where there is none (the leaf goes); a
   // row of entries removed where there is a code row (the leaf is the
   // first form's: 66 bytes) and where there is none (the leaf goes);
   // both removed; a row of entries that gains a kind above 1, and one
   // that is left with kind 1 alone.
   const auto fourth = node.produce(
       {[&](Database& db)
        {
           removeCode(db, account("code row and kind 1"));
           removeCode(db, account("code row alone"));
           removeCode(db, account("code row and kind 7"));
           removeCode(db, account("code row with no hash"));
           putEntries(db, account("code row and kinds 1, 2 and 7"), {});
           putEntries(db, account("kind 7 alone"), {});
           putEntries(db, account("code row and kind 7"), {});
           putEntries(db, account("kind 1 alone"), {{1, filled(0xc2)}, {2, filled(0xc3)}});
           putEntries(db, account("kinds 2 and 255"), {{1, filled(0x21)}});
           return true;
        }});
   held(node, fourth);
   {
      const auto table   = node.tree();
      auto       leafRow = [&](std::string_view name) -> std::optional<std::size_t>
      {
         const auto row = table.find(hex(nodeKey(64, account(name))));
         if (row == table.end())
            return std::nullopt;
         return row->second.size() / 2;
      };
      CHECK(leafRow("code row and kind 1") == std::optional<std::size_t>{66});
      CHECK(leafRow("code row alone") == std::nullopt);
      CHECK(leafRow("code row and kinds 1, 2 and 7") == std::optional<std::size_t>{66});
      CHECK(leafRow("kind 7 alone") == std::nullopt);
      CHECK(leafRow("code row and kind 7") == std::nullopt);
      CHECK(leafRow("kind 1 alone") == std::optional<std::size_t>{99});
      CHECK(leafRow("kinds 2 and 255") == std::optional<std::size_t>{66});
      CHECK(leafRow("code row with no hash") == std::nullopt);
   }

   // Block 5: every row as block 3 left it. The same tree.
   const auto fifth = node.produce({written});
   CHECK(hex(held(node, fifth)) == hex(all));
   CHECK(node.tree() == allTable);

   // Block 6: every row removed. The tree of the first block.
   const auto sixth = node.produce({[&](Database& db)
                                    {
                                       for (const auto& form : forms)
                                       {
                                          if (form.account >> 8 == 0)
                                             continue;
                                          removeCode(db, form.account);
                                          putEntries(db, form.account, {});
                                       }
                                       return true;
                                    }});
   CHECK(hex(held(node, sixth)) == hex(alone));
   CHECK(node.tree() == firstTable);

   // Block 7: the one service's own code row removed. No leaf is left,
   // and no row of the tree: the root is the root of the tree with no
   // leaf.
   const auto seventh = node.produce({[&](Database& db)
                                      {
                                         removeCode(db, transactionServiceNum.value);
                                         return true;
                                      }});
   CHECK(hex(held(node, seventh)) == hex(deployment::noLeafRoot()));
   CHECK(node.tree().empty());
}

// WHAT THE END OF A BLOCK LOOKS AT, AND WHAT IT COSTS
// (doc/consensus/deployment-directory.md, 6.1, 6.4 and 6.5): the accounts
// whose code row or row of code entries a transaction the block KEPT put
// or removed, each once.
TEST_CASE("deployment tree: the end of a block looks at the accounts its kept writes named",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node                node;
   const auto          first = node.produce();
   const auto          alone = held(node, first);
   const std::uint64_t a = 0x1000, b = 0x1001, c = std::uint64_t{1} << 63 | 0x4200;

   // A block that wrote no code row and no row of code entries does not
   // read the tree at all, and has the root of the block before
   {
      const auto before = deployment::work();
      const auto block  = node.produce({[](Database& db)
                                        {
                                          // (a write to another table of `native`, and one to
                                          // a service's rows: no reason to look at an account)
                                          db.kvPutRaw(DbId::service, Bytes{1, 2, 3}, Bytes{4});
                                          return true;
                                        }});
      CHECK(since(before) == deployment::Work{});
      CHECK(hex(held(node, block)) == hex(alone));
   }

   // An undone transaction leaves no account to look at: its rows are as
   // they were
   {
      const auto before = deployment::work();
      const auto block  = node.produce({[&](Database& db)
                                        {
                                          putCode(db, a, filled(0xaa), 0, 1);
                                          putEntries(db, b, {{1, filled(0xbb)}});
                                          return false;
                                        }});
      CHECK(since(before) == deployment::Work{});
      CHECK(hex(held(node, block)) == hex(alone));
   }

   // A nested session that is abandoned inside a transaction that is
   // kept: what was noted since it began is dropped with its changes,
   // and what the transaction itself wrote stays
   Checksum256 withA;
   {
      const auto before = deployment::work();
      const auto block  = node.produce({[&](Database& db)
                                        {
                                          putCode(db, a, filled(0xaa), 0, 1);
                                          {
                                             auto inner = db.startWrite(node.writer);
                                             putCode(db, b, filled(0xbb), 0, 1);
                                             putCode(db, c, filled(0xcc), 0, 1);
                                          }
                                          return true;
                                        }});
      const auto work   = since(before);
      CHECK(work.candidates == 1);
      CHECK(work.rowReads == 2);
      // (the root row, read; the leaf, a fork over it and the service's
      // leaf, and the root row, written)
      CHECK(work.treeReads == 1);
      CHECK(work.treeWrites == 3);
      withA = held(node, block);
      CHECK(hex(withA) != hex(alone));
      CHECK(node.tree().size() == 4);
   }

   // A put that leaves a row as it was still notes the account. The
   // account is looked at and nothing is written for it: not its leaf's
   // row, not a fork above it, not the root row.
   {
      const auto before = deployment::work();
      const auto table  = node.tree();
      const auto block  = node.produce({[&](Database& db)
                                        {
                                          putCode(db, a, filled(0xaa), 0, 1);
                                          return true;
                                        }});
      const auto work   = since(before);
      CHECK(work.candidates == 1);
      CHECK(work.rowReads == 2);
      // (the root row and the one fork on the way down)
      CHECK(work.treeReads == 2);
      CHECK(work.treeWrites == 0);
      CHECK(hex(held(node, block)) == hex(withA));
      CHECK(node.tree() == table);
      CHECK(treeRecords(node.delta).empty());
   }

   // An account is looked at once, however many writes named it, and in
   // however many transactions; a row put and removed in one block leaves
   // the tree as it was
   {
      const auto before = deployment::work();
      const auto table  = node.tree();
      const auto block  = node.produce({[&](Database& db)
                                        {
                                          putCode(db, b, filled(0xb1), 0, 1);
                                          putCode(db, b, filled(0xb2), 0, 1);
                                          putEntries(db, b, {{1, filled(0xb3)}});
                                          return true;
                                        },
                                        [&](Database& db)
                                        {
                                          putEntries(db, b, {});
                                          removeCode(db, b);
                                          return true;
                                        }});
      const auto work   = since(before);
      CHECK(work.candidates == 1);
      CHECK(work.rowReads == 2);
      CHECK(work.treeWrites == 0);
      CHECK(hex(held(node, block)) == hex(withA));
      CHECK(node.tree() == table);
   }

   // A number whose primary is 0 is not looked at: what notes one is the
   // removal of a row that is not there. Its rows are not read; the root
   // row is, once.
   {
      const auto before = deployment::work();
      const auto block  = node.produce({[&](Database& db)
                                        {
                                          removeCode(db, 0);
                                          removeCode(db, 255);
                                          putEntries(db, 1, {});
                                          return true;
                                        }});
      const auto work   = since(before);
      CHECK(work.candidates == 0);
      CHECK(work.rowReads == 0);
      CHECK(work.treeReads == 1);
      CHECK(work.treeWrites == 0);
      CHECK(hex(held(node, block)) == hex(withA));
   }
}

// THE ACCOUNTS A BLOCK WROTE ARE TAKEN IN RISING ORDER OF THEIR NUMBERS,
// WHATEVER ORDER THE BLOCK WROTE THEM IN (6.2). The tree a block leaves
// is the same in any order. The rows written on the way are not: a fork
// made for one account and removed for the next is a row the block wrote,
// so the block's state delta has a record of it, and the header of the
// next block names that delta. The twin of
// the_accounts_of_a_block_are_taken_in_rising_order, block for block.
TEST_CASE("deployment tree: the accounts of a block are taken in rising order", "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node node;
   node.produce();

   const std::uint64_t service = transactionServiceNum.value;
   const std::uint64_t low = 0x1000, high = 0x1001;
   const auto          len = static_cast<std::uint8_t>(std::countl_zero(service ^ low));
   // The service parts from both accounts at one bit, above their last
   REQUIRE(len >= 1);
   REQUIRE(len < 63);
   REQUIRE(std::countl_zero(service ^ high) == len);
   // The fork that parts the service from the two accounts, the fork of
   // the two, and the root row
   const auto above = hex(nodeKey(len, service >> (64 - len) << (64 - len)));
   const auto both  = hex(nodeKey(63, low));
   const auto root  = hex(rootRowKey);
   using Records    = std::map<std::string, std::string>;

   const auto third = node.produce({[&](Database& db)
                                    {
                                       putCode(db, low, filled(0x11), 0, 1);
                                       return true;
                                    }});
   held(node, third);
   CHECK(node.tree().contains(above));

   // The higher account's code row put, then the lower one's removed. In
   // rising order the lower leaf goes first, and the fork above it with
   // it; the higher leaf then takes the place it had. The fork of the
   // two is never made, and four rows of the tree are written.
   const auto fourth = node.produce({[&](Database& db)
                                     {
                                        putCode(db, high, filled(0x22), 0, 1);
                                        removeCode(db, low);
                                        return true;
                                     }});
   held(node, fourth);
   const auto fourthDelta = node.delta;
   CHECK(treeRecords(fourthDelta) == Records{{hex(nodeKey(64, low)), "remove"},
                                             {above, "part"},
                                             {hex(nodeKey(64, high)), "put"},
                                             {root, "part"}});

   // The higher one's row removed, then the lower one's put back. In
   // rising order the lower leaf is put while the higher one is there,
   // so the fork of the two is made, and the removal of the higher leaf
   // takes it away: five rows, that fork among them as a removal.
   const auto fifth = node.produce({[&](Database& db)
                                    {
                                       removeCode(db, high);
                                       putCode(db, low, filled(0x11), 0, 1);
                                       return true;
                                    }});
   held(node, fifth);
   const auto fifthDelta = node.delta;
   CHECK(treeRecords(fifthDelta) == Records{{hex(nodeKey(64, low)), "put"},
                                            {both, "remove"},
                                            {above, "part"},
                                            {hex(nodeKey(64, high)), "remove"},
                                            {root, "part"}});

   // Each of those deltas is what the header of the next block names.
   const auto sixth = node.produce();
   auto       named = [](const std::vector<unsigned char>& delta)
   {
      const auto ref = state_delta::fileId(delta).ref;
      return std::optional{StateDeltaRef{ref.id, ref.size}};
   };
   CHECK(fifth.header.previousDelta == named(fourthDelta));
   CHECK(sixth.header.previousDelta == named(fifthDelta));
}

// A HEADER WITHOUT THE ROOT IS REFUSED, AND A NODE NEVER COPIES THE ROOT OF
// A BLOCK IT IS SENT (section 2, rules 2 and 6).
TEST_CASE("deployment tree: a node that takes a block makes the root itself", "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node       maker;
   const auto first = maker.produce();
   held(maker, first);
   REQUIRE(first.header.deploymentRoot.has_value());

   Node taker;
   // The first block's header too: without the root the block is refused
   // before anything of it is applied
   {
      auto without = first;
      without.header.deploymentRoot.reset();
      CHECK(refusal([&] { taker.apply(without); }) == "the header has no deploymentRoot");
      CHECK(taker.read([](Database& db)
                       { return !db.kvGet<StatusRow>(StatusRow::db, statusKey()); }));
   }
   // With another root in the header that came, the node makes the block
   // of its own state all the same: the id is the id of the header with
   // the root the node made, which is not the id of what came
   {
      auto other                  = first;
      other.header.deploymentRoot = filled(0xee);
      Node second;
      CHECK(second.apply(other) == maker.headId);
      CHECK(BlockInfo{other.header}.blockId != maker.headId);
      CHECK(second.tree() == maker.tree());
      CHECK(second.head().header.deploymentRoot == first.header.deploymentRoot);
   }
   CHECK(taker.apply(first) == maker.headId);
   CHECK(taker.tree() == maker.tree());
   CHECK(deployment::rootOf(taker.head().header) == *first.header.deploymentRoot);
}

// DAMAGE IS THE NODE'S OWN (section 8): what stops the end of a block is
// no answer about the block. The failure is a StoreFailure whose text
// begins `deployment tree: `; with the damage mended, the same node makes
// the block.
TEST_CASE("deployment tree: a damaged tree stops the end of a block as the node's own failure",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node node;
   node.produce();
   const std::uint64_t a = 0x1000, b = 0x1001;
   const auto          second = node.produce({[&](Database& db)
                                              {
                                        putCode(db, a, filled(0xaa), 0, 1);
                                        return true;
                                              }});
   held(node, second);
   const auto table = node.tree();
   REQUIRE(table.size() == 4);
   const auto   head = node.head();
   const Writes puts = [&](Database& db)
   {
      putCode(db, b, filled(0xbb), 0, 1);
      return true;
   };
   auto row = [&](const Bytes& key) { return unhex(table.at(hex(key))); };
   // The one fork: of the service and the account
   const auto fork = std::ranges::find_if(
       table, [](const auto& row) { return row.first.size() == 24 && unhex(row.first)[3] < 64; });
   REQUIRE(fork != table.end());
   const auto forkKey = unhex(fork->first);

   struct Damage
   {
      std::string          what;
      Bytes                key;
      std::optional<Bytes> value;
      // What the end of a block that looks at an account says
      std::string blockEnd;
      // What the state says where it is asked for its head; empty: this
      // damage is below the root row, which is all that is asked there
      std::string headCheck;
   };
   auto otherRoot = row(rootRowKey);
   otherRoot[40] ^= 1;
   auto otherFork = row(forkKey);
   otherFork[81] ^= 1;
   const std::vector<Damage> damages{
       {"the root row names another root", rootRowKey, otherRoot,
        "deployment tree: the root row is not the root of the header before",
        "deployment directory disagrees with head commitment"},
       {"the root row is gone", rootRowKey, std::nullopt,
        "deployment tree: the root row is not the root of the header before",
        "deployment directory disagrees with head commitment"},
       {"the root row is no link", rootRowKey, Bytes(40, 0),
        "deployment tree: invalid deployment link length", "invalid deployment link length"},
       {"a fork is gone", forkKey, std::nullopt, "deployment tree: deployment fork missing", ""},
       {"a fork is not the fork its link names", forkKey, otherFork,
        "deployment tree: deployment subtree does not match previous header", ""},
       {"a fork's row does not decode", forkKey, Bytes(81, 0),
        "deployment tree: invalid deployment branch length", ""},
   };
   for (const auto& damage : damages)
   {
      INFO(damage.what);
      node.plant(damage.key,
                 damage.value ? std::optional<std::span<const char>>{*damage.value} : std::nullopt);
      // The state where it is asked for its head: a snapshot's in plain
      // words, the node's own as the store's failure
      const auto plain = node.read([&](Database& db)
                                   { return refusal([&] { deployment::checkHead(db, head); }); });
      const auto own   = node.read(
          [&](Database& db) { return storeFailure([&] { deployment::checkOwnHead(db, head); }); });
      if (damage.headCheck.empty())
      {
         CHECK(plain == "(not refused)");
         CHECK(own == "(no failure of the store)");
      }
      else
      {
         CHECK(plain == damage.headCheck);
         CHECK(own == "deployment tree: " + damage.headCheck);
      }
      // The end of a block that looks at an account stops, and adds
      // nothing to what the ends of blocks have done
      const auto before = deployment::work();
      const auto id     = node.headId;
      CHECK(storeFailure([&] { node.produce({puts}); }) == damage.blockEnd);
      CHECK(since(before) == deployment::Work{});
      CHECK(node.headId == id);
      // Mended: the row as it was
      const auto mended = row(damage.key);
      node.plant(damage.key, std::span<const char>{mended});
      CHECK(node.tree() == table);
   }
   // A block that looks at no account does not read the tree, damaged or
   // not: it ends, with the root of the block before
   node.plant(forkKey, std::nullopt);
   const auto third = node.produce();
   CHECK(third.header.deploymentRoot == second.header.deploymentRoot);
   {
      const auto mended = row(forkKey);
      node.plant(forkKey, std::span<const char>{mended});
   }
   // With the damage mended, the same node makes the block
   const auto fourth = node.produce({puts});
   held(node, fourth);
   CHECK(node.tree().size() == 6);

   // A code row or a row of code entries that is not of its form (a
   // snapshot's rows are not held one by one) stops the end of the block
   // that looks at its account, and is still nothing the block did
   {
      const auto key = psio::encode(psio::key{}, codeEntriesKey(AccountNumber{a}));
      // (a row with no entry)
      const auto empty = psio::to_pssz(CodeEntriesRow{.account = AccountNumber{a}});
      node.plant(key, std::span<const char>{empty});
      CHECK(storeFailure(
                [&]
                {
                   node.produce({[&](Database& db)
                                 {
                                    putCode(db, a, filled(0xab), 0, 1);
                                    return true;
                                 }});
                }) == "deployment tree: the row of code entries of account " +
                          AccountNumber{a}.str() +
                          ": CodeEntriesRow has no entry: an account with no entry has no row");
      node.plant(key, std::nullopt);
      const auto code = psio::encode(psio::key{}, codeKey(AccountNumber{b}));
      node.plant(code, std::span<const char>{empty}.first(5));
      CHECK(storeFailure(
                [&]
                {
                   node.produce({[&](Database& db)
                                 {
                                    putEntries(db, b, {{1, filled(0xbc)}});
                                    return true;
                                 }});
                }) == "deployment tree: the code row of account " + AccountNumber{b}.str() +
                          " does not decode");
   }
}

// A head without the root is in no state a node made or took: where a
// block is started on one it is the node's own state that is wrong.
TEST_CASE("deployment tree: a block does not start on a head whose header has no root",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node node;
   node.produce();
   // The status row as the block left it, with the root taken out of the
   // head's header
   auto status =
       node.read([](Database& db) { return *db.kvGet<StatusRow>(StatusRow::db, statusKey()); });
   const auto asItWas = psio::to_pssz(status);
   status.head->header.deploymentRoot.reset();
   const auto without = psio::to_pssz(status);
   const auto key     = psio::encode(psio::key{}, statusKey());
   node.plant(key, std::span<const char>{without});
   CHECK(storeFailure([&] { node.produce(); }) ==
         "deployment tree: the head of this node's state has no deploymentRoot");
   CHECK(node.read([&](Database& db)
                   { return storeFailure([&] { deployment::checkOwnHead(db, *status.head); }); }) ==
         "deployment tree: the header has no deploymentRoot");
   node.plant(key, std::span<const char>{asItWas});
   const auto next = node.produce();
   held(node, next);
}

// A STORED HEAD WHOSE TREE IS NOT THE ONE ITS HEADER NAMES IS THE NODE'S
// OWN DAMAGE, AND THE NODE DOES NOT OPEN ITS STORE. The root row is
// changed, cut short or removed in the state of a node's head; the fork
// database then is not opened on the store, and what stops it is the
// store's failure, as any damage to the node's own state is: nobody's
// block and nobody's state is refused by it. A head whose header has no
// root is the same. With the row mended the store opens at the head it
// had, and the node goes on. The twins of
// a_damaged_root_row_keeps_the_node_from_starting_as_its_own_damage and
// a_stored_head_without_the_root_keeps_the_node_from_starting in
// rust/node/psinode-native/tests/deployment_root.rs.
TEST_CASE("deployment tree: a damaged head of the node's own store keeps the store from opening",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node node;
   node.produce();
   const std::uint64_t a      = 0x1000;
   const auto          second = node.produce({[&](Database& db)
                                              {
                                        putCode(db, a, filled(0x11), 0, 1);
                                        return true;
                                              }});
   held(node, second);
   // What opening the fork database on the store says
   const std::string opens  = "(no failure of the store)";
   auto              opened = [&]
   {
      return storeFailure(
          [&]
          {
             ForkDb chain{&node.system};
             REQUIRE(chain.get_head_state()->blockId() == node.headId);
          });
   };
   CHECK(opened() == opens);

   const auto  rootKey = deployment::rootKey();
   const Bytes key{rootKey.begin(), rootKey.end()};
   const auto  row = unhex(node.tree().at(hex(key)));
   REQUIRE(row.size() == 41);
   auto changed = row;
   changed[40] ^= 1;
   const Bytes       cut{row.begin(), row.begin() + 40};
   const std::string disagrees =
       "deployment tree: deployment directory disagrees with head commitment";
   node.plant(key, std::span<const char>{changed});
   CHECK(opened() == disagrees);
   node.plant(key, std::span<const char>{cut});
   CHECK(opened() == "deployment tree: invalid deployment link length");
   node.plant(key, std::nullopt);
   CHECK(opened() == disagrees);
   node.plant(key, std::span<const char>{row});
   CHECK(opened() == opens);

   // The head's header without the root
   {
      auto status =
          node.read([](Database& db) { return *db.kvGet<StatusRow>(StatusRow::db, statusKey()); });
      const auto asItWas = psio::to_pssz(status);
      status.head->header.deploymentRoot.reset();
      const auto without  = psio::to_pssz(status);
      const auto statusAt = psio::encode(psio::key{}, statusKey());
      node.plant(statusAt, std::span<const char>{without});
      CHECK(opened() == "deployment tree: the header has no deploymentRoot");
      node.plant(statusAt, std::span<const char>{asItWas});
      CHECK(opened() == opens);
   }
   const auto third = node.produce({[&](Database& db)
                                    {
                                       putCode(db, a, filled(0x12), 0, 1);
                                       return true;
                                    }});
   held(node, third);
}

// A STORE WITH NO CHAIN IS NOT ASKED FOR ITS TREE WHERE IT IS OPENED, AND
// ONE THAT HOLDS A ROOT ROW STOPS THE NODE AT ITS FIRST BLOCK. A store
// with no head has no header to hold its state to. No road of a node
// leaves a row of the tree in such a store, so one that has one is
// damaged, and the first block finds it where it reaches its end: the
// tree a chain's first block starts from is the one with no leaf, the
// root row names another, and the block's end stops with the store's
// failure. With the row removed the node goes on. The twin of
// a_store_with_no_chain_that_holds_a_root_row_stops_the_node_at_its_first_block
// in rust/node/psinode-native/tests/deployment_root.rs.
TEST_CASE("deployment tree: a store with no chain that holds a root row stops the first block",
          "[deployment-tree]")
{
   ExecutionContext::registerHostFunctions();
   Node node;
   // The root row and nothing else: a link to a leaf that is not there
   const auto  rootKey = deployment::rootKey();
   const Bytes key{rootKey.begin(), rootKey.end()};
   const auto  link = deployment::Link{.prefix = 0x1000, .len = 64, .hash = filled(7)}.pack();
   node.plant(key, std::span<const char>{link});
   CHECK(node.tree().size() == 1);
   CHECK(storeFailure([&] { ForkDb chain{&node.system}; }) == "(no failure of the store)");
   CHECK(storeFailure([&] { node.produce(); }) ==
         "deployment tree: the root row is not the root of the header before");
   CHECK(node.tree().size() == 1);
   node.plant(key, std::nullopt);
   const auto first = node.produce();
   held(node, first);
}
