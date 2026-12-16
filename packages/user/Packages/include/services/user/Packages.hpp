#pragma once

#include <psibase/Service.hpp>
#include <psibase/schema.hpp>
#include <psibase/siteFiles.hpp>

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

   // What names a package file (.psi): its IPFS handle, the content id the
   // Files app gives a file of those bytes (psibase::site_files::fileHandle;
   // the profile unixfs-v1-2025, packages/user/Ipfs/FORMAT.md). Its 36
   // bytes. The SHA-256 of a package file is in a package index only, as a
   // check of a download; no record here holds it.
   using PackageHandle = psibase::site_files::Handle;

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
      // The handle of the package file `file`.
      PackageHandle                       handle;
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
                handle,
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
      // The handle of the package file (.psi) that was installed, which
      // a package index states as `ipfs`. Two builds of one version differ
      // here.
      PackageHandle handle;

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
                owner,
                handle)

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

   struct Packages : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"packages"};
      using Tables                  = psibase::ServiceTables<InstalledPackageTable,
                                                             PackageManifestTable,
                                                             TransactionOrderTable,
                                                             InstalledSchemaTable,
                                                             PublishedPackageTable,
                                                             PackageSourcesTable>;
      // This should be the last action run when installing a package.
      // `handle` is the handle of the package file that was installed.
      void postinstall(PackageMeta package, PackageHandle handle, std::vector<char> manifest);
      void setSchema(psibase::ServiceSchema schema);
      auto getSchema(psibase::AccountNumber service) -> std::optional<psibase::ServiceSchema>;

      // `handle` is the handle of the package file `file`. A package that
      // is published (owner, name, version) is not published again with
      // another handle.
      void publish(PackageMeta package, PackageHandle handle, std::string file);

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
                method(postinstall, package, handle, manifest),
                method(setSchema, schema),
                method(getSchema, service),
                method(publish, package, handle, attr(file, utf8)),
                method(setSources, sources),
                method(checkOrder, id, index),
                method(removeOrder, id))
   PSIBASE_REFLECT_TABLES(Packages, Packages::Tables)

}  // namespace UserService
