#include <services/user/Packages.hpp>

#include <psibase/Service.hpp>
#include <psibase/schema.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include "TestService.hpp"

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

   // No tables
   struct ServiceV8 : Service
   {
      static constexpr AccountNumber service{"alice"};
   };
   PSIO_REFLECT(ServiceV8)
   PSIBASE_REFLECT_TABLES(ServiceV8)

   // The keys TestService is told to write under a table's prefix: a row
   // (index 0, then a primary key) and a key of a secondary index
   const std::vector<char> rowKey{0, 1};
   const std::vector<char> secondaryKey{1, 42};
}  // namespace

// A table that has rows can evolve or be left out, nothing else
TEST_CASE("test table compatibility")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addService<TestService>("Packages-TestService.wasm"));

   REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).succeeded());
   REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());

   SECTION("valid upgrade")
   {
      // Table 0 evolves under its rows, and table 1 is new and empty
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV2>()).succeeded());
   }
   SECTION("Invalid row upgrade")
   {
      CHECK(
          alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).failed("Incompatible"));
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV3>())
                .failed("table 0 (TableV1) still has rows: delete them first"));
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
   SECTION("The refusal names the table")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV4>())
                .failed("Cannot change indexes for table TableV1: table 0 (TableV1) still has "
                        "rows: delete them first"));
   }
   SECTION("A new table number under which rows are stored")
   {
      REQUIRE(alice.to<TestService>().put(1, rowKey).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV2>())
                .failed("Cannot declare table TableV1: table 1 still has rows: delete them "
                        "first"));
      REQUIRE(alice.to<TestService>().remove(1, rowKey).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV2>()).succeeded());
   }
   SECTION("Remove table")
   {
      // Never refused. The rows stay where they are
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      auto recorded = alice.to<Packages>().getSchema("alice"_a).returnVal();
      REQUIRE(recorded.has_value());
      CHECK((!recorded->database || !recorded->database->contains("service") ||
             recorded->database->at("service").empty()));

      SECTION("It comes back over its rows with the type it had")
      {
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).succeeded());
         // and is the recorded table again
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV3>())
                   .failed("Incompatible update for table TableV1"));
      }
      SECTION("It comes back over its rows with a type that evolves from the one it had")
      {
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV2>()).succeeded());
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV1>())
                   .failed("Incompatible update for table TableV2"));
      }
      SECTION("Its number takes no other table over the rows")
      {
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV3>())
                   .failed("Incompatible update for table TableV1"));
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV3>())
                   .failed("table 0 (TableV1) still has rows: delete them first"));
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV6>())
                   .failed("Cannot change indexes for table TableV1: table 0 (TableV1) still has "
                           "rows: delete them first"));
         // Its declaration is kept through any number of schemas
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV7>())
                   .failed("Cannot change indexes for table TableV1"));
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).succeeded());
      }
      SECTION("A key of a secondary index is a row")
      {
         REQUIRE(alice.to<TestService>().put(0, secondaryKey).succeeded());
         REQUIRE(alice.to<TestService>().remove(0, rowKey).succeeded());
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV3>())
                   .failed("table 0 (TableV1) still has rows"));
      }
      SECTION("Its number takes any table once the rows are deleted")
      {
         REQUIRE(alice.to<TestService>().remove(0, rowKey).succeeded());
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
         // The new declaration is the only one kept from here on: left
         // out with a row, the number does not take the first type back
         REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV1>())
                   .failed("Incompatible update for table TableV3"));
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
      }
      SECTION("Its declaration is forgotten once nothing is stored")
      {
         REQUIRE(alice.to<TestService>().remove(0, rowKey).succeeded());
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
         // What is written under the number afterwards is nobody's table
         REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
         CHECK(alice.to<Packages>()
                   .setSchema(ServiceSchema::make<ServiceV1>())
                   .failed("Cannot declare table TableV1: table 0 still has rows: delete them "
                           "first"));
      }
   }
   SECTION("Any change once the rows are deleted")
   {
      REQUIRE(alice.to<TestService>().remove(0, rowKey).succeeded());
      SECTION("row type")
      {
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
      }
      SECTION("indexes")
      {
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV6>()).succeeded());
      }
      SECTION("remove table")
      {
         CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      }
   }
}

// A table that has no rows can take any row type and any indexes
TEST_CASE("test empty table")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addService<TestService>("Packages-TestService.wasm"));

   REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).succeeded());

   SECTION("Invalid row upgrade")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
      // The new row type is the recorded one from here on
      REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
      CHECK(
          alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV1>()).failed("Incompatible"));
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
   }
   SECTION("Add index")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV4>()).succeeded());
   }
   SECTION("Remove index")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV5>()).succeeded());
   }
   SECTION("Change index")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV6>()).succeeded());
   }
   SECTION("Change key type")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV7>()).succeeded());
   }
   SECTION("Remove table")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      // Nothing remembers the table: its number is as any other that the
      // schema does not have, free while nothing is stored under it
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV4>()).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV4>())
                .failed("Cannot declare table TableV4: table 0 still has rows"));
   }
   SECTION("A key of a secondary index counts as a row")
   {
      // What a table that lost a row but not the row's secondary key holds
      REQUIRE(alice.to<TestService>().put(0, secondaryKey).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<ServiceV5>())
                .failed("still has rows"));
   }
   SECTION("Rows of another table are not this table's")
   {
      REQUIRE(alice.to<TestService>().put(1, rowKey).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV5>()).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV3>()).succeeded());
   }
}

// Only the `service` database is read in a transaction: a table of another
// database is never known to be empty
TEST_CASE("test tables that cannot be read")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));
   auto             db    = GENERATE("writeOnly", "subjective", "session");
   auto             in    = [&](ServiceSchema schema)
   {
      auto tables = std::move(schema.database->at("service"));
      schema.database->clear();
      schema.database->emplace(db, std::move(tables));
      return schema;
   };

   REQUIRE(alice.to<Packages>().setSchema(in(ServiceSchema::make<ServiceV1>())).succeeded());

   SECTION("valid upgrade")
   {
      // Table 0 evolves; table 1 is new to the database, which is accepted
      // unseen
      CHECK(alice.to<Packages>().setSchema(in(ServiceSchema::make<ServiceV2>())).succeeded());
   }
   SECTION("Invalid row upgrade")
   {
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV3>()))
                .failed("table 0 (TableV1) is in the " + std::string(db) +
                        " database, whose rows cannot be read in a transaction"));
   }
   SECTION("Change index")
   {
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV6>()))
                .failed("Cannot change indexes for table TableV1: table 0 (TableV1) is in the " +
                        std::string(db) + " database"));
   }
   SECTION("Remove table")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      // Nothing can show what a node still holds under the number: its
      // declaration is kept for good, and it only comes back as that
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV3>()))
                .failed("Incompatible update for table TableV1"));
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV3>()))
                .failed("table 0 (TableV1) is in the " + std::string(db) +
                        " database, whose rows cannot be read in a transaction"));
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV8>()).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV6>()))
                .failed("Cannot change indexes for table TableV1: table 0 (TableV1) is in the"));
      SECTION("with the type it had")
      {
         CHECK(alice.to<Packages>().setSchema(in(ServiceSchema::make<ServiceV1>())).succeeded());
      }
      SECTION("with a type that evolves from it")
      {
         CHECK(alice.to<Packages>().setSchema(in(ServiceSchema::make<ServiceV2>())).succeeded());
      }
   }
   SECTION("Move table")
   {
      // The same number in another database is another table
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV6>()).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(in(ServiceSchema::make<ServiceV6>()))
                .failed("Cannot change indexes for table TableV1"));
   }
}

// Nothing is compared when nothing is recorded, whatever the account holds:
// a service's first schema says what its rows are
TEST_CASE("test first schema")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addService<TestService>("Packages-TestService.wasm"));

   REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
   CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<ServiceV6>()).succeeded());
   // From then on the rule holds
   CHECK(alice.to<Packages>()
             .setSchema(ServiceSchema::make<ServiceV1>())
             .failed("Cannot change indexes for table TableV6: table 0 (TableV6) still has rows"));
}

namespace
{
   // The tables of one earlier build of `packages`: the six it has and a
   // seventh, which that build filled and this one leaves out
   struct SeventhRow
   {
      AccountNumber              service;
      std::string                db;
      std::uint16_t              table;
      std::optional<std::string> name;
      std::vector<char>          prefix;
      BlockNum                   since;

      using Key = CompositeKey<&SeventhRow::service, &SeventhRow::db, &SeventhRow::table>;
   };
   PSIO_REFLECT(SeventhRow, service, attr(db, utf8), table, attr(name, utf8), prefix, since)
   using SeventhTable = Table<SeventhRow, SeventhRow::Key{}>;
   PSIO_REFLECT_TYPENAME(SeventhTable)

   struct EarlierPackages : Service
   {
      static constexpr AccountNumber service{"packages"};
      using Tables = ServiceTables<InstalledPackageTable,
                                   PackageManifestTable,
                                   TransactionOrderTable,
                                   InstalledSchemaTable,
                                   PublishedPackageTable,
                                   PackageSourcesTable,
                                   SeventhTable>;
   };
   PSIO_REFLECT(EarlierPackages)
   PSIBASE_REFLECT_TABLES(EarlierPackages, EarlierPackages::Tables)
}  // namespace

// The package manager's tables have rows on every chain, and its package is
// installed again like any other
TEST_CASE("test the schema of packages itself")
{
   DefaultTestChain t;
   auto             packages = t.from(Packages::service);

   auto tablesOf = [&]
   {
      auto recorded = packages.to<Packages>().getSchema(Packages::service).returnVal();
      REQUIRE(recorded.has_value());
      REQUIRE(recorded->database.has_value());
      return recorded->database->at("service").size();
   };
   CHECK(tablesOf() == 6);
   CHECK(tablesOf() == ServiceSchema::make<Packages>().database->at("service").size());

   SECTION("the same schema")
   {
      CHECK(packages.to<Packages>().setSchema(ServiceSchema::make<Packages>()).succeeded());
   }
   SECTION("from the build that had a seventh table")
   {
      REQUIRE(
          packages.to<Packages>().setSchema(ServiceSchema::make<EarlierPackages>()).succeeded());
      CHECK(tablesOf() == 7);
      // What an upgrade from that build does: the table is left out
      CHECK(packages.to<Packages>().setSchema(ServiceSchema::make<Packages>()).succeeded());
      CHECK(tablesOf() == 6);
   }
   SECTION("another row type for a table that has rows")
   {
      auto  next   = ServiceSchema::make<Packages>();
      auto& tables = next.database->at("service");
      tables[0].type    = tables[1].type;
      tables[0].indexes = tables[1].indexes;
      CHECK(packages.to<Packages>()
                .setSchema(std::move(next))
                .failed("Incompatible update for table InstalledPackageTable"));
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
   auto             alice = t.from(t.addService<TestService>("Packages-TestService.wasm"));

   // An index cannot change under rows
   REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());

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

   struct MerkleV1 : Service
   {
      static constexpr AccountNumber service{"alice"};
      struct Events
      {
         struct Merkle
         {
            void m1() {}
         };
      };
   };
   PSIO_REFLECT(MerkleV1)
   PSIBASE_REFLECT_MERKLE_EVENTS(MerkleV1, method(m1))
   PSIBASE_REFLECT_TABLES(MerkleV1)

   // Invalid upgrade
   struct MerkleV2 : Service
   {
      static constexpr AccountNumber service{"alice"};
      struct Events
      {
         struct Merkle
         {
            void m1(std::uint32_t i) {}
         };
      };
   };
   PSIO_REFLECT(MerkleV2)
   PSIBASE_REFLECT_MERKLE_EVENTS(MerkleV2, method(m1, i))
   PSIBASE_REFLECT_TABLES(MerkleV2)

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
                .failed("Cannot remove event history.e1"));
   }
}

// Events are not rows a service can delete: an event that was emitted is
// read with its recorded type for as long as the chain keeps it, so the
// rules for events do not look at any table
TEST_CASE("test merkle event compatibility")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   REQUIRE(alice.to<Packages>().setSchema(ServiceSchema::make<MerkleV1>()).succeeded());

   SECTION("Same events")
   {
      CHECK(alice.to<Packages>().setSchema(ServiceSchema::make<MerkleV1>()).succeeded());
   }
   SECTION("Invalid upgrade")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<MerkleV2>())
                .failed("Incompatible update to event merkle.m1"));
   }
   SECTION("Remove event")
   {
      CHECK(alice.to<Packages>()
                .setSchema(ServiceSchema::make<EventsV4>())
                .failed("Cannot remove event merkle.m1"));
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
   auto             alice = t.from(t.addService<TestService>("Packages-TestService.wasm"));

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
      // An empty table takes any row type, so the table is given a row
      REQUIRE(alice.to<TestService>().put(0, rowKey).succeeded());
      CHECK(alice.to<Packages>()
                .setSchema(nestedRowSchema(300))
                .failed("type nesting too deep"));
   }
}
