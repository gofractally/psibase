// A sub-account is found and answered by its primary's name and its number
// (gofractally/psibase#3612).
//
// The row of a sub-account holds its own name, the label its primary gave
// it (0 while it has none), and not its primary's name: that is in the
// primary's row. Every C++ reader of a row takes the name from there, by
// one function (services/system/Accounts.hpp, numberedName).
//
// FAULT: the readers took the row's own `fullName` for the primary's name,
// so the account `bob+2` was `+2`, and `pit+2` once bob named it `pit`:
// THE TEXT OF ANOTHER ACCOUNT, the sub-account 2 of `pit`, and one the
// primary chooses. The accounts query found no sub-account by its name,
// answered that other text for one it was asked by number, and ended a
// page of names at the first sub-account (`invalid account name index`); a
// host told a signed-in sub-account of a long name that it was `+7`, or
// whichever account's sub-account 7 its primary named it after.
//
// THE TEXT BEFORE `+N` IS THE PRIMARY'S NAME, FROM THE PRIMARY'S ROW,
// ALWAYS: the cases below name a sub-account after another account that
// exists and has a sub-account of the same number, and hold every reader
// to `<primary>+N` all the same.
//
// The chain is the default one: it runs the build of accounts that is
// packed, which writes such rows. Each case names what it fails for.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/fileUtil.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>

#include <charconv>
#include <cstdint>
#include <initializer_list>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <string_view>
#include <vector>

using namespace SystemService;
using namespace psibase;

namespace
{
   // The two actions of the service that its C++ class does not declare:
   // the C++ build of accounts has neither (Accounts.cpp says so at its
   // top), and the build that is packed has both.
   struct SubNames
   {
      static constexpr auto service = Accounts::service;

      void                         setSubName(AccountNumber child, std::string label) {}
      std::optional<AccountNumber> getSub(AccountNumber parent, std::string label) { return {}; }
   };
   PSIO_REFLECT(SubNames,
                method(setSubName, child, attr(label, utf8)),
                method(getSub, parent, attr(label, utf8)))

   std::string hexOf(std::span<const char> bytes)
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

   // A number as the vector file writes it: every digit, the most
   // significant first.
   std::string hex64(std::uint64_t value)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out(16, '0');
      for (std::size_t at = out.size(); at-- > 0; value >>= 4)
         out[at] = digits[static_cast<unsigned>(value & 0xf)];
      return out;
   }
   std::string hex128(unsigned __int128 value)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out(32, '0');
      for (std::size_t at = out.size(); at-- > 0; value >>= 4)
         out[at] = digits[static_cast<unsigned>(value & 0xf)];
      return out;
   }

   psio::json_value parse(std::span<const char> text)
   {
      return psio::from_ijson<psio::json_value>(text);
   }

   // The member at `path` of a value; the test ends where there is none.
   const psio::json_value& at(const psio::json_value&                 value,
                              std::initializer_list<std::string_view> path)
   {
      const psio::json_value* found = &value;
      for (auto key : path)
      {
         INFO("member " << key << " of " << psio::to_ijson(value));
         found = found->find(key);
         REQUIRE(found != nullptr);
      }
      return *found;
   }

   std::string textAt(const psio::json_value& value, std::string_view member)
   {
      auto text = at(value, {member}).as_string();
      REQUIRE(text != nullptr);
      return *text;
   }

   std::string quoted(std::string_view text)
   {
      return "\"" + std::string{text} + "\"";
   }

   // What the accounts query answers to `query`, asked as a page asks it:
   // `/graphql` at the host of accounts. The test ends where the request
   // is not answered (a query that aborts is not).
   psio::json_value ask(DefaultTestChain& t, const std::string& query)
   {
      auto        reply = t.post(Accounts::service, "/graphql", GraphQLBody{query});
      std::string body{reply.body.begin(), reply.body.end()};
      INFO(query << ": " << static_cast<int>(reply.status) << " " << body);
      REQUIRE(reply.status == HttpStatus::ok);
      auto answer = parse(std::span<const char>{body.data(), body.size()});
      auto errors = answer.find("errors");
      REQUIRE((errors == nullptr || errors->is_null()));
      return answer;
   }

   // `field` of the answer to a query of one field, as JSON text
   std::string answered(DefaultTestChain& t, std::string_view field, const std::string& query)
   {
      return psio::to_ijson(at(ask(t, query), {"data", field}));
   }

   // An object of an answer as the texts of these members, with a space
   // between two; `null` for a null
   std::string membersOf(const psio::json_value&                 object,
                         std::initializer_list<std::string_view> members)
   {
      if (object.is_null())
         return "null";
      std::string out;
      for (auto member : members)
         out += (out.empty() ? "" : " ") + textAt(object, member);
      return out;
   }

   AccountNumber makeSub(DefaultTestChain& t,
                         AccountNumber     primary,
                         std::uint8_t      number,
                         AccountNumber     authService = AuthAny::service)
   {
      const AccountNumber child{primary, number};
      REQUIRE(t.from(primary)
                  .to<Accounts>()
                  .newAccount(child, authService, NewAccountMode::requireNew)
                  .succeeded());
      return child;
   }

   void nameSub(DefaultTestChain& t, AccountNumber child, const std::string& label)
   {
      INFO("setSubName(" << child.str() << ", " << label << ")");
      REQUIRE(t.from(child.base()).to<SubNames>().setSubName(child, label).succeeded());
   }

   // A name short enough to be its number, and one that is kept as a hash
   const char* const shortName = "qsuba";
   const char* const longName  = "qsubbbbbbbbbbbbbbbbbbbbb";
   // Another account, after which sub-accounts of the two are named
   const char* const otherName = "qsubd";
}  // namespace

// THE RULE, HELD TO THE CASES THE RUST WRAPPER IS HELD TO
// (doc/consensus/vectors/sub-accounts.json, `labels`; the Rust test is
// `a_sub_accounts_label_is_as_the_vectors_say`). Each call of `setSubName`
// that the file says is taken is made on the chain; then the two rows are
// read, and `numberedName` and the accounts query are held to the member
// `numbered`. (All on one chain, each case after the one before: the label
// a case says the sub-account had is given first, by the same action. The
// byte `state` of a case is not set: no reader of a name reads it.)
//
// Fails where `numberedName` gives another text than the file states for a
// sub-account's row and its primary's (the row's own name read as the
// primary's: `pit+2`), where the query does not find the sub-account by
// that text, and where it answers another text for the sub-account's
// number.
TEST_CASE("accounts: a sub-account's name is as the vectors say, and the query answers by it")
{
   auto bytes = readWholeFile("sub-accounts.json");
   auto file  = parse(std::span<const char>{bytes.data(), bytes.size()});

   // The two actions as this test packs them are the ones the file states
   {
      const AccountNumber  bob{"bob"};
      const AccountNumber  child{bob, std::uint8_t{2}};
      transactor<SubNames> pack{bob, Accounts::service};
      auto                 calls = at(file, {"calls"}).as_array();
      REQUIRE(calls != nullptr);
      auto stated = [&](std::string_view action)
      {
         for (const auto& call : *calls)
            if (textAt(call, "action") == action)
               return textAt(call, "method") + " " + textAt(call, "arguments");
         return std::string{"<not in the file>"};
      };
      auto packed = [](const Action& action)
      { return hex64(action.method.value) + " " + hexOf(action.rawData); };
      CHECK(packed(pack.setSubName(child, "pit")) == stated("setSubName"));
      CHECK(packed(pack.getSub(bob, "pit")) == stated("getSub"));
   }

   DefaultTestChain        t;
   auto                    asker = t.addAccount("asker");
   std::set<std::uint64_t> made;
   auto                    cases = at(file, {"labels"}).as_array();
   REQUIRE(cases != nullptr);
   // Every primary account a case names is registered before the first
   // case: a label may be the name of another account that exists (N12)
   for (const auto& c : *cases)
   {
      const auto primaryName = textAt(c, "primary");
      if (made.insert(AccountNumber{primaryName}.value).second)
         (void)t.addAccount(primaryName.c_str());
   }
   int taken = 0;
   int after = 0;
   for (const auto& c : *cases)
   {
      if (c.find("refused"))
         continue;
      const auto id          = textAt(c, "case");
      const auto primaryName = textAt(c, "primary");
      const auto numbered    = textAt(c, "numbered");
      INFO("case " << id);

      std::uint64_t number = 0;
      {
         const auto hex   = textAt(c, "child");
         auto [end, fail] = std::from_chars(hex.data(), hex.data() + hex.size(), number, 16);
         REQUIRE((fail == std::errc{} && end == hex.data() + hex.size()));
      }
      const AccountNumber child{number};
      const AccountNumber primary{primaryName};
      REQUIRE(primary == child.base());
      REQUIRE(child.subaccount() != 0);

      REQUIRE(made.contains(primary.value));
      if (made.insert(child.value).second)
         makeSub(t, primary, child.subaccount());
      nameSub(t, child, textAt(c, "had"));
      nameSub(t, child, textAt(c, "label"));

      auto row        = t.from(asker).to<Accounts>().getAccount(child).returnVal();
      auto primaryRow = t.from(asker).to<Accounts>().getAccount(primary).returnVal();
      REQUIRE(row.has_value());
      REQUIRE(primaryRow.has_value());
      // The row is as the file says the service leaves it: the label, and
      // not the primary's name
      CHECK(hex128(row->fullName) == textAt(c, "fullName"));
      CHECK((primaryRow->fullName == packAccountName(primaryName)));

      // The rule
      CHECK(numberedName(*row, *primaryRow) == numbered);
      CHECK(numberedName(*primaryRow, *primaryRow) == primaryName);
      // (the text read back is the sub-account's number)
      CHECK(AccountNumber{numbered} == child);

      // The query: found by the text, and answered as the text
      CHECK(membersOf(at(ask(t, "query { getAccount(accountName: " + quoted(numbered) +
                                    ") { accountNum } }"),
                         {"data", "getAccount"}),
                      {"accountNum"}) == numbered);
      CHECK(answered(t, "accountNames",
                     "query { accountNames(accountNames: [" + quoted(numbered) + ", " +
                         quoted(primaryName) + "]) }") ==
            "[" + quoted(numbered) + "," + quoted(primaryName) + "]");

      // NO NAME OF THE SUB-ACCOUNT BEGINS WITH ITS LABEL. Where the label
      // is the name of another account of the chain, that account's
      // sub-account of the same number is made too: each of the two is
      // then found by its own primary's name, and answered as it.
      const auto          label = textAt(c, "label");
      const AccountNumber labelled{label};
      if (!label.empty() && labelled != primary && made.contains(labelled.value))
      {
         const std::string   others = label + "+" + std::to_string(child.subaccount());
         const AccountNumber other{labelled, child.subaccount()};
         REQUIRE(AccountNumber{others} == other);
         if (made.insert(other.value).second)
            makeSub(t, labelled, child.subaccount(), AuthNone::service);
         auto one = [&](const std::string& asked)
         {
            auto answer = ask(t, "query { getAccount(accountName: " + quoted(asked) +
                                     ") { accountNum authService } }");
            return membersOf(at(answer, {"data", "getAccount"}), {"accountNum", "authService"});
         };
         CHECK(one(numbered) == numbered + " auth-any");
         CHECK(one(others) == others + " auth-none");
         CHECK(answered(t, "accountNames",
                        "query { accountNames(accountNames: [" + quoted(numbered) + ", " +
                            quoted(others) + "]) }") ==
               "[" + quoted(numbered) + "," + quoted(others) + "]");
         ++after;
      }
      ++taken;
   }
   // The cases this test is known to run: the ones the file says are
   // taken (N01 to N08, N10, N11 and N12), and the one whose label is the
   // name of another account (N12)
   CHECK(taken == 11);
   CHECK(after == 1);
}

// Every answer of the accounts query that holds an account's name, for
// sub-accounts with a label and without, of a name that is its number and
// of one that is kept as a hash. The label is the name of another account
// (`qsubd`), which has a sub-account 1 of its own: `qsubd+1` is that
// account's and nobody else's.
//
// Fails where a sub-account is not found by `<primary>+N`; where it is
// found by anything else (its label before `+N`, its primary's name, `/`
// and its label); where a list, the held accounts, or the auth service of
// an account names it by another text, the other account's above all; and
// where a page of names by prefix is not answered, or leaves out or
// misplaces a sub-account.
TEST_CASE("accounts: the query finds and lists a sub-account by its primary's name and number")
{
   DefaultTestChain t;
   const auto       direct = t.addAccount(shortName);
   const auto       hashed = t.addAccount(longName);
   REQUIRE(!direct.isHashed());
   REQUIRE(hashed.isHashed());
   const std::string name{shortName};
   const std::string longer{longName};

   const auto named   = makeSub(t, direct, 1);
   const auto plain   = makeSub(t, direct, 2);
   const auto farther = makeSub(t, hashed, 255);
   // The other account, and its own sub-account 1 (under another auth
   // service, to tell the two rows apart)
   const auto        other = t.addAccount(otherName);
   const std::string others{otherName};
   makeSub(t, other, 1, AuthNone::service);
   nameSub(t, named, others);
   nameSub(t, farther, others);
   // An account whose auth service is the sub-account of the long name
   const AccountNumber ruled{"qsubc"};
   REQUIRE(t.from(Accounts::service)
               .to<Accounts>()
               .newAccount(ruled, farther, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(t.from(Accounts::service)
               .to<Accounts>()
               .freeze(std::vector{named, plain}, std::optional<std::string>{})
               .succeeded());

   // The account asked for as `<accountNum> <authService>`; `null`: none
   auto one = [&](const std::string& asked)
   {
      auto answer = ask(t, "query { getAccount(accountName: " + quoted(asked) +
                               ") { accountNum authService } }");
      return membersOf(at(answer, {"data", "getAccount"}), {"accountNum", "authService"});
   };
   auto found = [](const std::string& account, const std::string& authService)
   { return account + " " + authService; };

   // Found by the name of its number, with a label and without
   CHECK(one(name + "+1") == found(name + "+1", "auth-any"));
   CHECK(one(name + "+2") == found(name + "+2", "auth-any"));
   CHECK(one(longer + "+255") == found(longer + "+255", "auth-any"));
   // ... and by its number written out, which is answered as the name
   CHECK(one(farther.str()) == found(longer + "+255", "auth-any"));
   // By nothing else. Its label where the primary's name is finds the
   // other account's sub-account, where there is one, and nobody where
   // there is none. The text it is shown to a person by is no account's
   // number (accounts.getSub finds a sub-account by its label). And there
   // is nothing where there is no such sub-account.
   CHECK(one(others + "+1") == found(others + "+1", "auth-none"));
   CHECK(one(others + "+255") == "null");
   CHECK(one(name + "/" + others) == "null");
   CHECK(one(name + "+3") == "null");
   CHECK(one(longer + "+1") == "null");
   // The auth service of an account is named the same way
   CHECK(one("qsubc") == found("qsubc", longer + "+255"));

   {
      auto answer = ask(t, "query { getAccounts(accountNames: [" + quoted(name + "+1") + ", " +
                               quoted(name + "/" + others) + ", " + quoted(longer + "+255") +
                               ", " + quoted(others + "+1") + "]) { accountNum authService } }");
      auto list   = at(answer, {"data", "getAccounts"}).as_array();
      REQUIRE(list != nullptr);
      std::vector<std::string> listed;
      for (const auto& row : *list)
         listed.push_back(membersOf(row, {"accountNum", "authService"}));
      CHECK(listed == std::vector<std::string>{found(name + "+1", "auth-any"), "null",
                                               found(longer + "+255", "auth-any"),
                                               found(others + "+1", "auth-none")});
   }
   CHECK(answered(t, "accountNames",
                  "query { accountNames(accountNames: [" + quoted(name + "+1") + ", " +
                      quoted(name + "+2") + ", " + quoted(name + "+3") + ", " +
                      quoted(longer + "+255") + ", " + quoted(others + "+1") + "]) }") ==
         "[" + quoted(name + "+1") + "," + quoted(name + "+2") + ",null," +
             quoted(longer + "+255") + "," + quoted(others + "+1") + "]");

   // The names by prefix: a primary, its sub-accounts by number after it,
   // then the next name
   {
      auto answer = ask(t, "query { accountsByPre(prefix: \"qsub\", first: 10) { edges { node { "
                           "accountNum authService } } pageInfo { hasNextPage } } }");
      auto edges  = at(answer, {"data", "accountsByPre", "edges"}).as_array();
      REQUIRE(edges != nullptr);
      std::vector<std::string> listed;
      for (const auto& edge : *edges)
         listed.push_back(textAt(at(edge, {"node"}), "accountNum"));
      CHECK(listed == std::vector<std::string>{name, name + "+1", name + "+2", longer,
                                               longer + "+255", "qsubc", others, others + "+1"});
      CHECK(psio::to_ijson(at(answer, {"data", "accountsByPre", "pageInfo", "hasNextPage"})) ==
            "false");
      REQUIRE(edges->size() == 8);
      CHECK(textAt(at((*edges)[5], {"node"}), "authService") == longer + "+255");
   }

   // The accounts that are held
   {
      auto answer = ask(t, "query { frozenAccounts(first: 10) { edges { node { account "
                           "authService } } } }");
      auto edges  = at(answer, {"data", "frozenAccounts", "edges"}).as_array();
      REQUIRE(edges != nullptr);
      REQUIRE(edges->size() == 2);
      CHECK(membersOf(at((*edges)[0], {"node"}), {"account", "authService"}) ==
            name + "+1 auth-any");
      CHECK(membersOf(at((*edges)[1], {"node"}), {"account", "authService"}) ==
            name + "+2 auth-any");
   }
}

// AN APP'S VALIDATOR, AS THE SUPERVISOR'S HOST ASKS FOR IT
// (packages/user/Supervisor/ui/src/host/verifiers.ts, `validatorNow`): the
// app's sub-account 255, by the text of the query as that file writes it.
// There is a validator where the answer is an object; evidence that names
// the validator is refused where the host is told there is none.
//
// Fails where the query answers null for a validator that has a row (the
// host then lists no validator for any app), and where it answers an object
// for an app that has none.
TEST_CASE("accounts: an app's validator is found as the supervisor asks for it")
{
   DefaultTestChain t;
   const auto       direct = t.addAccount(shortName);
   const auto       hashed = t.addAccount(longName);
   const auto       bare   = t.addAccount(otherName);
   makeSub(t, direct, 255);
   makeSub(t, hashed, 255);
   // (a sub-account that is no validator is not taken for one)
   makeSub(t, bare, 254);

   // What the host reads of the answer: there is a validator where
   // `getAccount` is an object. `<authService>` for one, `null` for none.
   auto validator = [&](const std::string& app)
   {
      const std::string account = app + "+255";
      auto answer = ask(t, "query { getAccount(accountName: \"" + account +
                               "\") { authService } }");
      return membersOf(at(answer, {"data", "getAccount"}), {"authService"});
   };
   CHECK(validator(shortName) == "auth-any");
   CHECK(validator(longName) == "auth-any");
   CHECK(validator(otherName) == "null");
   CHECK(validator("qsube") == "null");
}

// WHO A SESSION IS, AS THE NODE'S HTTP SERVICE SAYS IT (`/common/whoami`,
// HttpServer.cpp, registeredName): the name of the account's number. For a
// number that is not made from a hash that is the number written out; for
// one that is, the name is asked of accounts, which reads the primary's
// row. The same function gives the text of the header that tells a route
// whose session a host has, and of every host the service builds.
//
// Fails where a signed-in sub-account of a long name is told another text
// than its primary's name and its number: `+7` before it has a label, and
// once its primary names it after another account (`qsuba`), the name of
// THAT account's sub-account 7, which exists and signs in here too. And
// where the request is not answered.
TEST_CASE("http-server: a signed-in sub-account of a long name is told the name of its number")
{
   DefaultTestChain t;
   const auto       direct = t.addAccount(shortName);
   const auto       hashed = t.addAccount(longName);
   REQUIRE(!direct.isHashed());
   REQUIRE(hashed.isHashed());
   const std::string name{shortName};
   const std::string longer{longName};

   auto whoami = [&](AccountNumber user)
   {
      const std::string token = t.login(user, Accounts::service);
      auto              reply = t.get(Accounts::service, "/common/whoami", token);
      std::string       body{reply.body.begin(), reply.body.end()};
      INFO(user.str() << ": " << static_cast<int>(reply.status) << " " << body);
      REQUIRE(reply.status == HttpStatus::ok);
      return body;
   };
   auto told = [](const std::string& account) { return "{\"account\":" + quoted(account) + "}"; };

   const auto child   = makeSub(t, hashed, 7);
   const auto sibling = makeSub(t, direct, 7);
   CHECK(whoami(child) == told(longer + "+7"));
   // Named after the other account, whose sub-account 7 is another's
   nameSub(t, child, name);
   CHECK(whoami(child) == told(longer + "+7"));
   CHECK(whoami(sibling) == told(name + "+7"));
   // ... and that one named after the long name's account
   nameSub(t, sibling, longer);
   CHECK(whoami(sibling) == told(name + "+7"));
   CHECK(whoami(child) == told(longer + "+7"));
   // A primary account is told its registered name
   CHECK(whoami(hashed) == told(longer));
   CHECK(whoami(direct) == told(name));
}
