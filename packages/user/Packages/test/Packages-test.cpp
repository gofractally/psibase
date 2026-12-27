#include <services/user/Packages.hpp>

#include <psibase/Service.hpp>
#include <psibase/schema.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/package.hpp>

using namespace psibase;
using namespace UserService;

namespace
{
   struct TableKey
   {
      std::uint32_t value;
   };
   PSIO_REFLECT(TableKey, value)

   struct TableKeyExtended
   {
      std::uint32_t                value;
      std::optional<std::uint32_t> o;
   };
   PSIO_REFLECT(TableKeyExtended, value, o)

   struct TableRowV1
   {
      TableKey k1;
      TableKey k2;
      TableKey k3;
   };
   PSIO_REFLECT(TableRowV1, k1, k2, k3);
   using TableV1 = Table<TableRowV1, &TableRowV1::k1, &TableRowV1::k2>;
   PSIO_REFLECT_TYPENAME(TableV1)

   struct ServiceV1 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV1>;
   };
   PSIO_REFLECT(ServiceV1)
   PSIBASE_REFLECT_TABLES(ServiceV1, ServiceV1::Tables)

   // Valid extension
   struct TableRowV2
   {
      TableKey                     k1;
      TableKey                     k2;
      TableKeyExtended             k3;
      std::optional<std::uint32_t> o;
   };
   PSIO_REFLECT(TableRowV2, k1, k2, k3, o);
   using TableV2 = Table<TableRowV2, &TableRowV2::k1, &TableRowV2::k2>;
   PSIO_REFLECT_TYPENAME(TableV2)

   struct ServiceV2 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV2, TableV1>;
   };
   PSIO_REFLECT(ServiceV2)
   PSIBASE_REFLECT_TABLES(ServiceV2, ServiceV2::Tables)

   // Add non-optional field
   struct TableRowV3
   {
      TableKey      k1;
      TableKey      k2;
      TableKey      k3;
      std::uint32_t o;
   };
   PSIO_REFLECT(TableRowV3, k1, k2, k3, o);
   using TableV3 = Table<TableRowV3, &TableRowV3::k1, &TableRowV3::k2>;
   PSIO_REFLECT_TYPENAME(TableV3)

   struct ServiceV3 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV3>;
   };
   PSIO_REFLECT(ServiceV3)
   PSIBASE_REFLECT_TABLES(ServiceV3, ServiceV3::Tables)

   // Add index
   using TableRowV4 = TableRowV1;
   using TableV4    = Table<TableRowV4, &TableRowV4::k1, &TableRowV4::k2, &TableRowV4::k3>;
   PSIO_REFLECT_TYPENAME(TableV4)

   struct ServiceV4 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV4>;
   };
   PSIO_REFLECT(ServiceV4)
   PSIBASE_REFLECT_TABLES(ServiceV4, ServiceV4::Tables)

   // Remove index
   using TableRowV5 = TableRowV1;
   using TableV5    = Table<TableRowV5, &TableRowV5::k1>;
   PSIO_REFLECT_TYPENAME(TableV5)

   struct ServiceV5 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV5>;
   };
   PSIO_REFLECT(ServiceV5)
   PSIBASE_REFLECT_TABLES(ServiceV5, ServiceV5::Tables)

   // Change index
   using TableRowV6 = TableRowV1;
   using TableV6    = Table<TableRowV6, &TableRowV6::k1, &TableRowV6::k3>;
   PSIO_REFLECT_TYPENAME(TableV6)

   struct ServiceV6 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV6>;
   };
   PSIO_REFLECT(ServiceV6)
   PSIBASE_REFLECT_TABLES(ServiceV6, ServiceV6::Tables)

   // Change key type
   struct TableRowV7
   {
      TableKey         k1;
      TableKeyExtended k2;
      TableKey         k3;
   };
   PSIO_REFLECT(TableRowV7, k1, k2, k3);
   using TableV7 = Table<TableRowV7, &TableRowV7::k1, &TableRowV7::k2>;
   PSIO_REFLECT_TYPENAME(TableV7)

   struct ServiceV7 : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableV7>;
   };
   PSIO_REFLECT(ServiceV7)
   PSIBASE_REFLECT_TABLES(ServiceV7, ServiceV7::Tables)

}  // namespace

TEST_CASE("test table compatibility")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).succeeded());

   SECTION("valid upgrade")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV2>()).succeeded());
   }
   SECTION("Invalid row upgrade")
   {
      CHECK(
          alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).failed("Incompatible"));
   }
   SECTION("Add index")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV4>())
                .failed("Cannot change indexes"));
   }
   SECTION("Remove index")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV5>())
                .failed("Cannot change indexes"));
   }
   SECTION("Change index")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV6>())
                .failed("Cannot change indexes"));
   }
   SECTION("Change key type")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV7>())
                .failed("Cannot change indexes"));
   }
}

namespace
{
   // A transformed
   struct TableRowXForm
   {
      TableKey k;
      auto     inner() const { return k.value; }
      auto     outer() const { return k; }
      auto     rev() const { return ~k.value; }
   };
   PSIO_REFLECT(TableRowXForm, k)
   PSIBASE_REFLECT_KEY_TRANSFORM(&TableRowXForm::inner, "inner")
   PSIBASE_REFLECT_KEY_TRANSFORM(&TableRowXForm::outer, "outer")
   PSIBASE_REFLECT_KEY_TRANSFORM(&TableRowXForm::rev, "rev")
   struct TableRowXFormExtended
   {
      TableKeyExtended k;
      auto             inner() const { return k.value; }
      auto             outer() const { return k; }
   };
   PSIO_REFLECT(TableRowXFormExtended, k)
   PSIBASE_REFLECT_KEY_TRANSFORM(&TableRowXFormExtended::inner, "inner")
   PSIBASE_REFLECT_KEY_TRANSFORM(&TableRowXFormExtended::outer, "outer")

   using TableXFormIV1 = Table<TableRowXForm, &TableRowXForm::inner>;
   PSIO_REFLECT_TYPENAME(TableXFormIV1)
   struct ServiceXFormIV1
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableXFormIV1>;
   };
   PSIO_REFLECT(ServiceXFormIV1)
   PSIBASE_REFLECT_TABLES(ServiceXFormIV1, ServiceXFormIV1::Tables)

   // Upgrade without affecting the key
   using TableXFormIV2 = Table<TableRowXFormExtended, &TableRowXFormExtended::inner>;
   PSIO_REFLECT_TYPENAME(TableXFormIV2)
   struct ServiceXFormIV2
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableXFormIV2>;
   };
   PSIO_REFLECT(ServiceXFormIV2)
   PSIBASE_REFLECT_TABLES(ServiceXFormIV2, ServiceXFormIV2::Tables)

   // Change transform
   using TableXFormIV3 = Table<TableRowXForm, &TableRowXForm::rev>;
   PSIO_REFLECT_TYPENAME(TableXFormIV3)
   struct ServiceXFormIV3
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableXFormIV3>;
   };
   PSIO_REFLECT(ServiceXFormIV3)
   PSIBASE_REFLECT_TABLES(ServiceXFormIV3, ServiceXFormIV3::Tables)

   // Upgrade that changes the key
   using TableXFormOV1 = Table<TableRowXForm, &TableRowXForm::outer>;
   PSIO_REFLECT_TYPENAME(TableXFormOV1)
   struct ServiceXFormOV1
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableXFormOV1>;
   };
   PSIO_REFLECT(ServiceXFormOV1)
   PSIBASE_REFLECT_TABLES(ServiceXFormOV1, ServiceXFormOV1::Tables)
   using TableXFormOV2 = Table<TableRowXFormExtended, &TableRowXFormExtended::outer>;
   PSIO_REFLECT_TYPENAME(TableXFormOV2)
   struct ServiceXFormOV2
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<TableXFormOV2>;
   };
   PSIO_REFLECT(ServiceXFormOV2)
   PSIBASE_REFLECT_TABLES(ServiceXFormOV2, ServiceXFormOV2::Tables)
}  // namespace

TEST_CASE("test key transform compatibility")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   SECTION("key base upgrade")
   {
      REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceXFormIV1>()).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceXFormIV2>()).succeeded());
   }
   SECTION("change transform")
   {
      REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceXFormIV1>()).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceXFormIV3>())
                .failed("Cannot change indexes"));
   }
   SECTION("actual key upgrade")
   {
      REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceXFormOV1>()).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceXFormOV2>())
                .failed("Cannot change indexes"));
   }
}

namespace
{
   struct EventsV1 : Service
   {
      static constexpr AccountNumber service{"alice"};
      struct Events
      {
         struct History
         {
            void e1() {}
         };
      };
   };
   PSIO_REFLECT(EventsV1)
   PSIBASE_REFLECT_HISTORY_EVENTS(EventsV1, method(e1))
   PSIBASE_REFLECT_TABLES(EventsV1)

   // Valid upgrade
   struct EventsV2 : Service
   {
      static constexpr AccountNumber service{"alice"};
      struct Events
      {
         struct History
         {
            void e1(std::optional<std::uint32_t> o) {}
            void e2(std::uint32_t i) {}
         };
      };
   };
   PSIO_REFLECT(EventsV2)
   PSIBASE_REFLECT_HISTORY_EVENTS(EventsV2, method(e1, o), method(e2, i))
   PSIBASE_REFLECT_TABLES(EventsV2)

   // Invalid upgrade
   struct EventsV3 : Service
   {
      static constexpr AccountNumber service{"alice"};
      struct Events
      {
         struct History
         {
            void e1(std::uint32_t i) {}
         };
      };
   };
   PSIO_REFLECT(EventsV3)
   PSIBASE_REFLECT_HISTORY_EVENTS(EventsV3, method(e1, i))
   PSIBASE_REFLECT_TABLES(EventsV3)

   // Remove event
   struct EventsV4 : Service
   {
      static constexpr AccountNumber service{"alice"};
   };
   PSIO_REFLECT(EventsV4)
   PSIBASE_REFLECT_TABLES(EventsV4)

}  // namespace

TEST_CASE("test event compatibility")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<EventsV1>()).succeeded());

   SECTION("Valid upgrade")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<EventsV2>()).succeeded());
   }
   SECTION("Invalid upgrade")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<EventsV3>()).failed("Incompatible"));
   }
   SECTION("Remove event")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<EventsV4>())
                .failed("Cannot remove event"));
   }
}

namespace
{
   // A table whose row is a ServiceSchema, as Events keeps one per service:
   // a recursive type (through the Schema IR's AnyType) that nests about 13
   // deep.
   using SchemaRowTable = Table<ServiceSchema, &ServiceSchema::service>;
}  // namespace
namespace psibase
{
   // (found by the namespace of Table and ServiceSchema)
   PSIO_REFLECT_TYPENAME(SchemaRowTable)
}
namespace
{
   struct SchemaRowService : Service
   {
      static constexpr AccountNumber service{"alice"};
      using Tables = psibase::ServiceTables<SchemaRowTable>;
   };
   PSIO_REFLECT(SchemaRowService)
   PSIBASE_REFLECT_TABLES(SchemaRowService, SchemaRowService::Tables)

   // A schema whose one table has a row type nested `levels` deep: named
   // records, each holding a list of the next, around a u32.
   //
   //    Deep0 = {k: u32, f: List<Deep1>}, Deep1 = {f: List<Deep2>}, ...
   ServiceSchema nestedRowSchema(std::size_t levels)
   {
      namespace st = psio::schema_types;
      auto name    = [](std::size_t i) { return "Deep" + std::to_string(i); };
      auto boxed   = [](st::AnyType type) { return st::Box<st::AnyType>{std::move(type)}; };
      ServiceSchema result{"alice"_a};
      for (std::size_t i = 0; i < levels; ++i)
      {
         st::Object record;
         if (i == 0)
            record.members.push_back(st::Member{"k", boxed(st::Int{32, false}), {}});
         record.members.push_back(
             st::Member{"f", boxed(st::List{boxed(st::Type{name(i + 1)})}), {}});
         result.types.insert(name(i), std::move(record));
      }
      result.types.insert(name(levels), st::Int{32, false});
      result.database.emplace();
      (*result.database)["service"].push_back(TableInfo{.name    = "DeepTable",
                                                        .table   = 0,
                                                        .type    = st::Type{name(0)},
                                                        .indexes = {{FieldId{.path = {0}}}}});
      return result;
   }
}  // namespace

// The comparison of an installed schema with the one that replaces it uses
// the same stack however deep a row type nests (a service has 8 KB of it):
// gofractally/psibase#2340.
TEST_CASE("test deeply nested table rows")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   SECTION("a row that is a ServiceSchema")
   {
      REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<SchemaRowService>()).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<SchemaRowService>()).succeeded());
   }
   SECTION("a row nested 200 deep")
   {
      // 100 records, each a record and a list.
      REQUIRE(alice.to<Packages>().setSchema(nestedRowSchema(100)).succeeded());
      CHECK(alice.to<Packages>().setSchema(nestedRowSchema(100)).succeeded());
   }
   SECTION("a row nested past the bound is refused")
   {
      // psio compares types nested up to 512 deep. Nothing is compared when
      // a schema is first installed.
      REQUIRE(alice.to<Packages>().setSchema(nestedRowSchema(300)).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(nestedRowSchema(300))
                .failed("type nesting too deep"));
   }
}

// THE FAULT THIS HOLDS OFF: the record of an installed package does not say
// what was installed. Every build makes its packages at one version, so a
// package whose file changed could not be told from the one on the chain.
//
// What names the file is its IPFS handle (the content id the Files app gives
// those bytes), 36 bytes: the record holds the handle it was given, and
// nothing that is no content id.
TEST_CASE("the record of an installed package holds the handle of the file that was installed")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   PackageMeta meta{.name = "Pkg", .version = "1.0.0", .scope = "network", .description = "d"};
   auto        handleOfBytes = [](std::string_view bytes)
   { return site_files::fileHandle(std::span<const char>{bytes.data(), bytes.size()}); };
   PackageHandle first  = handleOfBytes("the file that was installed");
   PackageHandle second = handleOfBytes("another file of that version");
   REQUIRE(first != second);

   auto recorded = [&]
   {
      auto reply = t.post(
          Packages::service, "/graphql",
          GraphQLBody{
              R"( query { installed(first: 500) { edges { node { name version owner handle } } } } )"});
      return std::string(reply.body.begin(), reply.body.end());
   };
   auto row = [&](const PackageHandle& handle)
   {
      return R"({"node":{"name":"Pkg","version":"1.0.0","owner":"alice","handle":)" +
             psio::to_ijson(handle) + "}}";
   };

   REQUIRE(alice.to<Packages>().postinstall(meta, first, std::vector<char>{}).succeeded());
   t.finishBlock();
   CHECK_THAT(recorded(), Catch::Matchers::ContainsSubstring(row(first)));

   // The same version installed again from another file: the record follows.
   REQUIRE(alice.to<Packages>().postinstall(meta, second, std::vector<char>{}).succeeded());
   t.finishBlock();
   auto after = recorded();
   CHECK_THAT(after, Catch::Matchers::ContainsSubstring(row(second)));
   CHECK_THAT(after, !Catch::Matchers::ContainsSubstring(row(first)));

   // 36 bytes that are no content id (a SHA-256 with four bytes before it,
   // a content id of another version) name no file: refused, and the record
   // stays.
   PackageHandle notOne = second;
   notOne[0]            = 2;
   CHECK(alice.to<Packages>()
             .postinstall(meta, notOne, std::vector<char>{})
             .failed("not a content id"));
   CHECK(alice.to<Packages>()
             .postinstall(meta, PackageHandle{}, std::vector<char>{})
             .failed("not a content id"));
   t.finishBlock();
   CHECK_THAT(recorded(), Catch::Matchers::ContainsSubstring(row(second)));
}

// THE FAULT THIS HOLDS OFF: a package that is published is replaced by
// another file under the name and version it has, so that two chains that
// installed "the same" package run different code.
TEST_CASE("a published package is not published again with another handle")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   PackageMeta meta{.name = "Pkg", .version = "1.0.0", .scope = "network", .description = "d"};
   auto        handleOfBytes = [](std::string_view bytes)
   { return site_files::fileHandle(std::span<const char>{bytes.data(), bytes.size()}); };
   PackageHandle first  = handleOfBytes("the file that was published");
   PackageHandle second = handleOfBytes("another file of that version");

   REQUIRE(alice.to<Packages>().publish(meta, first, "/packages/Pkg-1.0.0.psi").succeeded());
   // The same file again: nothing changes, and it is not an error.
   CHECK(alice.to<Packages>().publish(meta, first, "/packages/Pkg-1.0.0.psi").succeeded());
   CHECK(alice.to<Packages>()
             .publish(meta, second, "/packages/Pkg-1.0.0.psi")
             .failed("Package already published"));
   CHECK(alice.to<Packages>()
             .publish(meta, PackageHandle{}, "/packages/Pkg-1.0.0.psi")
             .failed("not a content id"));
   t.finishBlock();

   auto reply = t.post(
       Packages::service, "/graphql",
       GraphQLBody{
           R"( query { package(owner: "alice", name: "Pkg", version: "1.0.0") { handle file } } )"});
   CHECK_THAT(std::string(reply.body.begin(), reply.body.end()),
              Catch::Matchers::ContainsSubstring(R"("handle":)" + psio::to_ijson(first) +
                                                 R"(,"file":"/packages/Pkg-1.0.0.psi")"));
}

// THE FAULT THIS HOLDS OFF: the C++ library records something other than the
// handle of the file it read (zeros, a plain SHA-256, or the handle of an
// archive it made again), so a chain the C++ tester or psinode started would
// show every package as changed beside the directory it was made from.
//
// Every package of a chain's start is recorded with the IPFS handle of its
// .psi file's bytes as they are in the package directory, which is also what
// the directory's index.json states as `ipfs` (written there by the command
// line, `psibase files id`: the Rust statement of the same rule).
TEST_CASE("the packages of a chain's start are recorded with the handle of their files")
{
   DefaultTestChain t;
   auto             reply = t.post(
       Packages::service, "/graphql",
       GraphQLBody{R"( query { installed(first: 500) { edges { node { name handle } } } } )"});
   std::string said(reply.body.begin(), reply.body.end());

   std::size_t recorded = 0;
   for (std::size_t pos = 0; (pos = said.find(R"({"node":{"name":)", pos)) != std::string::npos;
        ++pos)
      ++recorded;

   auto        dir     = TestChain::defaultPackageDir();
   std::size_t checked = 0;
   for (auto& info : DirectoryRegistry(dir).index())
   {
      auto name = R"({"node":{"name":)" + psio::to_ijson(info.name) + ",";
      if (said.find(name) == std::string::npos)
         continue;  // in the directory, not on this chain
      ++checked;
      INFO(info.name);
      // The file's bytes, read here; their handle, computed here.
      auto bytes  = readWholeFile(dir + "/" + info.file);
      auto handle = site_files::fileHandle(bytes);
      CHECK(site_files::cidOf(handle).has_value());
      CHECK(site_files::handleToString(handle) == info.ipfs);
      CHECK_THAT(said, Catch::Matchers::ContainsSubstring(name + R"("handle":)" +
                                                          psio::to_ijson(handle) + "}}"));
   }
   // Every record was compared, and the chain has more than one package.
   CHECK(recorded > 1);
   CHECK(checked == recorded);
}

// THE FAULT THIS HOLDS OFF: TestChain::install leaves a step of an
// installation out, or does them in an order the chain refuses (a subaccount
// made before its base account, code set for an account that is not there, no
// record of the package), and nothing notices, because nothing else in the
// tree installs a package on a chain that is already running.
//
// Hosts is in none of the sets a chain boots from, nor a package any of them
// needs, and it has a service and a query service on a subaccount of it.
// After install: the package is recorded with the handle of the file it
// came from, and the query service answers at the service's own host (a
// subaccount has no host: its base account names it as its server).
//
// install puts ONE package on the chain, not what it names. Of what Hosts
// names, a default test chain lacks Profiles alone: it is booted with it.
TEST_CASE("a package installed on a booted chain is recorded and its services answer")
{
   auto packages = DefaultTestChain::defaultPackages();
   packages.push_back("Profiles");
   DefaultTestChain t{packages};

   auto installed = [&]
   {
      auto reply = t.post(
          Packages::service, "/graphql",
          GraphQLBody{R"( query { installed(first: 500) { edges { node { name handle } } } } )"});
      return std::string(reply.body.begin(), reply.body.end());
   };
   auto asked = [&]
   {
      // With nobody signed in the answer is no hosts, whoever is asked about.
      auto reply = t.post(AccountNumber{"hosts"}, "/graphql",
                          GraphQLBody{R"( query { hostsOf(account: "alice") } )"});
      return std::pair{static_cast<int>(reply.status),
                       std::string(reply.body.begin(), reply.body.end())};
   };

   auto dir     = TestChain::defaultPackageDir();
   auto package = DirectoryRegistry(dir).get("Hosts");
   auto handle  = site_files::fileHandle(readWholeFile(dir + "/Hosts.psi"));
   auto record  = R"({"node":{"name":"Hosts","handle":)" + psio::to_ijson(handle) + "}}";

   // Not there on a new chain: what follows is install's doing.
   REQUIRE_THAT(installed(), !Catch::Matchers::ContainsSubstring(R"("name":"Hosts")"));
   REQUIRE(asked().first != 200);

   t.install(package);
   t.finishBlock();

   CHECK_THAT(installed(), Catch::Matchers::ContainsSubstring(record));
   auto [status, body] = asked();
   CHECK(status == 200);
   CHECK(body == R"({"data":{"hostsOf":[]}})");
}
