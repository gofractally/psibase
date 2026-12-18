// The page that the node names as the reader of an answer
// (psibase/siblingPage.hpp): the cases of the Rust node's tests of
// `sibling_page` (rust/node/psinode-http/src/handle_request.rs), on the C++
// node's twin, and the node's own names as psinode reads them.

#include <psibase/siblingPage.hpp>

#include <boost/beast/http/empty_body.hpp>
#include <boost/beast/http/message.hpp>

#include <catch2/catch_all.hpp>

#include <optional>
#include <string>
#include <vector>

using namespace psibase::http;
namespace bhttp = boost::beast::http;

namespace
{
   // The names the node of these tests answers to
   const std::vector<std::string> HOSTS = {"net.example", "psibase.localhost", "example.com",
                                           "psibase.example"};

   using Response = bhttp::response<bhttp::empty_body>;

   std::optional<std::string> header(const Response& res, bhttp::field name)
   {
      auto pos = res.find(name);
      if (pos == res.end())
         return std::nullopt;
      return std::string(pos->value());
   }

   struct Answers
   {
      Response served;
      Response failed;
   };

   // A service's answer that anyone may read, as the node sends it to a
   // page of `origin` that asked `host`; and the node's own answer to a
   // run of that page's request that failed.
   Answers answers(std::string_view                host,
                   std::optional<std::string_view> origin,
                   bool                            secure,
                   const std::vector<std::string>& hosts      = HOSTS,
                   bool                            proxyHttps = false)
   {
      std::string sibling;
      if (origin && siblingPage(*origin, host, secure, proxyHttps, hosts))
         sibling = std::string(*origin);
      Answers result;
      result.served.set(bhttp::field::access_control_allow_origin, "*");
      result.served.set(bhttp::field::access_control_allow_headers, "*");
      fixSiblingCors(result.served, sibling, "content-type");
      failureForSibling(result.failed, sibling);
      return result;
   }

   void checkNamed(std::string_view                host,
                   std::string_view                origin,
                   bool                            secure,
                   const std::vector<std::string>& hosts      = HOSTS,
                   bool                            proxyHttps = false)
   {
      INFO(origin << " of " << host);
      auto both = answers(host, origin, secure, hosts, proxyHttps);
      for (const Response* answer : {&both.served, &both.failed})
      {
         CHECK(header(*answer, bhttp::field::access_control_allow_origin) == std::string(origin));
         CHECK(header(*answer, bhttp::field::access_control_allow_credentials) == "true");
         CHECK(header(*answer, bhttp::field::vary) == "Origin");
      }
      // With credentials a browser reads "*" in the allowed headers as a name
      CHECK(header(both.served, bhttp::field::access_control_allow_headers) == "content-type");
   }

   // Nothing of either answer names the page.
   void checkNotNamed(std::string_view                host,
                      std::optional<std::string_view> origin,
                      bool                            secure,
                      const std::vector<std::string>& hosts      = HOSTS,
                      bool                            proxyHttps = false)
   {
      INFO(origin.value_or("(no origin)") << " of " << host);
      auto both = answers(host, origin, secure, hosts, proxyHttps);
      CHECK(header(both.served, bhttp::field::access_control_allow_origin) == "*");
      CHECK(header(both.served, bhttp::field::access_control_allow_credentials) == std::nullopt);
      CHECK(header(both.served, bhttp::field::vary) == std::nullopt);
      CHECK(header(both.served, bhttp::field::access_control_allow_headers) == "*");
      CHECK(header(both.failed, bhttp::field::access_control_allow_origin) == std::nullopt);
      CHECK(header(both.failed, bhttp::field::access_control_allow_credentials) == std::nullopt);
      CHECK(header(both.failed, bhttp::field::vary) == std::nullopt);
   }
}  // namespace

TEST_CASE("an answer names the Supervisor and the node-local pages", "[sibling]")
{
   checkNamed("tokens.net.example", "https://supervisor.net.example", true);
   checkNamed("tokens.net.example", "https://x-admin.net.example", true);
   // (behind a proxy on the node's socket)
   checkNamed("tokens.net.example", "https://supervisor.net.example", false);
   checkNamed("tokens.net.example:8443", "https://x-admin.net.example:8443", true);
   checkNamed("tokens.psibase.localhost", "http://supervisor.psibase.localhost", false);
   checkNamed("tokens.psibase.localhost:8080", "http://x-admin.psibase.localhost:8080", false);
}

TEST_CASE("an answer does not name a page of an app", "[sibling]")
{
   for (std::string_view origin :
        {"https://homepage.net.example", "https://supervisorx.net.example",
         "https://xadmin.net.example", "https://x.net.example", "https://-x-.net.example",
         "https://net.example"})
      checkNotNamed("tokens.net.example", origin, true);
}

TEST_CASE("an answer does not name a page over plain http", "[sibling]")
{
   for (std::string_view origin : {"http://supervisor.net.example", "http://x-admin.net.example"})
      checkNotNamed("tokens.net.example", origin, false);
}

TEST_CASE("an answer does not name a page at another port", "[sibling]")
{
   checkNotNamed("tokens.net.example", "https://supervisor.net.example:8443", true);
   checkNotNamed("tokens.net.example:8443", "https://x-admin.net.example", true);
   checkNotNamed("tokens.psibase.localhost:8080", "http://supervisor.psibase.localhost:8081",
                 false);
   checkNotNamed("tokens.psibase.localhost", "http://supervisor.psibase.localhost", true);
}

TEST_CASE("an answer does not name a page under a name that is not the node's", "[sibling]")
{
   checkNotNamed("tokens.other.example", "https://supervisor.other.example", true);
   checkNotNamed("example.com", "https://supervisor.com", true);
   checkNotNamed("example.com", "https://x-admin.com", true);
   checkNotNamed("psibase.example", "https://supervisor.example", true);
   checkNotNamed("app.example.com", "https://supervisor.badexample.com", true);
}

TEST_CASE("an answer to no page and to the host's own page is as it was", "[sibling]")
{
   checkNotNamed("tokens.net.example", std::nullopt, true);
   checkNotNamed("tokens.net.example", "https://tokens.net.example", true);
   checkNotNamed("tokens.net.example", "https://elsewhere.example", true);
   // A node-local service answers for itself
   checkNotNamed("x-admin.net.example", "https://supervisor.net.example", true);
}

TEST_CASE("what a service says of another page is left alone", "[sibling]")
{
   REQUIRE(siblingPage("https://supervisor.net.example", "tokens.net.example", true, false, HOSTS));
   const std::string sibling = "https://supervisor.net.example";
   // no word of the service: none of the node
   Response none;
   fixSiblingCors(none, sibling, "");
   CHECK(header(none, bhttp::field::access_control_allow_origin) == std::nullopt);
   CHECK(header(none, bhttp::field::access_control_allow_credentials) == std::nullopt);
   // another page named by the service
   Response other;
   other.set(bhttp::field::access_control_allow_origin, "https://homepage.net.example");
   fixSiblingCors(other, sibling, "");
   CHECK(header(other, bhttp::field::access_control_allow_origin) ==
         "https://homepage.net.example");
   CHECK(header(other, bhttp::field::access_control_allow_credentials) == std::nullopt);
}

TEST_CASE("a node that was not told its names names no page", "[sibling]")
{
   const std::vector<std::string> none;
   checkNotNamed("tokens.net.example", "https://supervisor.net.example", true, none);
   checkNotNamed("tokens.psibase.localhost", "http://x-admin.psibase.localhost", false, none);
   // (an empty name in the list is no name: nodeHostNames drops it)
   CHECK(nodeHostNames(std::vector<std::string>{"", "."}).empty());
}

TEST_CASE("a name that ends with the node's name is not under it", "[sibling]")
{
   const std::vector<std::string> hosts = {"psiber.net"};
   checkNamed("tokens.psiber.net", "https://supervisor.psiber.net", true, hosts);
   // the page is under another name that ends the same
   checkNotNamed("tokens.psiber.net", "https://supervisor.evilpsiber.net", true, hosts);
   checkNotNamed("tokens.evilpsiber.net", "https://supervisor.evilpsiber.net", true, hosts);
   checkNotNamed("tokens.psiber.net", "https://supervisorpsiber.net", true, hosts);
   checkNotNamed("tokens.psiber.net", "https://x-evilpsiber.net", true, hosts);
   // two labels under the node's name
   checkNotNamed("tokens.psiber.net", "https://supervisor.a.psiber.net", true, hosts);
   checkNotNamed("a.tokens.psiber.net", "https://supervisor.psiber.net", true, hosts);
}

TEST_CASE("upper case in the origin's host or the host asked is the same name", "[sibling]")
{
   checkNamed("Tokens.NET.Example", "https://Supervisor.Net.EXAMPLE", true);
   checkNamed("TOKENS.net.example:8443", "https://X-Admin.net.example:8443", true);
   // the node's names as they were given
   const auto hosts = nodeHostNames(std::vector<std::string>{"Net.Example."});
   REQUIRE(hosts == std::vector<std::string>{"net.example"});
   checkNamed("tokens.net.example", "https://supervisor.net.example", true, hosts);
   // the scheme is not a name: only "https" and "http" as browsers write them
   checkNotNamed("tokens.net.example", "HTTPS://supervisor.net.example", true);
}

TEST_CASE("a name with a dot at its end is not one of the node's", "[sibling]")
{
   // (as the Rust node: the name asked is taken as it is given, and
   // "tokens.net.example." is not one label under "net.example")
   checkNotNamed("tokens.net.example.", "https://supervisor.net.example", true);
   checkNotNamed("tokens.net.example", "https://supervisor.net.example.", true);
   checkNotNamed("tokens.net.example.", "https://supervisor.net.example.", true);
}

TEST_CASE("an origin with a path, a user or an address is no page", "[sibling]")
{
   checkNotNamed("tokens.net.example", "https://supervisor.net.example/", true);
   checkNotNamed("tokens.net.example", "https://supervisor.net.example/page", true);
   checkNotNamed("tokens.net.example", "https://user@supervisor.net.example", true);
   checkNotNamed("tokens.net.example", "https://user:pw@supervisor.net.example", true);
   checkNotNamed("tokens.net.example", "https://supervisor.net.example:", true);
   checkNotNamed("tokens.net.example", "https://supervisor.net.example:port", true);
   checkNotNamed("tokens.net.example", "https://supervisor.net.example:99999", true);
   checkNotNamed("tokens.net.example", "supervisor.net.example", true);
   checkNotNamed("tokens.net.example", "null", true);
   checkNotNamed("tokens.net.example", "https://", true);
   // IPv6 and IPv4 literals
   checkNotNamed("[::1]", "https://[::1]", true);
   checkNotNamed("[::1]:8443", "https://supervisor.net.example:8443", true);
   checkNotNamed("tokens.net.example", "https://[2001:db8::1]", true);
   const std::vector<std::string> v4 = {"0.1"};
   checkNotNamed("127.0.0.1", "https://supervisor.0.1", true, v4);
}

TEST_CASE("a proxy's word that the connection is https", "[sibling]")
{
   CHECK(proxySaysHttps("https", std::nullopt));
   CHECK(proxySaysHttps(" HTTPS ", std::nullopt));
   CHECK(!proxySaysHttps("http", std::nullopt));
   // X-Forwarded-Proto, where it is there, is the one that counts
   CHECK(!proxySaysHttps("http", "proto=https"));
   CHECK(proxySaysHttps(std::nullopt, "for=1.2.3.4;proto=https;by=5.6.7.8"));
   CHECK(proxySaysHttps(std::nullopt, "for=1.2.3.4, Proto=HTTPS"));
   CHECK(proxySaysHttps(std::nullopt, "for=1.2.3.4; \"proto=https\""));
   CHECK(!proxySaysHttps(std::nullopt, "for=1.2.3.4;proto=http"));
   CHECK(!proxySaysHttps(std::nullopt, std::nullopt));
   // On a UNIX socket with no word from a proxy, a host asked without a
   // port is at the default port of the page's scheme; with the proxy's
   // word it is at 443
   checkNamed("tokens.psibase.localhost", "http://supervisor.psibase.localhost", false);
   checkNotNamed("tokens.psibase.localhost", "http://supervisor.psibase.localhost", false, HOSTS,
                 true);
   checkNamed("tokens.psibase.localhost", "https://supervisor.psibase.localhost", false, HOSTS,
              true);
}

TEST_CASE("the node's own names as psinode reads them", "[sibling][hosts]")
{
   using V = std::vector<std::string>;
   auto of = [](const V& argv) { return nodeHostNamesOf(&argv, nullptr); };
   // the forms x-admin takes
   CHECK(of({"--host", "net.example"}) == V{"net.example"});
   CHECK(of({"--host=net.example"}) == V{"net.example"});
   CHECK(of({"-o", "net.example"}) == V{"net.example"});
   CHECK(of({"-onet.example"}) == V{"net.example"});
   CHECK(of({"--host", "a.example", "--host", "psibase.localhost", "--p2p"}) ==
         V{"a.example", "psibase.localhost"});
   CHECK(of({"--peer", "--host", "--host", "Net.Example.", "--p2p=off", "--admin-reset-passkey"}) ==
         V{"net.example"});
   CHECK(of({"--peer=wss://x.example", "--p2p"}).empty());
   // what x-admin would not take gives no names at all
   CHECK(of({"--host", "net.example", "--unknown"}).empty());
   CHECK(of({"--host", "net.example", "positional"}).empty());
   CHECK(of({"--hostnet.example"}).empty());
   CHECK(of({"--host"}).empty());
   CHECK(of({"--host", "net.example", "--p2px"}).empty());
   // the configuration's `host`, when the command line gave none
   const V config = {"Cfg.Example"};
   const V noArgs;
   CHECK(nodeHostNamesOf(nullptr, &config) == V{"cfg.example"});
   CHECK(nodeHostNamesOf(&noArgs, &config) == V{"cfg.example"});
   const V cli = {"--host", "cli.example"};
   CHECK(nodeHostNamesOf(&cli, &config) == V{"cli.example"});
   const V bad = {"--nonsense"};
   CHECK(nodeHostNamesOf(&bad, &config).empty());
   CHECK(nodeHostNamesOf(nullptr, nullptr).empty());
}
