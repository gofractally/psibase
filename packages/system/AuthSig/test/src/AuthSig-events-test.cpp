// WHAT auth-sig SAYS WHEN WHAT IS STORED OF AN ACCOUNT CHANGED, AND TO WHOM
// (gofractally/psibase#2712). One UI event, bit 0, `Changed { account }`:
// emitted once by an action that changed what is stored of the account and
// by none that is refused; sent to the account and, where the table at
// `changed` in ../../src/AuthSig.cpp says so, to its recovery partner; not
// public; nothing of the record in it. Each row of that table is a step of
// the case below, with the action's name.
//
// The Rust build of the service is held to the same story with the same
// accounts by the Rust node's test
// (rust/node/psinode-native/tests/system_services.rs,
// `auth_sig_says_what_changed_to_the_account_and_to_its_partner_by_the_table`).
//
// THE NUMBERS ARE WRITTEN HERE, NOT TAKEN FROM THE HEADER: a client plugin
// that is on people's devices knows the event by its bit and reads its data
// as it was packed. Change either in the service and this fails.
//
// TWO FILES ARE HELD TO THE RUNNING SERVICE, so that whoever reads or
// builds these bytes elsewhere is held to one file and not to its own
// reading:
//   ../vectors/ui-changed.json       the body a subscriber is sent for the
//                                    event, for two accounts
//   ../vectors/partner-actions.json  the five actions of a recovery partner
//                                    (confirm, reject, endPause,
//                                    rejectRecovery, unfreeze): the name and
//                                    the packed arguments of each, as the
//                                    service's declaration packs them and as
//                                    an action that was applied here had them
// A run with PSIO_WRITE_FIXTURES=1 in its environment writes them from the
// service and FAILS (a run that writes compares nothing); every other run
// compares and writes nothing. Nobody computes these bytes by hand.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/UiEvent.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>

#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

#include <fcntl.h>
#include <unistd.h>

using namespace SystemService;
using namespace psibase;
using AuthSig::KeySpec;
using AuthSig::PrivateKeyInfo;
using AuthSig::SubjectPublicKeyInfo;
using AuthService = AuthSig::AuthSig;

#ifndef AUTHSIG_TEST_DIR
#error "AUTHSIG_TEST_DIR: the directory of this test's CMakeLists.txt, in the source tree"
#endif

namespace
{
   constexpr std::int64_t day = 24 * 60 * 60;

   // Which of the service's events `Changed` is: bit 0
   constexpr std::uint64_t changedBit = 1;

   // ---- the file -----------------------------------------------------------

   struct FileCase
   {
      std::string name;
      // The account the event names, as it is spelled
      std::string account;
      // Hex: the body a subscriber is sent for the event. Written by a run
      // with PSIO_WRITE_FIXTURES=1, never by hand. Nothing: the case has
      // not been run yet, and the test fails for it
      std::optional<std::string> body;
   };
   PSIO_REFLECT(FileCase, name, account, body)
   struct File
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<FileCase>    cases;
   };
   PSIO_REFLECT(File, about, rule, cases)

   const std::string vectorPath = std::string{AUTHSIG_TEST_DIR} + "/vectors/ui-changed.json";

   struct ActionCase
   {
      std::string name;
      // The action's name in the service
      std::string method;
      // The account the action is about, as it is spelled
      std::string account;
      // The id of the set of new keys, in the two actions that name one
      std::optional<std::uint32_t> requestId;
      // Hex: the action's packed arguments. Written by a run with
      // PSIO_WRITE_FIXTURES=1, never by hand. Nothing: the case has not
      // been run yet, and the test fails for it
      std::optional<std::string> data;
   };
   PSIO_REFLECT(ActionCase, name, method, account, requestId, data)
   struct ActionFile
   {
      std::string              about;
      std::vector<std::string> rule;
      std::vector<ActionCase>  cases;
   };
   PSIO_REFLECT(ActionFile, about, rule, cases)

   const std::string actionsPath =
       std::string{AUTHSIG_TEST_DIR} + "/vectors/partner-actions.json";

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
      const char* digits = "0123456789abcdef";
      std::string out;
      for (auto c : bytes)
      {
         auto byte = static_cast<unsigned char>(c);
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   // ---- the chain ----------------------------------------------------------

   struct Key
   {
      PrivateKeyInfo       priv = PrivateKeyInfo::create();
      SubjectPublicKeyInfo pub  = getSubjectPublicKeyInfo(priv);
      KeySpec              spec() const { return KeySpec{pub, 0, {}}; }
      KeyPair              pair() const { return {pub, priv}; }
   };

   // One event auth-sig emitted: the account its data names, and who is
   // sent it, in the order they are named
   struct Told
   {
      AccountNumber              account;
      std::vector<AccountNumber> readers;

      friend bool operator==(const Told&, const Told&) = default;
   };

   std::string show(const std::vector<Told>& events)
   {
      std::string out = "[";
      for (const auto& e : events)
      {
         out += " " + e.account.str() + " ->";
         for (auto reader : e.readers)
            out += " " + reader.str();
         out += ";";
      }
      return out + " ]";
   }

   struct Fixture
   {
      DefaultTestChain t;
      // Two accounts that need no signature: the recovery partners
      AccountNumber alice = t.addAccount(AccountNumber{"alice"});
      AccountNumber bob   = t.addAccount(AccountNumber{"bob"});

      // The accounts with keys: one with a partner, one without, and one
      // whose number is a hash of its spelling
      const AccountNumber user{"keyholder"};
      const AccountNumber alone{"nopartner"};
      const std::string   hashedName = "abcdefghijklmnopqrstuvwx";
      const AccountNumber hashed{std::string_view{hashedName}};

      transactor<AuthService> as{user, AuthService::service};
      transactor<AuthService> byAlice{alice, AuthService::service};
      transactor<AuthService> byBob{bob, AuthService::service};

      // The body of every event auth-sig emitted, by the account its data
      // names (for the file)
      std::vector<std::pair<AccountNumber, std::vector<char>>> bodies;

      // Every action that was applied, by its name and its packed
      // arguments (for the second file)
      std::vector<std::pair<MethodNumber, std::vector<char>>> applied;

      Fixture()
      {
         // Whatever setting up the chain emitted is not this test's
         t.startBlock();
         t.takeEvents();
      }

      // A transaction of this action signed with these keys, in a block of
      // its own
      TraceResult push(Action action, std::vector<const Key*> keys = {})
      {
         t.startBlock();
         KeyList list;
         for (auto key : keys)
            list.push_back(key->pair());
         const MethodNumber      method = action.method;
         const std::vector<char> data   = action.rawData;
         std::vector<Action>     actions;
         actions.push_back(std::move(action));
         TraceResult result(t.pushTransaction(t.makeTransaction(std::move(actions)), list));
         // (asked of the trace itself: `succeeded` also writes a note
         // for a refusal, and a refusal is what some steps are for)
         const auto& error = result.trace().error;
         if (!error.has_value() || error->empty())
            applied.emplace_back(method, data);
         return result;
      }

      void advance(std::int64_t seconds) { t.startBlock(seconds * 1000); }

      // What auth-sig emitted since this was last called. Every one of
      // them is the service's one UI event: bit 0 as the node holds a UI
      // event's type, readers that are named, and as its data the record
      // of one account (the record's size in one byte, then the account)
      // and nothing else.
      std::vector<Told> told()
      {
         // (an event is reported when its block is finished)
         t.startBlock();
         std::vector<Told> result;
         for (const auto& e : t.takeEvents())
         {
            if (e.service != AuthService::service)
               continue;
            CHECK(e.kind == static_cast<std::uint32_t>(EventKind::ui));
            REQUIRE(psio::validate_strict<UiEvent>(psio::pssz{}, e.event).ok());
            auto event = psio::from_pssz<UiEvent>(e.event);
            auto body  = event.body.decode();
            CHECK(body.service == AuthService::service);
            CHECK(body.type == (eventKindBit(EventKind::ui) | changedBit));
            // Not public: its readers are named
            auto readers = std::get_if<EventReaders>(&event.audience);
            REQUIRE(readers != nullptr);
            REQUIRE(body.data.size() == 9);
            CHECK(body.data[0] == 8);
            std::uint64_t number = 0;
            std::memcpy(&number, body.data.data() + 1, sizeof(number));
            const AccountNumber named{number};
            auto                sent = event.body.bytes();
            bodies.emplace_back(named, std::vector<char>(sent.begin(), sent.end()));
            result.push_back(Told{named, readers->accounts});
         }
         return result;
      }
   };
}  // namespace

// FAULTS: an action that says nothing (the partner's lists and the account's
// own page keep what they read before); one that leaves the partner untold of
// a new active key (its list shows a key that is no longer the account's); one
// that leaves the partner before untold when another account becomes the
// partner (its list keeps an account that is no longer its to act on); one
// that tells a partner of what no list shows; an event for a refused action;
// an event to everybody; a body that is not the file's.
TEST_CASE("auth-sig says what changed: to the account, and to its partner by the table")
{
   Fixture f;
   Key     owner, active, active2, active3, owner2, owner3, owner4, owner5;
   Key     loneOwner, loneActive, hashedKey, bobs;
   const auto user  = f.user;
   const auto alone = f.alone;
   const auto alice = f.alice;
   const auto bob   = f.bob;

   // One event that names `who`, sent to these accounts in this order
   auto said = [](AccountNumber who, std::vector<AccountNumber> readers)
   { return std::vector<Told>{Told{who, std::move(readers)}}; };
   const std::vector<Told> nothing;
   // What auth-sig said since the last step is exactly this
   auto says = [&](const char* row, const std::vector<Told>& expected)
   {
      auto got = f.told();
      INFO(row << ": said " << show(got) << ", expected " << show(expected));
      CHECK((got == expected));
   };
   const char* const notPartner = "sender is not the recovery partner of this account";

   // newAccount: the account, and the partner it names
   REQUIRE(f.push(f.byAlice.newAccount(user, owner.spec(), active.spec(), alice)).succeeded());
   says("newAccount with a partner", said(user, {user, alice}));
   // ... the account alone where it names none
   REQUIRE(f.push(f.byAlice.newAccount(alone, loneOwner.spec(), loneActive.spec(), std::nullopt))
               .succeeded());
   says("newAccount without a partner", said(alone, {alone}));
   // newNamed: as newAccount
   REQUIRE(f.push(f.byAlice.newNamed(f.hashedName, hashedKey.spec(), hashedKey.spec(), bob))
               .succeeded());
   says("newNamed", said(f.hashed, {f.hashed, bob}));

   // setActive: the partner too. Its list shows the account's active key, and
   // would go on showing one that is no longer the account's.
   REQUIRE(f.push(f.as.setActive(active2.spec()), {&owner}).succeeded());
   says("setActive", said(user, {user, alice}));
   // A refused action says nothing
   CHECK(f.push(f.byBob.confirm(user)).failed(notPartner));
   says("confirm by another account than the partner", nothing);

   // requestOwnerChange, and reject by the partner
   REQUIRE(f.push(f.as.requestOwnerChange(owner2.spec(), active2.spec()), {&owner}).succeeded());
   says("requestOwnerChange", said(user, {user, alice}));
   REQUIRE(f.push(f.byAlice.reject(user)).succeeded());
   says("reject", said(user, {user, alice}));
   // requestDelays, and confirm by the partner
   REQUIRE(f.push(f.as.requestDelays(day, 7 * day), {&owner}).succeeded());
   says("requestDelays", said(user, {user, alice}));
   REQUIRE(f.push(f.byAlice.confirm(user)).succeeded());
   says("confirm of new delays", said(user, {user, alice}));
   // pause, and endPause by the partner
   REQUIRE(f.push(f.as.pause(), {&owner}).succeeded());
   says("pause", said(user, {user, alice}));
   REQUIRE(f.push(f.byAlice.endPause(user)).succeeded());
   says("endPause", said(user, {user, alice}));
   CHECK(f.push(f.byAlice.endPause(user)).failed("account is not paused"));
   says("endPause of an account that is not paused", nothing);

   // requestPartnerChange: the partner there is, and not the account that
   // is only asked for
   REQUIRE(f.push(f.as.requestPartnerChange(bob), {&owner}).succeeded());
   says("requestPartnerChange", said(user, {user, alice}));
   // confirm of it: the new partner, and the partner before, once
   REQUIRE(f.push(f.byAlice.confirm(user)).succeeded());
   says("confirm of a new partner", said(user, {user, bob, alice}));

   // A PAUSE THAT RUNS OUT IS NO ACTION AND SAYS NOTHING; THE FIRST ACTION
   // THAT SEES IT TELLS THE PARTNERS, WHATEVER IT IS. Here refresh, which by
   // itself tells nobody but the account: alice is the partner now, and bob,
   // as stored, was.
   REQUIRE(f.push(f.as.requestPartnerChange(alice), {&owner}).succeeded());
   says("requestPartnerChange back", said(user, {user, bob}));
   f.advance(day + 10);
   says("time passing", nothing);
   REQUIRE(f.push(f.byAlice.refresh(user)).succeeded());
   says("refresh, the first action after the pause ran out", said(user, {user, alice, bob}));
   // refresh where what is stored is as it was: nothing is said
   REQUIRE(f.push(f.byAlice.refresh(user)).succeeded());
   says("refresh with nothing due", nothing);
   // ... and here setActive, which by itself tells the partner there is: bob
   // is the partner now, and alice, as stored, was
   REQUIRE(f.push(f.as.requestPartnerChange(bob), {&owner}).succeeded());
   says("requestPartnerChange a third time", said(user, {user, alice}));
   f.advance(day + 10);
   REQUIRE(f.push(f.as.setActive(active3.spec()), {&owner}).succeeded());
   says("setActive, the first action after the pause ran out", said(user, {user, bob, alice}));

   // An owner key change nobody confirms; pause, signed with the new owner
   // key, is the first action to see it
   REQUIRE(f.push(f.as.requestOwnerChange(owner2.spec(), active3.spec()), {&owner}).succeeded());
   says("requestOwnerChange, left to run out", said(user, {user, bob}));
   f.advance(day + 10);
   REQUIRE(f.push(f.as.pause(), {&owner2}).succeeded());
   says("pause, the first action after the pause ran out", said(user, {user, bob}));
   REQUIRE(f.push(f.byBob.endPause(user)).succeeded());
   says("endPause by the new partner", said(user, {user, bob}));
   // refresh that writes a replaced owner key away and nothing else: what is
   // stored changed, no pause ended, the account alone
   f.advance(9 * day);
   REQUIRE(f.push(f.byAlice.refresh(user)).succeeded());
   says("refresh that drops a replaced owner key", said(user, {user}));
   REQUIRE(f.push(f.byAlice.refresh(user)).succeeded());
   says("refresh with nothing due, again", nothing);

   // freeze, proposeRecovery, rejectRecovery, unfreeze
   REQUIRE(f.push(f.as.freeze(), {&owner2}).succeeded());
   says("freeze", said(user, {user, bob}));
   REQUIRE(f.push(f.as.proposeRecovery(owner3.spec(), active.spec()), {&owner2}).succeeded());
   says("proposeRecovery 1", said(user, {user, bob}));
   REQUIRE(f.push(f.as.proposeRecovery(owner4.spec(), active.spec()), {&owner2}).succeeded());
   says("proposeRecovery 2", said(user, {user, bob}));
   REQUIRE(f.push(f.byBob.rejectRecovery(user, 1)).succeeded());
   says("rejectRecovery", said(user, {user, bob}));
   CHECK(f.push(f.byBob.rejectRecovery(user, 1)).failed("recovery request not found"));
   says("rejectRecovery of a request that is gone", nothing);
   REQUIRE(f.push(f.byBob.unfreeze(user, 2)).succeeded());
   says("unfreeze", said(user, {user, bob}));
   // unfreezeWith
   REQUIRE(f.push(f.as.freeze(), {&owner4}).succeeded());
   says("freeze again", said(user, {user, bob}));
   REQUIRE(f.push(f.byBob.unfreezeWith(user, owner5.spec(), active.spec())).succeeded());
   says("unfreezeWith", said(user, {user, bob}));

   // An account that has no partner: an action the partner would be told of
   // tells the account alone
   transactor<AuthService> asAlone{alone, AuthService::service};
   REQUIRE(f.push(asAlone.pause(), {&loneOwner}).succeeded());
   says("pause of an account without a partner", said(alone, {alone}));

   // setKeys, by an account that does not use this service: the account
   // alone where no record is replaced
   REQUIRE(f.push(f.byBob.setKeys(bobs.spec(), bobs.spec())).succeeded());
   says("setKeys, no record before", said(bob, {bob}));
   // ... and the partner of the record it replaces: the account went to
   // another auth service and left a record here that names bob
   transactor<Accounts> accounts{user, Accounts::service};
   REQUIRE(f.push(accounts.setAuthServ(AuthAny::service), {&owner5}).succeeded());
   says("setAuthServ is not this service's", nothing);
   REQUIRE(f.push(f.as.setKeys(owner.spec(), active.spec())).succeeded());
   says("setKeys over a record that named a partner", said(user, {user, bob}));

   // THE BODY A SUBSCRIBER IS SENT IS THE FILE'S, for each account the file
   // has. Every event that names an account carried the same body.
   auto bytes = readFile(vectorPath);
   INFO(vectorPath);
   REQUIRE(bytes.has_value());
   auto file = psio::from_ijson<File>(*bytes);
   REQUIRE(file.cases.size() == 2);
   CHECK(file.cases[0].account == "keyholder");
   CHECK(file.cases[1].account == f.hashedName);
   for (auto& c : file.cases)
   {
      INFO(c.account);
      const AccountNumber        account{std::string_view{c.account}};
      std::optional<std::string> body;
      for (const auto& [named, sent] : f.bodies)
      {
         if (named != account)
            continue;
         if (!body)
            body = hex(sent);
         CHECK(hex(sent) == *body);
      }
      REQUIRE(body.has_value());
      if (writing())
         c.body = *body;
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.body.has_value());
         CHECK(*body == *c.body);
      }
   }

   // THE FIVE ACTIONS OF A RECOVERY PARTNER, AS A TRANSACTION CARRIES THEM,
   // ARE THE SECOND FILE'S. For each case: the action is built here by the
   // service's own declaration, from the case's arguments; an action with
   // that name and those bytes was applied above; and its bytes are the
   // file's. Who builds one of them elsewhere (auth-sig's client plugin) is
   // held to the file.
   auto actionBytes = readFile(actionsPath);
   INFO(actionsPath);
   REQUIRE(actionBytes.has_value());
   auto actionFile = psio::from_ijson<ActionFile>(*actionBytes);
   REQUIRE(actionFile.cases.size() == 5);
   std::vector<std::string> methods;
   for (auto& c : actionFile.cases)
   {
      INFO(c.name);
      // Each of the five once
      CHECK(std::find(methods.begin(), methods.end(), c.method) == methods.end());
      methods.push_back(c.method);
      const AccountNumber   account{std::string_view{c.account}};
      const bool            namesASet = c.method == "unfreeze" || c.method == "rejectRecovery";
      std::optional<Action> action;
      REQUIRE(c.requestId.has_value() == namesASet);
      if (c.method == "confirm")
         action = f.byAlice.confirm(account);
      else if (c.method == "reject")
         action = f.byAlice.reject(account);
      else if (c.method == "endPause")
         action = f.byAlice.endPause(account);
      else if (c.method == "unfreeze")
         action = f.byAlice.unfreeze(account, *c.requestId);
      else if (c.method == "rejectRecovery")
         action = f.byAlice.rejectRecovery(account, *c.requestId);
      if (!action.has_value())
         FAIL("`" << c.method << "` is none of the five actions");
      // (by their numbers: a method's number reads back as text in small
      // letters, and the file has the name as the service declares it)
      CHECK(action->method.value == MethodNumber{std::string_view{c.method}}.value);
      // (whoever sent it: the sender is no part of an action's bytes)
      bool wasApplied = false;
      for (const auto& [method, sent] : f.applied)
         wasApplied = wasApplied || (method == action->method && sent == action->rawData);
      if (!wasApplied)
         FAIL_CHECK("no action with this name and these arguments was applied in the story above");
      const std::string data = hex(action->rawData);
      if (writing())
         c.data = data;
      else
      {
         INFO("the file has no bytes for this case: they are made by a run of this test with "
              "PSIO_WRITE_FIXTURES=1");
         REQUIRE(c.data.has_value());
         CHECK(data == *c.data);
      }
   }

   if (writing())
   {
      auto laidOut = psio::format_json(psio::to_ijson(file), psio::json_layout{.indent = 1});
      laidOut += '\n';
      writeFile(vectorPath, laidOut);
      auto actionsLaidOut =
          psio::format_json(psio::to_ijson(actionFile), psio::json_layout{.indent = 1});
      actionsLaidOut += '\n';
      writeFile(actionsPath, actionsLaidOut);
      FAIL("PSIO_WRITE_FIXTURES=1: wrote " << vectorPath << " and " << actionsPath
                                           << "; run again without it to compare");
   }
}
