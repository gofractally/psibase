#pragma once

#include <map>
#include <optional>
#include <psibase/AccountNumber.hpp>
#include <psibase/GetSchemaFn.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psibase/siteFiles.hpp>
#include <psibase/zip.hpp>
#include <psio/reflect.hpp>
#include <services/user/Packages.hpp>
#include <span>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

namespace psibase
{
   using UserService::PackageExport;
   using UserService::PackageMeta;
   using UserService::PackageRef;

   // One entry of a package index (index.json): what a package is, its
   // file, the SHA-256 of the file (`sha256`: a check of a download and
   // nothing else) and the file's IPFS handle as text (`ipfs`: what names
   // the file). This library reads neither to name a file: the handle of
   // a package it installs is computed from the bytes it was handed
   // (PackagedService::handle).
   struct PackageInfo
   {
      std::string                name;
      std::string                version;
      std::string                scope;
      std::string                description;
      std::vector<PackageRef>    depends;
      std::vector<AccountNumber> accounts;
      std::vector<AccountNumber> services;
      std::vector<PackageExport> exports;
      Checksum256                sha256;
      std::string                ipfs;
      std::string                file;
   };
   PSIO_REFLECT(PackageInfo,
                name,
                version,
                scope,
                description,
                depends,
                accounts,
                services,
                exports,
                sha256,
                ipfs,
                file)

   std::weak_ordering operator<=>(const PackageInfo&, const PackageInfo&);

   struct ServiceInfo
   {
      std::vector<std::string>     flags;
      std::optional<AccountNumber> server;
      std::optional<ServiceSchema> schema;

      std::uint64_t parseFlags() const;
   };
   PSIO_REFLECT(ServiceInfo, flags, server, schema)

   struct PackagedService
   {
      explicit PackagedService(std::vector<char> buf);
      std::span<const AccountNumber> accounts() const;

      // returns {target path, mime-type}
      static std::pair<std::string_view, std::string_view> dataFileInfo(std::string_view path);

      void genesis(std::vector<GenesisService>& out) const;
      bool hasService(AccountNumber service) const;
      void installCode(std::vector<Action>& actions) const;
      void setSchema(std::vector<Action>& actions) const;
      void storeData(std::vector<Action>& actions) const;
      // Whether the package keeps a site in Files (`site-store = "files"`):
      // its pages are under site/<account>/ in the archive.
      bool hasSite() const;
      // The package's sites as they will be stored in Files, one for each
      // account that has one.
      std::vector<site_files::SitePlan> sitePlans() const;
      // The actions that put the package's sites in Files on a chain that
      // is being booted: everything, in order, sent by the app's account,
      // each site ending with its switch (SitePlan::switchActions: the
      // path, the app's own code entry, the file store's follow). The
      // `ipfs` and `setcode` services must be installed by then.
      //
      // `whole` gets, for each site, the range [first, last) of `actions`
      // that is its switch: a range is ONE transaction's, and whoever cuts
      // `actions` into transactions cuts inside none. (The twin of the
      // groups of PackagedService::store_site in
      // rust/psibase/src/package.rs.)
      void storeSite(std::vector<Action>&                              actions,
                     std::vector<std::pair<std::size_t, std::size_t>>& whole) const;
      void regServer(std::vector<Action>& actions) const;
      void postinstall(std::vector<Action>&             actions,
                       std::span<const PackagedService> packages) const;
      void postinstall(std::vector<Action>& actions, const GetSchemaFn& schemas) const;
      void commitInstall(std::vector<Action>& actions, AccountNumber sender) const;
      bool needsUI() const;

      std::vector<char> manifest() const;

      std::vector<char>                                                    buf;
      zip::ZipReader                                                       archive;
      PackageMeta                                                          meta;
      // Spelling needed by the account registration action. The wire
      // PackageMeta contains only numeric IDs.
      std::map<AccountNumber, std::string>                                  accountNames;
      // The IPFS handle of the package file: of `buf`.
      site_files::Handle                                                   handle;
      std::vector<std::tuple<AccountNumber, zip::FileHeader, ServiceInfo>> services;
      std::vector<std::pair<AccountNumber, zip::FileHeader>>               data;
      std::vector<std::pair<AccountNumber, zip::FileHeader>>               site;
      std::optional<zip::FileHeader>                                       postinstallScript;
   };

   struct PackageSchemas
   {
      std::span<const PackagedService> packages;
      const ServiceSchema*             operator()(AccountNumber service) const;
   };

   // Sorts packages in the correct order for installation
   void sortPackages(std::span<PackagedService>     packages,
                     std::span<const AccountNumber> priorityServices);

   class DirectoryRegistry
   {
     public:
      DirectoryRegistry(std::string_view path);
      std::vector<PackageInfo> index() const;

      PackagedService get(std::string_view name) const;
      PackagedService get(const PackageInfo& info) const;
      // The order of the result is unspecified
      std::vector<PackageInfo> resolveInfo(std::span<const std::string> packages);
      // Returns packages in the correct order for installation
      std::vector<PackagedService> resolve(std::span<const std::string>   packages,
                                           std::span<const AccountNumber> priorityServices);

     private:
      std::string path;
   };

}  // namespace psibase
