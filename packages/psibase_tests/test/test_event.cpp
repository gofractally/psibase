#include <services/test/EmitEvents.hpp>

#include <psibase/DefaultTestChain.hpp>
#include <psibase/serveGraphQL.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Events.hpp>

#include <catch2/catch_all.hpp>

using namespace psibase;
using namespace TestService;
using namespace std::literals::string_literals;

///////////////////////////////////

struct HistoryEvent
{
   std::string s;
   int         i;
};
PSIO_REFLECT(HistoryEvent, s, i);

struct Events
{
   std::vector<HistoryEvent> history;
};
PSIO_REFLECT(Events, history);

struct EventsData
{
   Events events;
};
PSIO_REFLECT(EventsData, events);

struct EventsRoot
{
   EventsData data;
};
PSIO_REFLECT(EventsRoot, data);

///////////////////////////////////

struct FooEventRecord
{
   std::string s;
   int         i;
};
PSIO_REFLECT(FooEventRecord, s, i);

struct FooEventRecordEdge
{
   FooEventRecord node;
   std::string    cursor;
};
PSIO_REFLECT(FooEventRecordEdge, node, cursor);

struct FooEventRecordConnection
{
   std::vector<FooEventRecordEdge> edges;
};
PSIO_REFLECT(FooEventRecordConnection, edges);

struct Foo2Events
{
   FooEventRecordConnection foo2Events;
};
PSIO_REFLECT(Foo2Events, foo2Events);

struct Foo2EventsRoot
{
   Foo2Events data;
};
PSIO_REFLECT(Foo2EventsRoot, data);

///////////////////////////////////

struct ExampleRecordQuery
{
   ExampleRecord r;
};
PSIO_REFLECT(ExampleRecordQuery, r);

struct ExampleRecordQueryEdge
{
   ExampleRecordQuery node;
   std::string        cursor;
};
PSIO_REFLECT(ExampleRecordQueryEdge, node, cursor);

struct ExampleRecordQueryConnection
{
   std::vector<ExampleRecordQueryEdge> edges;
};
PSIO_REFLECT(ExampleRecordQueryConnection, edges);

struct ExampleRecordData
{
   ExampleRecordQueryConnection exampleRecords;
};
PSIO_REFLECT(ExampleRecordData, exampleRecords);

struct ExampleRecordQueryRoot
{
   ExampleRecordData data;
};
PSIO_REFLECT(ExampleRecordQueryRoot, data);

///////////////////////////////////

auto query(DefaultTestChain& t, const std::string& query_str)
{
   std::string_view query_sv = query_str;
   auto             query    = GraphQLBody{query_sv};

   std::cout << "Querying: " << std::string(query_sv) << "\n";
   auto res = t.post(EmitEvents::service, "/graphql", query);

   auto body = std::string(res.body.begin(), res.body.end());
   std::cout << "Response: " << body << "\n";

   return body;
}

template <typename QueryRoot>
auto gql(DefaultTestChain& t, const std::string& query_str)
{
   auto body = query(t, query_str);
   return psio::from_ijson<QueryRoot>(body);
}

// A merkle event is emitted through the `merkle` service
// (MerkleEventProxy: merkle.emit), which forms the leaf {emitter, key,
// value} with the emitting service as the emitter; the block's header
// commits to the leaves. For an event of a service's Events::Merkle the
// key is the event's name as a number, 8 bytes little-endian, and the
// value its packed arguments. emit returns the leaf's place in the block.
namespace
{
   struct MerkleLeaf
   {
      AccountNumber     emitter;
      std::vector<char> key;
      std::vector<char> value;
      PSIO_REFLECT(MerkleLeaf, emitter, key, value)
   };
}  // namespace

TEST_CASE("test merkle events")
{
   // The leaf's bytes, as packages/user/Merkle/INTERFACE.md works them out
   auto hash = Merkle::hash_leaf(
       MerkleLeaf{AccountNumber{"tokens"}, {'p', 'r', 'o', 'v', 'e', 'n'}, {1, 2, 3}});
   std::string hex;
   for (auto b : hash)
   {
      hex += "0123456789abcdef"[b >> 4];
      hex += "0123456789abcdef"[b & 15];
   }
   CHECK(hex == "85a6f444544431c29ea225a29e1f4534d8a9087d5cfd352a382301c2a32eeebd");

   // (The `merkle` service is not in the default test packages.)
   auto packages = DefaultTestChain::defaultPackages();
   packages.push_back("Merkle");
   DefaultTestChain t{packages};
   t.addService(EmitEvents::service, "EmitEvents.wasm");
   auto event_service = t.from(EmitEvents::service).to<EmitEvents>();
   t.setAutoBlockStart(false);
   auto leaf = [](std::string s)
   {
      const std::uint64_t name = MethodNumber{"m"}.value;
      std::vector<char>   key(8);
      for (int i = 0; i < 8; ++i)
         key[i] = static_cast<char>(name >> (8 * i));
      return MerkleLeaf{EmitEvents::service, std::move(key),
                        psio::to_pssz(std::tuple{std::move(s)})};
   };
   t.startBlock();
   {
      CHECK(event_service.emitMerkle("a").returnVal() == 0);
      Merkle merkle;
      merkle.push(leaf("a"));
      auto expected_root = merkle.root();
      t.startBlock();
      auto actual_root = SystemService::getStatus().head->header.eventMerkleRoot;
      CHECK(expected_root == actual_root);
      CHECK(actual_root != Checksum256{});
   }
   {
      CHECK(event_service.emitMerkle("a").returnVal() == 0);
      CHECK(event_service.emitMerkle("b").returnVal() == 1);
      Merkle merkle;
      merkle.push(leaf("a"));
      merkle.push(leaf("b"));
      auto expected_root = merkle.root();
      t.startBlock();
      auto actual_root = SystemService::getStatus().head->header.eventMerkleRoot;
      CHECK(expected_root == actual_root);
   }
}

TEST_CASE("test event in failed transaction")
{
   DefaultTestChain t;

   auto event_service =
       t.from(t.addService(EmitEvents::service, "EmitEvents.wasm")).to<EmitEvents>();

   t.setAutoBlockStart(false);
   t.startBlock();

   REQUIRE(event_service.foo("a", 1).succeeded());
   REQUIRE(event_service.foo("b", 2).succeeded());
   CHECK(event_service.emitFail("c", 3).failed("die"));
   REQUIRE(event_service.foo("d", 4).succeeded());
   // History is part of the block: it is there once the block is finished
   t.startBlock();

   // What the service emitted, in order, without what the failed
   // transaction emitted. An event's number is its block and its place
   // among the block's history events.
   auto events = UserService::Events{}.openEvents(EventDb::historyEvent, KvMode::read);
   std::vector<std::string>   seen;
   std::vector<std::uint64_t> ids;
   for (auto row : events.getIndex<0>())
   {
      if (row.service != EmitEvents::service)
         continue;
      auto args = psio::from_pssz<std::tuple<std::string, int>>(row.rawData);
      seen.push_back(std::get<0>(args));
      ids.push_back(row.id);
   }
   CHECK(seen == std::vector<std::string>{"a", "b", "d"});
   REQUIRE(ids.size() == 3);
   CHECK(ids[0] < ids[1]);
   CHECK(ids[1] < ids[2]);
   CHECK((ids[0] >> 32) == (ids[2] >> 32));
}

// A history event is one of its service's events. Bytes a service hands to
// the node as history under a name its schema does not list are not kept;
// while the service has no schema at all they are, and are looked at again.
namespace
{
   // The history events of the test service that are stored: their names
   std::vector<std::uint64_t> storedNames()
   {
      auto events = UserService::Events{}.openEvents(EventDb::historyEvent, KvMode::read);
      std::vector<std::uint64_t> names;
      for (auto row : events.getIndex<0>())
         if (row.service == EmitEvents::service)
            names.push_back(row.type.value);
      return names;
   }

   // The data of a history event: a name, then bytes
   std::vector<char> named(std::uint64_t name, std::string_view rest)
   {
      std::vector<char> data(8);
      std::memcpy(data.data(), &name, 8);
      data.insert(data.end(), rest.begin(), rest.end());
      return data;
   }
}  // namespace

TEST_CASE("a history event whose name its service's schema does not have is not kept")
{
   DefaultTestChain t;
   auto             event_service =
       t.from(t.addService(EmitEvents::service, "EmitEvents.wasm")).to<EmitEvents>();
   // The service has a schema
   REQUIRE(event_service.init().succeeded());
   t.setAutoBlockStart(false);
   t.startBlock();

   const std::uint64_t garbage = 0x6567616272616721ull;
   const auto          known   = MethodNumber{"e"}.value;
   REQUIRE(event_service.foo("kept", 1).succeeded());
   REQUIRE(event_service.rawHistory(named(garbage, "not an event of the service")).succeeded());
   // Fewer bytes than a name: never stored at all
   REQUIRE(event_service.rawHistory(std::vector<char>{'a', 'b', 'c'}).succeeded());
   t.startBlock();
   // Stored as it arrived: a schema set in the block that emits is not in
   // view yet, so nothing is decided in that block
   CHECK(storedNames() == std::vector<std::uint64_t>{known, garbage});

   // A later block is indexed: the schema as it now is has no such event
   REQUIRE(event_service.foo("later", 2).succeeded());
   t.startBlock();
   CHECK(storedNames() == std::vector<std::uint64_t>{known, known});

   // And the ones it knows are read back by name
   auto body = query(t, "query { foo2Events { edges { node { s i } cursor } } }");
   auto read = psio::from_ijson<Foo2EventsRoot>(body);
   REQUIRE(read.data.foo2Events.edges.size() == 2);
   CHECK(read.data.foo2Events.edges[0].node.s == "kept");
   CHECK(read.data.foo2Events.edges[1].node.s == "later");
}

TEST_CASE("history of a service that has no schema yet is kept and indexed when it has one")
{
   DefaultTestChain t;
   auto             event_service =
       t.from(t.addService(EmitEvents::service, "EmitEvents.wasm")).to<EmitEvents>();
   t.setAutoBlockStart(false);
   t.startBlock();

   const std::uint64_t garbage = 0x6567616272616721ull;
   const auto          known   = MethodNumber{"e"}.value;
   // No schema: nothing says what is and is not an event of the service
   REQUIRE(event_service.foo("early", 1).succeeded());
   REQUIRE(event_service.rawHistory(named(garbage, "who knows")).succeeded());
   t.startBlock();
   REQUIRE(event_service.foo("still early", 2).succeeded());
   t.startBlock();
   CHECK(storedNames() == std::vector<std::uint64_t>{known, garbage, known});

   // It gets one; when a later block is indexed the events it lists are
   // indexed and what it does not list goes
   REQUIRE(event_service.init().succeeded());
   t.startBlock();
   REQUIRE(event_service.foo("with a schema", 3).succeeded());
   t.startBlock();
   CHECK(storedNames() == std::vector<std::uint64_t>{known, known, known});
   auto body = query(t, "query { foo2Events { edges { node { s i } cursor } } }");
   auto read = psio::from_ijson<Foo2EventsRoot>(body);
   REQUIRE(read.data.foo2Events.edges.size() == 3);
   CHECK(read.data.foo2Events.edges[0].node.s == "early");
   CHECK(read.data.foo2Events.edges[2].node.s == "with a schema");
}

TEST_CASE("graphql")
{
   DefaultTestChain t;

   auto event_service =
       t.from(t.addService(EmitEvents::service, "EmitEvents.wasm")).to<EmitEvents>();
   REQUIRE(event_service.init().succeeded());

   auto query = [](std::string query_name, std::string params, std::string fields) {  //
      if (!params.empty())
         params = "(" + params + ")";
      return "query { " + query_name + params + " { edges { node { " + fields + " } cursor } } }";
   };

   auto foo_query = [&](std::string params) {  //
      return query("foo2Events", params, "s i");
   };

   auto example_query = [&](std::string params) {  //
      return query("exampleRecords", params, "r { count value message }");
   };

   REQUIRE(event_service.foo2("h", 1).succeeded());
   REQUIRE(event_service.foo2("e", 2).succeeded());
   REQUIRE(event_service.foo2("l", 3).succeeded());
   REQUIRE(event_service.foo2("l", 4).succeeded());
   REQUIRE(event_service.foo2("o", 5).succeeded());

   auto r     = gql<Foo2EventsRoot>(t, foo_query(""));
   auto edges = r.data.foo2Events.edges;
   REQUIRE(edges.size() == 5);
   auto c1 = edges[0].cursor;
   auto c2 = edges[1].cursor;
   auto c3 = edges[2].cursor;
   auto c4 = edges[3].cursor;
   auto c5 = edges[4].cursor;

   auto quote = [](std::string s) { return "\"" + s + "\""; };

   {
      auto response = gql<Foo2EventsRoot>(t, foo_query("first: 1"));
      auto events   = response.data.foo2Events.edges;
      CHECK(events.size() == 1);
      CHECK(events[0].node.s == "h");
   }

   {
      auto response = gql<Foo2EventsRoot>(t, foo_query("first: 1 after: " + quote(c1)));
      auto events   = response.data.foo2Events.edges;
      CHECK(events.size() == 1);
      CHECK(events[0].cursor == c2);
   }

   {
      auto response = gql<Foo2EventsRoot>(t, foo_query("last: 1"));
      auto events   = response.data.foo2Events.edges;
      CHECK(events.size() == 1);
      CHECK(events[0].node.s == "o");
   }

   {
      auto response = gql<Foo2EventsRoot>(t, foo_query("last: 2, before: " + quote(c4)));
      auto events   = response.data.foo2Events.edges;
      CHECK(events.size() == 2);
      CHECK(events[0].cursor == c2);
      CHECK(events[1].cursor == c3);
   }

   REQUIRE(event_service.emitExample(ExampleRecord{4, -4, "square root of 16"}).succeeded());

   {
      auto response = gql<ExampleRecordQueryRoot>(t, example_query(""));
      auto edges    = response.data.exampleRecords.edges;
      REQUIRE(edges.size() == 1);
      CHECK(edges[0].node.r == ExampleRecord{4, -4, "square root of 16"});
   }
}
