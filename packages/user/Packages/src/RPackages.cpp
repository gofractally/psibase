#include <services/user/Packages.hpp>
#include <services/user/RPackages.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/to_hex.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>

using namespace SystemService;

namespace
{
   void requireAccount(psibase::AccountNumber account)
   {
      if (!psibase::to<Accounts>().exists(account))
         psibase::abortMessage(std::format("account '{}' does not exist", account.str()));
   }
}  // namespace

namespace UserService
{
   // A retiring table of a service (Packages::retiring), as a query shows it
   struct RetiringTableInfo
   {
      std::string                db;
      std::uint16_t              table;
      std::optional<std::string> name;
      std::string                prefix;   // hex
      psibase::BlockNum          since;
      std::optional<bool>        hasRows;  // absent: the database cannot be read
   };
   PSIO_REFLECT(RetiringTableInfo, db, table, name, prefix, since, hasRows)

   struct Query
   {
      // The tables that the schema of `service` dropped and whose rows are
      // not all deleted yet
      auto retiring(psibase::AccountNumber service) const -> std::vector<RetiringTableInfo>
      {
         std::vector<RetiringTableInfo> result;
         std::vector<RetiringStatus>    list = psibase::to<Packages>().retiring(service);
         for (auto& [row, rows] : list)
            result.push_back({std::move(row.db), row.table, std::move(row.name),
                              psio::to_hex(row.prefix), row.since, rows});
         return result;
      }
      auto installed() const
      {
         return Packages::Tables(Packages::service)
             .open<InstalledPackageTable>()
             .getIndex<0>()
             .subindex<PackageKey>(std::tuple{});
      }
      // Returns the accounts that need to be created to install a package.
      // Validates that existing accounts have the correct owner.
      auto newAccounts(std::vector<psibase::AccountNumber> accounts,
                       psibase::AccountNumber              owner) const
      {
         std::vector<psibase::AccountNumber> result;
         for (auto account : accounts)
         {
            if (auto accountRow = psibase::to<Accounts>().getAccount(account))
            {
               if (accountRow->authService != AuthDelegate::service)
               {
                  if (account != owner &&
                      std::ranges::find(accounts, accountRow->authService) == accounts.end())
                  {
                     psibase::abortMessage("Account " + account.str() + " does not use " +
                                           AuthDelegate::service.str() + " as its auth service");
                  }
               }
               else
               {
                  // TODO: return gql errors instead of aborting
                  auto accountOwner = psibase::to<AuthDelegate>().getOwner(account);
                  if (!accountOwner)
                  {
                     psibase::abortMessage("account does not have an owning account");
                  }
                  else if (*accountOwner != owner)
                  {
                     psibase::abortMessage("Account " + account.str() + " is not owned by " +
                                           owner.str());
                  }
               }
            }
            else
               result.push_back(account);
         }
         return result;
      }

      auto package(psibase::AccountNumber owner, std::string name, std::string version) const
      {
         requireAccount(owner);
         return Packages{}.open<PublishedPackageTable>().get(std::tuple(owner, name, version));
      }

      auto packages(psibase::AccountNumber     owner,
                    std::optional<std::string> name,
                    psio::graphql::page_args   page) const
      {
         requireAccount(owner);

         auto published = Packages{}.open<PublishedPackageTable>().getIndex<0>();
         if (name)
         {
            return psio::graphql::paginate(
                psibase::IndexView{published.subindex(std::tuple(owner, *name))}, page,
                psibase::allRows);
         }
         else
         {
            return psio::graphql::paginate(psibase::IndexView{published.subindex(owner)}, page,
                                           psibase::allRows);
         }
      }

      auto sources(psibase::AccountNumber account) const -> std::vector<PackageSource>
      {
         requireAccount(account);

         auto table = Packages{}.open<PackageSourcesTable>();
         if (auto row = table.get(account))
         {
            return std::move(row->sources);
         }
         return {};
      }
   };
   PSIO_REFLECT(  //
       Query,
       method(installed),
       method(newAccounts, accounts, owner),
       method(package, owner, name, version),
       method(packages, owner, name, page),
       method(sources, account),
       method(retiring, service))

   struct ManifestQuery
   {
      std::string owner;
      std::string package;
      PSIO_REFLECT(ManifestQuery, owner, package)
   };

   std::optional<psibase::HttpReply> servePackageManifest(psibase::HttpRequest& request)
   {
      auto path = request.path();
      if (request.method == "GET" && path == "/manifest")
      {
         auto query = request.query<ManifestQuery>();
         auto manifestIndex =
             Packages::Tables(Packages::service).open<PackageManifestTable>().getIndex<0>();
         if (auto result =
                 manifestIndex.get(std::tuple(query.package, psibase::AccountNumber(query.owner))))
         {
            return psibase::HttpReply{
                .contentType = "application/json",
                .body        = std::move(result->data),
                .headers     = {{"Content-Encoding", "gzip"},
                                {"Access-Control-Allow-Origin", "*"},
                                {"Access-Control-Allow-Methods", "GET, OPTIONS, HEAD"},
                                {"Access-Control-Allow-Headers", "*"}},
            };
         }
      }
      return {};
   }

   struct SchemaQuery
   {
      std::string service;
      PSIO_REFLECT(SchemaQuery, service)
   };

   std::optional<psibase::HttpReply> serveSchema(psibase::HttpRequest& request)
   {
      auto path = request.path();
      if (request.method == "GET" && path == "/schema")
      {
         auto query       = request.query<SchemaQuery>();
         auto schemaTable = Packages{}.open<InstalledSchemaTable>();
         if (auto row = schemaTable.get(psibase::AccountNumber{query.service}))
         {
            psibase::HttpReply reply{
                .contentType = "application/json",
                .headers     = psibase::allowCors(),
            };
            auto text = psio::to_ijson(row->schema);
            reply.body.assign(text.begin(), text.end());
            return std::move(reply);
         }
         else
         {
            std::string msg = "No schema for service '" + query.service + "'";
            return psibase::HttpReply{
                .status      = psibase::HttpStatus::notFound,
                .contentType = "text/html",
                .body        = {msg.begin(), msg.end()},
                .headers     = psibase::allowCors(),
            };
         }
      }
      return {};
   }

   std::optional<psibase::HttpReply> RPackages::serveSys(psibase::HttpRequest request)
   {
      if (auto result = psibase::serveGraphQL(request, Query{}))
         return result;
      if (auto result = servePackageManifest(request))
         return result;
      if (auto result = serveSchema(request))
         return result;
      return std::nullopt;
   }
}  // namespace UserService

PSIBASE_DISPATCH(UserService::RPackages)
