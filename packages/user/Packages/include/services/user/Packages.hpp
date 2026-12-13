#pragma once

#include <psibase/Service.hpp>
#include <psibase/schema.hpp>

namespace UserService
{
   struct PackageRef
   {
      std::string name;
      std::string version;
   };
   PSIO_REFLECT(PackageRef, attr(name, utf8), attr(version, utf8))

   struct PackageExport
   {
      std::string            name;
      psibase::AccountNumber service;
   };
   PSIO_REFLECT(PackageExport, attr(name, utf8), service)

   struct PackageMeta
   {
      std::string                         name;
      std::string                         version;
      std::string                         scope;
      std::string                         description;
      std::vector<PackageRef>             depends;
      std::vector<psibase::AccountNumber> accounts;
      std::vector<psibase::AccountNumber> services;
      std::vector<PackageExport>          exports;
   };
   PSIO_REFLECT(PackageMeta,
                attr(name, utf8),
                attr(version, utf8),
                attr(scope, utf8),
                attr(description, utf8),
                depends,
                accounts,
                services,
                exports)

   struct PublishedPackage
   {
      psibase::AccountNumber              owner;
      std::string                         name;
      std::string                         version;
      std::string                         scope;
      std::string                         description;
      std::vector<PackageRef>             depends;
      std::vector<psibase::AccountNumber> accounts;
      std::vector<psibase::AccountNumber> services;
      std::vector<PackageExport>          exports;
      psibase::Checksum256                sha256;
      std::string                         file;

      using Key = psibase::CompositeKey<&PublishedPackage::owner,
                                        &PublishedPackage::name,
                                        &PublishedPackage::version>;
   };
   PSIO_REFLECT(PublishedPackage,
                owner,
                name,
                version,
                scope,
                description,
                depends,
                accounts,
                services,
                exports,
                sha256,
                file)

   struct PackageSource
   {
      std::optional<std::string>            url;
      std::optional<psibase::AccountNumber> account;
   };
   PSIO_REFLECT(PackageSource, attr(url, utf8), account)

   struct PackageSources
   {
      psibase::AccountNumber     owner;
      std::vector<PackageSource> sources;
   };
   PSIO_REFLECT(PackageSources, owner, sources)

   struct PackageKey
   {
      std::string            name;
      psibase::AccountNumber owner;
   };
   PSIO_REFLECT(PackageKey, name, owner)

   struct InstalledPackage
   {
      std::string                         name;
      std::string                         version;
      std::string                         description;
      std::vector<PackageRef>             depends;
      std::vector<psibase::AccountNumber> accounts;
      std::vector<psibase::AccountNumber> services;
      std::vector<PackageExport>          exports;
      psibase::AccountNumber              owner;

      using ByName = psibase::CompositeKey<&InstalledPackage::name, &InstalledPackage::owner>;
   };
   PSIO_REFLECT(InstalledPackage,
                attr(name, utf8),
                attr(version, utf8),
                attr(description, utf8),
                depends,
                accounts,
                services,
                exports,
                owner)

   struct PackageDataFile
   {
      psibase::AccountNumber account;
      psibase::AccountNumber service;
      std::string            filename;
   };
   PSIO_REFLECT(PackageDataFile, account, service, filename)

   struct PackageManifest
   {
      std::string            name;
      psibase::AccountNumber owner;
      // gzipped json vector<PackageDataFile>
      std::vector<char> data;

      using ByName = psibase::CompositeKey<&PackageManifest::name, &PackageManifest::owner>;
   };
   PSIO_REFLECT(PackageManifest, attr(name, utf8), owner, data)

   /// Tables that a service's schema left out, as they were last declared.
   /// `types` is the document that the tables' types resolve in (the one
   /// of the schema that declared them last).
   struct DroppedTables
   {
      psio::schema_types::Schema                            types;
      std::map<std::string, psibase::ServiceDatabaseSchema> database;
   };
   PSIO_REFLECT(DroppedTables, types, database)

   struct InstalledSchema
   {
      psibase::AccountNumber account;
      psibase::ServiceSchema schema;
      /// The tables that `schema` no longer declares while something may
      /// still be stored under their numbers. A number that comes back is
      /// compared with what is kept here. Not part of the schema: nothing
      /// that reads `schema` sees them.
      std::optional<std::vector<DroppedTables>> dropped;
   };
   PSIO_REFLECT(InstalledSchema, account, schema, dropped)

   using InstalledSchemaTable = psibase::Table<InstalledSchema, &InstalledSchema::account>;
   PSIO_REFLECT_TYPENAME(InstalledSchemaTable)

   struct TransactionOrder
   {
      psibase::AccountNumber owner;
      std::uint64_t          id;
      std::uint32_t          index;

      using Key = psibase::CompositeKey<&TransactionOrder::owner, &TransactionOrder::id>;
   };
   PSIO_REFLECT(TransactionOrder, owner, id, index)

   using InstalledPackageTable = psibase::Table<InstalledPackage, InstalledPackage::ByName{}>;
   PSIO_REFLECT_TYPENAME(InstalledPackageTable)
   using PackageManifestTable = psibase::Table<PackageManifest, PackageManifest::ByName{}>;
   PSIO_REFLECT_TYPENAME(PackageManifestTable)
   using TransactionOrderTable = psibase::Table<TransactionOrder, TransactionOrder::Key{}>;
   PSIO_REFLECT_TYPENAME(TransactionOrderTable)
   using PublishedPackageTable = psibase::Table<PublishedPackage, PublishedPackage::Key{}>;
   PSIO_REFLECT_TYPENAME(PublishedPackageTable)
   using PackageSourcesTable = psibase::Table<PackageSources, &PackageSources::owner>;
   PSIO_REFLECT_TYPENAME(PackageSourcesTable)

   struct Packages : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"packages"};
      using Tables                  = psibase::ServiceTables<InstalledPackageTable,
                                                             PackageManifestTable,
                                                             TransactionOrderTable,
                                                             InstalledSchemaTable,
                                                             PublishedPackageTable,
                                                             PackageSourcesTable>;
      // This should be the last action run when installing a package
      void postinstall(PackageMeta package, std::vector<char> manifest);
      /// Records the schema of the sender, which replaces the one recorded
      /// before.
      /// - A table that the new schema leaves out is accepted. Its rows
      ///   stay where they are, and its last declaration is kept for as
      ///   long as something may be stored under its number.
      /// - A table that the new schema declares is compared with the last
      ///   declaration of its number, whether the schema recorded before
      ///   has it or left it out: if its row type evolves from that one
      ///   (optional members appended) and its indexes are the same, it
      ///   is accepted, rows or not.
      /// - Any other table that the new schema declares (a number never
      ///   declared, another row type, other indexes) is accepted only if
      ///   no row is stored under the table's number.
      /// - An event cannot be removed and its type can only evolve.
      ///
      /// Nothing is compared when the service has no recorded schema.
      void setSchema(psibase::ServiceSchema schema);
      auto getSchema(psibase::AccountNumber service) -> std::optional<psibase::ServiceSchema>;

      void publish(PackageMeta package, psibase::Checksum256 sha256, std::string file);

      void setSources(std::vector<PackageSource> sources);

      /// Used to ensure that the transactions that install packages
      /// are executed in order.
      ///
      /// - id: A unique id that identifies the group of transactions
      /// - index: Counter that starts at 0 and must increment by one with each call
      void checkOrder(std::uint64_t id, std::uint32_t index);
      void removeOrder(std::uint64_t id);
   };
   PSIO_REFLECT(Packages,
                method(postinstall, package, manifest),
                method(setSchema, schema),
                method(getSchema, service),
                method(publish, package, sha256, attr(file, utf8)),
                method(setSources, sources),
                method(checkOrder, id, index),
                method(removeOrder, id))
   PSIBASE_REFLECT_TABLES(Packages, Packages::Tables)

}  // namespace UserService
