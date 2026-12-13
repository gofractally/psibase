#include <services/user/Packages.hpp>

#include <psibase/check.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>

using namespace psibase;
using namespace SystemService;

namespace UserService
{
   namespace
   {
      namespace ir = psio::pssz_ir;
      using psio::schema_types::AnyType;
      using psio::schema_types::Schema;

      // The type of one component of an index key: the transform's result,
      // or the member the path leads to (checkValid resolved every path).
      const AnyType& keyType(const Schema& schema, const AnyType& row, const FieldId& field)
      {
         if (field.type)
            return *field.type;
         const char* msg    = nullptr;
         auto*       result = psibase::getFieldType(schema, row, field.path, msg);
         if (!result)
            abortMessage(msg);
         return *result;
      }

      // An installed schema and the one that replaces it are of one service:
      // they are compared as contracts
      // (doc/migrations/2026-11-fracpack-to-pssz/flip-interop.md section 0.1).
      bool indexesEqual(const Schema&                 lschema,
                        const AnyType&                ltype,
                        const std::vector<IndexInfo>& lhs,
                        const Schema&                 rschema,
                        const AnyType&                rtype,
                        const std::vector<IndexInfo>& rhs)
      {
         return std::ranges::equal(
             lhs, rhs,
             [&](const auto& lhs, const auto& rhs)
             {
                return std::ranges::equal(
                    lhs, rhs,
                    [&](const auto& lhs, const auto& rhs)
                    {
                       return lhs.path == rhs.path && lhs.transform == rhs.transform &&
                              ir::equivalent(lschema, keyType(lschema, ltype, lhs), rschema,
                                             keyType(rschema, rtype, rhs), ir::compare::contract)
                                  .ok;
                    });
             });
      }

      // Whether every value of `prev` is a value of `next` with the same
      // bytes (docs/pssz-spec.md 7.5: members are appended and optional, no
      // offset width moves)
      std::string upgradeError(const Schema&  prevSchema,
                               const AnyType& prev,
                               const Schema&  nextSchema,
                               const AnyType& next)
      {
         auto result =
             ir::evolves_from(prevSchema, prev, nextSchema, next, ir::compare::contract);
         if (result)
            return {};
         return ": " + result.path + ": " + result.reason;
      }

      // Whether anything is stored under a table number of `service`;
      // nothing when that cannot be known. A table's keys all start with
      // the service's account and the table's number (tablePrefix): index
      // 0 holds the rows and the other indexes hold keys that point at
      // them. A table is empty when there is no key at all under that
      // prefix, so a key of a secondary index that was left behind counts
      // as a row.
      //
      // Only the `service` database can be asked: `writeOnly` is not read
      // in a transaction and `subjective` and `session` are each node's
      // own, so no transaction can depend on what they hold. The `db`
      // service lets this service read under another service's prefix.
      std::optional<bool> hasRows(AccountNumber service, std::string_view db, std::uint16_t table)
      {
         if (db != "service")
            return std::nullopt;
         auto handle = proxyKvOpen(DbId::service, tablePrefix(service, table), KvMode::read);
         return raw::kvGreaterEqual(handle, nullptr, 0, 0) != static_cast<std::uint32_t>(-1);
      }

      const TableInfo* findTable(const std::map<std::string, ServiceDatabaseSchema>& database,
                                 const std::string&                                  db,
                                 std::uint16_t                                       table)
      {
         auto pos = database.find(db);
         if (pos == database.end())
            return nullptr;
         auto result = std::ranges::find_if(pos->second, [&](auto& t) { return t.table == table; });
         return result == pos->second.end() ? nullptr : &*result;
      }

      // The last declaration of a table number and the document its types
      // resolve in
      struct Declared
      {
         const Schema*    types = nullptr;
         const TableInfo* table = nullptr;
      };

      // What is recorded for a table number of `db`: the table of the
      // schema, or the declaration that was kept when a schema left the
      // table out
      Declared lastDeclared(const InstalledSchema& row, const std::string& db, std::uint16_t table)
      {
         if (row.schema.database)
            if (auto* result = findTable(*row.schema.database, db, table))
               return {&row.schema.types, result};
         if (row.dropped)
            for (const auto& group : *row.dropped)
               if (auto* result = findTable(group.database, db, table))
                  return {&group.types, result};
         return {};
      }
   }  // namespace

   void Packages::postinstall(PackageMeta package, std::vector<char> manifest)
   {
      auto sender = getSender();
      for (AccountNumber account : package.accounts)
      {
         if (auto auth = to<Accounts>().getAuthOf(account); auth != AuthDelegate::service)
         {
            // - A single account doesn't need to use delegation
            // - Accounts that have special auth defined in this package are okay
            if (account != sender &&
                std::ranges::find(package.accounts, auth) == package.accounts.end())
               abortMessage("Account " + account.str() + " in " + package.name + " does not use " +
                            AuthDelegate::service.str() + " as its auth service");
         }
         else
         {
            if (to<AuthDelegate>().checkOwner(account) != sender)
               abortMessage("Account " + account.str() + " in " + package.name +
                            " is not owned by " + sender.str());
         }
      }

      auto mtable = Tables(psibase::getReceiver()).open<PackageManifestTable>();
      mtable.put({.name = package.name, .owner = sender, .data = std::move(manifest)});

      auto table = Tables(psibase::getReceiver()).open<InstalledPackageTable>();
      table.put({.name        = std::move(package.name),
                 .version     = std::move(package.version),
                 .description = std::move(package.description),
                 .depends     = std::move(package.depends),
                 .accounts    = std::move(package.accounts),
                 .services    = std::move(package.services),
                 .exports     = std::move(package.exports),
                 .owner       = sender});
   }

   void Packages::setSchema(ServiceSchema schema)
   {
      auto service = getSender();
      schema.checkValid();
      auto schemas = Tables(getReceiver()).open<InstalledSchemaTable>();
      std::vector<DroppedTables> dropped;
      // Nothing is compared when nothing is recorded: a service's first
      // schema says what its rows are, whatever is stored already. (The
      // services of a chain's first block have rows before any schema is
      // recorded, the table of schemas itself among them.)
      if (auto existing = schemas.get(service))
      {
         // The last declaration of a table number stands for as long as
         // something may be stored under the number, whether the schema
         // recorded before has the table or left it out. So every table
         // that the new schema declares either continues that declaration
         // (optional members are appended, the indexes stay as they are)
         // or starts on a number under which nothing is stored.
         //
         // TODO: Changing the row type or the indexes of a table
         // that has rows is possible, but requires migration.
         // - Remove index: Migration deletes the rows of the index. Index can
         //   be reused after migration completes.
         // - Add index: All table writes update index. Migration writes index for
         //   existing rows. Key conflict on regular update fails as usual. Key
         //   conflict in migrate aborts migration. Index can be read after migration
         //   completes.
         if (schema.database)
         {
            for (const auto& [db, tables] : *schema.database)
            {
               for (const TableInfo& next : tables)
               {
                  auto [prevTypes, prev] = lastDeclared(*existing, db, next.table);
                  std::string change;
                  if (!prev)
                  {
                     change = "Cannot declare table " + next.str();
                  }
                  else if (auto err = upgradeError(*prevTypes, prev->type, schema.types, next.type);
                           !err.empty())
                  {
                     change = "Incompatible update for table " + prev->str() + err;
                  }
                  else if (!indexesEqual(*prevTypes, prev->type, prev->indexes, schema.types,
                                         next.type, next.indexes))
                  {
                     change = "Cannot change indexes for table " + prev->str();
                  }
                  else
                  {
                     continue;
                  }
                  auto stored = "table " + std::to_string(next.table);
                  if (prev && prev->name)
                     stored += " (" + *prev->name + ")";
                  auto rows = hasRows(service, db, next.table);
                  if (!rows)
                  {
                     // A database that no transaction can read. A number
                     // that was never declared there is accepted:
                     // otherwise no service could ever add a table there.
                     // One that was keeps its type for good, in the schema
                     // or left out of it: nothing can show it empty.
                     if (prev)
                        abortMessage(change + ": " + stored + " is in the " + db +
                                     " database, whose rows cannot be read in a transaction");
                  }
                  else if (*rows)
                  {
                     abortMessage(change + ": " + stored + " still has rows: delete them first");
                  }
               }
            }
         }
         // A table that the new schema leaves out is accepted: its rows
         // stay where they are, and only the service can read or delete
         // them. Its declaration is kept until the number is declared
         // again (that declaration is the record from then on) or nothing
         // is stored under it.
         auto keep = [&](const Schema& types, const auto& database)
         {
            DroppedTables group;
            for (const auto& [db, tables] : database)
               for (const TableInfo& table : tables)
                  if (!(schema.database && findTable(*schema.database, db, table.table)) &&
                      hasRows(service, db, table.table) != false)
                     group.database[db].push_back(table);
            if (!group.database.empty())
            {
               group.types = types;
               dropped.push_back(std::move(group));
            }
         };
         if (existing->schema.database)
            keep(existing->schema.types, *existing->schema.database);
         if (existing->dropped)
            for (const auto& group : *existing->dropped)
               keep(group.types, group.database);
         const auto& prevTypes = existing->schema.types;
         for (const auto& [name, ty] : existing->schema.history)
         {
            auto pos = schema.history.find(name);
            if (pos == schema.history.end())
            {
               abortMessage("Cannot remove event history." + name);
            }
            else
            {
               if (auto err = upgradeError(prevTypes, ty.type, schema.types, pos->second.type);
                   !err.empty())
               {
                  abortMessage("Incompatible update to event history." + name + err);
               }
               // Changing access is allowed because it doesn't break the layout
            }
         }
         for (const auto& [name, ty] : existing->schema.merkle)
         {
            auto pos = schema.merkle.find(name);
            if (pos == schema.merkle.end())
            {
               abortMessage("Cannot remove event merkle." + name);
            }
            else
            {
               if (auto err = upgradeError(prevTypes, ty.type, schema.types, pos->second.type);
                   !err.empty())
               {
                  abortMessage("Incompatible update to event merkle." + name + err);
               }
            }
         }
      }
      schemas.put({service, std::move(schema),
                   dropped.empty() ? std::nullopt : std::optional{std::move(dropped)}});
   }

   std::optional<ServiceSchema> Packages::getSchema(AccountNumber service)
   {
      auto schemas = open<InstalledSchemaTable>(KvMode::read);
      if (auto row = schemas.get(service))
         return std::move(row->schema);
      else
         return std::nullopt;
   }

   void Packages::publish(PackageMeta package, Checksum256 sha256, std::string file)
   {
      auto sender   = getSender();
      auto packages = open<PublishedPackageTable>();
      if (auto existing = packages.get(std::tie(sender, package.name, package.version)))
      {
         check(existing->sha256 == sha256, "Package already published");
      }
      packages.put({
          .owner       = sender,
          .name        = std::move(package.name),
          .version     = std::move(package.version),
          .scope       = std::move(package.scope),
          .description = std::move(package.description),
          .depends     = std::move(package.depends),
          .accounts    = std::move(package.accounts),
          .services    = std::move(package.services),
          .exports     = std::move(package.exports),
          .sha256      = std::move(sha256),
          .file        = std::move(file),
      });
   }

   void Packages::setSources(std::vector<PackageSource> sources)
   {
      open<PackageSourcesTable>().put({getSender(), std::move(sources)});
   }

   void Packages::checkOrder(std::uint64_t id, std::uint32_t index)
   {
      auto sender = getSender();
      auto table  = Tables(psibase::getReceiver()).open<TransactionOrderTable>();
      auto row =
          table.getIndex<0>().get(std::tuple(sender, id)).value_or(TransactionOrder{sender, id, 0});
      if (index != row.index)
      {
         abortMessage("Index should be " + std::to_string(row.index));
      }
      ++row.index;
      table.put(row);
   }

   void Packages::removeOrder(std::uint64_t id)
   {
      auto sender = getSender();
      auto table  = Tables(psibase::getReceiver()).open<TransactionOrderTable>();
      table.erase(std::tuple(sender, id));
   }
}  // namespace UserService

PSIBASE_DISPATCH(UserService::Packages)
