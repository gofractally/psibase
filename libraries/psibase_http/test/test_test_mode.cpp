// `--insecure-test-mode`: the refusals (psibase/testMode.hpp). The Rust
// node's rule, rust/node/psinode/src/run.rs `attach_vault`; its sentences
// are compared here word for word.

#include <psibase/testMode.hpp>

#include <catch2/catch_test_macros.hpp>

using namespace psibase::http;

namespace
{
   listen_spec http(const char* address, unsigned short port)
   {
      return tcp_listen_spec<false>{{boost::asio::ip::make_address(address), port}};
   }
   listen_spec https(const char* address, unsigned short port)
   {
      return tcp_listen_spec<true>{{boost::asio::ip::make_address(address), port}};
   }
   listen_spec local(const char* path)
   {
      return local_listen_spec{path};
   }
   std::optional<std::string> refusal(std::vector<std::string> hosts, std::vector<listen_spec> l)
   {
      return testModeRefusal(hosts, l);
   }
}  // namespace

TEST_CASE("test mode: the sentences are the Rust node's")
{
   CHECK(insecureTestModeWarning ==
         "INSECURE TEST MODE: the node's vault is unlocked without a passkey, from a value that "
         "is not secret, and no admin's touch is asked for. Its keys protect nothing");
   CHECK(oldDevSecretRefusal() ==
         "PSINODE_DEV_VAULT_SECRET is not read any more: a test node is started with "
         "--insecure-test-mode");
   CHECK(refusal({"example.com"}, {}) ==
         "--insecure-test-mode is refused on a node whose host is example.com (only localhost, a "
         "name under .localhost or under lvh.me, or a name without a dot). Unlock the vault with "
         "the admin passkey");
   CHECK(refusal({}, {http("0.0.0.0", 8080)}) ==
         "--insecure-test-mode is refused on a node that listens beyond this machine (http "
         "0.0.0.0:8080). Unlock the vault with the admin passkey");
}

TEST_CASE("test mode: names that only this machine resolves are taken")
{
   for (const char* host :
        {"localhost", "LOCALHOST", "localhost.", "psibase.localhost", "a.b.localhost",
         "Psibase.Localhost.", "lvh.me", "chain.lvh.me", "a.b.LVH.ME", "noah", "my-node", ""})
   {
      INFO(host);
      CHECK(!testModeHostIsPublic(host));
      CHECK(!refusal({host}, {}));
   }
}

TEST_CASE("test mode: a name others resolve is refused")
{
   for (const char* host :
        {"example.com", "psibase.io", "node.example.com.", "localhost.example.com",
         "notlocalhost.com", "xlvh.me", "lvh.me.example.com", "127.0.0.1", "10.0.0.5",
         "evil.localhost.com", "a.localhostx", "localhost.localdomain"})
   {
      INFO(host);
      CHECK(testModeHostIsPublic(host));
      auto text = refusal({"psibase.localhost", host}, {local("/tmp/s")});
      REQUIRE(text);
      CHECK(text->find(std::string("whose host is ") + host + " (") != std::string::npos);
   }
}

TEST_CASE("test mode: the first public name is the one named")
{
   auto text = refusal({"a", "one.example", "two.example"}, {});
   REQUIRE(text);
   CHECK(text->find("one.example") != std::string::npos);
   CHECK(text->find("two.example") == std::string::npos);
}

TEST_CASE("test mode: listeners on this machine alone are taken")
{
   CHECK(!refusal({}, {}));
   CHECK(!refusal({}, {local("/tmp/socket")}));
   CHECK(!refusal({}, {http("127.0.0.1", 8080)}));
   CHECK(!refusal({}, {http("127.5.6.7", 0)}));
   CHECK(!refusal({}, {https("127.0.0.1", 8443)}));
   CHECK(!refusal({}, {http("::1", 8080)}));
   CHECK(!refusal({"psibase.localhost"},
                  {local("/tmp/socket"), http("127.0.0.1", 8080), https("::1", 8443)}));
}

TEST_CASE("test mode: a listener beyond this machine is refused")
{
   struct Case
   {
      listen_spec spec;
      const char* named;
   };
   for (const auto& c :
        {Case{http("0.0.0.0", 8080), "(http 0.0.0.0:8080)"},
         Case{https("0.0.0.0", 8443), "(https 0.0.0.0:8443)"},
         Case{http("192.168.1.4", 80), "(http 192.168.1.4:80)"},
         Case{http("128.0.0.1", 80), "(http 128.0.0.1:80)"},
         Case{http("126.255.255.255", 80), "(http 126.255.255.255:80)"},
         Case{http("::", 8080), "(http [::]:8080)"}, Case{https("::2", 1), "(https [::2]:1)"},
         Case{http("fe80::1", 8080), "(http [fe80::1]:8080)"},
         // (not this machine by the Rust node's rule either)
         Case{http("::ffff:127.0.0.1", 8080), "(http [::ffff:127.0.0.1]:8080)"}})
   {
      INFO(c.named);
      auto text = refusal({"psibase.localhost"}, {local("/tmp/s"), http("127.0.0.1", 1), c.spec});
      REQUIRE(text);
      CHECK(text->find(c.named) != std::string::npos);
      CHECK(text->starts_with(
          "--insecure-test-mode is refused on a node that listens beyond this machine ("));
   }
}

TEST_CASE("test mode: the name is judged before the listeners")
{
   auto text = refusal({"example.com"}, {http("0.0.0.0", 8080)});
   REQUIRE(text);
   CHECK(text->find("whose host is example.com") != std::string::npos);
}

TEST_CASE("test mode: every host name the node was given")
{
   using V = std::vector<std::string>;
   V argv{"--peer",        "a:1",         "-o",          "one.example",
          "-otwo.example", "--host",      "three.test",  "--host=four.test",
          "--p2p",         "--hostile=x", "--other-opt", "-x"};
   V config{"five.test"};
   CHECK(testModeHostNames(&argv, &config) ==
         V{"one.example", "two.example", "three.test", "four.test", "five.test"});
   CHECK(testModeHostNames(nullptr, &config) == V{"five.test"});
   CHECK(testModeHostNames(&argv, nullptr) ==
         V{"one.example", "two.example", "three.test", "four.test"});
   CHECK(testModeHostNames(nullptr, nullptr).empty());
   // the command line does not hide the file here
   V    localArgv{"--host", "psibase.localhost"};
   V    publicConfig{"example.com"};
   auto names = testModeHostNames(&localArgv, &publicConfig);
   CHECK(testModeRefusal(names, {}));
   // a name at the very end, with nothing after the option
   V cut{"--host"};
   CHECK(testModeHostNames(&cut, nullptr).empty());
}
