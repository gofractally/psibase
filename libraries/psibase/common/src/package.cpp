#include <psibase/Actor.hpp>
#include <psibase/check.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/package.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/semver.hpp>
#include <psio/to_hex.hpp>
#include <psio/json_value.hpp>
#include <psibase/schema.hpp>
#include <services/local/XSites.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/SetCode.hpp>
#include <services/user/Packages.hpp>
#include <services/user/Sites.hpp>
#include <algorithm>
#include <list>
#include <unordered_map>
#include <unordered_set>

#include <zlib.h>

using namespace SystemService;
using namespace UserService;
using LocalService::XSites;

namespace psibase
{
   using namespace psibase::zip;

   namespace
   {
      const std::pair<std::string_view, std::string_view> fileTypes[] = {
          {".cpp", "text/plain"},
          {".css", "text/css"},
          {".eot", "application/vnd.ms-fontobject"},
          {".hpp", "text/plain"},
          {".html", "text/html"},
          {".js", "text/javascript"},
          {".json", "application/json"},
          {".mjs", "text/javascript"},
          {".png", "image/png"},
          {".svg", "image/svg+xml"},
          {".ttf", "font/ttf"},
          {".txt", "text/plain"},
          {".wasm", "application/wasm"},
          {".woff", "font/woff"},
          {".woff2", "font/woff2"}};
      std::string_view guessMimeType(std::string_view filename)
      {
         auto pos = filename.rfind('.');
         if (pos != std::string_view::npos)
         {
            auto extension = filename.substr(pos);
            auto result    = std::ranges::lower_bound(
                fileTypes, extension, {}, [](const auto& p) -> const auto& { return p.first; });
            if (result != std::end(fileTypes) && result->first == extension)
               return result->second;
         }
         check(false, "Cannot determine Mime-Type for " + std::string(filename));
         __builtin_unreachable();
      }

      std::vector<PrettyAction> readPostinstall(const PackagedService& package)
      {
         std::vector<PrettyAction> result;
         if (package.postinstallScript)
         {
            auto contents = package.archive.getEntry(*package.postinstallScript).read();
            if (auto status = psio::decode_json_checked(
                    psio::ijson{}, std::span<const char>{contents}, result);
                !status.ok())
               abortMessage("script/postinstall.json: " + std::string(status.error().what));
         }
         return result;
      }

      bool hasService(const PackagedService& package, AccountNumber account)
      {
         return std::ranges::find(package.meta.services, account) != package.meta.services.end();
      }

      struct RequiredAccounts
      {
         RequiredAccounts(PackagedService& package, std::span<const PackagedService> packages)
         {
            bool local = package.meta.scope == "local";

            if (!package.data.empty())
            {
               if (!local)
                  services.push_back(Sites::service);
               else
                  services.push_back(XSites::service);
            }

            for (const auto& [account, file, info] : package.services)
            {
               if (info.server)
               {
                  if (!local)
                     services.push_back(HttpServer::service);
                  // x-http is always present
                  break;
               }
            }

            // Every action nested in the arguments of an action of the
            // script names accounts too: the arguments are packed, and the
            // handler reports each action it reads.
            auto schemas  = GetSchemaFn{PackageSchemas{packages}};
            auto handlers = action_types(schemas,
                                         [this](AccountNumber sender, AccountNumber service)
                                         {
                                            if (sender != AccountNumber{})
                                               accounts.push_back(sender);
                                            services.push_back(service);
                                         });
            for (auto&& act : readPostinstall(package))
            {
               bool hasData = act.data.has_value();
               auto service = AccountNumber{std::string_view{act.service}};
               accounts.push_back(AccountNumber{std::string_view{act.sender}});
               services.push_back(service);
               if (hasData)
                  toAction(std::move(act), schemas, handlers);
            }

            std::ranges::sort(accounts);
            {
               auto res = std::ranges::unique(accounts);
               accounts.erase(res.begin(), res.end());
            }
            std::ranges::sort(services);
            {
               auto res = std::ranges::unique(services);
               services.erase(res.begin(), res.end());
            }
            packages = {};
         }
         std::vector<AccountNumber> accounts;
         std::vector<AccountNumber> services;
      };

      // Finds all packages reachable from package in deps.
      // Packages that should not be considered should be excluded from deps.
      void get_transitive_services(
          std::string_view                                                            package,
          const std::unordered_map<std::string_view, const std::vector<PackageRef>*>& deps,
          std::unordered_set<std::string_view>&                                       visited,
          std::vector<std::string_view>&                                              out)
      {
         if (auto pos = deps.find(package); pos != deps.end())
         {
            if (visited.insert(package).second)
            {
               out.push_back(package);
               for (const auto& dep : *pos->second)
               {
                  get_transitive_services(dep.name, deps, visited, out);
               }
            }
         }
      }

      void sortPackagesImpl(
          std::string_view                                                           package,
          const std::unordered_map<std::string_view, std::vector<std::string_view>>& graph,
          std::unordered_map<std::string_view, PackagedService*>&                    byName,
          std::vector<PackagedService*>&                                             out)
      {
         if (auto pos = byName.find(package); pos != byName.end())
         {
            if (pos->second == nullptr)
            {
               abortMessage("Circular install dependency for: " + std::string(package));
            }
            auto packagePtr = pos->second;
            pos->second     = nullptr;
            auto deps       = graph.find(package);
            if (deps == graph.end())
               abortMessage("Missing vertex for " + std::string(package));
            for (auto dep : deps->second)
            {
               sortPackagesImpl(dep, graph, byName, out);
            }
            out.push_back(packagePtr);
            byName.erase(pos);
         }
      }

      template <typename T>
      void applyPermutation(std::span<T> dest, std::span<T*> order)
      {
         assert(dest.size() == order.size());
         std::vector<T> tmp;
         tmp.reserve(dest.size());
         for (T* p : order)
            tmp.push_back(std::move(*p));
         std::ranges::move(tmp, dest.begin());
      }
   }  // namespace

   // puts higher priority packages first
   std::weak_ordering operator<=>(const PackageInfo& lhs, const PackageInfo& rhs)
   {
      if (auto result = lhs.name <=> rhs.name; result != 0)
         return result;
      return versionCompare(rhs.version, lhs.version);
   }

   std::uint64_t ServiceInfo::parseFlags() const
   {
      std::uint64_t result = 0;
      for (const auto& flag : flags)
      {
         if (flag == "isPrivileged")
            result |= CodeRow::isPrivileged;
         else if (flag == "isVerify")
            result |= CodeRow::isVerify;
         else if (flag == "allowSubjectiveMode")
            result |= CodeRow::allowSubjectiveMode;
         else if (flag == "allowCallbackMode")
            result |= CodeRow::allowCallbackMode;
         else if (flag == "indexCannotFail")
            result |= CodeRow::indexCannotFail;
         else if (flag == "isReplacement")
            result |= CodeRow::isReplacement;
         else
            check(false, "Invalid service flags");
      }
      return result;
   }

   PackagedService::PackagedService(std::vector<char> buf)
       : buf(std::move(buf)),
         archive(this->buf),
         handle(site_files::fileHandle(this->buf))
   {
      std::map<AccountNumber, FileHeader>               info_files;
      std::vector<std::pair<AccountNumber, FileHeader>> service_files;
      std::optional<FileHeader>                         meta_index;

      for (auto cd = archive.centralDirectory(); cd.hasNext();)
      {
         auto file = cd.next();
         if (file.filename == "meta.json")
         {
            meta_index = file;
         }
         else if (file.filename.starts_with("service/"))
         {
            auto name = file.filename.substr(8);
            if (name.ends_with(".wasm"))
            {
               name.remove_suffix(5);
               service_files.push_back({AccountNumber::withSeparator(name, "/"), file});
            }
            else if (name.ends_with(".json"))
            {
               name.remove_suffix(5);
               info_files.insert({AccountNumber::withSeparator(name, "/"), file});
            }
         }
         else if (file.filename.starts_with("data/") && file.isFile())
         {
            auto name = file.filename.substr(5);
            auto pos  = name.find('/');
            if (pos != std::string::npos)
            {
               data.push_back({AccountNumber{name.substr(0, pos)}, file});
            }
         }
         else if (file.filename.starts_with("site/") && file.isFile())
         {
            // site/<account>/<path>: a page of a site kept in Files
            auto name = file.filename.substr(5);
            auto pos  = name.find('/');
            if (pos != std::string::npos)
            {
               site.push_back({AccountNumber{name.substr(0, pos)}, file});
            }
         }
         else if (file.filename == "script/postinstall.json")
         {
            postinstallScript = file;
         }
      }

      check(!!meta_index, "Service does not contain meta.json");
      {
         auto metaContents = archive.getEntry(*meta_index).read();
         if (auto status = psio::decode_json_checked(psio::ijson{},
                                                     std::span<const char>{metaContents}, meta);
             !status.ok())
            abortMessage("meta.json: " + std::string(status.error().what));
         if (std::ranges::any_of(meta.accounts, &AccountNumber::isHashed))
         {
            psio::json_value doc;
            check(psio::decode_json_checked(psio::ijson{}, std::span<const char>{metaContents}, doc).ok(),
                  "invalid package metadata");
            auto names = doc.find("accounts");
            check(names && names->as_array() && names->as_array()->size() == meta.accounts.size(),
                  "invalid package account list");
            for (std::size_t i = 0; i < meta.accounts.size(); ++i)
            {
               auto id = meta.accounts[i];
               if (!id.isHashed())
                  continue;
               auto text = (*names->as_array())[i].as_string();
               check(text && !text->starts_with('#') && AccountNumber{*text} == id,
                     "meta.json requires the full account name");
               auto [it, added] = accountNames.emplace(id, *text);
               check(added || it->second == *text, "conflicting account names in meta.json");
            }
         }
      }
      for (const auto& [account, file] : service_files)
      {
         if (std::ranges::find(meta.accounts, account) == meta.accounts.end())
         {
            check(false, "Account " + account.str() + " not defined in meta.json");
         }
         ServiceInfo info = {};
         if (auto pos = info_files.find(account); pos != info_files.end())
         {
            // {flags, server?, schema?}: the schema is I-JSON
            auto contents = archive.getEntry(pos->second).read();
            if (auto status =
                    psio::decode_json_checked(psio::ijson{}, std::span<const char>{contents}, info);
                !status.ok())
               abortMessage("service/" + account.str() + ".json: " +
                            std::string(status.error().what));
         }
         services.push_back({account, file, info});
      }
      for (const auto& [account, file] : data)
      {
         if (std::ranges::find(meta.accounts, account) == meta.accounts.end())
         {
            check(false, "Account " + account.str() + " not defined in meta.json");
         }
      }
      for (const auto& [account, file] : site)
      {
         if (std::ranges::find(meta.accounts, account) == meta.accounts.end())
         {
            check(false, "Account " + account.str() + " not defined in meta.json");
         }
      }
   }

   std::pair<std::string_view, std::string_view> PackagedService::dataFileInfo(
       std::string_view filename)
   {
      assert(filename.starts_with("data/"));
      auto path = filename.substr(5);
      auto pos  = path.find('/');
      assert(pos != std::string::npos);
      path = path.substr(pos);
      return {path, guessMimeType(path)};
   }

   void PackagedService::genesis(std::vector<GenesisService>& out) const
   {
      for (const auto& [account, index, info] : services)
      {
         if (account.value == 0)
         {
            std::string filename = std::string(archive.getEntry(index).filename());
            abortMessage("Service with filename: " + filename + " has invalid account name");
         }

         // (A package holds each module as it was built. It goes into a
         // stream as it is: this runs as a wasm too, and no compressor is
         // run there.)
         auto stated = notCompressed(archive.getEntry(index).read());
         out.push_back(GenesisService{
             .service      = account,
             .flags        = info.parseFlags(),
             .vmType       = 0,
             .vmVersion    = defaultVmVersion,
             .inflatedSize = stated.inflatedSize,
             .code         = std::move(stated.code),
         });
      }
   }
   bool PackagedService::hasService(AccountNumber service) const
   {
      for (const auto& [account, index, info] : services)
      {
         if (account == service)
         {
            return true;
         }
      }
      return false;
   }
   void PackagedService::installCode(std::vector<Action>& actions) const
   {
      for (const auto& [account, index, info] : services)
      {
         if (account.value == 0)
         {
            std::string filename = std::string(archive.getEntry(index).filename());
            abortMessage("Service with filename: " + filename + " has invalid account name");
         }

         auto stated = notCompressed(archive.getEntry(index).read());
         // (the sender is the one `code_sender` names in
         // rust/psibase/src/account_number.rs: the account's primary)
         actions.push_back(transactor<SetCode>(account.base(), SetCode::service)
                               .setCode(account, 0, 0, stated.inflatedSize, stated.code));
         if (auto flags = info.parseFlags())
         {
            actions.push_back(
                transactor<SetCode>(SetCode::service, SetCode::service).setFlags(account, flags));
         }
      }
   }
   void PackagedService::setSchema(std::vector<Action>& actions) const
   {
      for (const auto& [account, index, info] : services)
      {
         if (info.schema)
         {
            actions.push_back(
                transactor<Packages>{account, Packages::service}.setSchema(*info.schema));
         }
      }
   }
   void PackagedService::storeData(std::vector<Action>& actions) const
   {
      for (const auto& [sender, index] : data)
      {
         auto [path, mimeType] = dataFileInfo(index.filename);
         actions.push_back(transactor<Sites>{sender, Sites::service}.storeSys(
             path, mimeType, std::nullopt, archive.getEntry(index).read()));
      }
   }
   bool PackagedService::hasSite() const
   {
      return !site.empty();
   }
   std::vector<site_files::SitePlan> PackagedService::sitePlans() const
   {
      // In the order of the archive, an account where its first file is
      std::vector<std::pair<AccountNumber, std::vector<std::pair<std::string, std::vector<char>>>>>
          byAccount;
      for (const auto& [account, index] : site)
      {
         // site/<account>/index.html is the site's /index.html
         std::string_view path = index.filename;
         path                  = path.substr(path.find('/', 5));
         auto pos = std::ranges::find(byAccount, account, [](auto& item) { return item.first; });
         if (pos == byAccount.end())
            pos = byAccount.insert(pos, {account, {}});
         pos->second.push_back({std::string{path}, archive.getEntry(index).read()});
      }
      std::vector<site_files::SitePlan> result;
      for (auto& [account, files] : byAccount)
         result.emplace_back(account, std::move(files));
      return result;
   }
   void PackagedService::storeSite(std::vector<Action>&                              actions,
                                   std::vector<std::pair<std::size_t, std::size_t>>& whole) const
   {
      for (const auto& plan : sitePlans())
      {
         auto n = plan.actions(actions);
         whole.push_back({actions.size() - n, actions.size()});
      }
   }
   void PackagedService::regServer(std::vector<Action>& actions) const
   {
      for (const auto& [account, index, info] : services)
      {
         if (info.server)
         {
            actions.push_back(
                transactor<HttpServer>{account, HttpServer::service}.registerServer(*info.server));
         }
      }
   }
   std::span<const AccountNumber> PackagedService::accounts() const
   {
      return meta.accounts;
   }
   bool PackagedService::needsUI() const
   {
      for (const auto& action : readPostinstall(*this))
      {
         if (AccountNumber{std::string_view{action.service}} == Sites::service)
         {
            return true;
         }
      }
      return false;
   }
   void PackagedService::postinstall(std::vector<Action>&             actions,
                                     std::span<const PackagedService> packages) const
   {
      postinstall(actions, PackageSchemas{packages});
   }
   void PackagedService::postinstall(std::vector<Action>& actions, const GetSchemaFn& schemas) const
   {
      auto handlers = action_types(schemas);
      for (auto&& action : readPostinstall(*this))
      {
         actions.push_back(toAction(std::move(action), schemas, handlers));
      }
   }

   std::vector<char> gzip(std::vector<char> in)
   {
      z_stream stream = {};
      if (int err = deflateInit2(&stream, Z_DEFAULT_COMPRESSION, Z_DEFLATED, 15 + 16, 8,
                                 Z_DEFAULT_STRATEGY);
          err != Z_OK)
      {
         abortMessage(zError(err));
      }
      std::vector<char> result(deflateBound(&stream, in.size()));
      stream.next_in   = reinterpret_cast<unsigned char*>(in.data());
      stream.avail_in  = in.size();
      stream.next_out  = reinterpret_cast<unsigned char*>(result.data());
      stream.avail_out = result.size();
      int err          = deflate(&stream, Z_FINISH);
      if (err != Z_STREAM_END)
      {
         abortMessage(std::string("deflate: ") + zError(err));
      }
      result.resize(stream.total_out);
      deflateEnd(&stream);
      return result;
   }

   std::vector<char> PackagedService::manifest() const
   {
      // {"services":{<account>:ServiceInfo},"data":[{"account","filename"}],
      //  "files":null | [{"account","filename"}]}
      // `data`: the files the package put in `sites`. `files`: those it put
      // in Files, in the folder `site` of each account's files; null: none.
      std::vector<char> manifest;
      auto              write = [&](std::string_view text)
      { manifest.insert(manifest.end(), text.begin(), text.end()); };
      bool first = true;
      write(R"({"services":{)");
      for (const auto& [account, header, info] : services)
      {
         if (first)
            first = false;
         else
            write(",");
         psio::to_ijson(account, manifest);
         write(":");
         psio::to_ijson(info, manifest);
      }
      write(R"(},"data":[)");
      first = true;
      for (const auto& [sender, index] : data)
      {
         auto path = index.filename.substr(5);
         auto pos  = path.find('/');
         assert(pos != std::string::npos);
         path = path.substr(pos);
         //
         if (first)
            first = false;
         else
            write(",");
         write(R"({"account":)");
         psio::to_ijson(sender, manifest);
         write(R"(,"filename":)");
         psio::to_ijson(path, manifest);
         write("}");
      }
      write(R"(],"files":)");
      if (site.empty())
         write("null");
      else
      {
         write("[");
         first = true;
         for (const auto& [sender, index] : site)
         {
            std::string_view path = index.filename;
            path                  = path.substr(path.find('/', 5));
            // A file the package carries compressed (`app.js.br`) is the
            // site's file `app.js`: the manifest names what a site serves.
            if (path.ends_with(".br"))
               path.remove_suffix(3);
            if (first)
               first = false;
            else
               write(",");
            write(R"({"account":)");
            psio::to_ijson(sender, manifest);
            write(R"(,"filename":)");
            psio::to_ijson(std::string{path}, manifest);
            write("}");
         }
         write("]");
      }
      write("}");

      return manifest;
   }

   void PackagedService::commitInstall(std::vector<Action>& actions, AccountNumber sender) const
   {
      actions.push_back(transactor<Packages>{sender, Packages::service}.postinstall(
          meta, handle, gzip(std::move(manifest()))));
   }

   const ServiceSchema* PackageSchemas::operator()(AccountNumber service) const
   {
      for (const auto& package : packages)
      {
         for (const auto& [account, _, info] : package.services)
         {
            if (service == account)
            {
               if (info.schema)
                  return &*info.schema;
               else
                  return nullptr;
            }
         }
      }
      return nullptr;
   }

   PackageInfo& get(std::vector<PackageInfo>& index, const PackageRef& ref)
   {
      auto byname = [](const auto& info) -> const auto& { return info.name; };
      for (PackageInfo& package : std::ranges::equal_range(index, ref.name, {}, byname))
      {
         if (versionMatch(ref.version, package.version))
            return package;
      }
      abortMessage("No package matches " + ref.name + "(" + ref.version + ")");
   }

   void dfs(std::vector<PackageInfo>&             index,
            std::span<const PackageRef>           names,
            std::unordered_set<std::string_view>& found,
            std::vector<PackageInfo*>&            result)
   {
      for (const auto& ref : names)
      {
         if (found.insert(ref.name).second)
         {
            auto& package = get(index, ref);
            dfs(index, package.depends, found, result);
            result.push_back(&package);
         }
      }
   }

   DirectoryRegistry::DirectoryRegistry(std::string_view path) : path(path) {}

   std::vector<PackageInfo> DirectoryRegistry::index() const
   {
      std::vector<PackageInfo> result;
      {
         auto index_json = readWholeFile(path + "/index.json");
         if (auto status = psio::decode_json_checked(psio::ijson{},
                                                     std::span<const char>{index_json}, result);
             !status.ok())
            abortMessage(path + "/index.json: " + std::string(status.error().what));
      }
      return result;
   }

   PackagedService DirectoryRegistry::get(std::string_view name) const
   {
      std::string filepath = path;
      filepath += '/';
      filepath += name;
      filepath += ".psi";
      return PackagedService(readWholeFile(filepath));
   }

   PackagedService DirectoryRegistry::get(const PackageInfo& info) const
   {
      std::string filepath = path;
      filepath += '/';
      filepath += info.file;
      return PackagedService(readWholeFile(filepath));
   }

   std::vector<PackageInfo> DirectoryRegistry::resolveInfo(std::span<const std::string> packages)
   {
      std::vector<PackageInfo> index = this->index();

      std::ranges::sort(index, std::less<>());
      std::vector<PackageRef> in;
      for (const auto& name : packages)
      {
         in.push_back({name, "*"});
      }
      std::vector<PackageInfo*> selected;
      {
         std::unordered_set<std::string_view> found;
         dfs(index, in, found, selected);
      }
      std::vector<PackageInfo> result;
      for (const auto* package : selected)
      {
         result.push_back(std::move(*package));
      }
      return result;
   }

   std::vector<PackagedService> DirectoryRegistry::resolve(
       std::span<const std::string>   packages,
       std::span<const AccountNumber> priorityServices)
   {
      auto                         packageInfo = resolveInfo(packages);
      std::vector<PackagedService> result;
      result.reserve(packageInfo.size());
      for (const auto& info : packageInfo)
      {
         result.push_back(get(info));
      }
      sortPackages(result, priorityServices);
      return result;
   }

   void sortPackages(std::span<PackagedService>     packages,
                     std::span<const AccountNumber> priorityServices)
   {
      std::map<AccountNumber, PackagedService*>                            provides_service;
      std::unordered_set<std::string_view>                                 has_postinstall;
      std::vector<PackageRef>                                              empty_deps;
      std::unordered_map<std::string_view, const std::vector<PackageRef>*> service_deps;
      std::unordered_map<std::string_view, std::vector<std::string_view>>  graph;
      // Build the graph of service dependencies. Service dependencies
      // can be cyclic as long as nothing calls any of the services in
      // the cycle before all of them are installed.
      for (PackagedService& package : packages)
      {
         // Create lookup table to find the package that contains
         // each service. Duplicates are an error.
         for (const auto& [service, header, info] : package.services)
         {
            auto [pos, inserted] = provides_service.insert({service, &package});
            if (!inserted)
            {
               abortMessage("The service " + service.str() +
                            " is defined by more than one package: " + pos->second->meta.name +
                            ", " + package.meta.name);
            }
         }
         bool postinstall = !readPostinstall(package).empty();
         if (postinstall)
         {
            has_postinstall.insert(package.meta.name);
         }
         if (!package.services.empty())
         {
            // If a package provides any services, direct dependents can
            // assume they are installed. This transitively requires all
            // services that this package might use to be installed.
            service_deps.insert({package.meta.name, &package.meta.depends});
         }
      }

      // A SITE'S NEED FOR FILES ORDERS ONLY THE SITE STEP (the rule of
      // rust/psibase/src/package.rs, order_services; the sites are stored
      // after every postinstall, DefaultTestChain.cpp). A package that
      // names the file store's package only to keep its site there does
      // not make the packages that depend on IT wait for the file store.
      // Without this the packages the file store itself needs (the
      // service that sets code, the common api, an auth service) could
      // not keep a site in Files: each would have to be installed before
      // the other.
      std::list<std::vector<PackageRef>> without_files;
      if (auto files = provides_service.find(AccountNumber{"ipfs"}); files != provides_service.end())
      {
         const std::string& files_package = files->second->meta.name;
         // WHICH packages: only those the file store's package itself
         // needs (reachable from its dependencies). Every other package
         // keeps the edge, site or not: whether its service calls the
         // file store at run time cannot be read from a package.
         std::unordered_map<std::string_view, const std::vector<PackageRef>*> depends;
         for (PackagedService& package : packages)
            depends.insert({package.meta.name, &package.meta.depends});
         std::unordered_set<std::string_view> needed_by_files;
         std::vector<std::string_view>        todo;
         for (const PackageRef& dep : files->second->meta.depends)
            todo.push_back(dep.name);
         while (!todo.empty())
         {
            auto name = todo.back();
            todo.pop_back();
            if (!needed_by_files.insert(name).second)
               continue;
            if (auto pos = depends.find(name); pos != depends.end())
               for (const PackageRef& dep : *pos->second)
                  todo.push_back(dep.name);
         }
         for (PackagedService& package : packages)
         {
            auto pos = service_deps.find(package.meta.name);
            if (pos == service_deps.end() || !package.hasSite() ||
                !needed_by_files.contains(package.meta.name))
               continue;
            auto required = RequiredAccounts{package, packages}.services;
            if (std::ranges::find(required, AccountNumber{"ipfs"}) != required.end())
               continue;
            auto& deps = without_files.emplace_back(package.meta.depends);
            std::erase_if(deps, [&](const PackageRef& dep) { return dep.name == files_package; });
            pos->second = &deps;
         }
      }

      // Construct a graph describing constraints on install order
      // All services that might be run during installation must
      // be installed first.
      for (PackagedService& package : packages)
      {
         std::vector<std::string_view>        all_required_packages;
         std::unordered_set<std::string_view> visited;
         for (auto service : RequiredAccounts{package, packages}.services)
         {
            auto pos = provides_service.find(service);
            if (pos == provides_service.end())
            {
               abortMessage("The account " + service.str() + " required by " + package.meta.name +
                            " is not defined by any package");
            }
            PackagedService* required_package = pos->second;
            if (required_package != &package)
            {
               if (visited.insert(required_package->meta.name).second)
               {
                  all_required_packages.push_back(required_package->meta.name);
               }
            }
            auto deps = service_deps.find(required_package->meta.name);
            for (const PackageRef& dep : deps != service_deps.end() ? *deps->second
                                                                    : required_package->meta.depends)
            {
               get_transitive_services(dep.name, service_deps, visited, all_required_packages);
            }
         }
         graph.insert({package.meta.name, std::move(all_required_packages)});
      }
      std::unordered_map<std::string_view, PackagedService*> by_name;
      for (PackagedService& package : packages)
      {
         by_name.insert({package.meta.name, &package});
      }
      std::vector<PackagedService*> result;
      for (AccountNumber service : priorityServices)
      {
         if (auto pos = provides_service.find(service); pos != provides_service.end())
         {
            sortPackagesImpl(pos->second->meta.name, graph, by_name, result);
         }
      }
      for (PackagedService& package : packages)
      {
         sortPackagesImpl(package.meta.name, graph, by_name, result);
      }
      applyPermutation<PackagedService>(packages, result);
   }
}  // namespace psibase
