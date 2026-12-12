#pragma once
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/serviceEntry.hpp>

namespace SystemService
{
   // GRAPHQL TEXT TO PQL AND BACK: all of it that is on the chain.
   //
   // pql is a GraphQL query compiled against the schema a service
   // publishes (psio/graphql/pql.hpp): the service answers `POST /pql` in
   // pssz and publishes the schema at `GET /pql-schema`. It parses no
   // GraphQL text and links no GraphQL engine. A client's host (the
   // Supervisor in the browser, clpsi in the terminal) compiles the text
   // itself and never comes here. This is for what has no host: curl, a
   // script, a tool that speaks GraphQL. To those, every service with a
   // pql door has a `/graphql` as well, which `http` adds (HttpServer.cpp,
   // "the virtual /graphql"): it asks this service to compile the text,
   // asks the service's `/pql` itself, as the request would have been
   // delivered, and asks this service to write the answer as the JSON of a
   // GraphQL response.
   //
   // The two actions are functions of their arguments: nothing is stored,
   // nothing is called, anybody may call them. The compiler and the reader
   // are psio's client (psio/graphql/pql_client.hpp). They are a service
   // of their own, and not part of `http`, because `http` runs for every
   // request to the chain and this is needed by few: with it `http` would
   // be more than twice its size.
   struct GraphqlProxy : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber("http+2");

      struct Compiled
      {
         // `schema` is not a pql schema: the service publishes none.
         bool noSchema = false;
         // The answer, when nothing is to be asked of the service: the
         // schema as SDL, a question about the schema, a query that does
         // not compile (a GraphQL response that says why).
         std::optional<psibase::HttpReply> reply;
         // Otherwise the body to POST to the service's `/pql`, and what
         // `read` needs to read its answer.
         std::vector<char> request;
         std::vector<char> reader;
         // `reply` says the text does not compile against `schema`. A
         // published schema is no promise that it holds every field: a
         // service that answers `/graphql` itself may have there what its
         // pql schema lacks, so `http` asks the service's own door before
         // it gives this reply.
         bool notInSchema = false;
         PSIO_REFLECT(Compiled, noSchema, reply, request, reader, notInSchema)
      };

      // `request` is a request to a `/graphql` as every text door of the
      // chain reads it (psibase/serveGraphQL.hpp): `GET` is the schema as
      // SDL; a query is the body as `application/graphql`, or `{query,
      // variables, operationName}` as `application/json`, or `?query=`.
      // `schema`: the bytes the service publishes.
      Compiled compile(std::vector<char> schema, psibase::HttpRequest request);

      // The GraphQL response (JSON) for what the service answered at
      // `/pql` to `Compiled::request`: the data, the fields that failed
      // with their paths, or the service's refusal of the query. The
      // status is 502 for an answer that cannot be read.
      psibase::HttpReply read(std::vector<char> schema, std::vector<char> reader, std::vector<char> answer);
   };
   PSIO_REFLECT(GraphqlProxy,  //
                method(compile, schema, request),
                method(read, schema, reader, answer))
   PSIBASE_REFLECT_TABLES(GraphqlProxy)
}  // namespace SystemService
