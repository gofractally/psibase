#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>

#include <psibase/DefaultTestChain.hpp>
#include <psibase/tester.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/BrowserSubmission.hpp>

#include <catch2/catch_all.hpp>

using namespace std::literals::string_literals;
using namespace psibase;

namespace psibase
{
   std::ostream& operator<<(std::ostream& os, const IPV4Address& addr)
   {
      return os << to_string(addr);
   }
   std::ostream& operator<<(std::ostream& os, const IPV6Address& addr)
   {
      return os << to_string(addr);
   }
}  // namespace psibase

TEST_CASE("getCookie")
{
   HttpRequest request{.headers = {{"CooKiE", "foo=10; bar=27; session=xxx"}}};
   auto        values = request.getCookie("bar");
   CHECK(values == std::vector<std::string_view>{"27"});
}

TEST_CASE("removeCookie")
{
   HttpRequest request{.headers = {{"CooKiE", "foo=10; bar=27; bar=42; session=xxx"},
                                   {"cookie", "bar=7"},
                                   {"cookie", "bar=17; extra=9"}}};
   request.removeCookie("bar");
   CHECK(request.headers.size() == 2);
   CHECK(request.headers[0].value == "foo=10; session=xxx");
   CHECK(request.headers[1].value == "extra=9");
}

TEST_CASE("HttpServer strips issued session credentials before application RPC")
{
   HttpRequest request{.headers = {{"Cookie", "theme=dark; __Host-SESSION=secret; local=1"},
                                   {"cOoKiE", "__Host-SESSION=duplicate; SESSION=old; session=app"},
                                   {"COOKIE", "__HOST-SESSION=legacy"},
                                   {"Authorization", "Bearer sensitive"},
                                   {"aUtHoRiZaTiOn", "Bearer duplicate"},
                                   {"X-App", "preserved"}}};
   SystemService::http_detail::stripAuthenticationHeaders(request);
   REQUIRE(request.headers.size() == 3);
   CHECK(request.headers[0].value == "theme=dark; local=1");
   CHECK(request.headers[1].value == "session=app");
   CHECK(request.headers[2].name == "X-App");
   CHECK_FALSE(request.getHeader("authorization"));
   for (auto name : {"__Host-SESSION", "__HOST-SESSION", "SESSION"})
      CHECK(request.getCookie(name).empty());
}

TEST_CASE("HttpServer removes whitespace-obscured credential cookies")
{
   HttpRequest request{.headers = {{"cookie", "\t__Host-SESSION \t=secret; app=value=with=equals"}}};
   SystemService::http_detail::stripAuthenticationHeaders(request);
   REQUIRE(request.headers.size() == 1);
   CHECK(request.headers[0].value == "app=value=with=equals");
}

TEST_CASE("HttpServer default preflight explicitly allows Authorization")
{
   auto headers = SystemService::http_detail::defaultPreflightHeaders();
   CHECK(HttpHeader::get(headers, "Access-Control-Allow-Origin") == "*");
   CHECK(HttpHeader::get(headers, "Access-Control-Allow-Headers") == "*, Authorization");
   CHECK_FALSE(HttpHeader::get(headers, "Access-Control-Allow-Credentials"));
   CHECK(HttpHeader::get(headers, "Access-Control-Max-Age") == "7200");
}

TEST_CASE("HttpServer leaves a service's own preflight lifetime alone")
{
   std::vector<HttpHeader> own{{"access-control-max-age", "60"}};
   SystemService::http_detail::setPreflightMaxAge(own);
   REQUIRE(own.size() == 1);
   CHECK(own[0].value == "60");
   std::vector<HttpHeader> none;
   SystemService::http_detail::setPreflightMaxAge(none);
   REQUIRE(none.size() == 1);
   CHECK(none[0].value == "7200");
}

// Who a request is served as, and whether a page of another host may make
// it (HttpServerRequest.hpp): what the chain's HTTP service serves by and
// x-http charges by.
namespace
{
   namespace hd = SystemService::http_detail;
   constexpr std::string_view root = "psibase.io";
   constexpr auto             alice = AccountNumber{"alice"};
   std::string origin(std::string_view label)
   {
      return "https://" + std::string{label} + ".psibase.io";
   }
   // A request to an app's host
   HttpRequest asked(std::string_view        app,
                     std::string_view        method,
                     std::string_view        target,
                     std::vector<HttpHeader> headers)
   {
      return HttpRequest{.host    = std::string{app} + ".psibase.io",
                         .method  = std::string{method},
                         .target  = std::string{target},
                         .headers = std::move(headers)};
   }
   bool refused(const HttpRequest& req, std::string_view app = "foo")
   {
      return hd::betweenHosts(req, root, AccountNumber{app}).refused;
   }
   const HttpHeader sameSite{"Sec-Fetch-Site", "same-site"};
   const HttpHeader navigate{"Sec-Fetch-Mode", "navigate"};
   const HttpHeader takesPage{"Accept", "text/html,application/xhtml+xml"};
}  // namespace

TEST_CASE("a request is served as its session's account only when the account itself asks")
{
   auto name = [](std::optional<AccountNumber> user)
   { return user ? user->str() : std::string{"nobody"}; };
   auto as = [&](bool bearer, std::vector<HttpHeader> headers)
   {
      return name(hd::sessionUser(std::optional{alice}, bearer,
                                  asked("foo", "POST", "/graphql", std::move(headers))));
   };
   // A cookie on a request that a page of another origin made: nobody
   CHECK(as(false, {{"Origin", origin("bar")}}) == "nobody");
   CHECK(as(false, {{"Origin", origin("supervisor")}}) == "nobody");
   CHECK(as(false, {{"Origin", "https://elsewhere.example"}}) == "nobody");
   CHECK(as(false, {{"Origin", "null"}}) == "nobody");
   CHECK(as(false, {{"oRiGiN", origin("bar")}, sameSite}) == "nobody");
   // The host's own page, and a client that names no origin: the account
   CHECK(as(false, {{"Origin", origin("foo")}}) == "alice");
   CHECK(as(false, {{"Origin", "https://FOO.psibase.io:8443"}}) == "alice");
   CHECK(as(false, {}) == "alice");
   CHECK(as(false, {{"Referer", origin("bar") + "/page"}}) == "alice");
   // A caller that attaches the token itself means it, wherever it asks from
   CHECK(as(true, {{"Origin", origin("supervisor")}}) == "alice");
   CHECK(as(true, {{"Origin", origin("bar")}}) == "alice");
   CHECK(as(true, {}) == "alice");
   // Nobody stays nobody
   CHECK(name(hd::sessionUser(std::nullopt, true, asked("foo", "GET", "/", {}))) == "nobody");

   // The same for a request that refers to its body (x-http's)
   HttpRequestRef ref{.host    = "foo.psibase.io",
                      .method  = "POST",
                      .target  = "/graphql",
                      .headers = {{"Origin", origin("bar")}}};
   CHECK(name(hd::sessionUser(std::optional{alice}, false, ref)) == "nobody");
   CHECK(name(hd::sessionUser(std::optional{alice}, true, ref)) == "alice");
}

// A page of another host can have a browser ask without an Origin: a
// picture, a script, a frame, a fetch in no-cors mode. The browser labels
// the request all the same (Sec-Fetch-Site). A host of the node's own
// services is held to the label (nodeSessionUser); an app's host is not
// (sessionUser): pages of the network enter it and read its files ahead
// that way.
TEST_CASE("at a host of the node's own services a cookie is nobody on a request the browser labels as another page's")
{
   auto name = [](std::optional<AccountNumber> user)
   { return user ? user->str() : std::string{"nobody"}; };
   auto labelled = [](std::string_view site, std::string_view mode, std::string_view dest)
   {
      std::vector<HttpHeader> headers{{"Sec-Fetch-Site", std::string{site}}};
      if (!mode.empty())
         headers.push_back({"Sec-Fetch-Mode", std::string{mode}});
      if (!dest.empty())
         headers.push_back({"Sec-Fetch-Dest", std::string{dest}});
      return headers;
   };
   auto at = [&](bool bearer, std::string_view method, std::vector<HttpHeader> headers)
   {
      return name(hd::nodeSessionUser(std::optional{alice}, bearer,
                                      asked("x-usage", method, "/me", std::move(headers))));
   };
   // What a page of another host asks without naming itself: nobody
   CHECK(at(false, "GET", labelled("same-site", "no-cors", "image")) == "nobody");
   CHECK(at(false, "GET", labelled("same-site", "no-cors", "empty")) == "nobody");
   CHECK(at(false, "GET", labelled("same-site", "navigate", "iframe")) == "nobody");
   CHECK(at(false, "GET", labelled("same-site", "", "")) == "nobody");
   CHECK(at(false, "GET", labelled("cross-site", "no-cors", "image")) == "nobody");
   CHECK(at(false, "GET", labelled("Same-Site", "no-cors", "image")) == "nobody");
   CHECK(at(false, "HEAD", labelled("same-site", "navigate", "document")) == "nobody");
   // A link the person followed: the answer goes to the person's own tab
   CHECK(at(false, "GET", labelled("same-site", "navigate", "document")) == "alice");
   CHECK(at(false, "GET", labelled("cross-site", "navigate", "document")) == "alice");
   // The host's own page, the address bar, a program that is no browser
   CHECK(at(false, "GET", labelled("same-origin", "cors", "empty")) == "alice");
   CHECK(at(false, "GET", labelled("none", "navigate", "document")) == "alice");
   CHECK(at(false, "GET", {}) == "alice");
   // A token in a header means it, whatever the label
   CHECK(at(true, "GET", labelled("same-site", "no-cors", "empty")) == "alice");
   // An Origin is judged as everywhere: another host's is nobody, the
   // host's own is the account
   CHECK(at(false, "POST", {{"Origin", origin("bar")}, sameSite}) == "nobody");
   CHECK(at(false, "POST", {{"Origin", origin("x-usage")}, {"Sec-Fetch-Site", "same-origin"}}) == "alice");
   CHECK(at(false, "GET", {{"Origin", "null"}}) == "nobody");

   // An app's host is not held to the label: the link that enters an app,
   // the frame the dock holds it in, a same-site fetch in no-cors mode
   auto app = [&](std::vector<HttpHeader> headers)
   {
      return name(hd::sessionUser(std::optional{alice}, false,
                                  asked("foo", "GET", "/", std::move(headers))));
   };
   CHECK(app(labelled("same-site", "navigate", "document")) == "alice");
   CHECK(app(labelled("same-site", "navigate", "iframe")) == "alice");
   CHECK(app(labelled("same-site", "no-cors", "empty")) == "alice");

   // The same for a request that refers to its body
   HttpRequestRef ref{.host    = "x-usage.psibase.io",
                      .method  = "GET",
                      .target  = "/me",
                      .headers = {sameSite}};
   CHECK(name(hd::nodeSessionUser(std::optional{alice}, false, ref)) == "nobody");
   CHECK(name(hd::nodeSessionUser(std::optional{alice}, true, ref)) == "alice");
   CHECK(!hd::nodeSessionSpeaks(false, ref));
   CHECK(hd::sessionSpeaks(false, ref));
}

TEST_CASE("a page of another app's host is known by the Origin it names, with or without a label")
{
   for (bool labelled : {true, false})
   {
      INFO("with Sec-Fetch-Site: " << labelled);
      auto from = [&](std::string_view source, std::vector<HttpHeader> more = {})
      {
         more.push_back({"Origin", std::string{source}});
         if (labelled)
            more.push_back(sameSite);
         return more;
      };
      // A script's request, a form's, a preflight
      CHECK(refused(asked("foo", "GET", "/hello.txt", from(origin("bar")))));
      CHECK(refused(asked("foo", "POST", "/graphql", from(origin("bar")))));
      CHECK(refused(asked("foo", "OPTIONS", "/graphql", from(origin("bar")))));
      CHECK(refused(asked("foo", "GET", "/common/whoami", from(origin("bar")))));
      // Whatever the port and the case of the names
      CHECK(refused(asked("foo", "GET", "/hello.txt", from("http://BAR.Psibase.IO:8080"))));
      // The network's bare name is another origin too
      CHECK(refused(asked("foo", "GET", "/hello.txt", from("https://psibase.io"))));
      // A name that merely looks like the trusted ones is another app
      CHECK(refused(asked("foo", "GET", "/hello.txt", from(origin("supervisor2")))));
      CHECK(refused(asked("foo", "GET", "/hello.txt", from(origin("ax-admin")))));
      // A GET that says it takes a page is still a script's when it names
      // an origin and does not say it is a navigation
      CHECK(refused(asked("foo", "GET", "/", from(origin("bar"), {takesPage}))));
      // What is asked of the vault, the two frame documents apart
      CHECK(refused(asked("vault", "GET", "/enter.html", from(origin("bar"))), "vault"));
      CHECK(refused(asked("vault", "POST", "/common/end-session", from(origin("bar"))), "vault"));
   }
   // With a label that says otherwise, the Origin still counts
   for (auto label : {"cross-site", "same-origin", "none"})
      CHECK(refused(asked("foo", "POST", "/graphql",
                          {{"Origin", origin("bar")}, {"Sec-Fetch-Site", label}})));
}

TEST_CASE("a request that names no host of the network as its origin is asked no more than before")
{
   // The command line tool, a script, another node: no label, no Origin
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {})));
   CHECK_FALSE(refused(asked("foo", "POST", "/graphql", {{"Content-Type", "application/json"}})));
   CHECK_FALSE(refused(asked("foo", "POST", "/push_transaction", {{"Authorization", "Bearer t"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/", {takesPage})));
   CHECK_FALSE(refused(asked("foo", "GET", "/", {{"Cookie", "__Host-SESSION=t"}})));
   // A Referer alone, without the browser's label, decides nothing
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {{"Referer", origin("bar") + "/page"}})));
   // This host's own page
   CHECK_FALSE(refused(asked("foo", "POST", "/graphql", {{"Origin", origin("foo")}})));
   CHECK_FALSE(refused(asked("foo", "POST", "/graphql", {{"Origin", "https://Foo.psibase.io:8443"}})));
   CHECK_FALSE(refused(
       asked("foo", "POST", "/graphql", {{"Origin", origin("foo")}, {"Sec-Fetch-Site", "same-origin"}})));
   // Another site entirely, and an origin that is none, are not this rule's
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {{"Origin", "https://example.com"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt",
                             {{"Origin", "https://example.com"}, {"Sec-Fetch-Site", "cross-site"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {{"Origin", "null"}})));
   // A name that ends like the network's is not a host of it
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {{"Origin", "https://bar.notpsibase.io"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {{"Origin", "https://bar.psibase.io.example"}})));

   // With the browser's label a source that cannot be told is another
   // subdomain, as it was
   CHECK(refused(asked("foo", "GET", "/hello.txt", {sameSite})));
   CHECK(refused(asked("foo", "GET", "/hello.txt",
                       {sameSite, {"Sec-Fetch-Dest", "image"}, {"Referer", origin("bar") + "/page"}})));
   CHECK(refused(asked("foo", "GET", "/hello.txt", {sameSite, {"Origin", "https://example.com"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/hello.txt", {sameSite, {"Origin", origin("foo")}})));
}

// A door that lets a page in by its Origin and then holds the page to the
// rule between two apps' hosts (the handshake of the events socket) reads
// the Origin as the rule does (originOfNetwork): one text is one host to
// both (gofractally/psibase#3424).
TEST_CASE("an Origin is a host of the network to a door exactly where the rule holds its page")
{
   // What a browser writes for a page of the network
   CHECK(hd::originOfNetwork(origin("bar"), root));
   CHECK(hd::originOfNetwork("http://BAR.Psibase.IO:8080", root));
   CHECK(hd::originOfNetwork("https://psibase.io", root));
   // (a root host that is named with its port)
   CHECK(hd::originOfNetwork(origin("bar"), "psibase.io:8443"));
   // Another site, an origin that is none, a name that ends like the network's
   CHECK_FALSE(hd::originOfNetwork("https://example.com", root));
   CHECK_FALSE(hd::originOfNetwork("null", root));
   CHECK_FALSE(hd::originOfNetwork("", root));
   CHECK_FALSE(hd::originOfNetwork("https://bar.notpsibase.io", root));
   CHECK_FALSE(hd::originOfNetwork("https://bar.psibase.io.example", root));
   // A hand-written text whose PATH ends in the network's name names
   // another site. (Read as all that follows `://`, it ended in the
   // network's name: a socket was opened for it, and the rule, which cuts
   // the host at the first `/`, held it as no page of the network.)
   CHECK_FALSE(hd::originOfNetwork("https://other.example/.psibase.io", root));
   CHECK_FALSE(hd::originOfNetwork("https://other.example/supervisor.psibase.io", root));
   CHECK_FALSE(hd::originOfNetwork("https://other.example/.psibase.io:8443", root));

   // ONE READING. Of each text the door says "a host of the network"
   // exactly where the rule says "a page of another host of the network"
   // of a request that carries it to an app's host which is not its own.
   for (auto text :
        {"https://bar.psibase.io", "http://BAR.Psibase.IO:8080", "https://psibase.io",
         "https://x-admin.psibase.io", "https://a.b.psibase.io", "https://example.com", "null", "",
         "https://bar.notpsibase.io", "https://bar.psibase.io.example",
         "https://other.example/.psibase.io", "https://other.example/supervisor.psibase.io",
         "https://other.example/.psibase.io:8443", "https://bar.psibase.io/page",
         "https://other.example:1/.psibase.io", "https://user@bar.psibase.io"})
   {
      INFO("Origin: " << text);
      auto asking = asked("foo", "GET", "/hello.txt", {{"Origin", text}});
      CHECK(hd::originOfNetwork(text, root) == hd::fromAnotherSubdomain(asking, root).is);
   }
}

TEST_CASE("what a page of another host may still ask of an app's host")
{
   // Everything of the supervisor's host
   CHECK_FALSE(refused(asked("supervisor", "POST", "/graphql", {{"Origin", origin("bar")}}),
                       "supervisor"));
   CHECK_FALSE(refused(
       asked("supervisor", "GET", "/plugin.wasm", {sameSite, {"Origin", origin("bar")}}),
       "supervisor"));
   // What the supervisor's pages and the node's own services' pages ask
   for (auto trusted : {"supervisor", "x-admin", "x-packages"})
   {
      INFO(trusted);
      CHECK_FALSE(refused(asked("foo", "POST", "/graphql", {{"Origin", origin(trusted)}})));
      CHECK_FALSE(refused(asked("foo", "POST", "/graphql", {sameSite, {"Origin", origin(trusted)}})));
   }
   // A link from one app to another: a top-level navigation
   CHECK_FALSE(refused(asked("foo", "GET", "/",
                             {sameSite, navigate, takesPage, {"Sec-Fetch-Dest", "document"},
                              {"Referer", origin("bar") + "/"}})));
   CHECK_FALSE(refused(asked("foo", "GET", "/", {sameSite, navigate, {"Referer", origin("bar") + "/"}})));
   // ... not a frame of it, and not a navigation that is no GET
   CHECK(refused(asked("foo", "GET", "/",
                       {sameSite, navigate, {"Sec-Fetch-Dest", "iframe"}, {"Referer", origin("bar") + "/"}})));
   CHECK(refused(asked("foo", "POST", "/",
                       {sameSite, navigate, {"Sec-Fetch-Dest", "document"}, {"Origin", origin("bar")}})));

   // The vault's two frame documents, as the document of a frame
   for (auto path : {"/enter.html", "/frame.html"})
   {
      INFO(path);
      CHECK_FALSE(refused(asked("vault", "GET", path,
                                {sameSite, navigate, {"Sec-Fetch-Dest", "iframe"},
                                 {"Origin", origin("bar")}}),
                          "vault"));
      CHECK_FALSE(refused(asked("vault", "HEAD", path, {sameSite, {"Sec-Fetch-Dest", "iframe"}}),
                          "vault"));
      // ... not as anything else, and not another host's file of that name
      CHECK(refused(asked("vault", "GET", path, {sameSite, {"Sec-Fetch-Dest", "script"}}), "vault"));
      CHECK(refused(asked("vault", "GET", path, {sameSite, {"Sec-Fetch-Dest", "empty"}, {"Origin", origin("bar")}}),
                    "vault"));
      CHECK(refused(asked("foo", "GET", path, {sameSite, {"Sec-Fetch-Dest", "iframe"}})));
   }
   CHECK(refused(asked("vault", "GET", "/index.html", {sameSite, {"Sec-Fetch-Dest", "iframe"}}),
                 "vault"));

   // The document of a frame the dock's page asks for, and nothing else of the dock's
   auto dock = asked("foo", "GET", "/",
                     {sameSite, navigate, {"Sec-Fetch-Dest", "iframe"}, {"Referer", origin("home") + "/"}});
   auto between = hd::betweenHosts(dock, root, AccountNumber{"foo"});
   CHECK_FALSE(between.refused);
   CHECK(between.dockFrame);
   CHECK(refused(asked("foo", "GET", "/hello.txt", {sameSite, {"Origin", origin("home")}})));
   CHECK(refused(asked("foo", "POST", "/graphql", {{"Origin", origin("home")}})));
   CHECK(refused(asked("foo", "GET", "/",
                       {sameSite, navigate, {"Sec-Fetch-Dest", "iframe"}})));
   // A request that is not refused for another reason is no frame of the dock
   CHECK_FALSE(hd::betweenHosts(asked("foo", "GET", "/", {}), root, AccountNumber{"foo"}).dockFrame);
}

TEST_CASE("forwardedFor")
{
   using R = std::vector<std::optional<IPAddress>>;
   SECTION("X-Forwarded-For")
   {
      SECTION("v4")
      {
         HttpRequest request{.headers = {{"X-Forwarded-For", "192.168.0.1"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v6")
      {
         HttpRequest request{.headers = {{"X-Forwarded-For", "::1"}}};
         IPV6Address expected{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("comma separated")
      {
         HttpRequest request{.headers = {{"X-Forwarded-For", "192.168.0.1, ::1"}}};
         IPV4Address expected0{192, 168, 0, 1};
         IPV6Address expected1{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected0, expected1});
      }
      SECTION("multiple headers")
      {
         HttpRequest request{
             .headers = {{"X-Forwarded-For", "192.168.0.1"}, {"X-Forwarded-For", "::1"}}};
         IPV4Address expected0{192, 168, 0, 1};
         IPV6Address expected1{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected0, expected1});
      }
      SECTION("invalid")
      {
         HttpRequest request{.headers = {{"X-Forwarded-For", "asdf, ::1"}}};
         IPV6Address expected1{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{std::nullopt, expected1});
      }
   }
   SECTION("Forwarded")
   {
      SECTION("v4")
      {
         HttpRequest request{.headers = {{"Forwarded", "for=192.168.0.1"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v4:port")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="192.168.0.1:12345")"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v4:obfport")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="192.168.0.1:_12345")"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v6")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="[::1]")"}}};
         IPV6Address expected{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v6 missing quote")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for=[::1])"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("v6:port")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="[::1]:12345")"}}};
         IPV6Address expected{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("v6:obfport")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="[::1]:_12345")"}}};
         IPV6Address expected{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("comma separated")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for=192.168.0.1, for="[::1]")"}}};
         IPV4Address expected0{192, 168, 0, 1};
         IPV6Address expected1{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected0, expected1});
      }
      SECTION("multiple headers")
      {
         HttpRequest request{
             .headers = {{"Forwarded", "for=192.168.0.1"}, {"Forwarded", R"(for="[::1]")"}}};
         IPV4Address expected0{192, 168, 0, 1};
         IPV6Address expected1{0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
         CHECK(forwardedFor(request) == R{expected0, expected1});
      }
      SECTION("other fields")
      {
         HttpRequest request{.headers = {{"Forwarded", "by=127.0.0.1;for=192.168.0.1;proto=http"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("invalid")
      {
         HttpRequest request{.headers = {{"Forwarded", "for=asdf,for=192.168.0.1"}}};
         IPV4Address expected1{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{std::nullopt, expected1});
      }
      SECTION("v4:invalid")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="192.168.0.1:err")"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("invalid obfport")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="192.168.0.1:_err$")"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("v6:invalid")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for="[::1]:err")"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("obf")
      {
         HttpRequest request{.headers = {{"Forwarded", "for=_asdf,for=192.168.0.1"}}};
         IPV4Address expected1{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{std::nullopt, expected1});
      }
      SECTION("unknown")
      {
         HttpRequest request{.headers = {{"Forwarded", "for=unknown,for=192.168.0.1"}}};
         IPV4Address expected1{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{std::nullopt, expected1});
      }
      SECTION("unknown extension with comma")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for=192.168.0.1;comment=",")"}}};
         IPV4Address expected1{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected1});
      }
      SECTION("unknown extension with semi")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(comment=";for=wrong";for=192.168.0.1)"}}};
         IPV4Address expected1{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected1});
      }
      SECTION("invalid extension")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(comment=a:b;for=192.168.0.1)"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("mismatched quote in extension")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for=192.168.0.1;comment=a")"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("duplicate parameter")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(for=192.168.0.1;for=127.0.0.1)"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
      SECTION("case-insensitive")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(FoR=192.168.0.1)"}}};
         IPV4Address expected{192, 168, 0, 1};
         CHECK(forwardedFor(request) == R{expected});
      }
      SECTION("case-insensitive duplicate")
      {
         HttpRequest request{.headers = {{"Forwarded", R"(FoR=192.168.0.1;comment=1;COMMENT=2)"}}};
         CHECK(forwardedFor(request) == R{std::nullopt});
      }
   }
}

TEST_CASE("Test QSplit")
{
   auto split = [](std::string_view s)
   {
      std::vector<std::string_view> result;
      for (std::string_view item : QSplit{s, ','})
      {
         result.push_back(item);
      }
      return result;
   };
   using V = std::vector<std::string_view>;
   CHECK(split({}) == V{""});
   CHECK(split("") == V{""});
   CHECK(split(" a ") == V{" a "});
   CHECK(split(",") == V{"", ""});
   CHECK(split(R"(",")") == V{R"(",")"});
   CHECK(split(R"("\",a")") == V{R"("\",a")"});
   CHECK(split(R"("\\",a")") == V{R"("\\")", R"(a")"});
   CHECK(split(R"(",", a )") == V{R"(",")", " a "});
   CHECK(std::ranges::equal(QSplit{"a,b,c", ','}, V{"a", "b", "c"}));
}

TEST_CASE("acceptWeight")
{
   auto weight = [](std::vector<std::string> accept)
   {
      HttpHeaders headers;
      for (auto& value : accept)
         headers.push_back({"Accept", std::move(value)});
      return acceptWeight(headers, "text", "html");
   };
   CHECK(weight({}) == 0);
   CHECK(weight({""}) == 0);
   CHECK(weight({"text/html"}) == 1000);
   CHECK(weight({"TEXT/Html"}) == 1000);
   CHECK(weight({"text/plain"}) == 0);
   CHECK(weight({"*/*"}) == 1000);
   CHECK(weight({"text/*;q=0.5"}) == 500);
   CHECK(weight({"text/html;q=0"}) == 0);
   CHECK(weight({"text/html ; Q=0.25"}) == 250);
   CHECK(weight({"text/html;q=0.05"}) == 50);
   CHECK(weight({"text/html;q=1.000"}) == 1000);
   CHECK(weight({"text/html;level=1;q=0.3"}) == 300);
   CHECK(weight({R"(text/html;foo=";q=0";q=0.3)"}) == 300);
   CHECK(weight({R"(text/html;q=0.3;foo=";q=0")"}) == 300);

   SECTION("malformed weights count as 0")
   {
      for (auto q : {"2", "1.5", "0.0001", "0.x", ".5", "", "-0"})
      {
         CHECK(weight({"text/html;q="s + q}) == 0);
      }
      CHECK(weight({"text/html;Q=x, */*"}) == 0);
   }

   SECTION("the most specific range applies")
   {
      CHECK(weight({"text/html;q=0, */*"}) == 0);
      CHECK(weight({"*/*, text/*;q=0.2, text/html;q=0.7"}) == 700);
      CHECK(weight({"*/*;q=0.1, text/*;q=0.2"}) == 200);
      CHECK(weight({"text/*;q=0.2", "text/html;q=0.6"}) == 600);
   }

   SECTION("browser navigation")
   {
      HttpHeaders headers{
          {"Accept",
           "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,"
           "image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"}};
      CHECK(acceptWeight(headers, "text", "html") == 1000);
      CHECK(acceptWeight(headers, "text", "plain") == 800);
   }
}

TEST_CASE("only the dock's host and the operator console may submit from a browser")
{
   auto may = [](std::vector<HttpHeader> headers, bool proxy = false, bool unknown = false)
   {
      auto request = asked("transact", "POST", "/push_transaction?wait_for=block", headers);
      return hd::maySubmit(request, proxy, unknown, origin);
   };
   CHECK(may({}));
   CHECK(may({{"Sec-Fetch-Mode", "cors"}}));  // Node fetch
   CHECK_FALSE(may({{"Sec-Fetch-Mode", "cors"}}, true));
   CHECK_FALSE(may({{"Sec-Fetch-Mode", "cors"}, {"Origin", origin("invite")}}));
   CHECK_FALSE(may({{"Sec-Fetch-Mode", "navigate"}}));
   for (auto header : {"Sec-Fetch-Site", "Sec-Fetch-Dest", "Referer"})
      CHECK_FALSE(may({{"Sec-Fetch-Mode", "cors"}, {header, "present"}}));
   CHECK_FALSE(may({}, true));
   CHECK(may({{"Origin", origin("supervisor")}}));
   CHECK(may({{"Origin", origin("x-admin")}}));
   CHECK_FALSE(may({{"Origin", origin("supervisor")}}, true));
   CHECK_FALSE(may({{"Origin", origin("supervisor")}}, false, true));
   for (auto app : {"home", "x-sample", "tokens", "invite", "transact"})
      CHECK_FALSE(may({{"Origin", origin(app)}}));
   CHECK_FALSE(may({{"Origin", "null"}}));
   CHECK_FALSE(may({{"Origin", "http://supervisor.psibase.io"}}));
   CHECK_FALSE(may({{"Origin", "https://supervisor.psibase.io:8888"}}));
   CHECK_FALSE(may({{"Origin", "https://supervisor.psibase.io.example.org"}}));
   for (auto header : {"Sec-Fetch-Site", "Sec-Fetch-Mode", "Sec-Fetch-Dest", "Referer"})
      CHECK_FALSE(may({{header, "present"}}));
}

TEST_CASE("an app says for itself whether it has a page at its own address")
{
   using Http = SystemService::HttpServer;
   DefaultTestChain t;
   const auto       app   = t.addAccount("ownpage");
   const auto       other = t.addAccount("otherapp");
   auto has = [&](AccountNumber account)
   {
      return t.from(other).to<Http>().hasOwnAddress(account).returnVal();
   };
   auto isPublic = [&](AccountNumber account)
   {
      return t.from(other).to<Http>().isPublic(account).returnVal();
   };

   CHECK_FALSE(has(app));
   REQUIRE(t.from(other).to<Http>().setPublic(true).succeeded());
   CHECK_FALSE(has(other));

   REQUIRE(t.from(app).to<Http>().setOwnAddress(true).succeeded());
   CHECK(has(app));
   CHECK_FALSE(isPublic(app));
   CHECK_FALSE(has(other));

   REQUIRE(t.from(other).to<Http>().setOwnAddress(false).succeeded());
   CHECK(has(app));
   CHECK(isPublic(other));

   REQUIRE(t.from(other).to<Http>().setOwnAddress(true).succeeded());
   REQUIRE(t.from(app).to<Http>().setOwnAddress(false).succeeded());
   CHECK_FALSE(has(app));
   CHECK(has(other));

   const AccountNumber child{app, 1};
   REQUIRE(t.from(app)
               .to<SystemService::Accounts>()
               .newAccount(child, SystemService::AuthAny::service,
                           SystemService::NewAccountMode::requireNew)
               .succeeded());
   CHECK(t.from(child).to<Http>().setOwnAddress(true).failed(
       "Subaccounts do not have domain names"));
   CHECK_FALSE(has(child));
}

namespace
{
   const HttpHeader tabDocument{"Sec-Fetch-Dest", "document"};
   const HttpHeader typedAddress{"Sec-Fetch-Site", "none"};

   int replyStatus(const HttpReply& reply)
   {
      return static_cast<int>(reply.status);
   }
   std::string replyHeader(const HttpReply& reply, std::string_view name)
   {
      return std::string{reply.getHeader(name).value_or(std::string_view{})};
   }
   std::string sentTo(const HttpReply& reply)
   {
      auto where = replyHeader(reply, "Location");
      auto at    = where.find("://");
      return at == std::string::npos ? where : where.substr(at + 3);
   }
   bool sentOn(const HttpReply& reply)
   {
      return replyStatus(reply) == 303 || !replyHeader(reply, "Location").empty();
   }
   bool variesByDest(const HttpReply& reply)
   {
      return replyHeader(reply, "Vary").find("Sec-Fetch-Dest") != std::string::npos;
   }
   HttpReply tabOpens(TestChain&              t,
                      std::string_view        app,
                      std::string_view        target,
                      std::vector<HttpHeader> more = {})
   {
      std::vector<HttpHeader> headers{tabDocument, navigate, typedAddress};
      for (auto& header : more)
         headers.push_back(std::move(header));
      return t.http(asked(app, "GET", target, std::move(headers)));
   }
   void dockDeclares(DefaultTestChain& t)
   {
      const auto home = t.addAccount("home");
      REQUIRE(t.from(home).to<SystemService::HttpServer>().setOwnAddress(true).succeeded());
   }
   bool sameAnswer(const HttpReply& one, const HttpReply& other)
   {
      return replyStatus(one) == replyStatus(other) && one.contentType == other.contentType &&
             one.body == other.body;
   }
}  // namespace

TEST_CASE("a tab is sent into the dock only where the dock said it has a page at its own address")
{
   using Http = SystemService::HttpServer;
   DefaultTestChain t;
   const auto       fetched = t.http(asked("http", "GET", "/", {}));
   REQUIRE(replyStatus(fetched) == 200);
   auto servedAsBefore = [&]
   {
      auto tab = tabOpens(t, "http", "/");
      return !sentOn(tab) && sameAnswer(tab, fetched) && variesByDest(tab);
   };

   CHECK(servedAsBefore());
   const auto home = t.addAccount("home");
   CHECK(servedAsBefore());

   REQUIRE(t.from(home).to<Http>().setOwnAddress(true).succeeded());
   CHECK(replyStatus(tabOpens(t, "http", "/")) == 303);

   REQUIRE(t.from(home).to<Http>().setOwnAddress(false).succeeded());
   CHECK(servedAsBefore());
}

TEST_CASE("a tab that opens an app's own address is sent to the same place in the dock")
{
   DefaultTestChain t;
   dockDeclares(t);
   REQUIRE(replyStatus(t.http(asked("http", "GET", "/", {}))) == 200);

   auto page = tabOpens(t, "http", "/");
   CHECK(replyStatus(page) == 303);
   CHECK(sentTo(page) == "home.psibase.io/@http/");
   CHECK(replyHeader(page, "Cache-Control") == "no-store");
   CHECK(variesByDest(page));
   CHECK(page.body.empty());

   auto deep = tabOpens(t, "transact", "/stats?since=1&of=a%2Fb");
   CHECK(replyStatus(deep) == 303);
   CHECK(sentTo(deep) == "home.psibase.io/@transact/stats?since=1&of=a%2Fb");

   REQUIRE_FALSE(AccountNumber{"nosuch"}.isHashed());
   auto nobody = tabOpens(t, "nosuch", "/x");
   CHECK(replyStatus(nobody) == 303);
   CHECK(sentTo(nobody) == "home.psibase.io/@nosuch/x");
}

TEST_CASE("the redirect of a tab leads to the dock's host and no other")
{
   DefaultTestChain t;
   dockDeclares(t);
   const std::string place = "home.psibase.io/@http";
   for (auto header : {HttpHeader{"X-Forwarded-Host", "evil.example"},
                       HttpHeader{"Forwarded", "host=evil.example"},
                       HttpHeader{"Referer", "https://evil.example/"}})
   {
      INFO(header.name);
      auto reply = tabOpens(t, "http", "/", {header});
      CHECK(replyStatus(reply) == 303);
      CHECK(sentTo(reply) == place + "/");
   }
   for (std::string target : {"/?path=https://evil.example/&app=evil", "/@evil.example/x",
                              "/x?next=//evil.example", "/https://evil.example/"})
   {
      INFO(target);
      auto reply = tabOpens(t, "http", target);
      CHECK(replyStatus(reply) == 303);
      CHECK(sentTo(reply) == place + target);
   }

   auto port = tabOpens(t, "http", "/", {{"Host", "http.psibase.io:8080"}});
   CHECK(replyStatus(port) == 303);
   CHECK(sentTo(port) == "home.psibase.io:8080/@http/");
}

TEST_CASE("a tab's address that cannot be sent on cleanly is served at the app's own address")
{
   DefaultTestChain t;
   dockDeclares(t);
   REQUIRE(replyStatus(tabOpens(t, "http", "/")) == 303);
   for (std::string target :
        {std::string{"//evil.example/x"}, std::string{"/\\evil.example/x"},
         std::string{"https://evil.example/"}, std::string{"/a\x01"} + "b",
         "/" + std::string(2048, 'a')})
   {
      INFO(target.substr(0, 40));
      auto tab = tabOpens(t, "http", target);
      CHECK_FALSE(sentOn(tab));
      CHECK(sameAnswer(tab, t.http(asked("http", "GET", target, {}))));
      CHECK(variesByDest(tab));
   }

   auto userinfo = tabOpens(t, "http", "/", {{"Host", "http.psibase.io:@evil.example"}});
   CHECK_FALSE(sentOn(userinfo));
   CHECK(sameAnswer(userinfo, t.http(asked("http", "GET", "/", {}))));
}

TEST_CASE("a redirect's address has the port of the Host header only where that is a number")
{
   DefaultTestChain t;
   auto             bareName = [&](std::string host)
   {
      return t.http(HttpRequest{.host    = "psibase.io",
                                .method  = "GET",
                                .target  = "/x",
                                .headers = {{"Host", std::move(host)}}});
   };
   auto numbered = bareName("psibase.io:8080");
   CHECK(replyStatus(numbered) == 307);
   CHECK(sentTo(numbered) == "home.psibase.io:8080/x");

   auto other = bareName("psibase.io:@evil.example");
   CHECK(replyStatus(other) == 307);
   CHECK(sentTo(other) == "home.psibase.io/x");
}

TEST_CASE("only a GET of a tab's document is sent into the dock")
{
   DefaultTestChain t;
   dockDeclares(t);
   for (auto method : {"POST", "HEAD"})
   {
      INFO(method);
      auto reply = t.http(asked("http", method, "/", {tabDocument, navigate, typedAddress}));
      CHECK_FALSE(sentOn(reply));
      CHECK_FALSE(variesByDest(reply));
   }
   CHECK(replyStatus(tabOpens(t, "http", "/")) == 303);
}

TEST_CASE("the dock's own address is never sent on, and a front page app of its own is served")
{
   using Http = SystemService::HttpServer;
   DefaultTestChain t;
   dockDeclares(t);
   auto own = tabOpens(t, "home", "/@http/");
   CHECK_FALSE(sentOn(own));
   CHECK_FALSE(variesByDest(own));

   auto first = tabOpens(t, "http", "/x?y=1");
   REQUIRE(replyStatus(first) == 303);
   auto where = sentTo(first);
   auto slash = where.find('/');
   REQUIRE(slash != std::string::npos);
   auto second = t.http(HttpRequest{.host    = where.substr(0, slash),
                                    .method  = "GET",
                                    .target  = where.substr(slash),
                                    .headers = {tabDocument, navigate, typedAddress}});
   CHECK_FALSE(sentOn(second));

   REQUIRE(t.from(Http::service).to<Http>().setFrontPage(Http::service).succeeded());
   auto chosen = tabOpens(t, "http", "/");
   CHECK(replyStatus(chosen) == 200);
   CHECK_FALSE(sentOn(chosen));
   CHECK(variesByDest(chosen));
   CHECK_FALSE(sentOn(tabOpens(t, "home", "/x")));
   auto other = tabOpens(t, "transact", "/x");
   CHECK(replyStatus(other) == 303);
   CHECK(sentTo(other) == "home.psibase.io/@transact/x");
}

TEST_CASE("the supervisor's own address is not sent on")
{
   DefaultTestChain t;
   dockDeclares(t);
   REQUIRE_FALSE(AccountNumber{"supervisor"}.isHashed());
   auto reply = tabOpens(t, "supervisor", "/sign-in.html?app=http&path=%2F");
   CHECK_FALSE(sentOn(reply));
   CHECK_FALSE(variesByDest(reply));
}

TEST_CASE("the vault's own address is not sent on")
{
   DefaultTestChain t;
   dockDeclares(t);
   REQUIRE_FALSE(AccountNumber{"vault"}.isHashed());
   auto reply = tabOpens(t, "vault", "/enter.html");
   CHECK_FALSE(sentOn(reply));
   CHECK_FALSE(variesByDest(reply));
}

TEST_CASE("a host whose label begins with x- is not sent on")
{
   DefaultTestChain t;
   dockDeclares(t);
   REQUIRE_FALSE(AccountNumber{"x-a"}.isHashed());
   auto reply = tabOpens(t, "x-a", "/");
   CHECK_FALSE(sentOn(reply));
   CHECK_FALSE(variesByDest(reply));
}

TEST_CASE("the platform's routes under /common/ are not sent on")
{
   DefaultTestChain t;
   dockDeclares(t);
   for (auto target : {"/common/rootdomain", "/common/enter?path=%2F"})
   {
      INFO(target);
      auto reply = tabOpens(t, "http", target);
      CHECK_FALSE(sentOn(reply));
      CHECK_FALSE(variesByDest(reply));
   }
   CHECK(replyStatus(tabOpens(t, "http", "/")) == 303);
}

TEST_CASE("an address under /proxy/ is refused to a tab and is never sent on")
{
   DefaultTestChain t;
   dockDeclares(t);
   auto tab = tabOpens(t, "http", "/proxy/transact/stats");
   CHECK(replyStatus(tab) == 403);
   CHECK(replyHeader(tab, "Location").empty());

   auto script = t.http(asked("http", "GET", "/proxy/transact/stats",
                              {{"Sec-Fetch-Dest", "empty"},
                               {"Sec-Fetch-Mode", "cors"},
                               {"Sec-Fetch-Site", "same-origin"}}));
   CHECK_FALSE(sentOn(script));
   CHECK_FALSE(variesByDest(script));
}

TEST_CASE("an app that declared a page at its own address is served there")
{
   using Http = SystemService::HttpServer;
   DefaultTestChain t;
   dockDeclares(t);
   const auto other = t.addAccount("otherapp");
   REQUIRE(replyStatus(tabOpens(t, "http", "/")) == 303);

   REQUIRE(t.from(other).to<Http>().setOwnAddress(true).succeeded());
   CHECK(replyStatus(tabOpens(t, "http", "/")) == 303);

   REQUIRE(t.from(Http::service).to<Http>().setOwnAddress(true).succeeded());
   auto served = tabOpens(t, "http", "/");
   CHECK(replyStatus(served) == 200);
   CHECK(served.contentType == "text/html");
   CHECK_FALSE(sentOn(served));
   CHECK(variesByDest(served));

   REQUIRE(t.from(Http::service).to<Http>().setOwnAddress(false).succeeded());
   CHECK(replyStatus(tabOpens(t, "http", "/")) == 303);
}

TEST_CASE("a frame's document and a plain fetch are served, and say what the answer depends on")
{
   DefaultTestChain t;
   dockDeclares(t);
   auto isPage = [](const HttpReply& reply)
   {
      return replyStatus(reply) == 200 && reply.contentType == "text/html" &&
             std::string_view{reply.body.data(), reply.body.size()}.find("SimpleUI.mjs") !=
                 std::string_view::npos;
   };

   auto frame = t.http(asked("http", "GET", "/",
                             {sameSite,
                              navigate,
                              {"Sec-Fetch-Dest", "iframe"},
                              {"Referer", origin("home") + "/"}}));
   CHECK(isPage(frame));
   CHECK_FALSE(sentOn(frame));
   CHECK(variesByDest(frame));

   auto fetched = t.http(asked("http", "GET", "/", {}));
   CHECK(isPage(fetched));
   CHECK_FALSE(sentOn(fetched));
   CHECK(variesByDest(fetched));

   auto script = t.http(asked("http", "GET", "/",
                              {{"Sec-Fetch-Dest", "empty"},
                               {"Sec-Fetch-Mode", "cors"},
                               {"Sec-Fetch-Site", "same-origin"}}));
   CHECK(isPage(script));
   CHECK(variesByDest(script));

   auto missing = t.http(asked("http", "GET", "/no-such-page", {}));
   CHECK(replyStatus(missing) == 404);
   CHECK(variesByDest(missing));
}

TEST_CASE("where visitors must sign in, a tab is still sent into the dock")
{
   DefaultTestChain t;
   dockDeclares(t);
   const std::string on = R"({"required":true})";
   REQUIRE(replyStatus(t.http(HttpRequest{.host        = "x-http.psibase.io",
                                          .method      = "PUT",
                                          .target      = "/identity_gate",
                                          .contentType = "application/json",
                                          .body = std::vector<char>(on.begin(), on.end())})) ==
           200);

   auto fetched = t.http(asked("http", "GET", "/", {}));
   REQUIRE(replyStatus(fetched) == 401);
   CHECK(variesByDest(fetched));

   auto tab = tabOpens(t, "http", "/");
   CHECK(replyStatus(tab) == 303);
   CHECK(sentTo(tab) == "home.psibase.io/@http/");
}
