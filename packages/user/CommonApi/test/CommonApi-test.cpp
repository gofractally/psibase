// GET /common/checkers (doc/consensus/claims-build.md, 3.4): the checkers
// of this chain and the hash of what each holds now, as bytes: 40 for each
// entry (the account's number, then the 32 bytes of the hash) and nothing
// else, in the order of the table of verifiers, answered to anybody and
// never out of a cache.
//
// What the SERVER must answer is held to doc/consensus/vectors/checkers.json:
// each accepted case there that a server can be in (every account of it is
// in the table of verifiers) is made the chain's state, and the answer is
// compared with the case's bytes. The refused cases of the file are for
// readers. Each case below names the fault it fails for.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <psio/json.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/CommonApi.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>

#include <algorithm>
#include <charconv>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
using namespace SystemService;

namespace
{
   // The table of verifiers in its order (psibase/verifier.hpp, the key
   // types in order and each type's verifiers, the default first), written
   // out: the order is part of what is tested.
   const AccountNumber table[] = {verifier::k1, verifier::r1, verifier::br1, verifier::p384};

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

   std::vector<char> unhex(std::string_view text)
   {
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         return -1;
      };
      REQUIRE(text.size() % 2 == 0);
      std::vector<char> out;
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         REQUIRE(digit(text[i]) >= 0);
         REQUIRE(digit(text[i + 1]) >= 0);
         out.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      }
      return out;
   }

   struct Entry
   {
      std::string account;   // the account's number, decimal
      std::string codeHash;  // 64 hex digits
   };
   PSIO_REFLECT(Entry, account, codeHash)
   struct Case
   {
      std::string                       name;
      std::string                       packed;
      std::string                       outcome;
      std::optional<std::vector<Entry>> entries;
   };
   PSIO_REFLECT(Case, name, packed, outcome, entries)
   struct Vectors
   {
      std::vector<Case> cases;
   };
   PSIO_REFLECT(Vectors, cases)

   AccountNumber accountOf(const Entry& entry)
   {
      std::uint64_t number = 0;
      auto [end, ec] =
          std::from_chars(entry.account.data(), entry.account.data() + entry.account.size(), number);
      REQUIRE(ec == std::errc{});
      REQUIRE(end == entry.account.data() + entry.account.size());
      return AccountNumber{number};
   }

   // The hash an entry of the file gives, all 32 bytes of it.
   Checksum256 hashOf(std::string_view text)
   {
      auto        bytes = unhex(text);
      Checksum256 hash;
      REQUIRE(bytes.size() == hash.size());
      for (std::size_t i = 0; i < hash.size(); ++i)
         hash[i] = static_cast<std::uint8_t>(bytes[i]);
      return hash;
   }

   // A hash for a row that must not be listed: no byte of it is zero, so
   // that nothing of it can be read as "nothing stored".
   Checksum256 anotherHash()
   {
      Checksum256 hash;
      for (std::size_t i = 0; i < hash.size(); ++i)
         hash[i] = static_cast<std::uint8_t>(0xc0 + i);
      return hash;
   }

   // The bytes of one entry
   constexpr std::size_t entryBytes = 40;

   // 40 bytes: the account's number, little-endian, and the 32 bytes of
   // the hash, in order.
   void append(std::vector<char>& out, AccountNumber account, const Checksum256& hash)
   {
      for (int i = 0; i < 8; ++i)
         out.push_back(static_cast<char>(account.value >> (8 * i)));
      for (const auto byte : hash)
         out.push_back(static_cast<char>(byte));
   }

   // What the rule says of the chain's own rows: an entry for each account
   // of the table whose code row is there, carries `isVerify`, names code
   // and has `vmType` 0.
   std::vector<char> fromRows(TestChain& t)
   {
      std::vector<char> out;
      for (auto account : table)
      {
         auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
         if (row && (row->flags & CodeRow::isVerify) != 0 && row->codeHash != Checksum256{} &&
             row->vmType == 0)
            append(out, account, row->codeHash);
      }
      return out;
   }

   HttpReply ask(TestChain& t, AccountNumber host = CommonApi::service)
   {
      // No token: nobody is signed in.
      return t.get(host, "/common/checkers");
   }

   std::string header(const HttpReply& reply, std::string_view name)
   {
      auto value = reply.getHeader(name);
      return value ? std::string{*value} : std::string{"<no header>"};
   }

   void requireAnswer(const HttpReply& reply)
   {
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == "application/octet-stream");
      CHECK(header(reply, "Cache-Control") == "no-store");
      CHECK(header(reply, "Access-Control-Allow-Origin") == "*");
   }

   // Starts blocks until no change of consensus is pending. A change of
   // the verify services (the flag `isVerify` given or taken, code of an
   // account that carries it replaced) is a change of the chain's
   // consensus, and `setcode` takes no further one in a LATER block until
   // the first has become the chain's own: "Cannot update verify services
   // while a consensus update is pending". A request to a server ends the
   // block a test is in (`ask` below), so a case that changes the verify
   // services, asks, and changes them again waits here in between.
   void settle(TestChain& t)
   {
      for (int i = 0; i < 20; ++i)
      {
         t.startBlock();
         auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         if (!status->consensus.next)
            return;
      }
      FAIL("a change of consensus did not end in 20 blocks");
   }
}  // namespace

// Fails when the path is not answered, is answered to a signed-in reader
// only, may be kept by a cache, cannot be read by a page of another origin,
// lists an account in another place than the table's, lists an account of the
// table this chain does not have (verify-384 here), or writes an entry in
// another form than 40 bytes (a count in front, a hash cut short).
TEST_CASE("common-api answers the chain's checkers to anybody, in the table's order")
{
   DefaultTestChain t;

   // The default chain: the three checkers the auth-sig package depends on,
   // and no verify-384.
   auto expected = fromRows(t);
   REQUIRE(expected.size() == 3 * entryBytes);
   REQUIRE(!t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384)).has_value());

   auto reply = ask(t);
   requireAnswer(reply);
   CHECK(hex(reply.body) == hex(expected));
   // The accounts, in the table's order (the hashes are whatever was
   // built).
   REQUIRE(reply.body.size() == 3 * entryBytes);
   for (std::size_t i = 0; i < 3; ++i)
   {
      std::uint64_t account = 0;
      for (int b = 7; b >= 0; --b)
         account = account << 8 | static_cast<unsigned char>(reply.body[entryBytes * i + b]);
      CHECK(AccountNumber{account} == table[i]);
   }

   SECTION("every host answers it, as it answers the head")
   {
      auto elsewhere = ask(t, Transact::service);
      requireAnswer(elsewhere);
      CHECK(hex(elsewhere.body) == hex(expected));
   }

   // Fails when the flag is not asked: the account keeps its code.
   SECTION("an account that loses the flag isVerify has no entry")
   {
      REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(verifier::br1, 0).succeeded());
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::br1));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      auto after = ask(t);
      requireAnswer(after);
      CHECK(after.body.size() == 2 * entryBytes);
      CHECK(hex(after.body) == hex(fromRows(t)));
      CHECK(hex(after.body) == hex(std::span<const char>{expected}.first(2 * entryBytes)));
   }

   // Fails when a name of the table is taken for a checker: anybody can
   // make an account this chain does not have and give it code.
   SECTION("an account somebody made under a checker's name has no entry")
   {
      t.addService(verifier::p384, "Nop.wasm");
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      REQUIRE((row->flags & CodeRow::isVerify) == 0);
      auto after = ask(t);
      requireAnswer(after);
      CHECK(hex(after.body) == hex(expected));
   }

   // Fails when a new entry is put at the end instead of in the table's
   // order, or when the chain's own authority giving the flag does not
   // make the account a checker.
   SECTION("an account of the table given verify code by the chain gains its entry, in its place")
   {
      REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(verifier::br1, 0).succeeded());
      t.addService(verifier::p384, "Nop.wasm", CodeRow::isVerify);
      auto after = ask(t);
      requireAnswer(after);
      // k1, r1, 384: br1 lost its flag above
      REQUIRE(after.body.size() == 3 * entryBytes);
      CHECK(hex(after.body) == hex(fromRows(t)));
      // (the two changes above were of one block, which asking ended)
      settle(t);
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(verifier::br1, CodeRow::isVerify)
                  .succeeded());
      auto all = ask(t);
      requireAnswer(all);
      REQUIRE(all.body.size() == 4 * entryBytes);
      CHECK(hex(all.body) == hex(fromRows(t)));
      // br1 is third, before 384, though it became a checker after it
      CHECK(hex(std::span<const char>{all.body}.subspan(2 * entryBytes, 8)) ==
            hex(std::span<const char>{expected}.subspan(2 * entryBytes, 8)));
   }
}

// Held to the vector file. Each accepted case a server can be in is made the
// chain's state by writing the code rows of the table's accounts as they
// are (a test's own write between blocks: the hashes of the file are of
// bytes this build does not have), and the answer is the case's bytes.
//
// An account of the table that the case does not list is given a row that
// fails the test in ONE way, a different one from case to case and account
// to account: no flag isVerify, a hash of zero bytes, or a vmType that is
// not 0. Fails when the server takes any of the three for a checker, writes
// an entry in another form than the file's, or orders the entries otherwise.
TEST_CASE("common-api answers the bytes of doc/consensus/vectors/checkers.json")
{
   auto vectors = psio::from_ijson<Vectors>(readWholeFile("checkers.json"));

   DefaultTestChain t;
   // The tester refuses a write to the chain's state while a block is
   // being built.
   t.finishBlock();

   std::size_t served = 0;
   std::size_t which  = 0;
   for (const auto& c : vectors.cases)
   {
      ++which;
      if (c.outcome != "accepted")
         continue;
      REQUIRE(c.entries.has_value());
      // A server lists accounts of the table only: a case with another
      // account is one a reader is given, never one a server is in.
      bool ofTable = std::ranges::all_of(
          *c.entries, [](const Entry& e)
          { return std::ranges::find(table, accountOf(e)) != std::end(table); });
      if (!ofTable)
         continue;
      INFO(c.name);

      std::size_t place = 0;
      for (auto account : table)
      {
         ++place;
         auto listed = std::ranges::find_if(
             *c.entries, [&](const Entry& e) { return accountOf(e) == account; });
         CodeRow row{.codeNum = account};
         if (listed != c.entries->end())
         {
            row.flags    = CodeRow::isVerify;
            row.codeHash = hashOf(listed->codeHash);
         }
         else
         {
            switch ((which + place) % 3)
            {
               case 0:  // code, and no flag
                  row.codeHash = anotherHash();
                  break;
               case 1:  // the flag, and no code
                  row.flags = CodeRow::isVerify;
                  break;
               default:  // the flag and code, of another kind of machine
                  row.flags    = CodeRow::isVerify;
                  row.codeHash = anotherHash();
                  row.vmType   = 1;
                  break;
            }
         }
         t.kvPut(CodeRow::db, codeKey(account), row);
      }
      tester::raw::commitState(t.nativeHandle());
      // The rows are the chain's now
      for (auto account : table)
         REQUIRE(t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value());

      auto reply = ask(t);
      requireAnswer(reply);
      CHECK(hex(reply.body) == c.packed);
      ++served;
   }
   // The empty list, one entry, the three defaults, all four with two
   // accounts holding one hash, and the three with a hash whose first
   // eight bytes are zero (a row a server lists as any other: no part of a
   // hash is read by itself). A file that lost them tests nothing.
   CHECK(served == 5);
}

// POST /common/set-host-cookie WITH `keep` (gofractally/psibase#2378).
//
// The route sets a cookie of the host a request is sent to (`__Host-` and
// the body's name), for a page of the supervisor's origin and no other. It
// writes the request's value whatever the browser holds. A page of the
// supervisor's keeps a key in such a cookie of its own host: two frames
// that both find no key each make one and set it, the later request wins,
// and what the other sealed under its own key opens no more.
//
// With `"keep": true` in the body the route goes by the cookie THE REQUEST
// CARRIED under that name, and its answer says what the browser holds once
// the answer is taken:
//
//   none carried     the request's value is set;
//                    {"stood":false,"value":<the request's>}
//   the same value   it is set again, which renews it;
//                    {"stood":true,"value":<it>}
//   another value    the request's value is NOT set; the value that stands
//                    is set again, with the request's max age;
//                    {"stood":true,"value":<the one that stands>}
//
// The answer is `application/json` and is never kept by a cache. A request
// without the member, or with `"keep": false`, is answered as before.
//
// THE ANSWER NAMES A COOKIE'S VALUE, and the value that stands is set
// again as a cookie that scripts are shown. A request does not say whether
// a cookie it carries was set HttpOnly. So `keep` is taken only for a name
// on the route's short list of the cookies that pages are MEANT to read
// (one today: `HOSTDB-KEY`), and only from a page of the very host the
// request is sent to. Refused with it, 400 and the reason in words: a
// request sent to another host than the asking page's; every name that is
// not on the list (the session's cookie, a slot of a value in transit, an
// admin's, one that nobody has named yet); a cookie that is to be
// HttpOnly; a max age of 0, which removes; a request that carries the
// cookie more than once with different values; and a carried value that
// is no cookie value as this route takes one. A refusal sets nothing.
//
// The 403 for every origin but the supervisor's comes before all of it.
//
// Each case below says what it fails for.
namespace
{
   // The supervisor's host on the test chain, and a page of it
   const std::string supervisorsHost   = "supervisor.psibase.io";
   const std::string supervisorsOrigin = "https://supervisor.psibase.io";
   // The cookie the cases set: `__Host-HOSTDB-KEY`
   const std::string keyName = "HOSTDB-KEY";

   // The refusals of a request with `keep`, in the route's words
   const std::string_view ownHostWords  = "Only a page of this host itself keeps what stands";
   const std::string_view notForWords   = "keep is only for a cookie that pages are meant to read";
   const std::string_view httpOnlyWords = "keep is not for an HttpOnly cookie";
   const std::string_view removalWords  = "keep removes nothing: a max age of 0 is refused with it";
   const std::string_view twiceWords =
       "The request carries this cookie more than once with different values";
   const std::string_view noValueWords = "The request carries a value that is no cookie value";

   // The route's body: the four members every request has, then `keep`
   // with the JSON text given for it (no member where the text is empty)
   std::string bodyOf(const std::string& name,
                      const std::string& value,
                      int                maxAge,
                      bool               httpOnly,
                      const std::string& keep)
   {
      std::string body = R"({"name":")" + name + R"(","value":")" + value + R"(","maxAge":)" +
                         std::to_string(maxAge) + R"(,"httpOnly":)" + (httpOnly ? "true" : "false");
      if (!keep.empty())
         body += R"(,"keep":)" + keep;
      return body + "}";
   }
   // ... for the key's cookie, with `keep`, for an hour
   std::string keeping(const std::string& value)
   {
      return bodyOf(keyName, value, 3600, false, "true");
   }

   // A POST of `body` to the route at `host`, as a page of `origin` sends
   // it (no Origin where that is empty), with `cookies` as the request's
   // Cookie header (none where that is empty)
   HttpReply setHostCookie(TestChain&         t,
                           const std::string& body,
                           const std::string& cookies = "",
                           const std::string& origin  = supervisorsOrigin,
                           const std::string& host    = supervisorsHost)
   {
      std::vector<HttpHeader> headers;
      if (!origin.empty())
         headers.push_back(HttpHeader{"Origin", origin});
      if (!cookies.empty())
         headers.push_back(HttpHeader{"Cookie", cookies});
      return t.http(HttpRequest{.host        = host,
                                .method      = "POST",
                                .target      = "/common/set-host-cookie",
                                .contentType = "application/json",
                                .headers     = std::move(headers),
                                .body        = std::vector<char>(body.begin(), body.end())});
   }

   std::string textOf(const HttpReply& reply)
   {
      return std::string(reply.body.begin(), reply.body.end());
   }

   // Every Set-Cookie of a reply, in the reply's order
   std::vector<std::string> cookiesSet(const HttpReply& reply)
   {
      std::vector<std::string> result;
      for (const auto& h : reply.headers)
         if (h.matches("Set-Cookie"))
            result.push_back(h.value);
      return result;
   }

   // The one Set-Cookie the route writes for a cookie that scripts are
   // shown: this value under this name, for this many seconds
   std::vector<std::string> onlySets(const std::string& value,
                                     int                maxAge,
                                     const std::string& name = keyName)
   {
      return {"__Host-" + name + "=" + value +
              "; Path=/; SameSite=Strict; Secure; Max-Age=" + std::to_string(maxAge)};
   }

   // The answer to a request with `keep` that is taken. `valueInJson`: the
   // value as it is written between the quotes of a JSON string.
   void checkKept(const HttpReply&                reply,
                  bool                            stood,
                  const std::string&              valueInJson,
                  const std::vector<std::string>& sets)
   {
      INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
      CHECK(static_cast<int>(reply.status) == 200);
      CHECK(reply.contentType == "application/json");
      CHECK(header(reply, "Cache-Control") == "no-store");
      CHECK(textOf(reply) == std::string{R"({"stood":)"} + (stood ? "true" : "false") +
                                 R"(,"value":")" + valueInJson + R"("})");
      CHECK(cookiesSet(reply) == sets);
   }

   // A refusal of a request with `keep`: 400, the reason in words, never
   // kept by a cache, and no cookie set
   void checkRefused(const HttpReply& reply, std::string_view words)
   {
      INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
      CHECK(static_cast<int>(reply.status) == 400);
      CHECK(reply.contentType == "text/plain");
      CHECK(textOf(reply) == words);
      CHECK(header(reply, "Cache-Control") == "no-store");
      CHECK(cookiesSet(reply).empty());
   }
}  // namespace

// POST /common/end-session ends what is in transit on the host: its reply
// clears every transit slot the request carries (gofractally/psibase#3653).
namespace
{
   // The route's most of slots cleared by one request
   const std::size_t mostCleared = 256;

   // A POST to the route at the supervisor's host, as a page of that host
   // sends it, with `cookies` as the request's Cookie header
   HttpReply endSession(TestChain& t, const std::string& cookies)
   {
      return t.http(HttpRequest{.host    = supervisorsHost,
                                .method  = "POST",
                                .target  = "/common/end-session",
                                .headers = {HttpHeader{"Origin", supervisorsOrigin},
                                            HttpHeader{"Cookie", cookies}}});
   }

   // The slot a visit to app number `n` leaves: `otk-a000`, `otk-a001`, ...
   std::string slotOf(std::size_t n)
   {
      auto digits = std::to_string(n);
      return "otk-a" + std::string(3 - digits.size(), '0') + digits;
   }

   // A Cookie header with the slots `from` to `to` (not `to` itself), in
   // that order, each with a value
   std::string carrying(std::size_t from, std::size_t to)
   {
      std::string cookies;
      for (auto n = from; n < to; ++n)
         cookies += (cookies.empty() ? "" : "; ") + ("__Host-TRANSIT-" + slotOf(n)) + "=v";
      return cookies;
   }

   // The cookie that clears a slot, as the route writes it
   std::string clearing(const std::string& slot)
   {
      return "__Host-TRANSIT-" + slot + "=; Path=/; SameSite=Strict; Secure; Max-Age=0; HttpOnly";
   }
   std::vector<std::string> clearingAll(std::size_t from, std::size_t to)
   {
      std::vector<std::string> result;
      for (auto n = from; n < to; ++n)
         result.push_back(clearing(slotOf(n)));
      return result;
   }

   // The Set-Cookie headers of a reply that are for a transit slot, in the
   // reply's order (the session's own cookies are set beside them)
   std::vector<std::string> transitSet(const HttpReply& reply)
   {
      std::vector<std::string> result;
      for (const auto& value : cookiesSet(reply))
         if (value.starts_with("__Host-TRANSIT-"))
            result.push_back(value);
      return result;
   }
}  // namespace

// Fails where the route stops at a count below what a host holds: it
// stopped at 24, and the six left were the newest.
TEST_CASE("end-session clears every transit slot the request carries, the last as the first")
{
   DefaultTestChain t;
   auto             reply = endSession(t, carrying(0, 30));
   INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(header(reply, "Cache-Control") == "no-store");
   CHECK(transitSet(reply) == clearingAll(0, 30));
}

// Fails where a name is cleared as often as it is carried, and where a
// cookie that is no transit slot is cleared with them: a slot's name is
// lower-case letters, digits and hyphens, 31 at most.
TEST_CASE("end-session clears a slot once and nothing that is no slot")
{
   DefaultTestChain t;
   const std::string cookies =
       "__Host-TRANSIT-login-chat=a; __Host-OTHER=b; __Host-TRANSIT-Login-Chat=c; "
       "__Host-TRANSIT-login-chat=d; __Host-TRANSIT-=e; TRANSIT-keys=f; __Host-TRANSIT-" +
       std::string(32, 'a') + "=g; __Host-TRANSIT-keys=h";
   auto reply = endSession(t, cookies);
   INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(transitSet(reply) ==
         std::vector<std::string>{clearing("login-chat"), clearing("keys")});
}

// Fails where a request with more slots than the most is cut at its end:
// the first are a browser's oldest, and they are the ones left.
TEST_CASE("end-session with more slots than its most clears the last of them")
{
   DefaultTestChain t;
   auto             reply = endSession(t, carrying(0, mostCleared + 4));
   INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(transitSet(reply) == clearingAll(4, mostCleared + 4));

   // Exactly the most: every one.
   reply = endSession(t, carrying(0, mostCleared));
   REQUIRE(static_cast<int>(reply.status) == 200);
   CHECK(transitSet(reply) == clearingAll(0, mostCleared));
}

// Fails where a request with `keep` is answered as one without it (an
// empty body of text), where the answer may be kept by a cache, or where
// the request's value is not set although the request carried none.
TEST_CASE("set-host-cookie with keep sets the request's value where the request carries none")
{
   DefaultTestChain t;
   checkKept(setHostCookie(t, keeping("fresh")), false, "fresh", onlySets("fresh", 3600));

   // Fails where another cookie of the request is taken for this one: a
   // longer name is another cookie, and so is one without the prefix.
   checkKept(setHostCookie(t, keeping("fresh"),
                           "__Host-HOSTDB-KEY-2=other; __Host-OTHER=fresh; __Host-HOSTDB=other"),
             false, "fresh", onlySets("fresh", 3600));
}

// Fails where the cookie the request carried is not read: the answer then
// says that nothing stood.
TEST_CASE("set-host-cookie with keep renews the value the request carries where it is the same")
{
   DefaultTestChain t;
   checkKept(setHostCookie(t, keeping("same"), "__Host-HOSTDB-KEY=same"), true, "same",
             onlySets("same", 3600));
}

// THE CASE THE MEMBER IS FOR. Fails where the request's value is set over
// the one that stands (the Set-Cookie then names `fresh`), where the value
// that stands is not renewed with the request's max age, or where the
// answer names the request's value.
TEST_CASE("set-host-cookie with keep leaves another value that stands and answers it")
{
   DefaultTestChain t;
   checkKept(setHostCookie(t, keeping("fresh"),
                           "__Host-OTHER=fresh; __Host-HOSTDB-KEY=old; __Host-HOSTDB-KEY-2=fresh"),
             true, "old", onlySets("old", 3600));

   // The max age is the request's
   checkKept(setHostCookie(t, bodyOf(keyName, "fresh", 60, false, "true"), "__Host-HOSTDB-KEY=old"),
             true, "old", onlySets("old", 60));

   // A value in quotes is a cookie value with its quotes, and they are part
   // of what stands. Fails where the answer is written without the JSON
   // writer: the quotes then end the string.
   checkKept(setHostCookie(t, keeping("fresh"), R"(__Host-HOSTDB-KEY="q")"), true, R"(\"q\")",
             onlySets(R"("q")", 3600));
}

// The session's cookie is not on the list. Fails where `keep` is taken for
// it: the request is then answered as a request to set a session is (404
// here, where no account holds the host's name). Fails too where it is
// refused in words of its own that name the cookies scripts are not shown.
TEST_CASE("set-host-cookie with keep refuses the session's cookie")
{
   DefaultTestChain t;
   checkRefused(setHostCookie(t, bodyOf("SESSION", "fresh", 3600, false, "true")), notForWords);
}

// Nor is a slot of a value in transit. Fails where `keep` is taken for
// one: such a cookie is HttpOnly, and the answer would show its value to a
// script. Fails too where it is refused in words of its own, as above.
TEST_CASE("set-host-cookie with keep refuses a transit slot's cookie")
{
   DefaultTestChain t;
   const auto       reply = setHostCookie(t, bodyOf("TRANSIT-key", "fresh", 3600, false, "true"),
                                          "__Host-TRANSIT-key=sealed");
   checkRefused(reply, notForWords);
   CHECK(textOf(reply).find("sealed") == std::string::npos);
}

// THE LIST IS OF WHAT IS TAKEN, NOT OF WHAT IS REFUSED. A name that nobody
// has listed is refused as the session's is. With a list of the names that
// are refused, a cookie that scripts are not shown and that the list does
// not know (an admin's here, or one that is added later) is told to a
// script in the answer, and set again without HttpOnly. Fails where `keep`
// is taken for a name that is not on the list: the answer then names
// `theirs`, and a Set-Cookie shows it to scripts.
//
// A name is on the list as it is written there, whole. Fails too where a
// longer or a shorter name, or one in other letters, is taken for it.
TEST_CASE("set-host-cookie with keep refuses every name that is not on the list")
{
   DefaultTestChain t;
   for (const std::string name : {"NOBODYS", "ADMIN", "HOSTDB-KEY-2", "HOSTDB", "hostdb-key"})
   {
      INFO("name: " << name);
      const auto reply = setHostCookie(t, bodyOf(name, "fresh", 3600, false, "true"),
                                       "__Host-" + name + "=theirs");
      checkRefused(reply, notForWords);
      CHECK(textOf(reply).find("theirs") == std::string::npos);
   }

   // WITHOUT `keep` such a name is set as before. Fails where the list is
   // put on every request.
   const auto before =
       setHostCookie(t, bodyOf("NOBODYS", "fresh", 3600, false, ""), "__Host-NOBODYS=theirs");
   INFO("the reply: " << static_cast<int>(before.status) << " " << textOf(before));
   CHECK(static_cast<int>(before.status) == 200);
   CHECK(textOf(before) == "");
   CHECK(cookiesSet(before) == onlySets("fresh", 3600, "NOBODYS"));
}

// Fails where `keep` is taken with `httpOnly`: the cookie is then set
// HttpOnly, and its value is in an answer a script reads.
TEST_CASE("set-host-cookie with keep refuses a cookie that is to be HttpOnly")
{
   DefaultTestChain t;
   checkRefused(setHostCookie(t, bodyOf(keyName, "fresh", 3600, true, "true")), httpOnlyWords);
}

// Fails where a max age of 0 is taken with `keep`: the value that stands
// is then set again with a max age of 0, which removes it.
TEST_CASE("set-host-cookie with keep refuses a max age of 0")
{
   DefaultTestChain t;
   checkRefused(
       setHostCookie(t, bodyOf(keyName, "fresh", 0, false, "true"), "__Host-HOSTDB-KEY=old"),
       removalWords);
   checkRefused(setHostCookie(t, bodyOf(keyName, "", 0, false, "true")), removalWords);
}

// Fails where one of two different values is taken for the one that
// stands: which of them the browser holds cannot be told.
TEST_CASE("set-host-cookie with keep refuses a cookie the request carries twice with two values")
{
   DefaultTestChain t;
   checkRefused(setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY=one; __Host-HOSTDB-KEY=two"),
                twiceWords);
   // (the request's own value among them changes nothing)
   checkRefused(
       setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY=fresh; __Host-HOSTDB-KEY=two"),
       twiceWords);

   // Twice with ONE value is that value. Fails where a cookie that is
   // carried twice is refused whatever its values are.
   checkKept(setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY=one; __Host-HOSTDB-KEY=one"),
             true, "one", onlySets("one", 3600));
}

// Fails where a carried value that this route would not set is set again
// (a comma is in no cookie value), or is named in the answer.
TEST_CASE("set-host-cookie with keep refuses a carried value that is no cookie value")
{
   DefaultTestChain t;
   checkRefused(setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY=a,b"), noValueWords);
}

// An empty value is no value that stands: the request's is set. Fails
// where the empty value is answered as the one that stands (a page would
// take it for its key), or where the request is refused.
TEST_CASE("set-host-cookie with keep takes an empty carried value for none")
{
   DefaultTestChain t;
   checkKept(setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY="), false, "fresh",
             onlySets("fresh", 3600));
}

// The answer names a cookie's value, so it is given only to a page of the
// host the request is sent to. Fails where a page of the supervisor's is
// answered, with `keep`, the value of a cookie of ANOTHER host: a cookie
// on the list is for the pages of its own host to read, and at another
// host the supervisor's page is none of them.
TEST_CASE("set-host-cookie with keep is answered only at the asking page's own host")
{
   DefaultTestChain  t;
   const std::string appsHost = "tokens.psibase.io";
   const auto        reply =
       setHostCookie(t, keeping("fresh"), "__Host-HOSTDB-KEY=theirs", supervisorsOrigin, appsHost);
   checkRefused(reply, ownHostWords);
   CHECK(textOf(reply).find("theirs") == std::string::npos);

   // WITHOUT `keep` the supervisor's page sets a cookie of another host as
   // before. Fails where the rule above is put on every request.
   const auto before = setHostCookie(t, bodyOf(keyName, "fresh", 3600, false, ""),
                                     "__Host-HOSTDB-KEY=theirs", supervisorsOrigin, appsHost);
   INFO("the reply: " << static_cast<int>(before.status) << " " << textOf(before));
   CHECK(static_cast<int>(before.status) == 200);
   CHECK(textOf(before) == "");
   CHECK(cookiesSet(before) == onlySets("fresh", 3600));
}

// WHAT MUST NOT CHANGE. A request without the member sets its value over
// the one that stands, removes with a max age of 0, and is answered an
// empty body of text. Fails where the member is not optional in the body
// (a request without it is then no body the route reads), where a `keep`
// of false is taken for `keep`, or where a request without it is answered
// as one with it.
TEST_CASE("set-host-cookie without keep replaces a value that stands as before")
{
   DefaultTestChain t;
   for (const std::string keep : {"", "false", "null"})
   {
      INFO("keep: " << (keep.empty() ? "no member" : keep));
      const auto reply =
          setHostCookie(t, bodyOf(keyName, "fresh", 3600, false, keep), "__Host-HOSTDB-KEY=old");
      INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
      CHECK(static_cast<int>(reply.status) == 200);
      CHECK(reply.contentType == "text/plain");
      CHECK(textOf(reply) == "");
      CHECK(cookiesSet(reply) == onlySets("fresh", 3600));
   }
   // The removal, as a page sends it
   const auto removed =
       setHostCookie(t, bodyOf(keyName, "", 0, false, ""), "__Host-HOSTDB-KEY=old");
   INFO("the reply: " << static_cast<int>(removed.status) << " " << textOf(removed));
   CHECK(static_cast<int>(removed.status) == 200);
   CHECK(textOf(removed) == "");
   CHECK(cookiesSet(removed) == onlySets("", 0));
}

// The 403 comes first. Each body here is one that `keep` refuses with 400,
// and the last is no JSON at all: fails where `keep`, or anything else of
// the body, is read before the origin is.
TEST_CASE("set-host-cookie answers another origin 403 before it reads keep")
{
   DefaultTestChain  t;
   const std::string refused = bodyOf("SESSION", "fresh", 0, true, "true");
   const std::string noJson  = R"({"keep":)";
   // A page of another app, a page of another site, a page of the
   // supervisor's name that is not secure, and a request that names no
   // origin
   for (const std::string origin : {"https://tokens.psibase.io", "https://supervisor.example.com",
                                    "http://supervisor.psibase.io", ""})
   {
      for (const auto& body : {refused, keeping("fresh"), noJson})
      {
         INFO("origin: " << (origin.empty() ? "none" : origin) << "; body: " << body);
         const auto reply = setHostCookie(t, body, "__Host-HOSTDB-KEY=old", origin);
         INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
         CHECK(static_cast<int>(reply.status) == 403);
         CHECK(textOf(reply) == "Only the supervisor sets a host's cookies");
         CHECK(cookiesSet(reply).empty());
      }
   }
}

// A REFUSAL IN PLAIN WORDS IS PLAIN TEXT. `/common/pack/Transaction`
// takes JSON: a body of another type is refused 415 in words. The refusal
// is `text/plain` and carries `X-Content-Type-Options: nosniff` (the type
// the answer names is the type it is taken as); its status, its words
// and the type it names in `Allow` are as they were.
//
// Fails where the refusal names another type or is without the header,
// and where its status, its words or its `Allow` are others.
TEST_CASE("pack refuses a body that is not JSON in plain text that forbids type guessing")
{
   DefaultTestChain t;
   const auto       reply = t.http(HttpRequest{.host        = supervisorsHost,
                                               .method      = "POST",
                                               .target      = "/common/pack/Transaction",
                                               .contentType = "text/plain",
                                               .body        = std::vector<char>{'{', '}'}});
   INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
   CHECK(static_cast<int>(reply.status) == 415);
   CHECK(reply.contentType == "text/plain");
   CHECK(header(reply, "X-Content-Type-Options") == "nosniff");
   CHECK(textOf(reply) == "Content-Type must be application/json");
   CHECK(header(reply, "Allow") == "application/json");
}

// THE CHAIN'S ID IS NEVER ANSWERED OUT OF A CACHE. `/common/chainid` is
// what a page tells a chain started anew under an address it knows from
// the chain it knew by. A copy of the answer kept by a browser, or by a
// proxy in front of the node, would let a page take one chain for the
// other (gofractally/psibase#3552). The answer is the id the chain's
// status holds, as JSON, to anybody, and it says `Cache-Control: no-store`.
//
// Fails where the header is missing or says something else, and where
// the body is not the id of the status row.
TEST_CASE("the chain's id is answered as the status row holds it and never out of a cache")
{
   DefaultTestChain t;
   const auto       status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
   REQUIRE(status.has_value());
   // No token: nobody is signed in.
   const auto reply = t.get(CommonApi::service, "/common/chainid");
   INFO("the reply: " << static_cast<int>(reply.status) << " " << textOf(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(reply.contentType == "application/json");
   CHECK(textOf(reply) == psio::to_ijson(status->chainId));
   CHECK(header(reply, "Access-Control-Allow-Origin") == "*");
   CHECK(header(reply, "Cache-Control") == "no-store");
}

// WHETHER AN ACCOUNT HOLDS A NAME, FOR A SUB-ACCOUNT
// (gofractally/psibase#3612). `/common/account-exists?name=<name>` says
// whether the name an account's number is written with is that text
// (services/system/Accounts.hpp, numberedName): for a sub-account its
// primary's name, `+` and its number, whatever label it has. A
// sub-account's row holds its label and not its primary's name, which is
// read in the primary's row.
//
// Fails where the answer for a sub-account that exists is false (the
// row's own name read as the primary's: `+2`, and once the sub-account is
// named after another account, `qsubd`, the text of THAT account's
// sub-account), where a sub-account that does not exist is said to, and
// where a text that is no account's number as it is written (the label
// after `/`) is taken for one.
namespace
{
   // The action of accounts that names a sub-account, which the service's
   // C++ class does not declare (the C++ build of accounts has none)
   struct SubNames
   {
      static constexpr auto service = Accounts::service;

      void setSubName(AccountNumber child, std::string label) {}
   };
   PSIO_REFLECT(SubNames, method(setSubName, child, attr(label, utf8)))
}  // namespace

TEST_CASE("account-exists answers for a sub-account by its primary's name and its number")
{
   DefaultTestChain t;
   const auto       direct = t.addAccount("qsuba");
   const auto       hashed = t.addAccount("qsubbbbbbbbbbbbbbbbbbbbb");
   // Another account: two sub-accounts below are named after it
   const auto other = t.addAccount("qsubd");
   REQUIRE(!direct.isHashed());
   REQUIRE(hashed.isHashed());
   const AccountNumber plain{direct, std::uint8_t{2}};
   const AccountNumber named{direct, std::uint8_t{3}};
   const AccountNumber farther{hashed, std::uint8_t{255}};
   // ... and its own sub-account 3 is not made until the end
   const AccountNumber others{other, std::uint8_t{3}};
   auto                make = [&](AccountNumber child)
   {
      REQUIRE(t.from(child.base())
                  .to<Accounts>()
                  .newAccount(child, AuthAny::service, NewAccountMode::requireNew)
                  .succeeded());
   };
   for (auto child : {plain, named, farther})
      make(child);
   for (auto child : {named, farther})
      REQUIRE(t.from(child.base()).to<SubNames>().setSubName(child, "qsubd").succeeded());

   // (`+` is written %2B in a query, and `/` %2F)
   auto exists = [&](const std::string& name)
   {
      const auto reply = t.get(CommonApi::service, "/common/account-exists?name=" + name);
      INFO(name << ": " << static_cast<int>(reply.status) << " " << textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      return textOf(reply);
   };
   CHECK(exists("qsuba") == "true");
   CHECK(exists("qsuba%2B2") == "true");
   CHECK(exists("qsuba%2B3") == "true");
   CHECK(exists("qsubbbbbbbbbbbbbbbbbbbbb") == "true");
   CHECK(exists("qsubbbbbbbbbbbbbbbbbbbbb%2B255") == "true");
   // No such sub-account, and texts no account's number is written as. A
   // label makes no account of the name it is: `qsubd+3` is the other
   // account's sub-account 3, and there is none yet.
   CHECK(exists("qsuba%2B4") == "false");
   CHECK(exists("qsubbbbbbbbbbbbbbbbbbbbb%2B1") == "false");
   CHECK(exists("qsubd%2B3") == "false");
   CHECK(exists("qsubd%2B255") == "false");
   CHECK(exists("qsuba%2Fqsubd") == "false");
   // ... and once there is one, each of the two holds its own name
   make(others);
   CHECK(exists("qsubd%2B3") == "true");
   CHECK(exists("qsuba%2B3") == "true");
}
