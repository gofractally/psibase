#include <services/system/GraphqlProxy.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/psibase.hpp>
#include <psibase/schema.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/graphql/pql_client.hpp>

using namespace psibase;

namespace SystemService
{
   namespace
   {
      namespace pql = psio::graphql::pql;

      // What of a compiled query reads its answer (pql::compiled_query),
      // carried by `http` from `compile` to `read` so that nothing is
      // compiled twice.
      struct Reader
      {
         std::vector<char>          pql;
         std::vector<std::string>   keys;
         std::vector<std::uint32_t> units;
         std::vector<std::uint32_t> lines;
         std::vector<std::uint32_t> columns;
         psio::AnyType              response;
         std::uint64_t              signature = 0;
         PSIO_REFLECT(Reader, pql, keys, units, lines, columns, response, signature)
      };

      HttpReply answer(HttpStatus status, std::string_view contentType, const std::string& body)
      {
         return HttpReply{.status      = status,
                          .contentType = std::string{contentType},
                          .body        = {body.begin(), body.end()},
                          .headers     = allowCors()};
      }
      // A GraphQL response that says why the query was not run.
      HttpReply refused(std::string_view why, HttpStatus status = HttpStatus::ok)
      {
         return answer(status, "application/json", pql::request_error(why));
      }
   }  // namespace

   GraphqlProxy::Compiled GraphqlProxy::compile(std::vector<char> schemaBytes, HttpRequest request)
   {
      auto schema = pql::read_schema(schemaBytes);
      if (!schema)
         return {.noSchema = true};

      auto asked = psibase::detail::parseGraphQLRequest(request);
      if (asked.kind == psibase::detail::GraphQLRequest::getSchema)
         return {.reply = answer(HttpStatus::ok, "text/plain", pql::to_sdl(*schema))};
      if (asked.kind != psibase::detail::GraphQLRequest::runQuery)
         return {.reply = refused("a query is POSTed as application/graphql or application/json",
                                  HttpStatus::unsupportedMediaType)};

      // The bounds of a text door (psio::graphql::limits), before anything
      // is parsed. The compiler bounds the depth of a query (32 selection
      // sets) and what compiling may visit; the service bounds what the
      // compiled query may do and how large its answer may be, as for
      // every pql request (`serve_pql`: psio::graphql::Limits).
      const psio::graphql::limits limits{};
      if (asked.query.size() > limits.max_document_bytes)
         return {.reply = refused("the query is larger than " + std::to_string(limits.max_document_bytes) + " bytes")};
      if (asked.variables.size() > limits.max_variables_bytes)
         return {.reply = refused("the variables are larger than " + std::to_string(limits.max_variables_bytes) + " bytes")};

      // A question about the schema is answered from it.
      if (pql::is_introspection(asked.query))
         return {.reply = answer(HttpStatus::ok, "application/json",
                                 pql::introspect(*schema, asked.query, asked.variables))};

      // Accounts and methods are written by their names.
      const auto           handlers = psibase::psibase_types();
      pql::compile_options options{.variables = asked.variables, .handlers = &handlers};
      if (!asked.operationName.empty())
         options.operation_name = asked.operationName;
      // A text the schema does not have is refused here, in the words of
      // the compiler and with the place in the text.
      auto query = pql::compile(*schema, asked.query, options);
      if (!query)
         return {.reply = refused(query.error().to_string()), .notInSchema = true};
      auto body = query->request();
      if (!body)
         return {.reply = refused(body.error())};

      Reader reader{.pql       = std::move(query->pql),
                    .keys      = std::move(query->keys),
                    .units     = std::move(query->units),
                    .response  = std::move(query->response),
                    .signature = query->signature};
      for (const auto& at : query->positions)
      {
         reader.lines.push_back(at.line);
         reader.columns.push_back(at.column);
      }
      return {.request = std::move(*body), .reader = psio::to_pssz(reader)};
   }

   HttpReply GraphqlProxy::read(std::vector<char> schemaBytes, std::vector<char> readerBytes, std::vector<char> answerBytes)
   {
      auto schema = pql::read_schema(schemaBytes);
      if (!schema || !psio::validate_pssz<Reader>(readerBytes).ok())
         return refused("not a schema and a query of it", HttpStatus::badRequest);
      auto reader = psio::from_pssz<Reader>(readerBytes);
      if (reader.lines.size() != reader.columns.size())
         return refused("not a schema and a query of it", HttpStatus::badRequest);
      pql::compiled_query query;
      query.pql       = std::move(reader.pql);
      query.keys      = std::move(reader.keys);
      query.units     = std::move(reader.units);
      query.response  = std::move(reader.response);
      query.signature = reader.signature;
      for (std::size_t i = 0; i < reader.lines.size(); ++i)
         query.positions.push_back({reader.lines[i], reader.columns[i]});

      // The pssz answer straight to the JSON of a GraphQL response: one
      // pass, no value in between. 64-bit integers are JSON numbers, as
      // the chain's text doors write them.
      const auto handlers = psibase::psibase_types();
      auto       json     = pql::read_answer(*schema, query, answerBytes,
                                             pql::read_options{.handlers = &handlers, .plain = true});
      if (!json)
         return refused("the service's answer cannot be read: " + json.error(), HttpStatus::badGateway);
      return answer(HttpStatus::ok, "application/json", *json);
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::GraphqlProxy)
