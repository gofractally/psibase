// The auth-delg query service (`auth-delg+1`) answers pql in front of its
// GraphQL text (gofractally/psibase#3695): `psibase::servePql` with the same
// reflected root `serveGraphQL` has. A service that publishes a pql schema
// has its `/graphql` text compiled by the node from then on (HttpServer,
// "the virtual /graphql"), so what a page sends as text today goes that
// road. Each case names the fault it fails for.
//
// The service's OWN text door is asked by calling `serveSys` in a
// transaction: an HTTP answer would be the node's compile of the text, not
// the text engine's.
//
// TWO FILES ARE HELD TO WHAT THE RUNNING SERVICE ANSWERS, so that every
// reader is held to one file and not to its own reading:
//   ../../schema.bin            the schema a reader's queries are prepared
//                               against at build time
//   ../vectors/owner-pql.json   the packed request and answer of each text
//                               that is sent to this service today, by a
//                               page, the terminal client or a walk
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
#include <psibase/schema.hpp>
#include <psio/graphql/pql_client.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/RAuthDelegate.hpp>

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

#ifndef AUTHDELEGATE_TEST_DIR
#error "AUTHDELEGATE_TEST_DIR: the directory of this test's CMakeLists.txt, in the source tree"
#endif

namespace
{
   namespace pql = psio::graphql::pql;

   // ---- the two files held to the running service -----------------------

   // One text of vectors/owner-pql.json.
   struct FileCase
   {
      std::string name;
      // Which of the five shapes the text has (`textOf`, below): "a" to "e"
      std::string shape;
      // The names the text asks for, in its order
      std::vector<AccountNumber> accounts;
      // The text exactly as it is sent. Written by hand, and it is what
      // `textOf` makes of `shape` and `accounts`: the test fails where the
      // two differ.
      std::string query;
      // The compiled query as it is POSTed to `/pql`, and the whole body of
      // the reply: lower-case hex. Written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand. Nothing: the case has not
      // been written yet, and the test fails for it.
      std::optional<std::string> request;
      std::optional<std::string> answer;
   };
   PSIO_REFLECT(FileCase, name, shape, accounts, query, request, answer)

   struct File
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<FileCase>    cases;
   };
   PSIO_REFLECT(File, about, rule, cases)

   const std::string vectorPath = std::string{AUTHDELEGATE_TEST_DIR} + "/vectors/owner-pql.json";
   const std::string schemaPath = std::string{AUTHDELEGATE_TEST_DIR} + "/../schema.bin";

   // THE FIVE SHAPES that are sent to this service today, spelled as they
   // are sent, the word `query` present or absent as the sender writes it:
   //   a  { owner(account: "A") { owner } ownerAuth(account: "A") }
   //   b  { o0: owner(account: "A0") { owner } a0: ownerAuth(account: "A0") o1: ... a1: ... }
   //   c  query { owner(account: "A") { owner } }
   //   d  query { a0: owner(account: "A0") { owner } a1: owner(account: "A1") { owner } ... }
   //   e  { owner(account: "A") { owner } }
   // `a`, `c` and `e` ask for one account; `b` and `d` for any number.
   struct Shape
   {
      bool        word;     // the text begins with the word `query`
      bool        aliased;  // each field is asked under a name with a number
      bool        auth;     // `ownerAuth` is asked beside `owner`
      const char* ownerAlias;
      const char* authAlias;
   };

   std::optional<Shape> shapeOf(std::string_view name)
   {
      if (name == "a")
         return Shape{false, false, true, "", ""};
      if (name == "b")
         return Shape{false, true, true, "o", "a"};
      if (name == "c")
         return Shape{true, false, false, "", ""};
      if (name == "d")
         return Shape{true, true, false, "a", ""};
      if (name == "e")
         return Shape{false, false, false, "", ""};
      return std::nullopt;
   }

   // The name `owner` (or `ownerAuth`) of the account at `i` is answered
   // under.
   std::string ownerKey(const Shape& shape, std::size_t i)
   {
      return shape.aliased ? shape.ownerAlias + std::to_string(i) : std::string{"owner"};
   }
   std::string authKey(const Shape& shape, std::size_t i)
   {
      return shape.aliased ? shape.authAlias + std::to_string(i) : std::string{"ownerAuth"};
   }

   std::string textOf(const Shape& shape, const std::vector<AccountNumber>& accounts)
   {
      std::string out = shape.word ? "query {" : "{";
      for (std::size_t i = 0; i < accounts.size(); ++i)
      {
         const auto arg = "(account: \"" + accounts[i].str() + "\")";
         out += ' ';
         if (shape.aliased)
            out += ownerKey(shape, i) + ": ";
         out += "owner" + arg + " { owner }";
         if (shape.auth)
         {
            out += ' ';
            if (shape.aliased)
               out += authKey(shape, i) + ": ";
            out += "ownerAuth" + arg;
         }
      }
      return out + " }";
   }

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


   // `name(arg,arg)` of the field `name` of an object type; `<no field>`
   // where the type publishes none by that name.
   std::string fieldOf(const pql::object_type& type, std::string_view name)
   {
      for (const auto& slot : type.slots)
      {
         if (!slot || slot->name != name)
            continue;
         std::string out = slot->name;
         if (!slot->args.empty())
         {
            out += '(';
            for (std::size_t i = 0; i < slot->args.size(); ++i)
               out += (i ? "," : "") + slot->args[i].name;
            out += ')';
         }
         return out;
      }
      return "<no field>";
   }

   // The names of an object type's fields, in slot order; a slot with no
   // field is `<hidden>`.
   std::string namesOf(const pql::object_type& type)
   {
      std::string out;
      for (const auto& slot : type.slots)
      {
         if (!out.empty())
            out += ' ';
         out += slot ? slot->name : std::string{"<hidden>"};
      }
      return out;
   }

   struct Asked
   {
      psio::json_value own;     // the service's own text door
      psio::json_value node;    // `/graphql` over HTTP: the node compiles and asks `/pql`
      psio::json_value packed;  // compiled here, POSTed to `/pql`, read here
   };

   struct Fixture
   {
      DefaultTestChain t;
      // Pushes the transactions that ask the text door.
      AccountNumber asker = t.addAccount("asker");
      // alice is owned under auth-delg, and her owner is bob; bob's auth
      // service is not auth-delg: he has a key of his own (auth-sig) and no
      // owner; carol's owner is alice, an account that is itself owned;
      // `nobody` is no account's name.
      AccountNumber alice  = t.addAccount("alice");
      AccountNumber bob    = t.addAccount("bob");
      AccountNumber carol  = t.addAccount("carol");
      AccountNumber nobody = AccountNumber{"nobody"};

      Fixture()
      {
         t.setAuth<AuthSig::AuthSig>(
             bob, AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(
                      "-----BEGIN PUBLIC KEY-----\n"
                      "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                      "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                      "-----END PUBLIC KEY-----\n")});
         REQUIRE(t.from(alice).to<AuthDelegate>().setOwner(bob).succeeded());
         REQUIRE(t.from(alice).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
         REQUIRE(t.from(carol).to<AuthDelegate>().setOwner(alice).succeeded());
         REQUIRE(t.from(carol).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
      }

      // What the chain says: the owner the service keeps of an account, and
      // an account's auth service as accounts has it.
      std::optional<AccountNumber> ownerOf(AccountNumber account)
      {
         auto asked = t.from(asker).to<AuthDelegate>().getOwner(account);
         REQUIRE(asked.succeeded());
         return asked.returnVal();
      }
      AccountNumber authOf(AccountNumber account)
      {
         auto asked = t.from(asker).to<Accounts>().getAuthOf(account);
         REQUIRE(asked.succeeded());
         return asked.returnVal();
      }

      // The rows every case stands on, read from the chain and not from
      // the query service.
      void rowsAreAsSaid()
      {
         REQUIRE(ownerOf(alice) == std::optional{bob});
         REQUIRE(!ownerOf(bob).has_value());
         REQUIRE(ownerOf(carol) == std::optional{alice});
         REQUIRE(!ownerOf(nobody).has_value());
         REQUIRE(authOf(alice) == AuthDelegate::service);
         REQUIRE(authOf(bob) == AuthSig::AuthSig::service);
         REQUIRE(authOf(carol) == AuthDelegate::service);
      }

      // `data` of an answer to a text of `shape` for `accounts` says what
      // the chain says of each of them, under the name the shape asks it
      // under.
      void saysWhatTheChainSays(const psio::json_value&           data,
                                const Shape&                      shape,
                                const std::vector<AccountNumber>& accounts)
      {
         for (std::size_t i = 0; i < accounts.size(); ++i)
         {
            INFO("account " << i << ", " << accounts[i].str());
            auto        kept  = ownerOf(accounts[i]);
            const auto& owner = at(data, {ownerKey(shape, i)});
            CHECK(owner.is_null() == !kept.has_value());
            if (kept && !owner.is_null())
               CHECK(psio::to_ijson(at(owner, {"owner"})) == "\"" + kept->str() + "\"");
            if (!shape.auth)
               continue;
            const auto& auth = at(data, {authKey(shape, i)});
            CHECK(auth.is_null() == !kept.has_value());
            if (kept && !auth.is_null())
               CHECK(psio::to_ijson(auth) == "\"" + authOf(*kept).str() + "\"");
         }
      }

      HttpReply getSchema(std::string_view        target  = "/pql-schema",
                          std::vector<HttpHeader> headers = {})
      {
         return t.http(
             HttpRequestBuilder{}.get(AuthDelegate::service, target, std::move(headers)));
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
         HttpRequest request{.host        = "auth-delg.psibase.io",
                             .method      = "POST",
                             .target      = "/graphql",
                             .contentType = "application/graphql",
                             .body        = {query.begin(), query.end()}};
         auto        result = t.from(asker).to<RAuthDelegate>().serveSys(request);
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
         auto reply = t.post(AuthDelegate::service, "/graphql", GraphQLBody{query});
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
         auto reply = t.post(AuthDelegate::service, "/pql", OctetBody{std::move(*body)});
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         return std::move(reply.body);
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
// schema, with no compile error. Fails when a root field auth-delg has under
// GraphQL (owned, owner, mayAct, ownerAuth), one of its arguments, or a
// member of the row it returns is not in the schema `GET /pql-schema`
// publishes.
TEST_CASE("auth-delg publishes every GraphQL field in its pql schema")
{
   Fixture f;
   auto    schema = f.schema();
   REQUIRE(schema.query < schema.objects.size());
   const auto& root = schema.objects[schema.query];
   CHECK(namesOf(root) == "owned owner mayAct ownerAuth");
   CHECK(fieldOf(root, "owner") == "owner(account)");
   CHECK(fieldOf(root, "mayAct") == "mayAct(role,person)");
   CHECK(fieldOf(root, "ownerAuth") == "ownerAuth(account)");
   // `owned` is a list read by pages: the account, then the page's
   // arguments.
   CHECK(fieldOf(root, "owned").starts_with("owned(account,"));

   auto row = std::ranges::find_if(schema.objects,
                                   [](const auto& o) { return o.name == "AuthDelegateRecord"; });
   REQUIRE(row != schema.objects.end());
   CHECK(namesOf(*row) == "account owner");
}

// The file's cases, read and held to the five shapes: each text is what
// `textOf` makes of the case's shape and names, and the rows a reader needs
// are among the names of the two wide cases.
std::vector<FileCase> casesOfTheFile(File& file)
{
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   file = psio::from_ijson<File>(*bytes);
   // One case for each shape, in their order.
   REQUIRE(file.cases.size() == 5);
   const char* const      shapes[] = {"a", "b", "c", "d", "e"};
   const std::size_t      widths[] = {1, 25, 1, 64, 1};
   const AccountNumber    needed[] = {AccountNumber{"alice"}, AccountNumber{"bob"},
                                      AccountNumber{"carol"}, AccountNumber{"nobody"}};
   for (std::size_t i = 0; i < file.cases.size(); ++i)
   {
      const auto& c = file.cases[i];
      INFO(c.name);
      REQUIRE(c.shape == shapes[i]);
      // 25 pairs: what the widest page sends; 64 accounts: what the widest
      // reader of owners alone sends.
      REQUIRE(c.accounts.size() == widths[i]);
      auto shape = shapeOf(c.shape);
      REQUIRE(shape.has_value());
      // The text is written by hand in the file; it is the shape's text.
      REQUIRE(c.query == textOf(*shape, c.accounts));
      if (c.accounts.size() > 1)
         for (auto name : needed)
            REQUIRE(std::ranges::find(c.accounts, name) != c.accounts.end());
   }
   return file.cases;
}

// THE TEXTS THAT ARE SENT TODAY (the five of owner-pql.json), each asked at
// the three doors. Fails when the pql engine answers a field with other
// data than the text engine does for the same root on the same rows (an
// alias dropped or answered under the field's own name, a null object
// answered as an object or the other way, an optional account written in
// another form), when the node's compile of the text answers otherwise than
// the service's own text door, when a text of 50 or of 64 root fields is
// refused at a door, or when the answer does not say what the chain says of
// the accounts.
TEST_CASE("auth-delg answers a compiled query as it answers the text")
{
   File file;
   auto cases = casesOfTheFile(file);

   Fixture f;
   f.rowsAreAsSaid();
   auto schema = f.schema();

   for (const auto& c : cases)
   {
      INFO(c.name);
      auto shape = *shapeOf(c.shape);
      auto asked = f.same(schema, c.query);
      CHECK(errorsOf(asked.packed).empty());
      const auto& data = at(asked.packed, {"data"});
      f.saysWhatTheChainSays(data, shape, c.accounts);
      if (shape.aliased)
      {
         // Under the aliases and under no other name.
         CHECK(data.find("owner") == nullptr);
         CHECK(data.find("ownerAuth") == nullptr);
      }
   }
}

// `owned`, a list read by pages. Fails for what the case above fails for,
// on a page of the accounts an account owns.
TEST_CASE("auth-delg answers a page of owned compiled as it answers the text")
{
   Fixture f;
   f.rowsAreAsSaid();
   auto schema = f.schema();
   auto asked  = f.same(schema, "{ owned(account: \"bob\", first: 10) { edges { node { account "
                                "owner } } pageInfo { hasNextPage } } }");
   CHECK(errorsOf(asked.packed).empty());
   auto edges = at(asked.packed, {"data", "owned", "edges"}).as_array();
   REQUIRE(edges != nullptr);
   // bob owns alice and nothing else.
   REQUIRE(edges->size() == 1);
   CHECK(psio::to_ijson(at((*edges)[0], {"node", "account"})) == "\"alice\"");
   CHECK(psio::to_ijson(at((*edges)[0], {"node", "owner"})) == "\"bob\"");
   CHECK(psio::to_ijson(at(asked.packed, {"data", "owned", "pageInfo", "hasNextPage"})) ==
         "false");
}

// THE SCHEMA FILE. A reader's queries are prepared against it at build
// time. Fails when the file is not, byte for byte, what the service
// publishes at `GET /pql-schema`: a member added, renamed or retyped in the
// query object without the file. A run with PSIO_WRITE_FIXTURES=1 writes
// the file and fails.
TEST_CASE("auth-delg's schema file is the schema the query service publishes")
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

// THE VECTOR FILE. Each of its five texts is compiled against the
// published schema, exactly as it stands in the file, and POSTed; the
// request's and the answer's bytes are the file's. Another compiler of the
// same text is held to these request bytes. Fails when a compiled query or
// an answer changes by one byte (a member moved, a type widened, an account
// with no owner answered otherwise than by nothing), when an answer does
// not say what the chain says of the case's names, when a text is not its
// shape's, or when the file has no bytes for a case. A run with
// PSIO_WRITE_FIXTURES=1 writes the bytes into the file and fails.
TEST_CASE("auth-delg answers the texts of owner-pql.json byte for byte")
{
   File file;
   casesOfTheFile(file);

   Fixture f;
   f.rowsAreAsSaid();
   auto schema = f.schema();

   for (auto& c : file.cases)
   {
      INFO(c.name);
      pql::compiled_query compiled;
      auto                answer  = f.pqlAnswer(schema, c.query, compiled);
      auto                request = compiled.request();
      REQUIRE(request.has_value());
      // 0: data and field errors (1: refused, 2: compiled for other fields).
      REQUIRE(!answer.empty());
      REQUIRE(answer[0] == 0);

      // The answer says what the chain says (whatever the bytes of the
      // file are, and before any are written into it).
      const auto handlers = psibase::psibase_types();
      auto       json     = pql::read_answer(
          schema, compiled, answer, pql::read_options{.handlers = &handlers, .plain = true});
      REQUIRE(json.has_value());
      INFO(*json);
      auto response = parse(*json);
      CHECK(errorsOf(response).empty());
      f.saysWhatTheChainSays(at(response, {"data"}), *shapeOf(c.shape), c.accounts);

      if (writing())
      {
         c.request = hex(*request);
         c.answer  = hex(answer);
      }
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.request.has_value());
         REQUIRE(c.answer.has_value());
         CHECK(hex(*request) == *c.request);
         CHECK(hex(answer) == *c.answer);
      }
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << "; run again without it to compare");
   }
}
