#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/user/Sites.hpp>

#include <regex>

using namespace psibase;
using namespace SystemService;

// gofractally/psibase#2403, for the C++ library: a query confined to one
// account by a sub-index answers with that account's rows only, whatever
// cursor or key bound the client sends. `sites` lists an account's files
// (`getContent(account)`) over the sub-index of the content table by
// account.
TEST_CASE("a paged query stays inside its sub-index whatever cursor it is given")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   auto             carol = t.addAccount("carol"_a);
   auto store = [&](AccountNumber who, std::string path)
   {
      REQUIRE(t.from(who)
                  .to<Sites>()
                  .storeSys(path, "text/plain", std::nullopt, std::vector<char>{'x'})
                  .succeeded());
   };
   // bob sorts between the two: rows before and after his
   for (auto path : {"/a.txt", "/m.txt", "/z.txt"})
   {
      store(alice, path);
      store(bob, path);
      store(carol, path);
   }
   store(bob, "/b.txt");
   t.startBlock();

   auto ask = [&](AccountNumber who, std::string args)
   {
      auto query = "query { getContent(account: \"" + who.str() + "\"" + args +
                   ") { pageInfo { hasPreviousPage hasNextPage } edges { cursor node { "
                   "account path } } } }";
      auto res  = t.post(Sites::service, "/graphql", GraphQLBody{query});
      auto body = std::string(res.body.begin(), res.body.end());
      std::printf("QUERY %s\nREPLY %s\n", query.c_str(), body.c_str());
      return body;
   };
   auto matches = [](const std::string& body, const std::string& pattern)
   {
      std::vector<std::string> result;
      std::regex               re{pattern};
      for (auto it = std::sregex_iterator(body.begin(), body.end(), re);
           it != std::sregex_iterator(); ++it)
         result.push_back((*it)[1]);
      return result;
   };
   auto accounts = [&](const std::string& body)
   { return matches(body, "\"account\":\"([^\"]*)\""); };
   auto paths = [&](const std::string& body) { return matches(body, "\"path\":\"([^\"]*)\""); };
   auto cursors = [&](const std::string& body)
   { return matches(body, "\"cursor\":\"([^\"]*)\""); };

   // Each account's own page
   auto ofAlice = ask(alice, "");
   auto ofBob   = ask(bob, "");
   auto ofCarol = ask(carol, "");
   REQUIRE(paths(ofAlice) == std::vector<std::string>{"/a.txt", "/m.txt", "/z.txt"});
   REQUIRE(paths(ofBob) == std::vector<std::string>{"/a.txt", "/b.txt", "/m.txt", "/z.txt"});
   auto aliceCursors = cursors(ofAlice);
   auto bobCursors   = cursors(ofBob);
   auto carolCursors = cursors(ofCarol);
   REQUIRE(bobCursors.size() == 4);

   // bob asked with cursors and bounds that are another account's, cut
   // short, extended, or not a cursor at all
   std::vector<std::string> crafted;
   for (auto& c : {aliceCursors.front(), aliceCursors.back(), carolCursors.front(),
                   carolCursors.back(), bobCursors.front(), bobCursors.back()})
   {
      crafted.push_back(c);
      crafted.push_back(c + "00");
      crafted.push_back(c + "ff");
      crafted.push_back(c.substr(0, c.size() / 2 & ~std::size_t{1}));
      crafted.push_back("00" + c);
      crafted.push_back("ff" + c);
   }
   for (auto c : {"", "00", "ff", "ffffffffffffffffffffffffffffffff", "0000000000000000", "zz"})
      crafted.push_back(c);

   for (auto& c : crafted)
   {
      for (auto args : {", after: \"" + c + "\"", ", before: \"" + c + "\"",
                        ", first: 2, after: \"" + c + "\"", ", last: 2, before: \"" + c + "\"",
                        ", last: 2, after: \"" + c + "\"", ", first: 2, before: \"" + c + "\""})
      {
         auto body = ask(bob, args);
         for (auto& account : accounts(body))
         {
            INFO(args);
            INFO(body);
            CHECK(account == "bob");
         }
      }
   }
   // Key bounds outside the account's rows
   for (auto args : {", ge: \"\"", ", gt: \"/zzzz\"", ", le: \"\\u00ff\\u00ff\"", ", lt: \"\"",
                     ", gt: \"\", last: 10", ", le: \"/zzzz\", last: 10"})
   {
      auto body = ask(bob, args);
      for (auto& account : accounts(body))
      {
         INFO(args);
         CHECK(account == "bob");
      }
   }

   // Honest paging, one row a page, forwards and backwards: every row once
   std::vector<std::string> seen;
   std::string              page = ", first: 1";
   for (int i = 0; i < 10; ++i)
   {
      auto body = ask(bob, page);
      auto p    = paths(body);
      if (p.empty())
         break;
      seen.push_back(p[0]);
      page = ", first: 1, after: \"" + cursors(body)[0] + "\"";
   }
   CHECK(seen == paths(ofBob));
   seen.clear();
   page = ", last: 1";
   for (int i = 0; i < 10; ++i)
   {
      auto body = ask(bob, page);
      auto p    = paths(body);
      if (p.empty())
         break;
      seen.insert(seen.begin(), p[0]);
      page = ", last: 1, before: \"" + cursors(body)[0] + "\"";
   }
   CHECK(seen == paths(ofBob));
   // A page read from the back carries the cursors the same rows have read forwards
   CHECK(cursors(ask(bob, ", last: 2")) ==
         std::vector<std::string>{bobCursors[2], bobCursors[3]});
}
