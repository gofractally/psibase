// A snapshot between nodes carries the databases of index threads 1 to 3
// (rust/node/psinode-native/INDEX-THREADS.md, "Snapshots and the signed
// state checksum", the path between nodes): the sender goes on from
// `native` to each of the three that has a row, the loader takes parts of
// 17, 18 and 19 and of no other number, and what was loaded is held to the
// signed checksum, which covers the three.
//
// The Rust node's test of the same is
// a_snapshot_through_the_loader_brings_the_events_databases
// (rust/node/psinode/tests/light_records.rs). As there, no signature is
// tested here: the producers of this chain have no key.
//
// What this does not do: land a snapshot. The node here has executed the
// block the snapshot is of, so a snapshot that passes every check is "not
// needed" and nothing is loaded. The rows that came are read from the
// loader's own state.

#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;

   struct Part
   {
      DbId                      db;
      std::vector<char>         low;
      std::vector<char>         high;
      std::vector<SnapshotItem> rows;
   };
   using Rows = std::map<std::vector<char>, std::vector<char>>;

   std::vector<char> chars(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // Everything the sender sends of a state
   std::vector<Part> partsOf(SystemContext* context, ConstRevisionPtr state)
   {
      SnapshotSender    sender(context, std::move(state));
      std::vector<Part> result;
      while (true)
      {
         Part part;
         if (!sender.next(part.db, part.low, part.high, part.rows))
            return result;
         result.push_back(std::move(part));
      }
   }

   // Every row of a database of a state
   Rows rowsOf(SystemContext* context, const ConstRevisionPtr& state, DbId db)
   {
      Database          database{context->sharedDatabase, state};
      auto              session = database.startRead();
      Rows              result;
      std::vector<char> key;
      while (auto row = database.kvGreaterEqualRaw(db, key, 0))
      {
         key.assign(row->key.begin(), row->key.end());
         result[key] = std::vector<char>(row->value.begin(), row->value.end());
         key.push_back(0);
      }
      return result;
   }

   // The text something is refused with; "taken" if it is not refused.
   const std::string taken = "taken";
   std::string       refusal(auto&& f)
   {
      try
      {
         f();
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return taken;
   }
}  // namespace

TEST_CASE("a snapshot between nodes carries the databases of index threads 1 to 3",
          "[snapshot][events]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   auto&                 shared  = context->sharedDatabase;
   auto                  writer  = shared.createWriter();
   // The chain's first block as a snapshot brings it. (This node has no
   // record of it: nothing here is irreversible.)
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   const auto firstBlock = chain.lightHeaderOfState(chain.get_head_state());
   // A block after the first, so that the four are the producers
   auto block1 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   const auto* head = chain.get_head_state();
   REQUIRE(head->blockId() == block1.id());
   REQUIRE(head->revision);
   REQUIRE(head->producers->weak_threshold() == 2);
   const auto id = head->blockId();

   // The state of the head, and the same state with rows in the databases
   // of index threads 1 and 3: two rows in the first; in the third enough
   // rows for more than one part, a row of the table of failed events and
   // a long row among them. Thread 2 has no row. (A row of writeOnly, the
   // history index of this node alone, is no part of a snapshot.)
   const std::vector<char> failedEventKey = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                                             0, 0, 0, 0, 5, 0, 0, 0, 2};
   ConstRevisionPtr        withEvents;
   {
      Database db{shared, head->revision};
      auto     session = db.startWrite(writer);
      db.kvPutRaw(DbId::events1, chars("first"), chars("one"));
      db.kvPutRaw(DbId::events1, chars("second"), chars("two"));
      db.kvPutRaw(DbId::events3, failedEventKey, chars("a failed event"));
      db.kvPutRaw(DbId::events3, chars("long"), std::vector<char>(300, 'x'));
      for (int i = 0; i < 700; ++i)
         db.kvPutRaw(DbId::events3, chars("row " + std::to_string(1000 + i)),
                     std::vector<char>(2500, static_cast<char>('a' + i % 26)));
      db.kvPutRaw(DbId::writeOnly, chars("history"), chars("this node's own"));
      withEvents = db.getModifiedRevision();
   }
   const auto plain          = BuildStateChecksum{head->revision, shared}();
   const auto signedChecksum = BuildStateChecksum{withEvents, shared}();
   REQUIRE(!plain.eventsRoots);
   REQUIRE(signedChecksum.eventsRoots);
   CHECK(signedChecksum.isCanonical());
   CHECK(signedChecksum.serviceRoot == plain.serviceRoot);
   CHECK(signedChecksum.nativeRoot == plain.nativeRoot);
   CHECK(signedChecksum.eventsRoots->events2 == Checksum256{});
   CHECK(signedChecksum.eventsRoots->events1 != Checksum256{});
   CHECK(signedChecksum.eventsRoots->events3 != Checksum256{});

   // ---- the sender ----
   // A state without a row in the three: `service` and `native`, as before
   for (const auto& part : partsOf(context, head->revision))
      CHECK((part.db == DbId::service || part.db == DbId::native));
   // With rows: `service`, `native`, 17, 19, in this order, each database
   // from the empty key to the empty key without a gap; nothing of 18
   const auto parts = partsOf(context, withEvents);
   {
      std::vector<DbId> order;
      for (const auto& part : parts)
      {
         if (order.empty() || order.back() != part.db)
         {
            order.push_back(part.db);
            CHECK(part.low.empty());
         }
      }
      CHECK(order == std::vector{DbId::service, DbId::native, DbId::events1, DbId::events3});
      for (std::size_t i = 0; i < parts.size(); ++i)
      {
         const bool last = i + 1 == parts.size() || parts[i + 1].db != parts[i].db;
         CHECK(parts[i].high.empty() == last);
         if (!last)
            CHECK(parts[i].high == parts[i + 1].low);
      }
      std::size_t ofThird = 0;
      Rows        sent[3];
      for (const auto& part : parts)
         for (std::size_t i = 0; i < 3; ++i)
            if (part.db == snapshotEventsDbs[i])
            {
               ofThird += i == 2;
               for (const auto& row : part.rows)
                  CHECK(sent[i].emplace(row.key, row.value).second);
            }
      CHECK(ofThird >= 2);
      for (std::size_t i = 0; i < 3; ++i)
         CHECK(sent[i] == rowsOf(context, withEvents, snapshotEventsDbs[i]));
      CHECK(sent[0].size() == 2);
      CHECK(sent[1].empty());
      CHECK(sent[2].size() == 702);
   }

   // ---- the loader ----
   // A node that has nothing takes the parts: the loader's state begins
   // empty.
   auto loaderOf = [&]
   {
      SnapshotLoader loader{std::make_unique<LightHeaderState>(context, head), id};
      loader.revision                      = shared.emptyRevision();
      loader.validator->records.firstBlock = firstBlock;
      return loader;
   };
   auto add = [&](SnapshotLoader& loader, const Part& part)
   { chain.add_to_snapshot(loader, part.db, part.low, part.high, part.rows); };
   auto addAll = [&](SnapshotLoader& loader, auto&& keep)
   {
      for (const auto& part : parts)
         if (keep(part))
            add(loader, part);
   };
   auto every = [](const Part&) { return true; };
   // (the producers of this chain have no key: a signature is a name and
   // the claim of that producer, which is empty)
   std::vector<snapshot::StateSignature> signatures;
   for (const auto& [name, claim] : head->producers->activeProducers)
      signatures.push_back({name, claim});
   // What the node says to a snapshot that came with `checksum` as the
   // signed one. Nothing: every check passed, and the node, which has
   // executed the block, has no use for the snapshot.
   auto applied = [&](SnapshotLoader&& loader, const snapshot::StateChecksum& checksum)
   {
      BlockHeaderState* loaded = nullptr;
      auto              result =
          refusal([&] { loaded = chain.apply_snapshot(std::move(loader), checksum, signatures); });
      CHECK(!loaded);
      return result;
   };
   auto untouched = [&]
   {
      CHECK(chain.get_head_state() == head);
      CHECK(chain.get_head_state()->revision == head->revision);
      for (DbId db : snapshotEventsDbs)
         CHECK(rowsOf(context, chain.get_head_state()->revision, db).empty());
   };
   {
      // Everything that was sent: the rows are there, the three databases
      // and the two others, and the checksum of what was loaded is the
      // signed one
      auto loader = loaderOf();
      CHECK(!loader.complete());
      addAll(loader, every);
      CHECK(loader.complete());
      for (DbId db : {DbId::service, DbId::native, DbId::events1, DbId::events2, DbId::events3})
         CHECK(rowsOf(context, loader.revision, db) == rowsOf(context, withEvents, db));
      CHECK(rowsOf(context, loader.revision, DbId::writeOnly).empty());
      CHECK(BuildStateChecksum{loader.revision, shared}() == signedChecksum);
      CHECK(applied(std::move(loader), signedChecksum) == taken);
      untouched();
   }
   {
      // Under a checksum that was signed without the three
      auto loader = loaderOf();
      addAll(loader, every);
      CHECK(applied(std::move(loader), plain) == "State checksum does not match");
      untouched();
   }
   {
      // A database that was signed and did not come
      auto loader = loaderOf();
      addAll(loader, [](const Part& part) { return part.db != DbId::events3; });
      CHECK(loader.complete());
      CHECK(applied(std::move(loader), signedChecksum) == "State checksum does not match");
   }
   {
      // Without the three, under the checksum of the state without them:
      // a chain that makes no index request sends what it sent
      auto loader = loaderOf();
      addAll(loader,
             [](const Part& part) { return part.db == DbId::service || part.db == DbId::native; });
      CHECK(loader.complete());
      CHECK(applied(std::move(loader), plain) == taken);
   }
   {
      // Rows in a database the signed checksum has as empty
      auto loader = loaderOf();
      addAll(loader, every);
      add(loader, Part{DbId::events2, {}, {}, {{chars("extra"), chars("row")}}});
      CHECK(loader.complete());
      CHECK(applied(std::move(loader), signedChecksum) == "State checksum does not match");
   }
   // A row whose value is not the signed one, a row more, a row less
   for (int change = 0; change < 3; ++change)
   {
      INFO("change " << change);
      auto loader = loaderOf();
      bool done   = false;
      for (auto part : parts)
      {
         if (part.db == DbId::events1 && !done)
         {
            done = true;
            REQUIRE(part.rows.size() == 2);
            if (change == 0)
               part.rows[1].value[0] ^= 1;
            else if (change == 1)
               part.rows.push_back({chars("third"), chars("three")});
            else
               part.rows.pop_back();
         }
         add(loader, part);
      }
      REQUIRE(done);
      CHECK(loader.complete());
      CHECK(applied(std::move(loader), signedChecksum) == "State checksum does not match");
      untouched();
   }
   {
      // Half a database
      auto loader = loaderOf();
      bool first  = true;
      addAll(loader, [&](const Part& part)
             { return part.db != DbId::events3 || std::exchange(first, false); });
      CHECK(!loader.complete());
      CHECK(applied(std::move(loader), signedChecksum) == "Incomplete snapshot");
      untouched();
   }
   {
      // The same part twice
      auto loader = loaderOf();
      addAll(loader, every);
      for (const auto& part : parts)
         if (part.db == DbId::events1 || part.db == DbId::events3)
            CHECK(refusal([&] { add(loader, part); }) == "Snapshot parts overlap");
   }
   {
      // A database that is no part of a snapshot: 16 (no database), 20,
      // writeOnly (thread 0), the block log, a node's own
      auto       loader = loaderOf();
      const auto before = loader.revision;
      for (DbId db : {static_cast<DbId>(16), static_cast<DbId>(20), DbId::writeOnly, DbId::blockLog,
                      DbId::blockProof, DbId::subjective})
      {
         INFO("database " << static_cast<unsigned>(db));
         CHECK(refusal([&] { add(loader, Part{db, {}, {}, {{chars("key"), chars("value")}}}); }) ==
               "Wrong database in snapshot");
      }
      // (the node's own database 65: said with the words of the loader of
      // a snapshot file, of the part's first row)
      CHECK(refusal([&] {
               add(loader, Part{DbId::nativeSubjective, {}, {}, {{chars("key"), chars("value")}}});
            }) == std::string(snapshotNotBlockData) + "6B6579");
      // and nothing was written for them
      CHECK(loader.revision == before);
   }
   {
      // A checksum that is not in its one form: the three roots of empty
      // databases written out
      auto loader = loaderOf();
      addAll(loader,
             [](const Part& part) { return part.db == DbId::service || part.db == DbId::native; });
      auto spelled        = plain;
      spelled.eventsRoots = snapshot::EventsRoots{};
      CHECK(applied(std::move(loader), spelled) == "State checksum is not in its one form");
      untouched();
   }
}

// A SNAPSHOT FROM A PEER WHOSE STATE HOLDS LIMITS NO BLOCK COULD HAVE
// WRITTEN IS REFUSED (doc/consensus/claims-build.md, 4.3, "Where limits
// are held"). The rows of a snapshot are stored as they come, with no
// write of a service. What says they are the chain's is the producers'
// signatures over the checksum of the state; whether this node runs code
// under the limits of that state is the node's own to say, and it says so
// after the state's checksum and before anything of the snapshot is its
// own (ForkDb::apply_snapshot, verifyStateLimits): the two rows of
// limits, and the limits for proofs the state's consensus announces,
// those in office and those of a change that is pending.
//
// The states are made here by a put of the test's own hand, and are
// signed as they are: the producers of this chain have no key. The twins:
// a_peers_snapshot_whose_state_holds_limits_no_block_could_have_written_is_refused
// and
// a_peers_snapshot_whose_consensus_announces_limits_no_block_could_have_written_is_refused
// (rust/node/psinode/tests/light_records.rs).
TEST_CASE(
    "a snapshot between nodes whose state holds limits no block could have written is "
    "refused",
    "[snapshot][limits]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   auto&                 shared  = context->sharedDatabase;
   auto                  writer  = shared.createWriter();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   const auto firstBlock = chain.lightHeaderOfState(chain.get_head_state());
   // A block after the first, so that the four are the producers
   auto block1 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   const auto* head = chain.get_head_state();
   REQUIRE(head->blockId() == block1.id());
   REQUIRE(head->revision);
   const auto id = head->blockId();
   // (a signature is a name and the claim of that producer, which is
   // empty)
   std::vector<snapshot::StateSignature> signatures;
   for (const auto& [name, claim] : head->producers->activeProducers)
      signatures.push_back({name, claim});

   // What the node says to a snapshot of the head's state with `change`
   // put into it, whole and with the checksum of that state as the signed
   // one. "taken": every check passed, and the node, which has executed
   // the block, has no use for the snapshot.
   const auto applied = [&](auto&& change)
   {
      ConstRevisionPtr state;
      {
         Database db{shared, head->revision};
         auto     session = db.startWrite(writer);
         change(db);
         state = db.getModifiedRevision();
      }
      const auto     checksum = BuildStateChecksum{state, shared}();
      SnapshotLoader loader{std::make_unique<LightHeaderState>(context, head), id};
      loader.revision                      = shared.emptyRevision();
      loader.validator->records.firstBlock = firstBlock;
      for (const auto& part : partsOf(context, state))
         chain.add_to_snapshot(loader, part.db, part.low, part.high, part.rows);
      REQUIRE(loader.complete());
      REQUIRE(BuildStateChecksum{loader.revision, shared}() == checksum);
      BlockHeaderState* loaded = nullptr;
      auto              result =
          refusal([&] { loaded = chain.apply_snapshot(std::move(loader), checksum, signatures); });
      CHECK(!loaded);
      // Nothing of a snapshot that is refused is the node's
      CHECK(chain.get_head_state() == head);
      CHECK(chain.get_head_state()->revision == head->revision);
      return result;
   };
   const std::string refused = "Snapshot holds limits no block could have written: ";
   const auto        putRow  = [](Database& db, NativeTableNum table, auto&& change)
   {
      auto row = WasmConfigRow::defaultFor(table);
      change(row);
      db.kvPut(WasmConfigRow::db, WasmConfigRow::key(table), row);
   };
   const auto putConsensus = [](Database& db, auto&& change)
   {
      auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      change(status->consensus);
      db.kvPut(StatusRow::db, statusKey(), *status);
   };

   // The state as it is, and with limits a block could have written
   CHECK(applied([](Database&) {}) == taken);
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, proofWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_pages = 512; });
                putRow(db, transactionWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_pages = 513; });
             }) == taken);

   // THE TWO ROWS OF LIMITS
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, proofWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_pages = 513; });
             }) ==
         refused + "wasm configuration for proofs: max_pages is 513, above its ceiling of 512");
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, proofWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_table_elements = 8193; });
             }) == refused +
                       "wasm configuration for proofs: max_table_elements is 8193, above its "
                       "ceiling of 8192");
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, proofWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_stack_bytes = 47; });
             }) == refused + "wasm configuration: max_stack_bytes is 47, under its floor of 48");
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, transactionWasmConfigTable,
                       [](WasmConfigRow& row) { row.vmOptions.max_stack_bytes = 0; });
             }) == refused + "wasm configuration: max_stack_bytes is 0, under its floor of 24");
   CHECK(applied(
             [&](Database& db)
             {
                putRow(db, transactionWasmConfigTable,
                       [](WasmConfigRow& row) { row.numExecutionMemories = 0; });
             }) == refused + "numExecutionMemories too small for a service to run");
   // (a row that is no row of limits)
   CHECK(applied(
             [&](Database& db)
             {
                const auto key = psio::to_key(WasmConfigRow::key(proofWasmConfigTable));
                db.kvPutRaw(DbId::native, key, chars("no row"));
             }) == refused + "WasmConfigRow has invalid format");

   // THE LIMITS FOR PROOFS ITS CONSENSUS ANNOUNCES: those in office
   CHECK(applied(
             [&](Database& db)
             {
                putConsensus(db, [](JointConsensus& consensus)
                             { consensus.current.wasmConfig.vmOptions.max_stack_bytes = 0; });
             }) == refused + "wasm configuration: max_stack_bytes is 0, under its floor of 48");
   CHECK(applied(
             [&](Database& db)
             {
                putConsensus(db, [](JointConsensus& consensus)
                             { consensus.current.wasmConfig.vmOptions.max_pages = 513; });
             }) ==
         refused + "wasm configuration for proofs: max_pages is 513, above its ceiling of 512");
   // and those of a change that is pending, which the headers that come
   // with a snapshot were not asked for
   CHECK(applied(
             [&](Database& db)
             {
                putConsensus(db,
                             [](JointConsensus& consensus)
                             {
                                consensus.next = PendingConsensus{consensus.current, 3};
                                consensus.next->consensus.wasmConfig.numExecutionMemories = 65;
                             });
             }) == refused + "numExecutionMemories too big");
}
