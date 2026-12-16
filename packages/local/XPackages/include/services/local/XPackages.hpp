#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/package.hpp>

namespace LocalService
{
   struct LocalPackage
   {
      std::string                         name;
      std::string                         version;
      std::string                         description;
      std::vector<psibase::PackageRef>    depends;
      std::vector<psibase::AccountNumber> accounts;
      std::vector<psibase::AccountNumber> services;
      std::vector<psibase::PackageExport> exports;
      // The IPFS handle of the package file that was installed
      // (UserService::PackageHandle).
      UserService::PackageHandle          handle;
   };
   PSIO_REFLECT(LocalPackage, name, version, description, depends, accounts, services, exports, handle)
   using LocalPackagesTable = psibase::Table<LocalPackage, &LocalPackage::name>;
   PSIO_REFLECT_TYPENAME(LocalPackagesTable)

   struct PendingLocalPackage
   {
      std::string                         name;
      std::string                         version;
      std::string                         description;
      std::vector<psibase::PackageRef>    depends;
      std::vector<psibase::AccountNumber> accounts;
      std::vector<psibase::AccountNumber> services;
      std::vector<psibase::PackageExport> exports;
      UserService::PackageHandle          handle;
      bool                                removing = false;

      using ByName = psibase::CompositeKey<&PendingLocalPackage::name,
                                           &PendingLocalPackage::version,
                                           &PendingLocalPackage::handle>;
   };
   PSIO_REFLECT(PendingLocalPackage,
                name,
                version,
                description,
                depends,
                accounts,
                services,
                exports,
                handle,
                removing)
   using PendingLocalPackagesTable =
       psibase::Table<PendingLocalPackage, PendingLocalPackage::ByName{}>;
   PSIO_REFLECT_TYPENAME(PendingLocalPackagesTable)

   struct XPackages : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-packages"};
      using Subjective = psibase::SubjectiveTables<LocalPackagesTable, PendingLocalPackagesTable>;
      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest        request,
                                                 std::optional<std::int32_t> socket);
   };
   PSIO_REFLECT(XPackages, method(serveSys, request, socket))
   PSIBASE_REFLECT_TABLES(XPackages, XPackages::Subjective)
}  // namespace LocalService
