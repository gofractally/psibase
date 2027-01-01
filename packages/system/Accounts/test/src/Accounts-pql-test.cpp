// The accounts query service (`accounts+1`) answers pql beside GraphQL text
// (gofractally/psibase#3079): `psibase::servePql` with the same reflected
// root `serveGraphQL` has. Each case names the fault it fails for.
//
// The service's OWN text door is asked by calling `serveSys` in a
// transaction: over HTTP, `/graphql` of a service that publishes a pql
// schema is answered by the node, which compiles the text and asks `/pql`
// (HttpServer, "the virtual /graphql"), so an HTTP answer would not be the
// text engine's.
//
// TWO FILES ARE HELD TO WHAT THE RUNNING SERVICE ANSWERS, so that every
// reader is held to one file and not to its own reading:
//   ../../schema.bin               the schema a reader's queries are
//                                  prepared against at build time
//   ../vectors/accounts-pql.json   the packed request and answer of one
//                                  query of several accounts' auth services
// A run with PSIO_WRITE_FIXTURES=1 in its environment writes from the
// service and FAILS (a run that writes compares nothing); every other run
// compares and writes nothing. Nobody computes these bytes by hand.
//
// WRITE CASE BY CASE. A case that writes ends in FAIL, and a FAIL ends the
// whole run here, not its case alone (a wasm test is built without
// exceptions). Name each of the two cases that write alone, one after the
// other, with the variable: the schema file's, then the vector's. Then run
// the whole test without the variable: that run is the judge.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/schema.hpp>
#include <psio/graphql/pql_client.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/RAccounts.hpp>

#include <algorithm>
#include <cstdlib>
#include <initializer_list>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

using namespace SystemService;
using namespace psibase;

#ifndef ACCOUNTS_TEST_DIR
#error "ACCOUNTS_TEST_DIR: the directory of this test's CMakeLists.txt, in the source tree"
#endif

namespace
{
   namespace pql = psio::graphql::pql;

   // ---- the two files held to the running service -----------------------

   // The names a prepared query is asked for: the value of its one
   // variable, as the JSON object of the variables has it.
   struct FileValues
   {
      std::vector<std::string> accountNames;
   };
   PSIO_REFLECT(FileValues, accountNames)

   // The second pair of the case: what the case's own query asks, in a
   // text that names no account. The names are its variable
   // `$accountNames`, a parameter of the compiled query, and `values` gives
   // them. It is the form a reader prepares once, when it is built, and
   // asks for any names. `query` and `values` are written by hand.
   struct FilePrepared
   {
      std::string query;
      FileValues  values;
      // As `request` and `answer` of the case: hex, written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FilePrepared, query, values, request, answer)

   // One query of vectors/accounts-pql.json.
   struct FileCase
   {
      std::string name;
      std::string query;
      // The compiled query as it is POSTed to `/pql`, and the whole body of
      // the reply: lower-case hex. Written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand. Nothing: the case has not
      // been written yet, and the test fails for it.
      std::optional<std::string> request;
      std::optional<std::string> answer;
      // Nothing: the case has no second pair, and the test fails for it
      std::optional<FilePrepared> prepared;
   };
   PSIO_REFLECT(FileCase, name, query, request, answer, prepared)

   struct File
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<FileCase>    cases;
   };
   PSIO_REFLECT(File, about, rule, cases)

   const std::string vectorPath = std::string{ACCOUNTS_TEST_DIR} + "/vectors/accounts-pql.json";
   const std::string schemaPath = std::string{ACCOUNTS_TEST_DIR} + "/../schema.bin";

   // The one query of the vector file: two names that are accounts of the
   // test chain, and between them one that is no account's.
   const char* const vectorQuery =
       "query { getAccounts(accountNames: [\"alice\", \"nobody\", \"bob\"]) { authService } }";

   // The text of the second pair: the same selection, the names a variable.
   const char* const preparedQuery =
       "query ($accountNames: [String!]!) { getAccounts(accountNames: $accountNames) { "
       "authService } }";

   bool writing()
   {
      const char* asked = std::getenv("PSIO_WRITE_FIXTURES");
      return asked && std::string_view{asked} == "1";
   }

   std::optional<std::vector<char>> readFile(const std::string& path)
   {
      int fd = ::open(path.c_str(), O_RDONLY);
      if (fd < 0)
         return std::nullopt;
      std::vector<char> out;
      char              buffer[4096];
      for (;;)
      {
         auto count = ::read(fd, buffer, sizeof(buffer));
         REQUIRE(count >= 0);
         if (count == 0)
            break;
         out.insert(out.end(), buffer, buffer + count);
      }
      ::close(fd);
      return out;
   }

   void writeFile(const std::string& path, std::span<const char> bytes)
   {
      int fd = ::open(path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0644);
      INFO("cannot write " << path);
      REQUIRE(fd >= 0);
      while (!bytes.empty())
      {
         auto count = ::write(fd, bytes.data(), bytes.size());
         REQUIRE(count > 0);
         bytes = bytes.subspan(static_cast<std::size_t>(count));
      }
      ::close(fd);
   }

   std::string hex(std::span<const char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out;
      for (auto c : bytes)
      {
         auto byte = static_cast<unsigned char>(c);
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   struct OctetBody
   {
      std::string       contentType() const { return "application/octet-stream"; }
      std::vector<char> body() const { return bytes; }
      std::vector<char> bytes;
   };

   std::string lowerHex(std::span<const std::uint8_t> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out;
      for (auto byte : bytes)
      {
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   std::string upper(std::string text)
   {
      for (auto& c : text)
         if (c >= 'a' && c <= 'z')
            c = static_cast<char>(c - ('a' - 'A'));
      return text;
   }

   std::string header(const HttpReply& reply, std::string_view name)
   {
      auto value = reply.getHeader(name);
      return value ? std::string{*value} : std::string{"<no header>"};
   }

   psio::json_value parse(const std::string& text)
   {
      return psio::from_ijson<psio::json_value>(std::span<const char>{text.data(), text.size()});
   }

   // The member at `path` of a response; the test ends where there is none.
   const psio::json_value& at(const psio::json_value&                 response,
                              std::initializer_list<std::string_view> path)
   {
      const psio::json_value* found = &response;
      for (auto key : path)
      {
         INFO("member " << key << " of " << psio::to_ijson(response));
         found = found->find(key);
         REQUIRE(found != nullptr);
      }
      return *found;
   }

   // Each field error of a response as `<message> at <path>` (not its
   // place in the text: a compiled query has the text's positions, and
   // they are not what is compared here).
   std::vector<std::string> errorsOf(const psio::json_value& response)
   {
      std::vector<std::string> out;
      if (auto errors = response.find("errors"))
         if (auto list = errors->as_array())
            for (const auto& error : *list)
            {
               auto message = error.find("message");
               auto path    = error.find("path");
               out.push_back((message ? psio::to_ijson(*message) : std::string{"<no message>"}) +
                             " at " + (path ? psio::to_ijson(*path) : std::string{"<no path>"}));
            }
      return out;
   }

   // `name(arg,arg)` of each field of an object type, in slot order; a
   // slot with no field is `<hidden>`.
   std::string fieldsOf(const pql::object_type& type)
   {
      std::string out;
      for (const auto& slot : type.slots)
      {
         if (!out.empty())
            out += ' ';
         if (!slot)
         {
            out += "<hidden>";
            continue;
         }
         out += slot->name;
         if (!slot->args.empty())
         {
            out += '(';
            for (std::size_t i = 0; i < slot->args.size(); ++i)
               out += (i ? "," : "") + slot->args[i].name;
            out += ')';
         }
      }
      return out;
   }

   const char* const accountFields = "accountNum authService authSequence txSequence";

   struct Asked
   {
      psio::json_value own;     // the service's own text door
      psio::json_value node;    // `/graphql` over HTTP: the node compiles and asks `/pql`
      psio::json_value packed;  // compiled here, POSTed to `/pql`, read here
   };

   struct Fixture
   {
      DefaultTestChain t;
      // Pushes the transactions that ask the text door. No query that is
      // compared selects its row (a transaction changes its sender's row).
      AccountNumber asker  = t.addAccount("asker");
      AccountNumber alice  = t.addAccount("alice");
      AccountNumber alicia = t.addAccount("alicia");
      AccountNumber alfred = t.addAccount("alfred");
      AccountNumber frozen = t.addAccount("frozen");

      Fixture()
      {
         REQUIRE(t.from(Accounts::service)
                     .to<Accounts>()
                     .freeze(std::vector{frozen}, std::optional<std::string>{})
                     .succeeded());
      }

      HttpReply getSchema(std::string_view        target  = "/pql-schema",
                          std::vector<HttpHeader> headers = {})
      {
         return t.http(HttpRequestBuilder{}.get(Accounts::service, target, std::move(headers)));
      }

      pql::published_schema schema()
      {
         auto reply = getSchema();
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         auto read = pql::read_schema(reply.body);
         INFO((read ? std::string{} : read.error()));
         REQUIRE(read.has_value());
         return std::move(*read);
      }

      // The service's own text door, asked in a transaction.
      std::string ownText(std::string_view query)
      {
         HttpRequest request{.host        = "accounts.psibase.io",
                             .method      = "POST",
                             .target      = "/graphql",
                             .contentType = "application/graphql",
                             .body        = {query.begin(), query.end()}};
         auto        result = t.from(asker).to<RAccounts>().serveSys(request);
         REQUIRE(result.succeeded());
         auto reply = result.returnVal();
         REQUIRE(reply.has_value());
         REQUIRE(reply->status == HttpStatus::ok);
         REQUIRE(reply->contentType == "application/json");
         return std::string(reply->body.begin(), reply->body.end());
      }

      // `/graphql` as a page posts it.
      std::string nodeText(std::string_view query)
      {
         auto reply = t.post(Accounts::service, "/graphql", GraphQLBody{query});
         REQUIRE(reply.status == HttpStatus::ok);
         return std::string(reply.body.begin(), reply.body.end());
      }

      // The answer of `POST /pql` to `query` compiled against `schema`.
      std::vector<char> pqlAnswer(const pql::published_schema& schema,
                                  std::string_view             query,
                                  pql::compiled_query&         compiled)
      {
         const auto handlers = psibase::psibase_types();
         auto       made = pql::compile(schema, query, pql::compile_options{.handlers = &handlers});
         INFO(query << ": " << (made ? std::string{} : made.error().to_string()));
         REQUIRE(made.has_value());
         compiled  = std::move(*made);
         auto body = compiled.request();
         REQUIRE(body.has_value());
         auto reply = t.post(Accounts::service, "/pql", OctetBody{std::move(*body)});
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         return std::move(reply.body);
      }

      // The request of a query that is prepared once and asked many times,
      // as a reader that keeps it has it: no variable's value is in the
      // query, each is a parameter of it, and their values follow the query
      // in the request. `values` is the JSON object of the variables.
      std::vector<char> preparedRequest(const pql::published_schema& schema,
                                        std::string_view             query,
                                        std::string_view             values,
                                        pql::compiled_query&         compiled)
      {
         const auto handlers = psibase::psibase_types();
         auto       made = pql::prepare(schema, query, pql::compile_options{.handlers = &handlers});
         INFO(query << ": " << (made ? std::string{} : made.error().to_string()));
         REQUIRE(made.has_value());
         compiled  = std::move(*made);
         auto body = pql::request(schema, compiled, values, &handlers);
         INFO(values << ": " << (body ? std::string{} : body.error()));
         REQUIRE(body.has_value());
         return std::move(*body);
      }

      // ... as the JSON of a GraphQL response.
      std::string pqlJson(const pql::published_schema& schema, std::string_view query)
      {
         pql::compiled_query compiled;
         auto                answer   = pqlAnswer(schema, query, compiled);
         const auto          handlers = psibase::psibase_types();
         auto json = pql::read_answer(schema, compiled, answer,
                                      pql::read_options{.handlers = &handlers, .plain = true});
         INFO(query << ": " << (json ? std::string{} : json.error()));
         REQUIRE(json.has_value());
         return std::move(*json);
      }

      // Asks `query` at the three doors and requires the same data and the
      // same field errors of each.
      Asked same(const pql::published_schema& schema, std::string_view query)
      {
         auto own    = ownText(query);
         auto node   = nodeText(query);
         auto packed = pqlJson(schema, query);
         INFO(query);
         INFO("own text door: " << own);
         INFO("node /graphql: " << node);
         INFO("pql:           " << packed);
         Asked asked{parse(own), parse(node), parse(packed)};
         CHECK(psio::to_ijson(at(asked.packed, {"data"})) ==
               psio::to_ijson(at(asked.own, {"data"})));
         CHECK(psio::to_ijson(at(asked.node, {"data"})) == psio::to_ijson(at(asked.own, {"data"})));
         CHECK(errorsOf(asked.packed) == errorsOf(asked.own));
         CHECK(errorsOf(asked.node) == errorsOf(asked.own));
         return asked;
      }
   };
}  // namespace

// The engine leaves a field whose type it cannot write out of the published
// schema, with no compile error. Fails when a root field accounts has under
// GraphQL, one of its arguments, or a member of a row it returns is not in
// the schema `GET /pql-schema` publishes.
TEST_CASE("accounts publishes every GraphQL field in its pql schema")
{
   Fixture f;
   auto    schema = f.schema();
   REQUIRE(schema.query < schema.objects.size());
   CHECK(fieldsOf(schema.objects[schema.query]) ==
         "getAccount(accountName) getAccounts(accountNames) accountNames(accountNames) "
         "accountsByPre(prefix,first,last,before,after) frozenAccounts(first,last,before,after)");

   auto object = [&](std::string_view name) -> std::string
   {
      auto found =
          std::ranges::find_if(schema.objects, [&](const auto& o) { return o.name == name; });
      return found == schema.objects.end() ? std::string{"<no such type>"} : fieldsOf(*found);
   };
   CHECK(object("AccountView") == "accountNum authService authSequence txSequence");
   CHECK(object("FrozenView") == "account authService");
   // PageInfo is psio's own type, not this service's. Its members are held as
   // a set: psio's C++ declares hasNextPage first and psio's Rust writes
   // hasPreviousPage first (gofractally/psibase#3105), and a reader names the
   // members it wants, so the order is not what this service publishes.
   auto sortedFields = [&](std::string_view name)
   {
      std::string              all = object(name);
      std::vector<std::string> names;
      std::size_t              from = 0;
      while (from <= all.size())
      {
         auto to = all.find(' ', from);
         if (to == std::string::npos)
            to = all.size();
         if (to > from)
            names.push_back(all.substr(from, to - from));
         from = to + 1;
      }
      std::sort(names.begin(), names.end());
      return names;
   };
   CHECK(sortedFields("PageInfo") ==
         std::vector<std::string>{"endCursor", "hasNextPage", "hasPreviousPage", "startCursor"});
}

// Fails when the pql engine answers a field with other data than the text
// engine does for the same root on the same rows: a member written in
// another order or form, a null where there is a row, a page that starts
// or ends elsewhere, an argument read as another value.
TEST_CASE("accounts answers a compiled query as it answers the text")
{
   Fixture f;
   auto    schema = f.schema();

   SECTION("getAccount")
   {
      auto asked = f.same(schema, std::string{"query { getAccount(accountName: \"alice\") { "} +
                                      accountFields + " } }");
      CHECK(psio::to_ijson(at(asked.packed, {"data", "getAccount", "accountNum"})) == "\"alice\"");
   }
   SECTION("an account that does not exist is null")
   {
      auto asked = f.same(schema, std::string{"query { getAccount(accountName: \"nobody\") { "} +
                                      accountFields + " } }");
      CHECK(at(asked.packed, {"data", "getAccount"}).is_null());
   }
   SECTION("getAccounts")
   {
      auto asked =
          f.same(schema, std::string{"query { getAccounts(accountNames: [\"alice\", \"nobody\", "
                                     "\"frozen\"]) { "} +
                             accountFields + " } }");
      auto list = at(asked.packed, {"data", "getAccounts"}).as_array();
      REQUIRE(list != nullptr);
      REQUIRE(list->size() == 3);
      CHECK(!(*list)[0].is_null());
      CHECK((*list)[1].is_null());
      CHECK(!(*list)[2].is_null());
   }
   SECTION("accountNames")
   {
      auto asked = f.same(schema, "query { accountNames(accountNames: [\"alice\", \"nobody\"]) }");
      CHECK(psio::to_ijson(at(asked.packed, {"data", "accountNames"})) == "[\"alice\",null]");
   }
   SECTION("accountsByPre, a page and the page after it")
   {
      const std::string selection =
          "{ edges { node { accountNum authService } cursor } pageInfo { hasNextPage endCursor } }";
      auto first =
          f.same(schema, "query { accountsByPre(prefix: \"al\", first: 2) " + selection + " }");
      auto edges = at(first.packed, {"data", "accountsByPre", "edges"}).as_array();
      REQUIRE(edges != nullptr);
      CHECK(edges->size() == 2);
      CHECK(psio::to_ijson(
                at(first.packed, {"data", "accountsByPre", "pageInfo", "hasNextPage"})) == "true");
      auto cursor =
          at(first.packed, {"data", "accountsByPre", "pageInfo", "endCursor"}).as_string();
      REQUIRE(cursor != nullptr);

      auto next = f.same(schema, "query { accountsByPre(prefix: \"al\", first: 2, after: \"" +
                                     *cursor + "\") " + selection + " }");
      auto rest = at(next.packed, {"data", "accountsByPre", "edges"}).as_array();
      REQUIRE(rest != nullptr);
      // alfred, alice, alicia: one is left.
      CHECK(rest->size() == 1);
      CHECK(psio::to_ijson(at(next.packed, {"data", "accountsByPre", "pageInfo", "hasNextPage"})) ==
            "false");
   }
   SECTION("frozenAccounts")
   {
      auto asked =
          f.same(schema,
                 "query { frozenAccounts(first: 10) { edges { node { account authService } "
                 "cursor } pageInfo { hasPreviousPage hasNextPage startCursor endCursor } } }");
      auto edges = at(asked.packed, {"data", "frozenAccounts", "edges"}).as_array();
      REQUIRE(edges != nullptr);
      REQUIRE(edges->size() == 1);
      CHECK(psio::to_ijson(at((*edges)[0], {"node", "account"})) == "\"frozen\"");
   }
   SECTION("page arguments that cannot be combined are a field error")
   {
      // Not an abort (the request is answered, status 200) and not a
      // refusal of the query: the field is null and the error is in the
      // answer, with the words the text door gives.
      auto asked =
          f.same(schema,
                 "query { accountsByPre(prefix: \"al\", first: 1, last: 1) { edges { node { "
                 "accountNum } } } }");
      CHECK(at(asked.packed, {"data", "accountsByPre"}).is_null());
      auto errors = errorsOf(asked.packed);
      REQUIRE(errors.size() == 1);
      CHECK(errors[0].find("cannot both be given") != std::string::npos);
   }
}

// Fails when the schema is tagged with something other than the hash of the
// code that publishes it, when an address that names the code is not kept
// (or one that names other code is), when a client that has the schema is
// sent it again, or when a page of another origin cannot read the answer.
TEST_CASE("accounts' pql schema is cached by the hash of its code")
{
   Fixture f;
   auto    code = f.t.kvGet<CodeRow>(CodeRow::db, codeKey(RAccounts::service));
   REQUIRE(code.has_value());
   const auto hash = lowerHex(code->codeHash);
   const auto tag  = "\"" + hash + "\"";

   auto plain = f.getSchema();
   CHECK(plain.status == HttpStatus::ok);
   CHECK(plain.contentType == "application/octet-stream");
   CHECK(!plain.body.empty());
   CHECK(header(plain, "ETag") == tag);
   CHECK(header(plain, "Cache-Control") == "no-cache");
   CHECK(header(plain, "Access-Control-Expose-Headers") == "ETag");
   CHECK(header(plain, "Access-Control-Allow-Origin") == "*");
   CHECK(plain.getHeader("Access-Control-Allow-Methods").has_value());
   CHECK(plain.getHeader("Access-Control-Allow-Headers").has_value());

   SECTION("an address that names the code is kept")
   {
      for (const auto& target :
           {"/pql-schema?v=" + hash, "/pql-schema?v=" + upper(hash), "/pql-schema?x=1&v=" + hash})
      {
         INFO(target);
         auto named = f.getSchema(target);
         CHECK(named.status == HttpStatus::ok);
         CHECK(header(named, "Cache-Control") == "max-age=31536000, immutable");
         CHECK(header(named, "ETag") == tag);
         CHECK(named.body == plain.body);
      }
   }
   SECTION("an address that names other code is not")
   {
      for (const auto& target : {"/pql-schema?v=" + std::string(64, '0'),
                                 std::string{"/pql-schema?v="}, "/pql-schema?w=" + hash})
      {
         INFO(target);
         auto other = f.getSchema(target);
         CHECK(other.status == HttpStatus::ok);
         CHECK(header(other, "Cache-Control") == "no-cache");
         CHECK(other.body == plain.body);
      }
   }
   SECTION("a client that has the schema is not sent it again")
   {
      for (const auto& asked : {tag, "W/" + tag, "\"other\", W/" + tag, std::string{"*"}})
      {
         INFO(asked);
         auto reply = f.getSchema("/pql-schema", {HttpHeader{"If-None-Match", asked}});
         CHECK(reply.status == HttpStatus::notModified);
         CHECK(reply.body.empty());
         CHECK(header(reply, "ETag") == tag);
         CHECK(header(reply, "Access-Control-Allow-Origin") == "*");
      }
   }
   SECTION("a client that has another schema is sent this one")
   {
      auto reply = f.getSchema("/pql-schema", {HttpHeader{"If-None-Match", "\"other\""}});
      CHECK(reply.status == HttpStatus::ok);
      CHECK(reply.body == plain.body);
   }
   SECTION("the answer to a query can be read from another origin")
   {
      auto                schema = f.schema();
      pql::compiled_query compiled;
      f.pqlAnswer(schema, "query { accountNames(accountNames: [\"alice\"]) }", compiled);
      auto body  = compiled.request();
      auto reply = f.t.post(Accounts::service, "/pql", OctetBody{std::move(*body)});
      CHECK(header(reply, "Access-Control-Allow-Origin") == "*");
   }
}

// accounts+1 runs with the default 8 KiB stack (its CMakeLists sets none),
// and the pql engine nests about two frames for each selection level and
// builds the schema anew for each request for it. Fails when the widest and
// deepest query accounts has (every member of every type under a 100 row
// page of every account), or the schema, is not answered: a service that
// runs out of stack traps, and the request is not answered with status 200.
// (The stack is not raised here: if this fails, that is the finding.)
TEST_CASE("accounts answers its deepest pql query and its schema within its stack")
{
   Fixture f;
   auto    schema = f.schema();

   pql::compiled_query compiled;
   auto                answer = f.pqlAnswer(
       schema,
       std::string{"query { accountsByPre(prefix: \"\", first: 100) { edges { node { "} +
           accountFields +
           " } cursor } pageInfo { hasPreviousPage hasNextPage startCursor endCursor } } }",
       compiled);
   // 0: data and field errors (1: refused, 2: compiled for other fields).
   REQUIRE(!answer.empty());
   CHECK(answer[0] == 0);
   const auto handlers = psibase::psibase_types();
   auto       json     = pql::read_answer(schema, compiled, answer,
                                          pql::read_options{.handlers = &handlers, .plain = true});
   REQUIRE(json.has_value());
   INFO(*json);
   auto response = parse(*json);
   CHECK(errorsOf(response).empty());
   auto edges = at(response, {"data", "accountsByPre", "edges"}).as_array();
   REQUIRE(edges != nullptr);
   // The five of the fixture and the chain's own.
   CHECK(edges->size() >= 5);
}

// THE SCHEMA FILE. A reader's queries are prepared against it at build
// time. Fails when the file is not, byte for byte, what the service
// publishes at `GET /pql-schema`: a member added, renamed or retyped in the
// query object without the file. A run with PSIO_WRITE_FIXTURES=1 writes
// the file and fails.
TEST_CASE("accounts' schema file is the schema the query service publishes")
{
   Fixture f;
   auto    reply = f.getSchema();
   REQUIRE(reply.status == HttpStatus::ok);
   REQUIRE(pql::read_schema(reply.body).has_value());

   if (writing())
   {
      writeFile(schemaPath, reply.body);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << schemaPath << "; run again without it to compare");
   }
   auto file = readFile(schemaPath);
   INFO(schemaPath << " is made by a run of this test with PSIO_WRITE_FIXTURES=1");
   REQUIRE(file.has_value());
   CHECK(hex(*file) == hex(reply.body));
}

// THE VECTOR FILE. Its one query asks the auth service of three names, the
// one in the middle no account's. The query is compiled against the
// published schema and POSTed, and the request's and the answer's bytes are
// the file's. Fails when the compiled query or the answer changes by one
// byte (a member moved, a type widened, a name that is no account's
// answered otherwise than by nothing), when the answer does not say what
// the chain says of the three names, when the file's query is another text,
// or when the file has no bytes. A run with PSIO_WRITE_FIXTURES=1 writes
// the bytes into the file and fails.
//
// THE CASE HAS A SECOND PAIR, `prepared`: the same selection in a text that
// names no account, the names its variable `$accountNames`. A reader that
// prepares its query once, when it is built, is held to this pair's request
// and not to the first's, which has the names written into the query. The
// query is prepared here, its values are the pair's `values`, and it is
// asked of the same chain after the first. The second pair fails for what
// the first fails for, and also when its text is another text, when its
// values are not the three names of the first query in their order, when
// the compiled query has not exactly one parameter, when its answer is not
// the first pair's answer byte for byte, or when the case has no `prepared`.
TEST_CASE("accounts answers the query of accounts-pql.json byte for byte")
{
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);
   REQUIRE(file.cases.size() == 1);
   auto& c = file.cases[0];
   INFO(c.name);
   // The text is written by hand, here and in the file: the same text.
   REQUIRE(c.query == vectorQuery);

   Fixture f;
   // Another auth service than alice's, so that the order of the answer
   // shows in it.
   const AccountNumber bob = f.t.addAccount("bob");
   REQUIRE(f.t.from(bob).to<AuthDelegate>().setOwner(f.alice).succeeded());
   REQUIRE(f.t.from(bob).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   const AccountNumber nobody = AccountNumber{"nobody"};
   auto                schema = f.schema();

   // What the chain says of the three names, read from the service itself.
   auto authOf = [&](AccountNumber name)
   {
      auto row = f.t.from(f.asker).to<Accounts>().getAccount(name);
      REQUIRE(row.succeeded());
      auto found = row.returnVal();
      return found ? std::optional{found->authService} : std::nullopt;
   };
   const auto alices = authOf(f.alice);
   const auto bobs   = authOf(bob);
   REQUIRE(alices.has_value());
   REQUIRE(bobs.has_value());
   REQUIRE(!authOf(nobody).has_value());
   REQUIRE(*alices != *bobs);

   pql::compiled_query compiled;
   auto                answer = f.pqlAnswer(schema, c.query, compiled);
   auto                request = compiled.request();
   REQUIRE(request.has_value());
   // 0: data and field errors (1: refused, 2: compiled for other fields).
   REQUIRE(!answer.empty());
   REQUIRE(answer[0] == 0);

   // The answer says what the chain says (whatever the bytes of the file
   // are, and before any are written into it).
   const auto handlers = psibase::psibase_types();
   auto       json     = pql::read_answer(schema, compiled, answer,
                                          pql::read_options{.handlers = &handlers, .plain = true});
   REQUIRE(json.has_value());
   INFO(*json);
   auto response = parse(*json);
   CHECK(errorsOf(response).empty());
   auto list = at(response, {"data", "getAccounts"}).as_array();
   REQUIRE(list != nullptr);
   REQUIRE(list->size() == 3);
   REQUIRE(!(*list)[0].is_null());
   CHECK(psio::to_ijson(at((*list)[0], {"authService"})) == "\"" + alices->str() + "\"");
   CHECK((*list)[1].is_null());
   REQUIRE(!(*list)[2].is_null());
   CHECK(psio::to_ijson(at((*list)[2], {"authService"})) == "\"" + bobs->str() + "\"");

   // THE SECOND PAIR, asked of the same rows.
   {
      INFO("the case has no `prepared`: its `query` and `values` are written by hand, and its "
           "bytes are made by a run of this test with PSIO_WRITE_FIXTURES=1");
      REQUIRE(c.prepared.has_value());
   }
   auto& prepared = *c.prepared;
   // The text and the names are written by hand, here and in the file.
   REQUIRE(prepared.query == preparedQuery);
   REQUIRE(prepared.values.accountNames ==
           std::vector<std::string>{f.alice.str(), nobody.str(), bob.str()});
   pql::compiled_query preparedCompiled;
   auto                preparedRequest =
       f.preparedRequest(schema, prepared.query,
                         "{\"accountNames\":" + psio::to_ijson(prepared.values.accountNames) + "}",
                         preparedCompiled);
   // The names are the query's one parameter.
   REQUIRE(preparedCompiled.parameters.size() == 1);
   auto preparedReply = f.t.post(Accounts::service, "/pql", OctetBody{preparedRequest});
   REQUIRE(preparedReply.status == HttpStatus::ok);
   const auto& preparedAnswer = preparedReply.body;
   REQUIRE(!preparedAnswer.empty());
   REQUIRE(preparedAnswer[0] == 0);
   // The same selection of the same rows: the same answer, to the byte.
   REQUIRE(hex(preparedAnswer) == hex(answer));

   if (writing())
   {
      c.request        = hex(*request);
      c.answer         = hex(answer);
      prepared.request = hex(preparedRequest);
      prepared.answer  = hex(preparedAnswer);
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
   INFO("the file has no bytes for its query: they are made by a run of this test with "
        "PSIO_WRITE_FIXTURES=1");
   REQUIRE(c.request.has_value());
   REQUIRE(c.answer.has_value());
   CHECK(hex(*request) == *c.request);
   CHECK(hex(answer) == *c.answer);
   REQUIRE(prepared.request.has_value());
   REQUIRE(prepared.answer.has_value());
   CHECK(hex(preparedRequest) == *prepared.request);
   CHECK(hex(preparedAnswer) == *prepared.answer);
   // The two pairs of the file ask the same thing: one answer.
   REQUIRE(*prepared.answer == *c.answer);
}
