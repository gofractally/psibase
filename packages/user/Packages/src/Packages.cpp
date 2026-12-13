#include <services/user/Packages.hpp>

#include <psibase/check.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Transact.hpp>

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

      // Whether a table of `service` has rows; nothing when that cannot
      // be known. A table's keys all start with the service's account and
      // the table's number (tablePrefix): index 0 holds the rows and the
      // other indexes hold keys that point at them. A table is empty when
      // there is no key at all under that prefix, so a key of a secondary
      // index that was left behind counts as a row.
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

      // Why a table cannot be taken as empty; nothing when it is
      std::string rowsError(AccountNumber                     service,
                            const std::string&                db,
                            std::uint16_t                     table,
                            const std::optional<std::string>& name)
      {
         auto result = "table " + std::to_string(table);
         if (name)
            result += " (" + *name + ")";
         auto rows = hasRows(service, db, table);
         if (!rows)
            return result + " is in the " + db +
                   " database, whose rows cannot be read in a transaction";
         if (*rows)
            return result + " still has rows: delete them first";
         return {};
      }

      bool declares(const ServiceSchema& schema, const std::string& db, std::uint16_t table)
      {
         if (!schema.database)
            return false;
         auto pos = schema.database->find(db);
         return pos != schema.database->end() &&
                std::ranges::any_of(pos->second, [&](auto& t) { return t.table == table; });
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
      auto tables  = Tables(getReceiver());
      auto schemas = tables.open<InstalledSchemaTable>();
      // A retiring table that has no rows left is forgotten. One that has
      // rows keeps its number: rows of the old type would be read as rows
      // of the new one.
      auto retiring = tables.open<RetiringTableTable>();
      for (auto row : retiring.getIndex<0>().subindex(service))
      {
         auto why = rowsError(service, row.db, row.table, row.name);
         if (why.empty())
            retiring.remove(row);
         else if (declares(schema, row.db, row.table))
            abortMessage("Cannot declare table " + std::to_string(row.table) +
                         " again: retired " + why);
      }
      if (auto existing = schemas.get(service))
      {
         const auto& prevTypes = existing->schema.types;
         if (existing->schema.database && !existing->schema.database->empty())
         {
            std::vector<TableInfo> nullTables;
            for (const auto& [db, existingTables] : *existing->schema.database)
            {
               const auto* currentTables = &nullTables;
               if (schema.database)
               {
                  auto pos = schema.database->find(db);
                  if (pos != schema.database->end())
                  {
                     currentTables = &pos->second;
                  }
               }
               for (const TableInfo& prev : existingTables)
               {
                  auto pos = std::ranges::find_if(*currentTables,
                                                  [&](auto& t) { return t.table == prev.table; });
                  if (pos == currentTables->end())
                  {
                     // A table can always be removed. Its rows stay where
                     // they are until the service deletes them: it is
                     // retiring until then.
                     if (hasRows(service, db, prev.table) != false)
                        retiring.put({.service = service,
                                      .db      = db,
                                      .table   = prev.table,
                                      .name    = prev.name,
                                      .prefix  = tablePrefix(service, prev.table),
                                      .since   = to<Transact>().currentBlock().blockNum});
                  }
                  else
                  {
                     // A table that has rows can only evolve: optional members
                     // are appended and the indexes stay as they are. An empty
                     // table can take any row type and any indexes.
                     //
                     // TODO: Changing the row type or the indexes of a table
                     // that has rows is possible, but requires migration.
                     // - Remove index: Migration deletes the rows of the index. Index can
                     //   be reused after migration completes.
                     // - Add index: All table writes update index. Migration writes index for
                     //   existing rows. Key conflict on regular update fails as usual. Key
                     //   conflict in migrate aborts migration. Index can be read after migration
                     //   completes.
                     auto err = upgradeError(prevTypes, prev.type, schema.types, pos->type);
                     if (!err.empty() || !indexesEqual(prevTypes, prev.type, prev.indexes,
                                                       schema.types, pos->type, pos->indexes))
                     {
                        if (auto why = rowsError(service, db, prev.table, prev.name);
                            !why.empty())
                           abortMessage((err.empty()
                                             ? "Cannot change indexes for table " + prev.str()
                                             : "Incompatible update for table " + prev.str() + err) +
                                        ": " + why);
                     }
                  }
               }
            }
         }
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
      schemas.put({service, std::move(schema)});
   }

   std::vector<RetiringStatus> Packages::retiring(AccountNumber service)
   {
      std::vector<RetiringStatus> result;
      for (auto row : open<RetiringTableTable>(KvMode::read).getIndex<0>().subindex(service))
      {
         auto rows = hasRows(service, row.db, row.table);
         result.push_back({std::move(row), rows});
      }
      return result;
   }

   std::uint32_t Packages::retired(AccountNumber service)
   {
      auto          retiring  = open<RetiringTableTable>();
      std::uint32_t remaining = 0;
      for (auto row : retiring.getIndex<0>().subindex(service))
      {
         if (hasRows(service, row.db, row.table) == false)
            retiring.remove(row);
         else
            ++remaining;
      }
      return remaining;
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
