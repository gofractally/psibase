#include <psibase/UsageMeter.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <psibase/Socket.hpp>
#include <psio/key.hpp>

#include <algorithm>
#include <cstdio>
#include <cstdlib>

#include <atomic>
#include <map>
#include <thread>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   const psibase::storage::database_config dbConfig{1 << 27, 1 << 27, 1 << 27, 1 << 27};

   IPAddress ip(std::string_view text)
   {
      return parseIPAddress(text).value();
   }
   SocketEndpoint tcp(std::string_view address, std::uint16_t port = 4000)
   {
      auto addr = ip(address);
      if (auto v4 = std::get_if<IPV4Address>(&addr))
         return IPV4Endpoint{*v4, port};
      return IPV6Endpoint{std::get<IPV6Address>(addr), port};
   }
   UsageIdentity id(std::string_view text)
   {
      return parseUsageIdentity(text).value();
   }
   using Forwarded = std::vector<std::optional<IPAddress>>;

   // A meter with a clock the test moves.
   struct TestMeter
   {
      std::uint64_t now = 1'000'000;
      UsageMeter    meter;
      explicit TestMeter(UsageSettings settings = {}) : meter(std::move(settings))
      {
         meter.clock = [this] { return now; };
      }
   };

   // What a reader of the table sees: the rows written so far.
   struct Stored
   {
      std::map<UsageIdentity, UsageRow> rows;
      void apply(const UsageMeter::Changes& changes)
      {
         for (const auto& identity : changes.removed)
            rows.erase(identity);
         for (const auto& row : changes.rows)
            rows[row.identity()] = row;
      }
      UsageCounters total() const
      {
         UsageCounters result;
         for (const auto& [_, row] : rows)
            result += row.total;
         return result;
      }
      const UsageRow* find(std::string_view text) const
      {
         auto pos = rows.find(id(text));
         return pos == rows.end() ? nullptr : &pos->second;
      }
   };

   UsageCounters sum(const std::vector<UsageRow>& rows)
   {
      UsageCounters result;
      for (const auto& row : rows)
         result += row.total;
      return result;
   }
}  // namespace

TEST_CASE("usage identity: addresses")
{
   CHECK(to_string(UsageIdentity::address(ip("203.0.113.7"))) == "ip:203.0.113.7");
   // IPv6 is counted by /64
   CHECK(UsageIdentity::address(ip("2001:db8:1:2:3:4:5:6")) == UsageIdentity::address(ip("2001:db8:1:2::1")));
   CHECK(to_string(UsageIdentity::address(ip("2001:db8:1:2:3:4:5:6"))) == "ip:2001:db8:1:2::/64");
   CHECK(UsageIdentity::address(ip("2001:db8:1:3::1")) != UsageIdentity::address(ip("2001:db8:1:2::1")));
   // IPv4-mapped IPv6 is the IPv4 address
   CHECK(UsageIdentity::address(ip("::ffff:203.0.113.7")) == UsageIdentity::address(ip("203.0.113.7")));
   // The zone is dropped
   IPV6Address zoned = std::get<IPV6Address>(ip("fe80::1"));
   zoned.zone        = 7;
   CHECK(UsageIdentity::address(zoned) == UsageIdentity::address(ip("fe80::2")));
}

TEST_CASE("an address prefix may be written with any address inside it")
{
   auto contains = [](std::string_view prefix, std::string_view address)
   { return parseIPAddressPrefix(prefix).value().contains(ip(address)); };
   CHECK(contains("10.0.0.0/8", "10.200.1.1"));
   CHECK(!contains("10.0.0.0/8", "11.0.0.1"));
   CHECK(contains("10.0.0.0/12", "10.15.255.255"));
   CHECK(!contains("10.0.0.0/12", "10.16.0.1"));
   // Bits beyond the length do not matter: 10.1.2.3/12 is 10.0.0.0/12
   CHECK(contains("10.1.2.3/12", "10.1.2.3"));
   CHECK(contains("10.1.2.3/12", "10.0.0.1"));
   CHECK(contains("10.1.2.3/12", "10.15.255.255"));
   CHECK(!contains("10.1.2.3/12", "10.16.0.1"));
   CHECK(contains("fd12:3456::1/10", "fd00::1"));
   CHECK(!contains("fd12:3456::1/10", "fe00::1"));
   // An address of the other family is in no prefix
   CHECK(!contains("10.0.0.0/8", "fd00::1"));
}

TEST_CASE("usage identity: text form is validated")
{
   for (std::string_view good :
        {"local:unix", "local:loopback", "local:node", "local:unknown", "ip:203.0.113.7",
         "ip:2001:db8:1:2::/64", "account:alice", "account:x-admin", "peer:203.0.113.9",
         "peer:loopback", "peer:unix", "overflow:ip", "expired:account"})
   {
      INFO(good);
      auto parsed = parseUsageIdentity(good);
      REQUIRE(parsed);
      CHECK(to_string(*parsed) == good);
   }
   std::string tooLong = "account:" + std::string(200, 'a');
   for (std::string_view bad :
        std::initializer_list<std::string_view>{"", "ip", "ip:", ":alice", "bogus:alice", "local:root", "ip:999.1.1.1",
         "ip:203.0.113.007", "ip:2001:db8:1:2::1", "ip:2001:db8:1:2:3::/64", "ip:2001:db8::/48",
         "ip:::ffff:1.2.3.4/64", "account:Alice", "account:alice bob", "account:", "guest:abc",
         "overflow:overflow", "overflow:nothing", "ip:203.0.113.7\n", tooLong})
   {
      INFO(bad);
      CHECK(!parseUsageIdentity(bad));
   }
   CHECK(!isValid(UsageIdentity{UsageKind::account, std::string("a\0b", 3)}));
}

TEST_CASE("usage identity: forwarding headers only from trusted proxies")
{
   std::vector<IPAddressPrefix> none;
   std::vector<IPAddressPrefix> proxies{parseIPAddressPrefix("10.0.0.0/8").value()};

   // No endpoint: nobody we can name
   CHECK(UsageIdentity::resolve(std::nullopt, {}, none) == id("local:unknown"));
   // Local transports without headers
   CHECK(UsageIdentity::resolve(LocalEndpoint{"/run/psinode.sock"}, {}, none) == id("local:unix"));
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), {}, none) == id("local:loopback"));
   CHECK(UsageIdentity::resolve(tcp("::1"), {}, none) == id("local:loopback"));
   // A direct client
   CHECK(UsageIdentity::resolve(tcp("203.0.113.7"), {}, none) == id("ip:203.0.113.7"));

   // A direct client cannot name itself: its headers are ignored
   CHECK(UsageIdentity::resolve(tcp("203.0.113.7"), Forwarded{ip("198.51.100.1")}, none) ==
         id("ip:203.0.113.7"));
   CHECK(UsageIdentity::resolve(tcp("203.0.113.7"), Forwarded{ip("127.0.0.1")}, proxies) ==
         id("ip:203.0.113.7"));

   // Behind a local reverse proxy
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), Forwarded{ip("198.51.100.1")}, none) ==
         id("ip:198.51.100.1"));
   CHECK(UsageIdentity::resolve(LocalEndpoint{"sock"}, Forwarded{ip("198.51.100.1")}, none) ==
         id("ip:198.51.100.1"));
   // The right-most address that is not itself a trusted proxy: what the
   // client wrote to the left of it is not believed.
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), Forwarded{ip("1.1.1.1"), ip("198.51.100.1")}, none) ==
         id("ip:198.51.100.1"));
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"),
                        Forwarded{ip("1.1.1.1"), ip("198.51.100.1"), ip("10.1.2.3")}, proxies) ==
         id("ip:198.51.100.1"));
   // An unconfigured intermediate is the nearest party we cannot vouch for
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"),
                        Forwarded{ip("1.1.1.1"), ip("198.51.100.1"), ip("10.1.2.3")}, none) ==
         id("ip:10.1.2.3"));
   // A configured proxy that is not local
   CHECK(UsageIdentity::resolve(tcp("10.1.2.3"), Forwarded{ip("198.51.100.1")}, proxies) ==
         id("ip:198.51.100.1"));
   CHECK(UsageIdentity::resolve(tcp("10.1.2.3"), Forwarded{ip("198.51.100.1")}, none) ==
         id("ip:10.1.2.3"));
   // Every hop trusted: the transport peer
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), Forwarded{ip("10.1.2.3"), ip("127.0.0.1")}, proxies) ==
         id("local:loopback"));
   CHECK(UsageIdentity::resolve(tcp("10.1.2.3"), Forwarded{ip("10.9.9.9")}, proxies) ==
         id("ip:10.1.2.3"));
   // An entry that is not an address ends the walk at the proxy
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), Forwarded{ip("198.51.100.1"), std::nullopt}, none) ==
         id("local:loopback"));
   // IPv6 clients behind a proxy are counted by /64
   CHECK(UsageIdentity::resolve(tcp("127.0.0.1"), Forwarded{ip("2001:db8:1:2:3:4:5:6")}, none) ==
         id("ip:2001:db8:1:2::/64"));

   // Peer connections are named by the address of the connection
   CHECK(UsageIdentity::peer(tcp("203.0.113.9", 8080)) == id("peer:203.0.113.9"));
   CHECK(UsageIdentity::peer(tcp("127.0.0.1")) == id("peer:loopback"));
   CHECK(UsageIdentity::peer(SocketEndpoint{LocalEndpoint{"x"}}) == id("peer:unix"));
   CHECK(UsageIdentity::peer(std::nullopt) == id("peer:unknown"));
}

TEST_CASE("usage retention grows with use, between a floor and a cap")
{
   UsageRetention r;
   UsageCounters  none;
   CHECK(r.seconds(none) == r.base);
   UsageCounters one;
   one.requests  = 1;
   one.requestNs = 2'500'000;  // 2 ms
   one.bytesIn   = 300;
   CHECK(usageUnits(one) == 3);
   CHECK(r.seconds(one) == r.base + 3 * r.perUnit);
   UsageCounters heavy = one;
   heavy.bytesOut      = 65536ull * 1000;
   heavy.trxPushed     = 50;
   heavy.trialNs       = 400'000'000;
   CHECK(usageUnits(heavy) == 3 + 1000 + 50 + 400);
   CHECK(r.seconds(heavy) > r.seconds(one));
   UsageCounters huge;
   huge.requests = ~std::uint64_t{0};
   huge.bytesIn  = ~std::uint64_t{0};
   CHECK(r.seconds(huge) == r.max);
}

TEST_CASE("usage meter: attribution")
{
   TestMeter t;
   auto      alice = t.meter.find(id("account:alice"));
   auto      addr  = t.meter.find(id("ip:203.0.113.7"));
   REQUIRE(alice);
   REQUIRE(addr);
   CHECK(alice != addr);
   CHECK(t.meter.find(id("account:alice")) == alice);
   CHECK(t.meter.find(id("account:alice"), alice) == alice);
   CHECK(t.meter.find(id("ip:203.0.113.7"), alice) == addr);
   // An identity that is not valid is not used as a key
   CHECK(t.meter.find(UsageIdentity{UsageKind::account, "Not A Name"})->identity ==
         id("local:unknown"));

   alice->add(UsageField::requests, 2);
   alice->add(UsageField::bytesIn, 100);
   alice->add(UsageField::requestNs, std::chrono::nanoseconds(5000));
   alice->add(UsageField::requestNs, std::chrono::nanoseconds(-1));  // ignored
   addr->add(UsageField::requests, 1);

   Stored stored;
   stored.apply(t.meter.collect());
   auto a = stored.find("account:alice");
   REQUIRE(a);
   CHECK(a->total.requests == 2);
   CHECK(a->total.bytesIn == 100);
   CHECK(a->total.requestNs == 5000);
   CHECK(a->current == a->total);
   CHECK(a->firstSeen == t.now);
   CHECK(a->lastSeen == t.now);
   CHECK(a->keepUntil == t.now + t.meter.settings().retention.seconds(a->total));
   REQUIRE(stored.find("ip:203.0.113.7"));
   CHECK(stored.find("ip:203.0.113.7")->total.requests == 1);

   // Nothing changed: nothing is written
   auto idle = t.meter.collect();
   CHECK(idle.rows.empty());
   CHECK(idle.removed.empty());

   // A record that counted nothing is not written, and is forgotten once
   // nobody holds it: a client whose requests are all charged to an account
   // leaves no record of its address.
   {
      auto unused = t.meter.find(id("ip:203.0.113.99"));
      auto held   = t.meter.collect();
      CHECK(held.rows.empty());
      CHECK(!unused->detached());
      CHECK(t.meter.find(id("ip:203.0.113.99")) == unused);
   }
   auto dropped = t.meter.collect();
   CHECK(dropped.rows.empty());
   CHECK(dropped.removed.empty());
   stored.apply(dropped);
   CHECK(!stored.find("ip:203.0.113.99"));
   CHECK(!stored.find("expired:ip"));
   CHECK(t.meter.totals()[1].records == 1);

   // Off: no handles at all
   UsageSettings off;
   off.enabled = false;
   UsageMeter disabled{off};
   CHECK(!disabled.find(id("account:alice")));
   CHECK(!disabled.node());
   CHECK(!disabled.runOrigin(1));
   CHECK(disabled.collect().rows.empty());
}

TEST_CASE("usage meter: a request with no session is counted against its address and its host")
{
   TestMeter t;
   auto      addr  = t.meter.find(id("ip:203.0.113.7"));
   auto      host  = t.meter.find(id("host:tokens"));
   auto      alice = t.meter.find(id("account:tokens"));
   REQUIRE(host);
   CHECK(host != alice);
   auto both = t.meter.together(addr, host);
   REQUIRE(both);
   CHECK(both != addr);
   CHECK(both->combined());
   CHECK(!addr->combined());
   CHECK(both->identity == id("ip:203.0.113.7"));
   // It is not one of the meter's records
   CHECK(t.meter.find(id("ip:203.0.113.7")) == addr);
   CHECK(t.meter.find(id("ip:203.0.113.7"), both) == addr);
   // Nothing to combine: the record itself
   CHECK(t.meter.together(addr, nullptr) == addr);
   CHECK(t.meter.together(addr, addr) == addr);

   both->add(UsageField::requests, 3);
   both->add(UsageField::bytesIn, 70);
   addr->add(UsageField::requests, 1);
   // Combined again, each record is still counted once
   auto other = t.meter.find(id("host:symbol"));
   t.meter.together(both, other)->add(UsageField::requests, 10);

   Stored stored;
   stored.apply(t.meter.collect());
   REQUIRE(stored.find("ip:203.0.113.7"));
   REQUIRE(stored.find("host:tokens"));
   REQUIRE(stored.find("host:symbol"));
   CHECK(stored.find("ip:203.0.113.7")->total.requests == 14);
   CHECK(stored.find("ip:203.0.113.7")->total.bytesIn == 70);
   CHECK(stored.find("host:tokens")->total.requests == 13);
   CHECK(stored.find("host:tokens")->total.bytesIn == 70);
   CHECK(stored.find("host:symbol")->total.requests == 10);
   // The account of the same name is another identity, and was not charged
   auto account = stored.find("account:tokens");
   CHECK((!account || account->total.requests == 0));
}

TEST_CASE("usage meter: recent windows")
{
   UsageSettings settings;
   settings.windowSeconds = 100;
   TestMeter t{settings};
   t.now      = 1000;
   auto alice = t.meter.find(id("account:alice"));
   Stored stored;

   alice->add(UsageField::requests, 3);
   stored.apply(t.meter.collect());
   CHECK(stored.find("account:alice")->window == 10);
   CHECK(stored.find("account:alice")->current.requests == 3);
   CHECK(stored.find("account:alice")->previous.requests == 0);

   t.now = 1050;
   alice->add(UsageField::requests, 2);
   stored.apply(t.meter.collect());
   CHECK(stored.find("account:alice")->current.requests == 5);

   // The next window
   t.now = 1100;
   alice->add(UsageField::requests, 7);
   stored.apply(t.meter.collect());
   CHECK(stored.find("account:alice")->window == 11);
   CHECK(stored.find("account:alice")->current.requests == 7);
   CHECK(stored.find("account:alice")->previous.requests == 5);
   CHECK(stored.find("account:alice")->total.requests == 12);

   // Two windows later the earlier use is no longer recent
   t.now = 1300;
   alice->add(UsageField::requests, 1);
   stored.apply(t.meter.collect());
   CHECK(stored.find("account:alice")->window == 13);
   CHECK(stored.find("account:alice")->current.requests == 1);
   CHECK(stored.find("account:alice")->previous.requests == 0);
   CHECK(stored.find("account:alice")->total.requests == 13);
}

TEST_CASE("usage meter: small visitors are dropped first, heavier ones kept longer")
{
   UsageSettings settings;
   settings.retention = {.base = 100, .perUnit = 10, .max = 1000};
   TestMeter t{settings};
   Stored    stored;
   auto      charge = [&](std::string_view who, std::uint64_t requests)
   { t.meter.find(id(who))->add(UsageField::requests, requests); };
   charge("ip:203.0.113.1", 1);      // kept 110 s
   charge("ip:203.0.113.2", 20);     // kept 300 s
   charge("account:alice", 5000);    // kept 1000 s (the cap)
   stored.apply(t.meter.collect());
   UsageCounters all = stored.total();
   CHECK(all.requests == 5021);
   CHECK(stored.find("ip:203.0.113.1")->keepUntil == t.now + 110);
   CHECK(stored.find("ip:203.0.113.2")->keepUntil == t.now + 300);
   CHECK(stored.find("account:alice")->keepUntil == t.now + 1000);

   t.now += 109;
   stored.apply(t.meter.collect());
   CHECK(stored.find("ip:203.0.113.1"));
   t.now += 1;
   stored.apply(t.meter.collect());
   CHECK(!stored.find("ip:203.0.113.1"));
   CHECK(stored.find("ip:203.0.113.2"));
   // Its counts are in the kind's `expired` row: the totals are unchanged
   REQUIRE(stored.find("expired:ip"));
   CHECK(stored.find("expired:ip")->total.requests == 1);
   CHECK(stored.find("expired:ip")->keepUntil == 0);
   // ... as old use, not as recent use
   CHECK(isZero(stored.find("expired:ip")->current));
   CHECK(stored.total() == all);

   // Coming back resets the wait
   t.now += 150;
   charge("ip:203.0.113.2", 1);
   stored.apply(t.meter.collect());
   t.now += 250;
   stored.apply(t.meter.collect());
   CHECK(stored.find("ip:203.0.113.2"));
   CHECK(stored.find("ip:203.0.113.2")->total.requests == 21);
   t.now += 100;
   stored.apply(t.meter.collect());
   CHECK(!stored.find("ip:203.0.113.2"));
   CHECK(stored.find("expired:ip")->total.requests == 22);
   CHECK(stored.find("account:alice"));

   t.now += 1000;
   stored.apply(t.meter.collect());
   CHECK(!stored.find("account:alice"));
   CHECK(stored.find("expired:account")->total.requests == 5000);
   CHECK(stored.total().requests == 5022);

   // A dropped visitor who returns starts a new record
   charge("ip:203.0.113.1", 4);
   stored.apply(t.meter.collect());
   CHECK(stored.find("ip:203.0.113.1")->total.requests == 4);
   CHECK(stored.find("ip:203.0.113.1")->firstSeen == t.now);
   CHECK(stored.total().requests == 5026);
}

TEST_CASE("usage meter: the table is bounded and eviction keeps totals exact")
{
   UsageSettings settings;
   settings.maxRecords = 16;
   TestMeter t{settings};
   Stored    stored;
   std::uint64_t charged = 0;
   auto          charge  = [&](const UsageIdentity& who, std::uint64_t requests)
   {
      auto handle = t.meter.find(who);
      handle->add(UsageField::requests, requests);
      charged += requests;
      return handle;
   };
   auto address = [](unsigned n)
   { return UsageIdentity::address(IPV4Address{{198, 51, static_cast<std::uint8_t>(n >> 8),
                                         static_cast<std::uint8_t>(n)}}); };

   // A heavy consumer, then a flood of one-request addresses
   auto heavy = charge(id("ip:203.0.113.7"), 100'000);
   charge(id("account:alice"), 3);
   for (unsigned n = 0; n < 15; ++n)
      charge(address(n), 1);
   // The kind is full: a newcomer is counted in the overflow record
   auto over = charge(address(1000), 1);
   CHECK(over->identity == id("overflow:ip"));
   CHECK(t.meter.totals()[1].kind == UsageKind::ip);
   CHECK(t.meter.totals()[1].records == 16);
   // Other kinds are not affected by a full one
   CHECK(t.meter.find(id("account:bob"))->identity == id("account:bob"));

   stored.apply(t.meter.collect());
   CHECK(stored.total().requests == charged);
   // The flush made room: an eighth of the kind, the soonest to expire
   CHECK(t.meter.totals()[1].records == 14);
   CHECK(stored.find("ip:203.0.113.7"));
   CHECK(stored.find("overflow:ip")->total.requests == 3);
   CHECK(heavy == t.meter.find(id("ip:203.0.113.7"), heavy));

   // The flood continues for many flushes: never more than the bound, the
   // heavy consumer stays, and every request is still in the totals.
   for (unsigned round = 0; round < 50; ++round)
   {
      t.now += 10;
      for (unsigned n = 0; n < 40; ++n)
         charge(address(2000 + round * 40 + n), 1);
      charge(id("ip:203.0.113.7"), 10);
      stored.apply(t.meter.collect());
      std::size_t ips = 0;
      for (const auto& [identity, _] : stored.rows)
         ips += identity.kind == UsageKind::ip;
      CHECK(ips <= 16);
      CHECK(stored.total().requests == charged);
   }
   REQUIRE(stored.find("ip:203.0.113.7"));
   CHECK(stored.find("ip:203.0.113.7")->total.requests == 100'500);
   CHECK(stored.find("account:alice")->total.requests == 3);
   CHECK(sum(t.meter.rows()).requests == charged);
   std::uint64_t byKind = 0;
   for (const auto& kind : t.meter.totals())
      byKind += kind.total.requests;
   CHECK(byKind == charged);
}

TEST_CASE("usage meter: counts added to an evicted record are not lost")
{
   UsageSettings settings;
   settings.maxRecords = 8;
   TestMeter t{settings};
   Stored    stored;
   // A connection keeps its handle
   auto held = t.meter.find(id("ip:198.51.100.1"));
   held->add(UsageField::bytesIn, 10);
   stored.apply(t.meter.collect());
   t.now += 5;
   for (unsigned n = 2; n < 10; ++n)
      t.meter.find(UsageIdentity::address(IPV4Address{{198, 51, 100, static_cast<std::uint8_t>(n)}}))
          ->add(UsageField::bytesIn, 1000);
   stored.apply(t.meter.collect());
   REQUIRE(held->detached());
   CHECK(!stored.find("ip:198.51.100.1"));
   CHECK(stored.total().bytesIn == 10 + 7 * 1000 + 1000);

   held->add(UsageField::bytesIn, 5);
   CHECK(sum(t.meter.rows()).bytesIn == 8015);
   stored.apply(t.meter.collect());
   CHECK(stored.total().bytesIn == 8015);
   // Whoever can look the identity up again gets a live record
   auto again = t.meter.find(id("ip:198.51.100.1"), held);
   CHECK(again != held);
   held->add(UsageField::bytesIn, 1);
   held.reset();
   stored.apply(t.meter.collect());
   stored.apply(t.meter.collect());
   CHECK(stored.total().bytesIn == 8016);
}

TEST_CASE("usage meter: run origins")
{
   TestMeter t;
   auto      alice = t.meter.find(id("account:alice"));
   t.meter.setRunOrigin(7, alice);
   CHECK(t.meter.runOrigin(7) == alice);
   CHECK(t.meter.runOrigin(7) == alice);  // a run may execute more than once
   // A run nobody remembers (posted before a restart)
   CHECK(t.meter.runOrigin(8)->identity == id("local:unknown"));
   t.meter.clearRunOrigin(7);
   CHECK(t.meter.runOrigin(7)->identity == id("local:unknown"));
   CHECK(t.meter.node()->identity == id("local:node"));
}

// A run posted for an account (gofractally/psibase#2368): what native does
// with a RunOriginRow written to nativeSession (applyRunOrigin, called from
// kvPut with the service whose code makes the write).
namespace
{
   const AccountNumber xRun{"x-run"};

   struct RunOriginFixture
   {
      TempDirectory  dir;
      SharedDatabase shared{dir.path / "db", dbConfig, psibase::storage::open_mode::create_new};
      WriterPtr      writer = shared.createWriter();
      Sockets        sockets{shared};
      SocketAutoCloseSet closing;
      Database           db{shared, shared.emptyRevision()};
      Database::Session  session = db.startWrite(writer);
      TestMeter          t;

      // What x-run::post does: the run's row, and, as native notes on that
      // write, the origin of whoever is executing (a timer callback is
      // nobody: the node).
      void postFromTimer(std::uint64_t run)
      {
         RunRow row{.id           = run,
                    .mode         = RunMode::rpc,
                    .maxTime      = MicroSeconds{1000},
                    .action       = {.sender = AccountNumber{"r-transact"},
                                     .service = AccountNumber{"r-transact"}},
                    .continuation = {.service = AccountNumber{"r-transact"},
                                     .method  = MethodNumber{"onRelease"}}};
         db.kvPutRaw(DbId::nativeSubjective, psio::to_key(runKey(run)), psio::to_pssz(row));
         t.meter.setRunOrigin(run, t.meter.node());
      }
      void write(const RunOriginRow& row, AccountNumber writer, bool local = true)
      {
         applyRunOrigin(&t.meter, db, writer, local, psio::to_key(row.key()), psio::to_pssz(row));
      }
      // What BlockContext::callRun charges a speculative run and its verify
      // runs with: to the run's origin.
      void charge(std::uint64_t run)
      {
         auto who = t.meter.runOrigin(run);
         who->add(UsageField::trxPushed, 1);
         who->add(UsageField::trialOk, 1);
         who->add(UsageField::trialNs, 1000);
         who->add(UsageField::verifyRuns, 2);
      }
   };
}  // namespace

TEST_CASE("usage meter: a run posted for an account is charged to it, not to the node")
{
   RunOriginFixture f;
   // In the section that posts the run, before it commits: x-run::postFor
   f.db.checkoutSubjective();
   f.postFromTimer(7);
   f.postFromTimer(8);
   CHECK(f.t.meter.runOrigin(7)->identity == id("local:node"));
   f.write(RunOriginRow{7, AccountNumber{"alice"}}, xRun);
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   CHECK(f.t.meter.runOrigin(7)->identity == id("account:alice"));
   // Exactly that run
   CHECK(f.t.meter.runOrigin(8)->identity == id("local:node"));
   // Nothing was stored: the write is a message
   CHECK(!f.db.kvGetRaw(DbId::nativeSession, psio::to_key(runOriginKey(7))));

   f.charge(7);
   // A run that the run posts inherits its origin (callRun makes the origin
   // the identity that is executing; noteRunPosted copies it)
   f.t.meter.setRunOrigin(9, f.t.meter.runOrigin(7));
   f.charge(9);
   Stored stored;
   stored.apply(f.t.meter.collect());
   auto alice = stored.find("account:alice");
   REQUIRE(alice);
   CHECK(alice->total.trxPushed == 2);
   CHECK(alice->total.trialOk == 2);
   CHECK(alice->total.trialNs == 2000);
   CHECK(alice->total.verifyRuns == 4);
   auto node = stored.find("local:node");
   CHECK((!node || node->total == UsageCounters{}));

   // An account the meter has not seen is created as by any first use
   CHECK(!stored.find("account:bob"));
   f.write(RunOriginRow{8, AccountNumber{"bob"}}, xRun);
   CHECK(f.t.meter.runOrigin(8)->identity == id("account:bob"));
   // The origin goes with the run's row
   f.t.meter.clearRunOrigin(7);
   CHECK(f.t.meter.runOrigin(7)->identity == id("local:unknown"));
}

TEST_CASE("usage meter: only x-run's code may say which account a run is posted for")
{
   RunOriginFixture f;
   f.db.checkoutSubjective();
   f.postFromTimer(7);
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   const RunOriginRow row{7, AccountNumber{"alice"}};
   // Other local services that can write nativeSession, and the one that
   // asks x-run for its runs
   for (auto other : {"x-http", "x-admin", "x-timer", "r-transact", "transact", "x-ru", "x-runn"})
   {
      INFO(other);
      CHECK_THROWS_WITH(f.write(row, AccountNumber{other}),
                        Catch::Matchers::ContainsSubstring("Only x-run"));
   }
   CHECK_THROWS_WITH(f.write(row, AccountNumber{}), Catch::Matchers::ContainsSubstring("Only x-run"));
   // A chain service that has the name is not the node's x-run
   CHECK_THROWS_WITH(f.write(row, xRun, false), Catch::Matchers::ContainsSubstring("Only x-run"));
   CHECK(f.t.meter.runOrigin(7)->identity == id("local:node"));
   Stored stored;
   stored.apply(f.t.meter.collect());
   CHECK(!stored.find("account:alice"));

   f.write(row, xRun);
   CHECK(f.t.meter.runOrigin(7)->identity == id("account:alice"));
}

TEST_CASE("usage meter: only x-http's code may say whose a socket's requests are")
{
   const auto refused = Catch::Matchers::ContainsSubstring("Only x-http");
   CHECK_NOTHROW(checkSocketIdentityWriter(AccountNumber{"x-http"}, true));
   // Other local services that can write nativeSession, and near names
   for (auto other : {"x-run", "x-admin", "x-timer", "r-transact", "http-server", "x-htt", "x-httpp"})
   {
      INFO(other);
      CHECK_THROWS_WITH(checkSocketIdentityWriter(AccountNumber{other}, true), refused);
   }
   CHECK_THROWS_WITH(checkSocketIdentityWriter(AccountNumber{}, true), refused);
   // A chain service that has the name is not the node's x-http
   CHECK_THROWS_WITH(checkSocketIdentityWriter(AccountNumber{"x-http"}, false), refused);
}

TEST_CASE("usage meter: a run origin for a run that does not exist is refused")
{
   RunOriginFixture f;
   const auto       refused = Catch::Matchers::ContainsSubstring("a run that does not exist");
   // Never posted
   CHECK_THROWS_WITH(f.write(RunOriginRow{7, AccountNumber{"alice"}}, xRun), refused);
   // Posted in a section that was given up
   f.db.checkoutSubjective();
   f.postFromTimer(7);
   f.db.abortSubjective();
   CHECK_THROWS_WITH(f.write(RunOriginRow{7, AccountNumber{"alice"}}, xRun), refused);
   // Posted, and finished (x-run::finish removes the row)
   f.db.checkoutSubjective();
   f.postFromTimer(8);
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   f.write(RunOriginRow{8, AccountNumber{"alice"}}, xRun);
   f.db.checkoutSubjective();
   f.db.kvRemoveRaw(DbId::nativeSubjective, psio::to_key(runKey(8)));
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   f.t.meter.clearRunOrigin(8);
   CHECK_THROWS_WITH(f.write(RunOriginRow{8, AccountNumber{"alice"}}, xRun), refused);
   // Nothing is left waiting for a run with that number: when it is
   // posted, by a timer, it is the node's
   CHECK(f.t.meter.runOrigin(8)->identity == id("local:unknown"));
   f.db.checkoutSubjective();
   f.postFromTimer(8);
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   CHECK(f.t.meter.runOrigin(8)->identity == id("local:node"));
}

TEST_CASE("usage meter: a run origin names an account, under its own key, or is refused")
{
   RunOriginFixture f;
   f.db.checkoutSubjective();
   f.postFromTimer(7);
   REQUIRE(f.db.commitSubjective(f.sockets, f.closing));
   // No account
   CHECK_THROWS_WITH(f.write(RunOriginRow{7, AccountNumber{}}, xRun),
                     Catch::Matchers::ContainsSubstring("does not name an account"));
   // The largest untagged payload is noncanonical. All tagged hashes
   // have a valid numeric spelling, including the all-ones value.
   AccountNumber tagged{~std::uint64_t{0}};
   REQUIRE(tagged.isHashed());
   CHECK(isValid(UsageIdentity::account(tagged)));
   CHECK(isValid(UsageIdentity::host(tagged)));
   AccountNumber notAName;
   notAName.value = (std::uint64_t{1} << 63) - 1;
   REQUIRE(!notAName.isHashed());
   REQUIRE(notAName.str().starts_with('#'));
   REQUIRE(AccountNumber{notAName.str()}.value == notAName.value);
   CHECK_THROWS_WITH(f.write(RunOriginRow{7, notAName}, xRun),
                     Catch::Matchers::ContainsSubstring("does not name an account"));
   // Under another run's key
   {
      RunOriginRow row{7, AccountNumber{"alice"}};
      CHECK_THROWS_WITH(applyRunOrigin(&f.t.meter, f.db, xRun, true,
                                       psio::to_key(runOriginKey(8)), psio::to_pssz(row)),
                        Catch::Matchers::ContainsSubstring("incorrect key"));
   }
   // Not a RunOriginRow: a SocketIdentityRow, which can name a host or a
   // visitor
   {
      SocketIdentityRow other{7, AccountNumber{}, AccountNumber{"homepage"}, {}};
      CHECK_THROWS_WITH(applyRunOrigin(&f.t.meter, f.db, xRun, true,
                                       psio::to_key(runOriginKey(7)), psio::to_pssz(other)),
                        Catch::Matchers::ContainsSubstring("invalid format"));
   }
   CHECK(f.t.meter.runOrigin(7)->identity == id("local:node"));

   // With metering off the write is checked the same and records nothing
   UsageSettings off;
   off.enabled = false;
   UsageMeter none{off};
   CHECK_THROWS(applyRunOrigin(&none, f.db, AccountNumber{"x-http"}, true,
                               psio::to_key(runOriginKey(7)),
                               psio::to_pssz(RunOriginRow{7, AccountNumber{"alice"}})));
   CHECK_THROWS(applyRunOrigin(nullptr, f.db, xRun, true, psio::to_key(runOriginKey(9)),
                               psio::to_pssz(RunOriginRow{9, AccountNumber{"alice"}})));
   CHECK_NOTHROW(applyRunOrigin(nullptr, f.db, xRun, true, psio::to_key(runOriginKey(7)),
                                psio::to_pssz(RunOriginRow{7, AccountNumber{"alice"}})));
   CHECK_NOTHROW(applyRunOrigin(&none, f.db, xRun, true, psio::to_key(runOriginKey(7)),
                                psio::to_pssz(RunOriginRow{7, AccountNumber{"alice"}})));
}

TEST_CASE("usage meter: concurrent charges")
{
   TestMeter                t;
   std::vector<std::thread> threads;
   std::atomic<bool>        done{false};
   for (unsigned n = 0; n < 4; ++n)
      threads.emplace_back(
          [&, n]
          {
             for (unsigned i = 0; i < 20000; ++i)
             {
                auto who = UsageIdentity::address(IPV4Address{{10, 0, 0, static_cast<std::uint8_t>(i % 8)}});
                t.meter.find(who)->add(UsageField::requests, 1);
                t.meter.find(id("account:alice"))->add(UsageField::bytesOut, n + 1);
             }
          });
   Stored      stored;
   std::thread flusher{[&]
                       {
                          while (!done)
                             stored.apply(t.meter.collect());
                       }};
   for (auto& thread : threads)
      thread.join();
   done = true;
   flusher.join();
   stored.apply(t.meter.collect());
   CHECK(stored.total().requests == 80000);
   CHECK(stored.total().bytesOut == 20000 * (1 + 2 + 3 + 4));
}

TEST_CASE("usage meter: flush, restart, reload")
{
   TempDirectory dir;
   auto          path = dir.path / "db";
   UsageSettings settings;
   settings.retention = {.base = 100, .perUnit = 10, .max = 1000};
   settings.trustedProxies.push_back(parseIPAddressPrefix("10.0.0.0/8").value());
   UsageCounters before;
   std::uint64_t now = 5000;
   {
      SharedDatabase shared(path, dbConfig, psibase::storage::open_mode::create_new);
      auto           writer = shared.createWriter();
      UsageMeter     meter{settings};
      meter.clock = [&] { return now; };
      meter.load(shared, *writer);
      meter.publishSettings(shared, *writer);
      auto config = shared.kvGetSubjective(*writer, UsageConfigRow::db,
                                           psio::to_key(usageConfigKey()));
      REQUIRE(config);
      auto configRow = psio::from_pssz<UsageConfigRow>(*config);
      CHECK(configRow.retentionBase == 100);
      CHECK(configRow.trustedProxies == std::vector<std::string>{"10.0.0.0/8"});

      meter.find(id("account:alice"))->add(UsageField::requests, 5);
      meter.find(id("account:alice"))->add(UsageField::trialNs, 123456789);
      meter.find(id("ip:203.0.113.7"))->add(UsageField::bytesIn, 77);
      meter.find(id("ip:203.0.113.8"))->add(UsageField::requests, 1);
      for (unsigned n = 0; n < 300; ++n)  // more than one write batch
         meter.find(UsageIdentity::address(IPV4Address{{10, 1, static_cast<std::uint8_t>(n >> 8),
                                                static_cast<std::uint8_t>(n)}}))
             ->add(UsageField::requests, 1);
      meter.flush(shared, *writer);
      now += 115;  // the one-request visitors expire (110 s); alice does not
      meter.find(id("account:alice"))->add(UsageField::requests, 1);
      meter.flush(shared, *writer);
      before = sum(meter.rows());
      CHECK(before.requests == 307);

      // The stored row is what a reader gets
      auto stored = shared.kvGetSubjective(*writer, UsageRow::db,
                                           psio::to_key(usageKey(id("account:alice"))));
      REQUIRE(stored);
      auto row = psio::from_pssz<UsageRow>(*stored);
      CHECK(row.identity() == id("account:alice"));
      CHECK(row.total.requests == 6);
      CHECK(row.total.trialNs == 123456789);
      CHECK(!shared.kvGetSubjective(*writer, UsageRow::db,
                                    psio::to_key(usageKey(id("ip:203.0.113.8")))));
      // Something counted and never flushed is lost with the process: at
      // most one flush interval.
      meter.find(id("account:alice"))->add(UsageField::requests, 1000);
   }
   {
      SharedDatabase shared(path, dbConfig, psibase::storage::open_mode::read_write);
      auto           writer = shared.createWriter();
      UsageMeter     meter{settings};
      meter.clock = [&] { return now; };
      meter.load(shared, *writer);
      CHECK(sum(meter.rows()) == before);
      std::map<UsageIdentity, UsageRow> rows;
      for (const auto& row : meter.rows())
         rows[row.identity()] = row;
      CHECK(rows.size() == 2);  // alice and expired:ip
      REQUIRE(rows.contains(id("account:alice")));
      CHECK(rows[id("account:alice")].total.requests == 6);
      CHECK(rows[id("account:alice")].firstSeen == 5000);
      CHECK(rows[id("account:alice")].lastSeen == 5115);
      CHECK(rows[id("expired:ip")].total.requests == 301);
      CHECK(rows[id("expired:ip")].total.bytesIn == 77);

      // Counting continues on the loaded record, and nothing is rewritten
      // until something changes.
      CHECK(meter.collect().rows.empty());
      meter.find(id("account:alice"))->add(UsageField::requests, 4);
      meter.flush(shared, *writer);
      auto stored = shared.kvGetSubjective(*writer, UsageRow::db,
                                           psio::to_key(usageKey(id("account:alice"))));
      CHECK(psio::from_pssz<UsageRow>(*stored).total.requests == 10);

      // A row that is not a valid record is removed at load, not trusted
      std::string junk = "junk";
      auto        key  = psio::to_key(usageKey(UsageIdentity{UsageKind::ip, "not-an-address"}));
      shared.kvPutSubjective(*writer, UsageRow::db, key, std::span<const char>{junk});
      UsageMeter again{settings};
      again.load(shared, *writer);
      CHECK(!shared.kvGetSubjective(*writer, UsageRow::db, key));
      CHECK(sum(again.rows()).requests == before.requests + 4);
   }
}

namespace
{
   std::span<const char> bytes(std::string_view s)
   {
      return {s.data(), s.size()};
   }
   std::string letters(unsigned n)
   {
      std::string result;
      for (int i = 0; i < 4; ++i, n /= 26)
         result += static_cast<char>('a' + n % 26);
      return result;
   }
   // The identities of a node whose every kind that can fill is full
   std::vector<UsageIdentity> manyIdentities(std::size_t perKind)
   {
      std::vector<UsageIdentity> result;
      for (unsigned n = 0; n < perKind; ++n)
      {
         IPV4Address addr{{10, static_cast<std::uint8_t>(n >> 16), static_cast<std::uint8_t>(n >> 8),
                           static_cast<std::uint8_t>(n)}};
         result.push_back(UsageIdentity::address(addr));
         result.push_back(UsageIdentity::account(AccountNumber{"acct" + letters(n)}));
         result.push_back(UsageIdentity::peer(SocketEndpoint{IPV4Endpoint{addr, 8080}}));
      }
      return result;
   }
   double ms(std::chrono::nanoseconds t)
   {
      return t.count() / 1e6;
   }
   std::uint64_t sumRequests(SharedDatabase& shared, Writer& writer)
   {
      std::uint64_t total = 0;
      shared.kvScanSubjective(writer, UsageRow::db, psio::to_key(usagePrefix()),
                              [&](std::span<const char>, std::span<const char> value)
                              { total += psio::from_pssz<UsageRow>(value).total.requests; });
      return total;
   }
}  // namespace

// The flush runs on the chain thread and writes through the node-local
// (subjective) roots a batch at a time, each batch under the write lock of
// those databases (gofractally/psibase#2276), while run-queue and HTTP
// threads open sections (which hold the same lock from start to commit) and
// put and remove socket rows. Neither side may lose anything: every count
// charged must be in the usage table, and every row the other threads
// committed must be there.
//
// The test must not pass without racing. Under the lock a batch can never
// land inside a section, so what shows that the two really contended is
// that they alternated: the number of times a flush batch was published
// right after a section committed, or the reverse. At least `minAlternations`
// are required; if the requested rounds did not produce them more are run,
// up to a bound. And neither side may starve: the longest any section
// waited for the lock, and the longest batch, are bounded.
//
// USAGE_RACE_ROUNDS repeats it (default 1).
TEST_CASE("usage meter: a flush racing subjective commits loses nothing on either side")
{
   unsigned rounds = 1;
   if (auto env = std::getenv("USAGE_RACE_ROUNDS"))
      rounds = static_cast<unsigned>(std::atoi(env));
   constexpr std::uint64_t minAlternations = 20;
   constexpr auto          maxWait         = std::chrono::seconds(5);
   std::uint64_t           totalAlternations = 0, totalBatches = 0, totalSections = 0;
   std::int64_t            worstSectionWait = 0, worstBatch = 0;
   const unsigned          maxRounds = rounds + 50;
   for (unsigned round = 0;
        round < rounds || (round < maxRounds && totalAlternations < minAlternations); ++round)
   {
      // 0: nothing yet, 1: a section committed last, 2: a flush batch did
      std::atomic<int>           last{0};
      std::atomic<std::uint64_t> alternations{0}, batches{0}, sections{0};
      std::atomic<std::int64_t>  sectionWait{0}, batchTime{0};
      auto event = [&](int kind)
      {
         auto previous = last.exchange(kind);
         if (previous != 0 && previous != kind)
            ++alternations;
      };
      auto raise = [](std::atomic<std::int64_t>& worst, std::int64_t value)
      {
         auto current = worst.load();
         while (value > current && !worst.compare_exchange_weak(current, value))
         {
         }
      };

      TempDirectory  dir;
      SharedDatabase shared(dir.path / "db", dbConfig, psibase::storage::open_mode::create_new);
      UsageMeter     meter;
      auto           identities = manyIdentities(100);
      constexpr unsigned writers = 3, commits = 120, chargers = 2, charges = 4000;
      std::atomic<bool>        failed{false};
      std::atomic<unsigned>    running{writers + chargers + 1};
      std::vector<std::thread> threads;

      // Services on run-queue threads: sections that write a service row, a
      // native row (the way x-run posts a run) and one row they all rewrite.
      for (unsigned t = 0; t < writers; ++t)
         threads.emplace_back(
             [&, t]
             {
                auto               writer = shared.createWriter();
                Sockets            sockets(shared);
                SocketAutoCloseSet closing;
                Database           db(shared, shared.emptyRevision());
                auto               session = db.startWrite(writer);
                for (unsigned i = 0; i < commits; ++i)
                {
                   auto key   = "svc-" + std::to_string(t) + "-" + std::to_string(i);
                   auto run   = "\x7f run-" + std::to_string(t) + "-" + std::to_string(i);
                   auto value = std::to_string(i);
                   auto start = std::chrono::steady_clock::now();
                   db.checkoutSubjective();  // takes the write lock
                   raise(sectionWait, (std::chrono::steady_clock::now() - start).count());
                   db.kvPutRaw(DbId::subjective, bytes("shared"), bytes(key));
                   db.kvPutRaw(DbId::subjective, bytes(key), bytes(value));
                   db.kvPutRaw(DbId::nativeSubjective, bytes(run), bytes(value));
                   // Recorded while the lock is still held, so the order of
                   // events is the order of publication.
                   event(1);
                   ++sections;
                   // Nothing else writes these rows: a section is never refused
                   if (!db.commitSubjective(sockets, closing))
                      failed = true;
                }
                --running;
             });
      // The HTTP layer: socket rows written and removed directly
      threads.emplace_back(
          [&]
          {
             auto writer = shared.createWriter();
             for (unsigned i = 0; i < 400; ++i)
             {
                auto key = "\x7f sock-" + std::to_string(i);
                shared.kvPutSubjective(*writer, DbId::nativeSession, bytes(key), bytes("s"));
                if (i % 2)
                   shared.kvRemoveSubjective(*writer, DbId::nativeSession, bytes(key));
             }
             --running;
          });
      // Requests being counted
      for (unsigned t = 0; t < chargers; ++t)
         threads.emplace_back(
             [&, t]
             {
                for (unsigned i = 0; i < charges; ++i)
                   meter.find(identities[(i * 7 + t) % identities.size()])
                       ->add(UsageField::requests, 1);
                --running;
             });
      // The chain thread: flush after flush, a batch at a time as psinode does
      {
         auto writer = shared.createWriter();
         while (running)
         {
            meter.prepareFlush();
            auto r = meter.writeFlush(shared, *writer, UsageMeter::batchRows);
            if (r.written)
            {
               event(2);
               ++batches;
               raise(batchTime, r.maxBatchTime.count());
            }
         }
         for (auto& thread : threads)
            thread.join();
         meter.writeFlush(shared, *writer);
         meter.flush(shared, *writer);

         CHECK(sumRequests(shared, *writer) == std::uint64_t{chargers} * charges);
         CHECK(sections == std::uint64_t{writers} * commits);
         for (unsigned t = 0; t < writers; ++t)
            for (unsigned i = 0; i < commits; ++i)
            {
               auto key = "svc-" + std::to_string(t) + "-" + std::to_string(i);
               auto run = "\x7f run-" + std::to_string(t) + "-" + std::to_string(i);
               auto a   = shared.kvGetSubjective(*writer, DbId::subjective, bytes(key));
               auto b   = shared.kvGetSubjective(*writer, DbId::nativeSubjective, bytes(run));
               if (!a || !b || std::string(a->begin(), a->end()) != std::to_string(i))
                  failed = true;
            }
         for (unsigned i = 0; i < 400; ++i)
         {
            auto key = "\x7f sock-" + std::to_string(i);
            auto row = shared.kvGetSubjective(*writer, DbId::nativeSession, bytes(key));
            if (row.has_value() != (i % 2 == 0))
               failed = true;
         }
         CHECK(!failed);
         // The rows of other tables are untouched by a reload of the meter
         UsageMeter again;
         again.load(shared, *writer);
         CHECK(sum(again.rows()).requests == std::uint64_t{chargers} * charges);
         CHECK(shared.kvGetSubjective(*writer, DbId::nativeSubjective, bytes("\x7f run-0-0")));
      }
      totalAlternations += alternations;
      totalBatches += batches;
      totalSections += sections;
      worstSectionWait = std::max(worstSectionWait, sectionWait.load());
      worstBatch       = std::max(worstBatch, batchTime.load());
   }
   std::printf("usage flush race: %llu sections and %llu flush batches alternated %llu times; "
               "longest wait of a section for the lock %.3f ms, longest batch %.3f ms\n",
               static_cast<unsigned long long>(totalSections),
               static_cast<unsigned long long>(totalBatches),
               static_cast<unsigned long long>(totalAlternations), worstSectionWait / 1e6,
               worstBatch / 1e6);
   REQUIRE(totalAlternations >= minAlternations);
   REQUIRE(std::chrono::nanoseconds(worstSectionWait) < maxWait);
   REQUIRE(std::chrono::nanoseconds(worstBatch) < maxWait);
}

// Not part of the suite: UsageMeterTests "[.bench]". How long a flush is,
// how long it holds the subjective write lock, and what another subjective
// writer sees meanwhile.
TEST_CASE("usage meter: flush cost", "[.bench]")
{
   TempDirectory  dir;
   SharedDatabase shared(dir.path / "db", dbConfig, psibase::storage::open_mode::create_new);
   auto           writer = shared.createWriter();
   UsageMeter     meter;  // default bound: 4096 records per kind
   auto           identities = manyIdentities(meter.settings().maxRecords);
   std::vector<UsageHandle> handles;
   for (const auto& identity : identities)
      handles.push_back(meter.find(identity));

   // Another subjective writer (a run-queue thread committing, a socket
   // being added): how long its writes take while the flush runs.
   std::atomic<bool>          stop{false};
   std::atomic<bool>          measuring{false};
   std::atomic<std::int64_t>  worstPut{0}, worstCommit{0};
   // Sections completed while a measurement is on: what a flush does to a
   // continuous stream of them
   std::atomic<std::uint64_t> sectionCount{0};
   std::thread               other{
       [&]
       {
          auto               mine = shared.createWriter();
          Sockets            sockets(shared);
          SocketAutoCloseSet closing;
          Database           db(shared, shared.emptyRevision());
          auto               session = db.startWrite(mine);
          unsigned           i       = 0;
          auto               record  = [&](std::atomic<std::int64_t>& worst, auto start)
          {
             auto t = (std::chrono::steady_clock::now() - start).count();
             if (measuring && t > worst)
                worst = t;
          };
          while (!stop)
          {
             auto key   = "other-" + std::to_string(i++ % 64);
             auto start = std::chrono::steady_clock::now();
             shared.kvPutSubjective(*mine, DbId::nativeSession, bytes(key), bytes("x"));
             record(worstPut, start);
             start = std::chrono::steady_clock::now();
             db.checkoutSubjective();
             db.kvPutRaw(DbId::subjective, bytes(key), bytes("y"));
             db.commitSubjective(sockets, closing);
             record(worstCommit, start);
             if (measuring)
                ++sectionCount;
          }
       }};

   auto dirty = [&](std::size_t n)
   {
      for (std::size_t i = 0; i < n; ++i)
         handles[i * (handles.size() / n)]->add(UsageField::requests, 1);
   };
   auto baseline = [&]
   {
      worstPut = worstCommit = 0;
      sectionCount           = 0;
      measuring              = true;
      std::this_thread::sleep_for(std::chrono::milliseconds(300));
      measuring = false;
      std::printf("%-44s other writer worst: put %.3f ms, section %.3f ms; %.0f sections/s\n",
                  "no flush (300 ms)", worstPut / 1e6, worstCommit / 1e6, sectionCount / 0.3);
   };
   auto whole = [&](const char* label)
   {
      worstPut = worstCommit = 0;
      measuring              = true;
      auto start             = std::chrono::steady_clock::now();
      auto r                 = meter.flush(shared, *writer);
      auto total             = std::chrono::steady_clock::now() - start;
      measuring              = false;
      std::printf("%-44s rows %5zu  total %8.3f ms (collect %.3f, write %.3f in %zu batches, "
                  "longest batch %.3f)  other writer worst: put %.3f ms, commit %.3f ms\n",
                  label, r.written, ms(total), ms(r.collectTime), ms(r.writeTime), r.batches,
                  ms(r.maxBatchTime), worstPut / 1e6, worstCommit / 1e6);
   };
   // As psinode does it: at most `rows` per task of the chain thread
   auto sliced = [&](const char* label, std::size_t rows)
   {
      worstPut = worstCommit = 0;
      measuring              = true;
      std::chrono::nanoseconds worstSlice{0}, all{0};
      std::size_t              slices = 0, written = 0;
      std::chrono::nanoseconds prepare{0};
      meter.prepareFlush(&prepare);  // on the timekeeping thread in psinode
      sectionCount   = 0;
      auto wallStart = std::chrono::steady_clock::now();
      for (;;)
      {
         auto start = std::chrono::steady_clock::now();
         auto r     = meter.writeFlush(shared, *writer, rows);
         auto t     = std::chrono::steady_clock::now() - start;
         worstSlice = std::max<std::chrono::nanoseconds>(worstSlice, t);
         all += t;
         ++slices;
         written += r.written;
         if (!r.remaining)
            break;
         std::this_thread::yield();
      }
      measuring = false;
      auto wall = std::chrono::steady_clock::now() - wallStart;
      std::printf("%-44s rows %5zu  prepare %.3f ms (off the chain thread), write %8.3f ms in "
                  "%zu slices, longest slice (chain thread stall) %.3f ms  other writer worst: "
                  "put %.3f ms, section %.3f ms; %.0f sections/s during the flush\n",
                  label, written, ms(prepare), ms(all), slices, ms(worstSlice), worstPut / 1e6,
                  worstCommit / 1e6, sectionCount / (wall.count() / 1e9));
   };

   baseline();
   dirty(handles.size());
   whole("full, first write (insert), one go");
   for (int i = 0; i < 3; ++i)
   {
      dirty(handles.size());
      whole("full, all dirty (update), one go");
   }
   for (int i = 0; i < 3; ++i)
   {
      dirty(handles.size());
      sliced("full, all dirty, 128 rows per slice", 128);
   }
   for (int i = 0; i < 3; ++i)
   {
      dirty(200);
      whole("200 dirty, one go");
   }
   for (int i = 0; i < 3; ++i)
   {
      dirty(200);
      sliced("200 dirty, 128 rows per slice", 128);
   }
   baseline();
   stop = true;
   other.join();
   CHECK(sumRequests(shared, *writer) == handles.size() * 7 + 200 * 6);
}

TEST_CASE("usage connection: the identity is resolved once and follows the forwarding headers")
{
   TestMeter t;
   using H = UsageConnection::ForwardedHeader;
   unsigned  lookups = 0;
   auto      loopback = [&]() -> std::optional<SocketEndpoint>
   {
      ++lookups;
      return tcp("127.0.0.1");
   };
   UsageConnection proxied;
   REQUIRE(proxied.trusted(t.meter, loopback));
   CHECK(proxied.record(t.meter, {})->identity == id("local:loopback"));
   std::vector<H> one{{"X-Forwarded-For", "198.51.100.7"}};
   auto           first = proxied.record(t.meter, one);
   CHECK(first->identity == id("ip:198.51.100.7"));
   // The same headers again: the same record, the peer is not asked again
   for (int i = 0; i < 3; ++i)
   {
      REQUIRE(proxied.trusted(t.meter, loopback));
      CHECK(proxied.record(t.meter, one) == first);
   }
   CHECK(lookups == 1);
   // Another client through the same proxy connection
   std::vector<H> other{{"X-Forwarded-For", "198.51.100.8"}};
   CHECK(proxied.record(t.meter, other)->identity == id("ip:198.51.100.8"));
   CHECK(proxied.record(t.meter, one) == first);
   std::vector<H> two{{"Forwarded", "for=203.0.113.9"}, {"X-Forwarded-For", "198.51.100.7"}};
   CHECK(proxied.record(t.meter, two)->identity == id("ip:198.51.100.7"));
   // No headers: the proxy itself again
   CHECK(proxied.record(t.meter, {})->identity == id("local:loopback"));

   // A direct client: its headers are never asked for
   UsageConnection direct;
   CHECK(!direct.trusted(t.meter, [&]() -> std::optional<SocketEndpoint> { return tcp("203.0.113.7"); }));
   auto mine = direct.record(t.meter, {});
   CHECK(mine->identity == id("ip:203.0.113.7"));
   CHECK(direct.record(t.meter, {}) == mine);

   // A kept record that was dropped is looked up again
   mine->add(UsageField::requests, 1);
   t.meter.collect();
   t.now += 100 * 24 * 3600;
   t.meter.collect();
   REQUIRE(mine->detached());
   auto again = direct.record(t.meter, {});
   CHECK(again != mine);
   CHECK(again->identity == id("ip:203.0.113.7"));

   // Off: nothing
   UsageSettings off;
   off.enabled = false;
   UsageMeter      disabled{off};
   UsageConnection none;
   none.trusted(disabled, loopback);
   CHECK(!none.record(disabled, one));
}

// Not part of the suite: UsageMeterTests "[.request]". What metering costs
// one HTTP request, without the HTTP: the identity of the request from its
// connection, the references the request takes on the record (the serving
// context, the request's socket, the reply) and the counters it adds to.
// "before" is what the request path did until the identity was kept with
// the connection: the peer looked up, the headers copied and parsed, the
// identity formatted and looked up, on every request.
TEST_CASE("usage meter: cost per request", "[.request]")
{
   using H = UsageConnection::ForwardedHeader;
   auto run = [](const char* label, unsigned threads, bool sameIdentity, bool proxied, bool before)
   {
      UsageMeter               meter;
      constexpr unsigned       requests = 400000;
      std::atomic<bool>        go{false};
      std::vector<std::thread> pool;
      std::vector<double>      ns(threads);
      for (unsigned t = 0; t < threads; ++t)
         pool.emplace_back(
             [&, t]
             {
                auto address = sameIdentity ? std::string("198.51.100.7")
                                            : "198.51.100." + std::to_string(10 + t);
                auto peer    = proxied ? tcp("127.0.0.1")
                                       : tcp(sameIdentity ? "203.0.113.7"
                                                          : "203.0.113." + std::to_string(10 + t));
                std::vector<H>  headers;
                if (proxied)
                   headers.push_back({"X-Forwarded-For", address});
                UsageConnection connection;
                while (!go)
                   std::this_thread::yield();
                auto start = std::chrono::steady_clock::now();
                for (unsigned i = 0; i < requests; ++i)
                {
                   if (before)
                      connection = {};
                   auto begin = std::chrono::steady_clock::now();
                   bool trusted = connection.trusted(
                       meter, [&]() -> std::optional<SocketEndpoint> { return peer; });
                   const auto& record = connection.record(
                       meter, trusted ? std::span<const H>{headers} : std::span<const H>{});
                   // the serving context, the request's socket, the reply
                   UsageHandle context = record, socket = record, reply = socket;
                   record->add(UsageField::requests, 1);
                   record->add(UsageField::bytesIn, 300);
                   record->add(UsageField::requestNs, std::chrono::steady_clock::now() - begin);
                   reply->add(UsageField::bytesOut, 300);
                }
                ns[t] = std::chrono::duration<double, std::nano>(
                            std::chrono::steady_clock::now() - start)
                            .count() /
                        requests;
             });
      go = true;
      for (auto& thread : pool)
         thread.join();
      std::ranges::sort(ns);
      std::printf("%-58s %2u threads: %7.1f ns per request (median thread), slowest %7.1f\n", label,
                  threads, ns[ns.size() / 2], ns.back());
      std::uint64_t total = 0;
      for (const auto& row : meter.rows())
         total += row.total.requests;
      CHECK(total == std::uint64_t{requests} * threads);
   };
   for (unsigned threads : {1u, 16u})
   {
      run("direct client, one identity", threads, true, false, false);
      run("direct client, an identity per thread", threads, false, false, false);
      run("behind a proxy, one identity", threads, true, true, false);
      run("behind a proxy, an identity per thread", threads, false, true, false);
      run("before: behind a proxy, resolved per request, one id", threads, true, true, true);
      run("before: direct client resolved per request, one id", threads, true, false, true);
   }
}
