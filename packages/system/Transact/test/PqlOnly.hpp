#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>

// A service that answers prepared queries only: a schema at `/pql-schema`,
// compiled queries at `/pql`, and no reader of GraphQL text. Whatever is
// answered to text at its `/graphql` is the node's doing. While its row
// says so, the read of its schema fails (503).
struct SchemaRead
{
   bool fails;
};
PSIO_REFLECT(SchemaRead, fails)
using SchemaReadTable = psibase::Table<SchemaRead, psibase::SingletonKey{}>;
PSIO_REFLECT_TYPENAME(SchemaReadTable)

struct PqlOnly : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"pql-only"};
   using Tables = psibase::ServiceTables<SchemaReadTable>;

   void                              failSchemaRead(bool fails);
   std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest                  req,
                                              std::optional<std::int32_t>           socket,
                                              std::optional<psibase::AccountNumber> user);
};
PSIO_REFLECT(PqlOnly, method(failSchemaRead, fails), method(serveSys, req, socket, user))
PSIBASE_REFLECT_TABLES(PqlOnly, PqlOnly::Tables)
