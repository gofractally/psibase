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

   struct InstalledSchema
   {
      psibase::AccountNumber account;
      psibase::ServiceSchema schema;
   };
   PSIO_REFLECT(InstalledSchema, account, schema)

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

   /// A table that a service's schema no longer declares and whose rows
   /// have not all been deleted yet. The rows are the service's: only its
   /// code can delete them (by key, under `prefix`). Until they are gone
   /// the table's number cannot be declared again.
   struct RetiringTable
   {
      psibase::AccountNumber     service;
      std::string                db;      ///< name of the database, as in a schema
      std::uint16_t              table;   ///< table number
      std::optional<std::string> name;    ///< table type name, as the schema had it
      std::vector<char>          prefix;  ///< every key of the table starts with this
      psibase::BlockNum          since;   ///< the block whose schema dropped the table

      using Key = psibase::CompositeKey<&RetiringTable::service,
                                        &RetiringTable::db,
                                        &RetiringTable::table>;
   };
   PSIO_REFLECT(RetiringTable, service, attr(db, utf8), table, attr(name, utf8), prefix, since)
   using RetiringTableTable = psibase::Table<RetiringTable, RetiringTable::Key{}>;
   PSIO_REFLECT_TYPENAME(RetiringTableTable)

   /// A retiring table and whether it still has rows. `hasRows` is absent
   /// for a table of a database that cannot be read in a transaction.
   struct RetiringStatus
   {
      RetiringTable       table;
      std::optional<bool> hasRows;
   };
   PSIO_REFLECT(RetiringStatus, table, hasRows)

   struct Packages : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"packages"};
      using Tables                  = psibase::ServiceTables<InstalledPackageTable,
                                                             PackageManifestTable,
                                                             TransactionOrderTable,
                                                             InstalledSchemaTable,
                                                             PublishedPackageTable,
                                                             PackageSourcesTable,
                                                             RetiringTableTable>;
      // This should be the last action run when installing a package
      void postinstall(PackageMeta package, std::vector<char> manifest);
      /// Records the schema of the sender, which replaces the one recorded
      /// before. Two things are refused:
      /// - a table whose row type or indexes change incompatibly while it
      ///   has rows (an empty table takes any row type and any indexes)
      /// - a table whose number was retired and whose old rows are not all
      ///   deleted yet
      ///
      /// A table that the new schema leaves out is retired: nothing is
      /// refused, and if it has rows it is listed by `retiring` until the
      /// service has deleted them.
      void setSchema(psibase::ServiceSchema schema);
      /// The retiring tables of `service`
      auto retiring(psibase::AccountNumber service) -> std::vector<RetiringStatus>;
      /// Forgets the retiring tables of `service` that have no rows left
      /// and returns how many are still retiring. Anyone may call it.
      std::uint32_t retired(psibase::AccountNumber service);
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
                method(retiring, service),
                method(retired, service),
                method(getSchema, service),
                method(publish, package, sha256, attr(file, utf8)),
                method(setSources, sources),
                method(checkOrder, id, index),
                method(removeOrder, id))
   PSIBASE_REFLECT_TABLES(Packages, Packages::Tables)

}  // namespace UserService
