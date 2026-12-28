#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Transact.hpp>

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <variant>
#include <vector>

using namespace SystemService;
using namespace psibase;

// THE GATEWAY CHECK, in the service that answers by it. An account of
// `auth-any` with no host data is open, as it always was. An account with
// host data (`setHost`) is left to the node that hosts it: in a block the
// answer is still yes, and where a node's own gateway asks
// (`AuthInterface::gatewayFlag`) it is yes only for the account's own
// sign-in (`signedIn`, the last argument of `checkAuthSys`).
//
// Here the service is asked directly: no road sets the flag yet. The fault
// each case is there to catch is named at it.

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto pub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
       "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
       "-----END PUBLIC KEY-----\n");
   auto priv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
       "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
       "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
       "-----END PRIVATE KEY-----\n");

   constexpr auto gateway = AuthInterface::gatewayFlag;

   std::vector<char> bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // The arguments of `checkAuthSys` as a caller packs them that was not
   // taught the last one: four.
   std::vector<char> four(std::uint32_t      flags,
                          AccountNumber      sender,
                          std::vector<Claim> claims = {},
                          ServiceMethod      action = {})
   {
      return psio::to_pssz(std::tuple(flags, sender, std::move(action), std::move(claims)));
   }

   // ... and as a caller packs them that names it
   std::vector<char> five(std::uint32_t                flags,
                          AccountNumber                sender,
                          std::optional<AccountNumber> signedIn,
                          std::vector<Claim>           claims = {})
   {
      return psio::to_pssz(
          std::tuple(flags, sender, ServiceMethod{}, std::move(claims), std::move(signedIn)));
   }

   // What `service` answers `asker` for `checkAuthSys` with these packed
   // arguments. (A block of its own, as a call through the tester has: the
   // same question may be put twice.)
   bool answered(DefaultTestChain& t,
                 AccountNumber     asker,
                 AccountNumber     service,
                 std::vector<char> arguments)
   {
      t.startBlock(0);
      auto trace = t.pushTransaction(t.makeTransaction({Action{.sender  = asker,
                                                               .service = service,
                                                               .method  = "checkAuthSys"_m,
                                                               .rawData = std::move(arguments)}}));
      INFO("the question was refused: " << trace.error.value_or(""));
      REQUIRE(!trace.error);
      return psio::from_pssz<bool>(actionResult(trace, 0));
   }

   // The arguments of every call of `checkAuthSys` of `service` that a
   // transaction's trace holds
   void questionsBelow(const ActionTrace&              trace,
                       AccountNumber                   service,
                       std::vector<std::vector<char>>& out)
   {
      if (trace.action.service == service && trace.action.method == MethodNumber{"checkAuthSys"})
         out.push_back(trace.action.rawData);
      for (const auto& inner : trace.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            questionsBelow(*below, service, out);
   }
   std::vector<std::vector<char>> questionsIn(const TransactionTrace& trace, AccountNumber service)
   {
      std::vector<std::vector<char>> out;
      for (const auto& action : trace.actionTraces)
         questionsBelow(action, service, out);
      return out;
   }

   // The `authSequence` of `account`'s row in `accounts`, asked by `asker`
   std::uint64_t authSequence(DefaultTestChain& t, AccountNumber asker, AccountNumber account)
   {
      auto row = t.from(asker).to<Accounts>().getAccount(account).returnVal();
      REQUIRE(row.has_value());
      return row->authSequence;
   }
}  // namespace

// THE RULE: {no host data, host data} x {no flag; flag and no sign-in; flag
// and the account's own sign-in; flag and another's}.
// FAULT this keeps out: the flag is not looked at, so an account with host
// data is refused in a block, where no request carries a sign-in.
// FAULT: any sign-in is taken (`signedIn.has_value()`), so whoever is
// signed in as anybody sends as the account.
// FAULT: the answer is no whenever the flag is set, so an open account is
// shut at every gateway.
TEST_CASE("auth-any: an account with host data is its own sign-in's at a gateway")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));
   auto             bob   = t.from(t.addAccount("bob"_a));
   const auto       none  = std::optional<AccountNumber>{};
   const auto       first = AuthInterface::firstAuthFlag;
   const auto       read  = AuthInterface::readOnlyFlag;

   auto asked =
       [&](std::uint32_t flags, AccountNumber sender, std::optional<AccountNumber> signedIn)
   {
      return bob.to<AuthAny>()
          .checkAuthSys(flags, sender, ServiceMethod{}, std::vector<Claim>{}, signedIn)
          .returnVal();
   };

   // No host data: open, whoever asks and whoever is signed in
   CHECK(asked(0, alice.id, none));
   CHECK(asked(gateway, alice.id, none));
   CHECK(asked(gateway, alice.id, alice.id));
   CHECK(asked(gateway, alice.id, bob.id));

   REQUIRE(alice.to<AuthAny>().setHost(bytes("what the host keeps")).succeeded());

   // Host data, and no gateway asks (a block, a transaction received from
   // another node): yes, whatever else the flags say
   CHECK(asked(0, alice.id, none));
   CHECK(asked(first, alice.id, none));
   CHECK(asked(read, alice.id, none));
   CHECK(asked(0, alice.id, bob.id));
   // ... and a gateway asks: only her own sign-in
   CHECK(!asked(gateway, alice.id, none));
   CHECK(asked(gateway, alice.id, alice.id));
   CHECK(!asked(gateway, alice.id, bob.id));
   CHECK(!asked(gateway | first, alice.id, none));
   CHECK(asked(gateway | first, alice.id, alice.id));
   CHECK(!asked(gateway | read, alice.id, bob.id));
   // bob keeps none: open as before, and alice's sign-in is nothing to him
   CHECK(asked(gateway, bob.id, none));
   CHECK(asked(gateway, bob.id, alice.id));

   // The data taken away: open again
   REQUIRE(alice.to<AuthAny>().setHost(std::vector<char>{}).succeeded());
   CHECK(asked(gateway, alice.id, none));
   CHECK(asked(gateway, alice.id, bob.id));
}

// A CALLER THAT WAS NOT TAUGHT THE LAST ARGUMENT packs four. Its call is
// the call of a caller that names nobody, byte for byte: with the flag
// passed on, an account with host data is refused (nobody is signed in),
// and without the flag the answer is the yes of a block.
// FAULT: the argument is declared as required, so every call made before
// it existed is refused as malformed.
TEST_CASE("auth-any: a call that names no sign-in is the call as it was")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);

   CHECK(five(0, alice, std::nullopt) == four(0, alice));
   CHECK(five(gateway, alice, std::nullopt) == four(gateway, alice));
   CHECK(five(gateway, alice, alice) != four(gateway, alice));

   CHECK(answered(t, bob, AuthAny::service, four(0, alice)));
   CHECK(answered(t, bob, AuthAny::service, four(gateway, alice)));
   REQUIRE(t.from(alice).to<AuthAny>().setHost(bytes("kept")).succeeded());
   CHECK(answered(t, bob, AuthAny::service, four(0, alice)));
   CHECK(!answered(t, bob, AuthAny::service, four(gateway, alice)));
   CHECK(answered(t, bob, AuthAny::service, five(gateway, alice, alice)));
}

// IN A BLOCK TRANSACT ASKS WHAT IT ASKED BEFORE. The auth interface
// declares the sign-in as a last optional argument and Transact, the
// caller, names it as none: the call it makes for a transaction in a block
// is, byte for byte, the four arguments it was, with no new bit in
// `flags`. No block's bytes and no block's answer move with the gateway's
// facts.
// FAULT: Transact names a sign-in (the sender, say), or sets the flag, for
// a transaction in a block: every block's calls are other bytes than they
// were, and an account with host data is refused in a block.
TEST_CASE("auth-any: in a block Transact asks with the four arguments it asked with")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));

   auto asked = alice.to<Accounts>().getAuthOf(alice.id);
   REQUIRE(asked.succeeded());
   const auto questions = questionsIn(asked.trace(), AuthAny::service);
   REQUIRE(!questions.empty());
   const auto action = ServiceMethod{Accounts::service, MethodNumber{"getAuthOf"}};
   for (const auto& question : questions)
      CHECK(question == four(AuthInterface::firstAuthFlag, alice.id, {}, action));
}

// setHost: the sender's own row, the bytes as given, none when empty, and
// no more than the bound.
// FAULT: the row is written under an account the caller names.
// FAULT: empty data is stored, so an account whose data was taken away is
// still refused at a gateway.
TEST_CASE("auth-any: setHost keeps the sender's bytes and no more than the bound")
{
   DefaultTestChain t;
   auto             alice  = t.from(t.addAccount("alice"_a));
   auto             bob    = t.from(t.addAccount("bob"_a));
   auto             hostOf = [&](AccountNumber account)
   { return bob.to<AuthAny>().getHost(account).returnVal(); };

   CHECK(!hostOf(alice.id));
   // bytes, kept as they are: no text is asked for
   const std::vector<char> kept{'\0', '\x01', '\x7f', '\x80', '\xff'};
   REQUIRE(alice.to<AuthAny>().setHost(kept).succeeded());
   CHECK(hostOf(alice.id) == std::optional{kept});
   CHECK(!hostOf(bob.id));

   // written over
   REQUIRE(alice.to<AuthAny>().setHost(bytes("other")).succeeded());
   CHECK(hostOf(alice.id) == std::optional{bytes("other")});

   // the bound: that many, and not one more
   const std::vector<char> most(AuthAny::maxHostData, 'x');
   auto                    more = most;
   more.push_back('x');
   CHECK(alice.to<AuthAny>().setHost(more).failed("host data is at most 2048 bytes"));
   CHECK(hostOf(alice.id) == std::optional{bytes("other")});
   REQUIRE(alice.to<AuthAny>().setHost(most).succeeded());
   CHECK(hostOf(alice.id) == std::optional{most});

   // In a block she still sends, with host data: nothing there is asked of
   // a sign-in. Empty data takes the row away.
   REQUIRE(alice.to<AuthAny>().setHost(std::vector<char>{}).succeeded());
   CHECK(!hostOf(alice.id));
   // ... and taking away what is not there is no fault
   CHECK(alice.to<AuthAny>().setHost(std::vector<char>{}).succeeded());
}

// setHost MOVES THE ACCOUNT'S NUMBER. A sign-in token is the account only
// while the `authSequence` of the account's row in `accounts` is what it
// was when the token was made (gofractally/psibase#2817), so setHost
// moves that number, as a replaced key does at auth-sig: on every call
// that is not refused, also one that changes nothing.
// That the number moves is all that is shown here: no token is made and
// none is refused. That no new sign-in is made as an account with host
// data is the door's (`/login` asks with the flag and with nobody signed
// in): its case is in packages/system/Transact/test/Transact-test.cpp.
// (What is kept in a row is no secret: `getHost` answers anybody, and the
// row lies in every node's state and in the block that carried setHost. A
// value kept there must stand guessing by anybody.)
// FAULT: setHost leaves the number, so a token made before what the host
// keeps was changed goes on being the account.
// FAULT: the number moves only where a row is written or removed, so a
// host that sets the same bytes again to end the sign-ins ends none.
TEST_CASE("auth-any: setHost moves the account's authSequence")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));
   auto             bob   = t.addAccount("bob"_a);
   auto             keyed = t.addAccount("keyed"_a, pub);
   const auto       keys  = KeyList{{pub, priv}};

   const auto bobs   = authSequence(t, bob, bob);
   auto       before = authSequence(t, bob, alice.id);
   REQUIRE(alice.to<AuthAny>().setHost(bytes("first")).succeeded());
   auto set = authSequence(t, bob, alice.id);
   CHECK(set != before);
   REQUIRE(alice.to<AuthAny>().setHost(bytes("second")).succeeded());
   auto changed = authSequence(t, bob, alice.id);
   CHECK(changed != set);
   REQUIRE(alice.to<AuthAny>().setHost(std::vector<char>{}).succeeded());
   auto removed = authSequence(t, bob, alice.id);
   CHECK(removed != changed);
   // A call that changes nothing moves it too: no bytes where there is no
   // row, and the bytes that are kept already
   REQUIRE(alice.to<AuthAny>().setHost(std::vector<char>{}).succeeded());
   auto nothing = authSequence(t, bob, alice.id);
   CHECK(nothing != removed);
   CHECK(!t.from(bob).to<AuthAny>().getHost(alice.id).returnVal());
   REQUIRE(alice.to<AuthAny>().setHost(bytes("third")).succeeded());
   auto third = authSequence(t, bob, alice.id);
   REQUIRE(alice.to<AuthAny>().setHost(bytes("third")).succeeded());
   CHECK(authSequence(t, bob, alice.id) != third);
   // bob's number is his own: nothing of alice's moved it
   CHECK(authSequence(t, bob, bob) == bobs);

   // An account of another auth service (a key account): what it stores
   // here is read by nobody while it is that service's, and `accounts`
   // moves the number only for the service an account has selected, so
   // this one's stays.
   auto other = authSequence(t, bob, keyed);
   REQUIRE(t.from(keyed).with(keys).to<AuthAny>().setHost(bytes("unused")).succeeded());
   CHECK(authSequence(t, bob, keyed) == other);
}

// AN ACCOUNT MADE WITH ITS HOST DATA, IN ONE ACTION (`newAccount`): it is
// on auth-any with the bytes it was made with, and a gateway that names no
// sign-in is told no about it from the start. Made by two actions
// (`accounts.newAccount`, then its own `setHost`) it is open between them.
// Empty data, more than the bound and a name that is an account already
// are refused, and a refusal leaves no row.
// FAULT: the account is made and no row is written, so it is an open
// account.
// FAULT: the row is written and stays when the account is refused, so
// whoever makes that name later is left to a host that never knew it.
TEST_CASE("auth-any: an account is made with its host data in one action")
{
   DefaultTestChain t;
   auto             alice  = t.from(t.addAccount("alice"_a));
   auto             bob    = t.from(t.addAccount("bob"_a));
   const auto       taken  = t.addAccount("takenname"_a);
   const auto       none   = std::optional<AccountNumber>{};
   const auto       hosted = "hostedone"_a;
   auto             hostOf = [&](AccountNumber account)
   { return bob.to<AuthAny>().getHost(account).returnVal(); };
   auto asked =
       [&](std::uint32_t flags, AccountNumber sender, std::optional<AccountNumber> signedIn)
   {
      return bob.to<AuthAny>()
          .checkAuthSys(flags, sender, ServiceMethod{}, std::vector<Claim>{}, signedIn)
          .returnVal();
   };

   // The three refusals; none leaves an account or a row
   CHECK(alice.to<AuthAny>()
             .newAccount(hosted, std::vector<char>{})
             .failed("no host data: an account made here is left to its host"));
   const std::vector<char> more(AuthAny::maxHostData + 1, 'x');
   CHECK(alice.to<AuthAny>().newAccount(hosted, more).failed("host data is at most 2048 bytes"));
   // (accounts holds a new name to its length before it asks whether the
   // name is an account, so the name refused here is a long one)
   CHECK(alice.to<AuthAny>().newAccount(taken, bytes("kept")).failed("account already exists"));
   CHECK(!bob.to<Accounts>().exists(hosted).returnVal());
   CHECK(!hostOf(hosted));
   CHECK(!hostOf(taken));
   CHECK(asked(gateway, taken, none));

   // Made: on auth-any, with the bytes as given
   const std::vector<char> kept{'\0', '\x01', '\x7f', '\x80', '\xff'};
   REQUIRE(alice.to<AuthAny>().newAccount(hosted, kept).succeeded());
   auto row = bob.to<Accounts>().getAccount(hosted).returnVal();
   REQUIRE(row.has_value());
   CHECK(row->authService == AuthAny::service);
   CHECK(hostOf(hosted) == std::optional{kept});
   // ... and left to its host at once: its own sign-in and no other
   CHECK(asked(0, hosted, none));
   CHECK(!asked(gateway, hosted, none));
   CHECK(!asked(gateway, hosted, alice.id));
   CHECK(asked(gateway, hosted, hosted));
   // (nothing of whoever made it: alice is open as she was)
   CHECK(!hostOf(alice.id));
   CHECK(asked(gateway, alice.id, none));

   // A second time: the name is an account
   CHECK(alice.to<AuthAny>().newAccount(hosted, bytes("other")).failed("account already exists"));
   CHECK(hostOf(hosted) == std::optional{kept});

   // By its spelling, for a name too long to be its own number
   const std::string spelled = "abcdefghijklmnopqrstuvwx";
   REQUIRE(AccountNumber{spelled}.isHashed());
   REQUIRE(alice.to<AuthAny>().newNamed(spelled, bytes("kept")).succeeded());
   CHECK(hostOf(AccountNumber{spelled}) == std::optional{bytes("kept")});
   CHECK(!asked(gateway, AccountNumber{spelled}, none));
   // ... and a name that is its own number is not taken there
   CHECK(alice.to<AuthAny>()
             .newNamed("hostedtwo", bytes("kept"))
             .failed("expected a hashed account name"));
}

// A NUMBERED NAME OF `auth-any` IS NOBODY'S TO MAKE THERE. Accounts holds a
// numbered name to one rule: its sender is the name's base. auth-any makes
// an account by asking Accounts as itself, so for a numbered name of ITS
// OWN that rule would pass for whoever asked. It refuses such a name
// itself, before anything is kept, in the words Accounts has for a
// numbered name.
// FAULT: any account has auth-any make `auth-any+1` to `auth-any+255`,
// each with host data of the asker's choice.
TEST_CASE("auth-any: no numbered name of its own is made")
{
   DefaultTestChain t;
   auto             alice  = t.from(t.addAccount("alice"_a));
   auto             bob    = t.from(t.addAccount("bob"_a));
   const char*      words  = "Subaccounts can only be created by the primary account";
   auto             hostOf = [&](AccountNumber account)
   { return bob.to<AuthAny>().getHost(account).returnVal(); };

   for (int sub : {1, 2, 255})
   {
      const AccountNumber name{AuthAny::service, static_cast<AccountNumber::Subaccount>(sub)};
      REQUIRE(name.base() == AuthAny::service);
      REQUIRE(name.subaccount() == sub);
      // THE FAULT
      CHECK(alice.to<AuthAny>().newAccount(name, bytes("kept")).failed(words));
      CHECK(!bob.to<Accounts>().exists(name).returnVal());
      CHECK(!hostOf(name));
   }

   // A numbered name of ANOTHER account: refused by Accounts in the same
   // words, whoever asks, the base itself included (who asks Accounts
   // here is auth-any, not the base). No row stays.
   const AccountNumber ofAlice{alice.id, AccountNumber::Subaccount{1}};
   CHECK(bob.to<AuthAny>().newAccount(ofAlice, bytes("kept")).failed(words));
   CHECK(alice.to<AuthAny>().newAccount(ofAlice, bytes("kept")).failed(words));
   CHECK(!bob.to<Accounts>().exists(ofAlice).returnVal());
   CHECK(!hostOf(ofAlice));

   // (and a name that is no numbered name is made as before)
   REQUIRE(alice.to<AuthAny>().newAccount("hostedone"_a, bytes("kept")).succeeded());
   CHECK(hostOf("hostedone"_a) == std::optional{bytes("kept")});
}

// WHAT ELSE A NEW NAME IS REFUSED FOR THERE. The rules of Accounts hold for
// a name made through auth-any: a name that starts with `x-` is not made,
// by its number or by its spelling. And `newNamed` is `newAccount` in
// every refusal of the data: none, and more than the bound. A spelling is
// looked at before the data: one that is no name, or a name that is its
// own number, is refused for that whatever data comes with it. (No
// spelling is a numbered name of auth-any: a spelling holds no `+`, and a
// name kept by its spelling is not auth-any's.) None of these leaves a
// row.
// FAULT: `newNamed` keeps a row with no data, or with more than the bound.
// FAULT: the two forms of the service refuse a spelling and its data in
// another order, so one call fails with two texts on two chains.
TEST_CASE("auth-any: a new name is refused by its spelling as by its number")
{
   DefaultTestChain t;
   auto             alice   = t.from(t.addAccount("alice"_a));
   auto             bob     = t.from(t.addAccount("bob"_a));
   const char* forProviders = "The 'x-' account prefix is reserved for infrastructure providers";
   const char* noData       = "no host data: an account made here is left to its host";
   const char* tooMuch      = "host data is at most 2048 bytes";
   const char* noSpelling   = "expected a hashed account name";
   auto        hostOf       = [&](AccountNumber account)
   { return bob.to<AuthAny>().getHost(account).returnVal(); };
   // a name kept by its spelling
   const std::string spelled = "abcdefghijklmnopqrstuvwx";
   REQUIRE(AccountNumber{spelled}.isHashed());
   const std::vector<char> none{};
   const std::vector<char> more(AuthAny::maxHostData + 1, 'x');

   // `x-`: by its number (a name that is its own number) ...
   const AccountNumber aProviders{"x-notify"};
   REQUIRE(aProviders.value != 0);
   REQUIRE(!aProviders.isHashed());
   CHECK(alice.to<AuthAny>().newAccount(aProviders, bytes("kept")).failed(forProviders));
   CHECK(!hostOf(aProviders));
   // ... and by its spelling
   const std::string aProvidersSpelled = "x-abcdefghijklmnopqrstuv";
   REQUIRE(AccountNumber{aProvidersSpelled}.isHashed());
   CHECK(alice.to<AuthAny>().newNamed(aProvidersSpelled, bytes("kept")).failed(forProviders));
   CHECK(!bob.to<Accounts>().exists(AccountNumber{aProvidersSpelled}).returnVal());
   CHECK(!hostOf(AccountNumber{aProvidersSpelled}));

   // `newNamed` with no data, and with more than the bound
   CHECK(alice.to<AuthAny>().newNamed(spelled, none).failed(noData));
   CHECK(alice.to<AuthAny>().newNamed(spelled, more).failed(tooMuch));
   CHECK(!bob.to<Accounts>().exists(AccountNumber{spelled}).returnVal());
   CHECK(!hostOf(AccountNumber{spelled}));

   // A spelling that is no name: a capital, a numbered name, the text of a
   // number, nothing, and more characters than a name has. Refused for the
   // spelling, also where the data would be refused too.
   for (std::string name : {"Abcdefghijklmnopqrstuvwx", "abcdefghijklmnopqrstuvwx+1", "auth-any+1",
                            "#aaaaaaaaaaaab", "", "abcdefghijklmnopqrstuvwxy"})
   {
      CHECK(alice.to<AuthAny>().newNamed(name, bytes("kept")).failed(noSpelling));
      CHECK(alice.to<AuthAny>().newNamed(name, none).failed(noSpelling));
      CHECK(alice.to<AuthAny>().newNamed(name, more).failed(noSpelling));
   }
   // (nothing was kept for the two that are the text of a number)
   CHECK(!hostOf(AccountNumber{"abcdefghijklmnopqrstuvwx+1"}));
   CHECK(!hostOf(AccountNumber{AuthAny::service, AccountNumber::Subaccount{1}}));
   // ... and a name that is its own number, with no data
   CHECK(alice.to<AuthAny>().newNamed("hostedtri", none).failed(noSpelling));
   CHECK(!bob.to<Accounts>().exists("hostedtri"_a).returnVal());

   // (the spelling with data is made, as before)
   REQUIRE(alice.to<AuthAny>().newNamed(spelled, bytes("kept")).succeeded());
   CHECK(hostOf(AccountNumber{spelled}) == std::optional{bytes("kept")});
}

// THE AUTH SERVICES THAT WERE NOT TAUGHT THE GATEWAY'S FACTS ANSWER AS
// BEFORE. auth-none and auth-sig declare four arguments. Asked with the
// flag, and with a sign-in named (five arguments, which each must take
// and read as its four), each answers what it answers to the call as it
// was: a sign-in buys nothing where a key decides. The gateway's carrier
// rests on this: these services are not touched.
// FAULT: a service refuses a call that carries an argument it does not
// declare, so every account of it is shut at a gateway.
TEST_CASE("auth-none and auth-sig answer the same with the gateway's facts")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   auto             keyed = t.addAccount("keyed"_a, pub);
   const auto       claim = t.keyClaim(pub.data);

   // auth-none: no, to everybody
   CHECK(!answered(t, bob, AuthNone::service, four(0, alice)));
   CHECK(!answered(t, bob, AuthNone::service, four(gateway, alice)));
   CHECK(!answered(t, bob, AuthNone::service, five(gateway, alice, alice)));
   CHECK(!answered(t, bob, AuthNone::service, five(gateway, alice, bob)));

   // auth-sig: the account's key decides
   const auto service = AuthSig::AuthSig::service;
   CHECK(answered(t, bob, service, four(0, keyed, {claim})));
   CHECK(answered(t, bob, service, four(gateway, keyed, {claim})));
   CHECK(answered(t, bob, service, five(gateway, keyed, keyed, {claim})));
   CHECK(answered(t, bob, service, five(gateway, keyed, bob, {claim})));
   // ... and with no key the account's own sign-in is still a no
   CHECK(!answered(t, bob, service, four(0, keyed)));
   CHECK(!answered(t, bob, service, four(gateway, keyed)));
   CHECK(!answered(t, bob, service, five(gateway, keyed, keyed)));
   CHECK(!answered(t, bob, service, five(gateway, keyed, bob)));
}

// A FIFTH ARGUMENT THAT IS NOT AN ACCOUNT IS REFUSED: `signedIn` is eight
// bytes where it is named, and bytes of any other size in its place are
// refused by the entry, before the action runs ("invalid argument
// encoding for <method>: ", and then the codec's own words). The same
// call and the same expectation as for the Rust form
// (`the_new_arguments_are_refused_where_they_are_not_well_formed` of
// rust/node/psinode-native/tests/system_services.rs). It is asked about
// bob, who is open: whatever is read in the argument's place, the answer
// is yes, so only the reading of the bytes decides.
// FAULT this keeps out: `checkAuthSys` declares four arguments. Whatever
// bytes stand in the fifth place are then passed over as a later member
// is, and the question is answered as if no sign-in were named.
TEST_CASE("auth-any: a fifth argument of the wrong size is refused")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);

   // The arguments about bob with these bytes where the sign-in stands
   auto withBytes = [&](std::vector<char> signedIn)
   {
      return psio::to_pssz(
          std::tuple(gateway, bob, ServiceMethod{}, std::vector<Claim>{}, std::move(signedIn)));
   };
   const auto number = psio::to_pssz(alice);
   REQUIRE(number.size() == 8);
   // (eight bytes in that place are the argument: alice's sign-in)
   REQUIRE(withBytes(number) == five(gateway, bob, alice));
   CHECK(answered(t, bob, AuthAny::service, withBytes(number)));

   const auto words = "invalid argument encoding for " + MethodNumber{"checkAuthSys"}.str() + ": ";
   auto       nine  = number;
   nine.push_back('\0');
   const std::vector<std::vector<char>> wrong{
       {number.begin(), number.begin() + 1},
       {number.begin(), number.begin() + 4},
       {number.begin(), number.begin() + 7},
       nine,
   };
   for (const auto& signedIn : wrong)
   {
      INFO(signedIn.size() << " bytes where the sign-in stands");
      t.startBlock(0);
      TraceResult asked(
          t.pushTransaction(t.makeTransaction({Action{.sender  = bob,
                                                      .service = AuthAny::service,
                                                      .method  = "checkAuthSys"_m,
                                                      .rawData = withBytes(signedIn)}})));
      CHECK(asked.failed(words));
   }
}
