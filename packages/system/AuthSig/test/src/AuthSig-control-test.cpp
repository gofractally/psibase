// Owner and active keys, pending changes, pause, freeze and the recovery
// partner (gofractally/psibase #2275, sections 4.1 and 5). Each case fails
// without the rule it names.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Nft.hpp>

#include <map>
#include <set>

using namespace SystemService;
using namespace psibase;
using AuthSig::AccountState;
using AuthSig::AuthKey;
using AuthSig::AuthRecord;
using AuthSig::ChangeKind;
using AuthSig::KeySpec;
using AuthSig::PrivateKeyInfo;
using AuthSig::RecoveryRequest;
using AuthSig::SubjectPublicKeyInfo;
using AuthService = AuthSig::AuthSig;

namespace
{
   constexpr std::int64_t hour = 60 * 60;
   constexpr std::int64_t day  = 24 * hour;

   const char* const denied       = "Authorization for";
   const char* const needsOwner   = "this action requires the owner key";
   const char* const notPartner   = "sender is not the recovery partner of this account";
   const char* const tooManyOwner = "too many owner key changes within the freeze window";

   Action runAs(transactor<Transact>& transact, Action action, std::vector<ServiceMethod> allowed)
   {
      return transact.runAs(std::move(action), std::move(allowed));
   }

   struct Key
   {
      PrivateKeyInfo       priv = PrivateKeyInfo::create();
      SubjectPublicKeyInfo pub  = getSubjectPublicKeyInfo(priv);
      KeySpec              spec(std::uint64_t seq = 0) const { return KeySpec{pub, seq, {}}; }
      KeyPair              pair() const { return {pub, priv}; }
   };

   // A key as the query service reports it. The hash of what checks the
   // key (`checker`, 32 bytes) is not asked for in this file:
   // AuthSig-pql-test.cpp holds what is handed out for it. (`verifier`, an
   // account's name, is gone from the query.)
   struct KeyShown
   {
      SubjectPublicKeyInfo key;
      std::uint64_t        seq = 0;
      PSIO_REFLECT(KeyShown, key, seq)
   };
   struct PriorShown
   {
      SubjectPublicKeyInfo key;
      std::uint64_t        seq = 0;
      TimePointSec         expires;
      bool                 paused = false;
      PSIO_REFLECT(PriorShown, key, seq, expires, paused)
   };
   struct PendingShown
   {
      ChangeKind                   kind = ChangeKind::ownerKeys;
      std::optional<KeyShown>      owner;
      std::optional<KeyShown>      active;
      std::optional<AccountNumber> partner;
      std::optional<std::uint32_t> pauseSeconds;
      std::optional<std::uint32_t> freezeSeconds;
      TimePointSec                 requested;
      PSIO_REFLECT(PendingShown,
                   kind,
                   owner,
                   active,
                   partner,
                   pauseSeconds,
                   freezeSeconds,
                   requested)
   };
   struct RequestShown
   {
      AccountNumber account;
      std::uint32_t id = 0;
      KeyShown      owner;
      KeyShown      active;
      KeyShown      signedBy;
      TimePointSec  time;
      PSIO_REFLECT(RequestShown, account, id, owner, active, signedBy, time)
   };

   // What the query service reports for an account
   struct Status
   {
      AccountNumber                account;
      KeyShown                     owner;
      KeyShown                     active;
      std::optional<AccountNumber> partner;
      std::uint32_t                pauseSeconds;
      std::uint32_t                freezeSeconds;
      AccountState                 state;
      std::optional<TimePointSec>  stateSince;
      std::optional<TimePointSec>  stateUntil;
      std::optional<PendingShown>  pending;
      std::vector<PriorShown>      priorOwners;
      std::vector<RequestShown>    recoveryRequests;
      PSIO_REFLECT(Status,
                   account,
                   owner,
                   active,
                   partner,
                   pauseSeconds,
                   freezeSeconds,
                   state,
                   stateSince,
                   stateUntil,
                   pending,
                   priorOwners,
                   recoveryRequests)
   };
   const char* const statusFields =
       "account owner { key seq } active { key seq } partner pauseSeconds "
       "freezeSeconds state stateSince stateUntil "
       "pending { kind owner { key seq } active { key seq } partner "
       "pauseSeconds freezeSeconds requested } "
       "priorOwners { key seq expires paused } "
       "recoveryRequests { account id owner { key seq } active { key seq } "
       "signedBy { key seq } time }";

   struct AccountData
   {
      std::optional<Status> account;
      PSIO_REFLECT(AccountData, account)
   };
   struct AccountReply
   {
      AccountData data;
      PSIO_REFLECT(AccountReply, data)
   };

   struct PageInfo
   {
      bool                       hasNextPage;
      std::optional<std::string> endCursor;
      PSIO_REFLECT(PageInfo, hasNextPage, endCursor)
   };
   struct Edge
   {
      Status node;
      PSIO_REFLECT(Edge, node)
   };
   struct Connection
   {
      std::vector<Edge> edges;
      PageInfo          pageInfo;
      PSIO_REFLECT(Connection, edges, pageInfo)
   };
   struct ByPartnerData
   {
      Connection accountsByPartner;
      PSIO_REFLECT(ByPartnerData, accountsByPartner)
   };
   struct ByPartnerReply
   {
      ByPartnerData data;
      PSIO_REFLECT(ByPartnerReply, data)
   };
   struct WaitingData
   {
      Connection requestsForPartner;
      PSIO_REFLECT(WaitingData, requestsForPartner)
   };
   struct WaitingReply
   {
      WaitingData data;
      PSIO_REFLECT(WaitingReply, data)
   };

   struct Fixture
   {
      DefaultTestChain t;
      // The account that creates the others and names itself their recovery
      // partner. It needs no signature.
      AccountNumber partner = t.addAccount(AccountNumber{"partner"});
      AccountNumber other   = t.addAccount(AccountNumber{"somebody"});

      Key           owner, active;
      AccountNumber alice = AccountNumber{"alicealice"};

      transactor<AuthService> as{alice, AuthService::service};
      transactor<AuthService> byPartner{partner, AuthService::service};

      Fixture() { create(alice, owner, active); }

      void create(AccountNumber name, const Key& o, const Key& a)
      {
         REQUIRE(t.from(partner).to<AuthService>().newAccount(name, o.spec(1), a.spec(2), partner).succeeded());
      }

      // A transaction of these actions signed with these keys. A new block
      // each time: the same action is pushed more than once.
      TraceResult push(std::vector<Action> actions, std::vector<const Key*> keys)
      {
         t.startBlock();
         KeyList list;
         for (auto key : keys)
            list.push_back(key->pair());
         return TraceResult(t.pushTransaction(t.makeTransaction(std::move(actions)), list));
      }
      TraceResult push(Action action, const Key& key) { return push({std::move(action)}, {&key}); }
      TraceResult unsignedPush(Action action) { return push({std::move(action)}, {}); }

      Action nop(AccountNumber sender) { return Action{.sender = sender, .service = AccountNumber{"nop"}}; }
      Action nop() { return nop(alice); }

      // Whether `key` authorizes an ordinary action of alice's now
      bool works(const Key& key) { return push(nop(), key).succeeded(); }

      void advance(std::int64_t seconds) { t.startBlock(seconds * 1000); }

      TimePointSec now()
      {
         // The block that transactions and queries now run in
         return std::chrono::time_point_cast<Seconds>(
             t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().current.time);
      }

      std::string graphql(std::string query)
      {
         auto res  = t.post(AuthService::service, "/graphql", GraphQLBody{query});
         auto body = std::string(res.body.begin(), res.body.end());
         UNSCOPED_INFO(body);
         return body;
      }

      // A query with `token`'s session at auth-sig's own host or, where
      // `through` names an app, through that app's host (`/proxy/auth-sig/...`).
      std::string graphqlAs(std::string                     query,
                            std::optional<std::string_view> token,
                            std::optional<AccountNumber>    through = std::nullopt)
      {
         auto res  = through ? t.post(*through, "/proxy/auth-sig/graphql", GraphQLBody{query}, token)
                             : t.post(AuthService::service, "/graphql", GraphQLBody{query}, token);
         auto body = std::string(res.body.begin(), res.body.end());
         UNSCOPED_INFO(body);
         return body;
      }

      Status status(AccountNumber account)
      {
         auto body = graphql(std::format(R"(query {{ account(name: "{}") {{ {} }} }})",
                                         account.str(), statusFields));
         return psio::from_ijson<AccountReply>(body).data.account.value();
      }
      Status status() { return status(alice); }

      // Requests an owner-key change and lets its pause run out.
      void changeOwner(const Key& from, const Key& toOwner, const Key& toActive)
      {
         REQUIRE(push(as.requestOwnerChange(toOwner.spec(), toActive.spec()), from).succeeded());
         advance(day + 60);
         REQUIRE(status().state == AccountState::normal);
         REQUIRE(status().owner.key == toOwner.pub);
      }
   };
}  // namespace

TEST_CASE("auth-sig: a new account has both keys and the recovery partner it was made with")
{
   Fixture f;
   auto    s = f.status();
   CHECK(s.account == f.alice);
   CHECK(s.owner.key == f.owner.pub);
   CHECK(s.owner.seq == 1);
   CHECK(s.active.key == f.active.pub);
   CHECK(s.active.seq == 2);
   CHECK(s.partner == f.partner);
   CHECK(s.pauseSeconds == day);
   CHECK(s.freezeSeconds == 7 * day);
   CHECK(s.state == AccountState::normal);
   CHECK(!s.stateUntil);
   CHECK(!s.pending);
   CHECK(s.priorOwners.empty());
   CHECK(s.recoveryRequests.empty());

   // Both keys sign ordinary actions; no other key does, and no signature does not.
   CHECK(f.works(f.active));
   CHECK(f.works(f.owner));
   Key stranger;
   CHECK(f.push(f.nop(), stranger).failed(denied));
   CHECK(f.unsignedPush(f.nop()).failed(denied));

   // The name cannot be taken again, and its keys cannot be overwritten.
   Key thief;
   CHECK(f.t.from(f.other)
             .to<AuthService>()
             .newAccount(f.alice, thief.spec(), thief.spec(), f.other)
             .failed("account already exists"));
   CHECK(f.push(f.as.setKeys(thief.spec(), thief.spec()), f.owner)
             .failed("account already uses auth-sig"));
   CHECK(f.status().owner.key == f.owner.pub);

   // An account that does not use auth-sig stores its keys with setKeys. It
   // has no recovery partner.
   Key one;
   REQUIRE(f.t.from(f.other).to<AuthService>().setKeys(one.spec(), one.spec()).succeeded());
   REQUIRE(f.t.from(f.other).to<Accounts>().setAuthServ(AuthService::service).succeeded());
   auto o = f.status(f.other);
   CHECK(!o.partner);
   CHECK(o.owner.key == one.pub);
   CHECK(o.active.key == one.pub);
   CHECK(f.push(f.nop(f.other), one).succeeded());
   CHECK(f.unsignedPush(f.nop(f.other)).failed(denied));
}

TEST_CASE("auth-sig: the recovery partner is who newAccount names, never its sender by itself")
{
   Fixture f;
   Key     key;
   // Made by `other`, which names `partner`: `partner` is it, and acts as it.
   AccountNumber named{"namedpartn"};
   REQUIRE(f.t.from(f.other)
               .to<AuthService>()
               .newAccount(named, key.spec(), key.spec(), f.partner)
               .succeeded());
   CHECK(f.status(named).partner == f.partner);
   transactor<AuthService> asNamed{named, AuthService::service};
   REQUIRE(f.push(asNamed.pause(), key).succeeded());
   CHECK(f.t.from(f.other).to<AuthService>().endPause(named).failed(notPartner));
   CHECK(f.t.from(f.partner).to<AuthService>().endPause(named).succeeded());

   // Made with no partner named: it has none, whoever sent it.
   AccountNumber alone{"nopartner1"};
   REQUIRE(f.t.from(f.other)
               .to<AuthService>()
               .newAccount(alone, key.spec(), key.spec(), std::nullopt)
               .succeeded());
   CHECK(!f.status(alone).partner);

   // A partner is an account that exists, and not the new account itself.
   CHECK(f.t.from(f.other)
             .to<AuthService>()
             .newAccount(AccountNumber{"selfpartnr"}, key.spec(), key.spec(),
                         AccountNumber{"selfpartnr"})
             .failed("an account cannot be its own recovery partner"));
   CHECK(f.t.from(f.other)
             .to<AuthService>()
             .newAccount(AccountNumber{"ghostpartn"}, key.spec(), key.spec(),
                         AccountNumber{"nosuchacct"})
             .failed("recovery partner does not exist"));
   CHECK(!f.t.to<Accounts>().exists(AccountNumber{"ghostpartn"}).returnVal());
}

TEST_CASE("auth-sig: the active key cannot perform a control action")
{
   Fixture f;
   Key     k1, k2;
   transactor<Accounts> accounts{f.alice, Accounts::service};
   transactor<Transact> transact{f.alice, Transact::service};

   std::vector<std::pair<const char*, Action>> control;
   control.emplace_back("setActive", f.as.setActive(k1.spec()));
   control.emplace_back("requestOwnerChange", f.as.requestOwnerChange(k1.spec(), k2.spec()));
   control.emplace_back("requestPartnerChange", f.as.requestPartnerChange(f.other));
   control.emplace_back("requestPartnerChange to none", f.as.requestPartnerChange(std::nullopt));
   control.emplace_back("requestDelays", f.as.requestDelays(2 * day, 14 * day));
   control.emplace_back("pause", f.as.pause());
   control.emplace_back("freeze", f.as.freeze());
   control.emplace_back("proposeRecovery", f.as.proposeRecovery(k1.spec(), k2.spec()));
   control.emplace_back("setKeys", f.as.setKeys(k1.spec(), k2.spec()));
   control.emplace_back("accounts::setAuthServ", accounts.setAuthServ(AuthAny::service));
   control.emplace_back("transact::runAs", runAs(transact, f.as.setActive(k1.spec()), {}));

   auto before = psio::to_ijson(f.status());
   for (auto& [name, action] : control)
   {
      INFO(name);
      CHECK(f.push(action, f.active).failed(denied));
      // Nor with a key that is not the account's, nor unsigned
      CHECK(f.push(action, k1).failed(denied));
      CHECK(f.unsignedPush(action).failed(denied));
   }
   CHECK(psio::to_ijson(f.status()) == before);
   CHECK(f.t.from(f.other).to<Accounts>().getAuthOf(f.alice).returnVal() == AuthService::service);

   // The owner key may do each of them (those that apply in this state).
   CHECK(f.push(f.as.setActive(k1.spec(9)), f.owner).succeeded());
   CHECK(f.status().active.key == k1.pub);
   CHECK(f.status().active.seq == 9);
   // The replaced active key is of no use at once; the new one is.
   CHECK(!f.works(f.active));
   CHECK(f.works(k1));
   CHECK(f.push(accounts.setAuthServ(AuthAny::service), f.owner).succeeded());
   CHECK(f.t.from(f.other).to<Accounts>().getAuthOf(f.alice).returnVal() == AuthAny::service);
}

TEST_CASE("auth-sig: an owner key change pauses the account and takes effect after the pause")
{
   Fixture f;
   Key     newOwner, newActive;
   REQUIRE(f.push(f.as.requestOwnerChange(newOwner.spec(3), newActive.spec(4)), f.owner).succeeded());
   auto requested = f.now();

   auto s = f.status();
   CHECK(s.state == AccountState::paused);
   REQUIRE(s.stateUntil);
   CHECK(*s.stateUntil == requested + Seconds{day});
   REQUIRE(s.pending);
   CHECK(s.pending->kind == ChangeKind::ownerKeys);
   CHECK(s.pending->owner->key == newOwner.pub);
   CHECK(s.pending->active->key == newActive.pub);
   CHECK(s.pending->requested == requested);
   // Not yet in effect
   CHECK(s.owner.key == f.owner.pub);
   CHECK(s.active.key == f.active.pub);

   // Nothing is authorized while it is pending, with any of the four keys.
   for (const Key* key : {&f.owner, &f.active, &newOwner, &newActive})
      CHECK(!f.works(*key));
   // In particular, no key of the account ends the pause or the change.
   CHECK(f.push(f.as.endPause(f.alice), f.owner).failed(denied));
   CHECK(f.push(f.as.reject(f.alice), f.owner).failed(denied));
   CHECK(f.push(f.as.confirm(f.alice), newOwner).failed(denied));
   CHECK(f.push(f.as.requestOwnerChange(f.owner.spec(), f.active.spec()), f.owner).failed(denied));
   CHECK(f.push(f.as.setActive(f.active.spec()), f.owner).failed(denied));

   // Just before the end: still paused
   f.advance(day - 600);
   CHECK(f.status().state == AccountState::paused);
   CHECK(!f.works(newOwner));

   // After it: the change is in effect, though nothing has written the record.
   f.advance(1200);
   s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(!s.pending);
   CHECK(!s.stateUntil);
   CHECK(s.owner.key == newOwner.pub);
   CHECK(s.owner.seq == 3);
   CHECK(s.active.key == newActive.pub);
   CHECK(s.active.seq == 4);
   // The replaced owner key keeps a freeze window, from when the change took effect.
   REQUIRE(s.priorOwners.size() == 1);
   CHECK(s.priorOwners[0].key == f.owner.pub);
   CHECK(s.priorOwners[0].expires == requested + Seconds{day} + Seconds{7 * day});
   CHECK(!s.priorOwners[0].paused);

   CHECK(f.works(newActive));
   CHECK(f.works(newOwner));
   // The old keys sign nothing ordinary any more.
   CHECK(!f.works(f.active));
   CHECK(!f.works(f.owner));
   // The old owner key cannot change the account either.
   Key k;
   CHECK(f.push(f.as.setActive(k.spec()), f.owner).failed(denied));
   CHECK(f.push(f.as.requestOwnerChange(k.spec(), k.spec()), f.owner).failed(denied));
}

TEST_CASE("auth-sig: the recovery partner makes an owner key change immediate")
{
   Fixture f;
   Key     newOwner, newActive;
   REQUIRE(f.push(f.as.requestOwnerChange(newOwner.spec(), newActive.spec()), f.owner).succeeded());

   // Only the partner
   CHECK(f.t.from(f.other).to<AuthService>().confirm(f.alice).failed(notPartner));
   CHECK(f.status().state == AccountState::paused);

   REQUIRE(f.t.from(f.partner).to<AuthService>().confirm(f.alice).succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(!s.pending);
   CHECK(s.owner.key == newOwner.pub);
   CHECK(s.active.key == newActive.pub);
   // A confirmed change leaves the replaced owner key no freeze window.
   CHECK(s.priorOwners.empty());
   CHECK(f.works(newActive));
   CHECK(f.push(f.as.freeze(), f.owner).failed(denied));
   CHECK(f.push(f.as.pause(), f.owner).failed(denied));
   CHECK(f.status().state == AccountState::normal);

   // There is nothing left to confirm.
   CHECK(f.t.from(f.partner).to<AuthService>().confirm(f.alice).failed("no pending change"));
}

TEST_CASE("auth-sig: a replaced owner key can freeze within its window and not after it")
{
   Fixture f;
   Key     newOwner, newActive;
   f.changeOwner(f.owner, newOwner, newActive);

   SECTION("within the window")
   {
      f.advance(6 * day);
      REQUIRE(f.status().priorOwners.size() == 1);
      // It freezes, and does nothing else.
      CHECK(f.push(f.nop(), f.owner).failed(denied));
      CHECK(f.push(f.as.setActive(f.active.spec()), f.owner).failed(denied));
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      CHECK(f.status().state == AccountState::frozen);
      CHECK(!f.works(newOwner));
      CHECK(!f.works(newActive));
   }
   SECTION("after the window")
   {
      f.advance(7 * day + 60);
      CHECK(f.status().priorOwners.empty());
      CHECK(f.push(f.as.freeze(), f.owner).failed(denied));
      CHECK(f.push(f.as.pause(), f.owner).failed(denied));
      CHECK(f.status().state == AccountState::normal);
      CHECK(f.works(newOwner));
   }
}

TEST_CASE("auth-sig: a fourth owner key change within the freeze window is refused")
{
   Fixture f;
   Key     o1, a1, o2, a2, o3, a3, o4, a4;
   f.changeOwner(f.owner, o1, a1);
   f.changeOwner(o1, o2, a2);
   f.changeOwner(o2, o3, a3);
   CHECK(f.status().priorOwners.size() == 3);

   CHECK(f.push(f.as.requestOwnerChange(o4.spec(), a4.spec()), o3).failed(tooManyOwner));
   CHECK(f.status().state == AccountState::normal);
   CHECK(!f.status().pending);

   // A change the partner confirms leaves no replaced key, but while three are
   // in their windows a request is refused all the same: it could not know.
   // Once the windows have ended there is room again. (Each later change
   // paused the account for a day, and the earlier keys' windows did not
   // run meanwhile, so the three windows end at about the same time, seven
   // days after the third change took effect.)
   f.advance(5 * day);
   CHECK(f.status().priorOwners.size() == 3);
   CHECK(f.push(f.as.requestOwnerChange(o4.spec(), a4.spec()), o3).failed(tooManyOwner));
   f.advance(2 * day + hour);
   CHECK(f.status().priorOwners.empty());
   REQUIRE(f.push(f.as.requestOwnerChange(o4.spec(), a4.spec()), o3).succeeded());
   CHECK(f.status().state == AccountState::paused);
}

TEST_CASE("auth-sig: pause and freeze")
{
   Fixture f;

   SECTION("the owner key pauses; the pause ends by itself")
   {
      REQUIRE(f.push(f.as.pause(), f.owner).succeeded());
      auto pausedAt = f.now();
      auto s        = f.status();
      CHECK(s.state == AccountState::paused);
      CHECK(!s.pending);
      CHECK(*s.stateUntil == pausedAt + Seconds{day});
      CHECK(!f.works(f.owner));
      CHECK(!f.works(f.active));
      // Not again while paused, and nothing else
      CHECK(f.push(f.as.pause(), f.owner).failed(denied));
      Key k;
      CHECK(f.push(f.as.setActive(k.spec()), f.owner).failed(denied));
      CHECK(f.push(f.as.requestOwnerChange(k.spec(), k.spec()), f.owner).failed(denied));
      CHECK(f.push(f.as.proposeRecovery(k.spec(), k.spec()), f.owner).failed(denied));

      f.advance(day - 600);
      CHECK(f.status().state == AccountState::paused);
      CHECK(!f.works(f.active));
      f.advance(1200);
      CHECK(f.status().state == AccountState::normal);
      CHECK(f.works(f.active));
      CHECK(f.works(f.owner));
   }
   SECTION("a pause is upgraded to a freeze by the owner key")
   {
      REQUIRE(f.push(f.as.pause(), f.owner).succeeded());
      // The active key cannot
      CHECK(f.push(f.as.freeze(), f.active).failed(denied));
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      auto s = f.status();
      CHECK(s.state == AccountState::frozen);
      CHECK(!s.stateUntil);
      // A freeze does not end by itself.
      f.advance(400 * day);
      CHECK(f.status().state == AccountState::frozen);
      CHECK(!f.works(f.owner));
      CHECK(!f.works(f.active));
      CHECK(f.push(f.as.freeze(), f.owner).failed(denied));
      CHECK(f.push(f.as.pause(), f.owner).failed(denied));
   }
   SECTION("the owner key freezes directly")
   {
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      CHECK(f.status().state == AccountState::frozen);
      CHECK(!f.works(f.owner));
   }
   SECTION("a replaced owner key pauses once, and may freeze")
   {
      Key newOwner, newActive;
      f.changeOwner(f.owner, newOwner, newActive);

      REQUIRE(f.push(f.as.pause(), f.owner).succeeded());
      CHECK(f.status().state == AccountState::paused);
      REQUIRE(f.status().priorOwners.size() == 1);
      CHECK(f.status().priorOwners[0].paused);
      f.advance(day + 60);
      CHECK(f.status().state == AccountState::normal);
      CHECK(f.works(newActive));

      // Not a second time
      CHECK(f.push(f.as.pause(), f.owner).failed(denied));
      CHECK(f.status().state == AccountState::normal);
      // The current owner key still may.
      REQUIRE(f.push(f.as.pause(), newOwner).succeeded());
      // And the replaced key upgrades that pause to a freeze.
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      CHECK(f.status().state == AccountState::frozen);
   }
   SECTION("a freeze drops the change that was pending")
   {
      // The owner's answer to a change somebody else got through
      Key thiefOwner, thiefActive;
      REQUIRE(f.push(f.as.requestOwnerChange(thiefOwner.spec(), thiefActive.spec()), f.owner)
                  .succeeded());
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      auto s = f.status();
      CHECK(s.state == AccountState::frozen);
      CHECK(!s.pending);
      f.advance(2 * day);
      s = f.status();
      CHECK(s.state == AccountState::frozen);
      CHECK(s.owner.key == f.owner.pub);
      CHECK(!f.works(thiefOwner));
      CHECK(!f.works(thiefActive));
   }
}

TEST_CASE("auth-sig: the recovery partner ends a pause")
{
   Fixture f;
   REQUIRE(f.push(f.as.pause(), f.owner).succeeded());

   CHECK(f.t.from(f.other).to<AuthService>().endPause(f.alice).failed(notPartner));
   // The account is not its own partner, whatever it signs with.
   CHECK(f.push(f.as.endPause(f.alice), f.owner).failed(denied));
   CHECK(f.status().state == AccountState::paused);

   REQUIRE(f.t.from(f.partner).to<AuthService>().endPause(f.alice).succeeded());
   CHECK(f.status().state == AccountState::normal);
   CHECK(f.works(f.active));
   CHECK(f.t.from(f.partner).to<AuthService>().endPause(f.alice).failed("account is not paused"));

   // A pause with a change pending is ended by deciding the change.
   Key k;
   REQUIRE(f.push(f.as.requestOwnerChange(k.spec(), k.spec()), f.owner).succeeded());
   CHECK(f.t.from(f.partner).to<AuthService>().endPause(f.alice).failed("has a pending change"));
   CHECK(f.status().state == AccountState::paused);
}

TEST_CASE("auth-sig: a recovery partner change is pending like an owner key change")
{
   Fixture f;
   auto    newPartner = f.other;

   CHECK(f.push(f.as.requestPartnerChange(AccountNumber{"nobodyhere"}), f.owner)
             .failed("recovery partner does not exist"));
   CHECK(f.push(f.as.requestPartnerChange(f.alice), f.owner)
             .failed("cannot be its own recovery partner"));

   REQUIRE(f.push(f.as.requestPartnerChange(newPartner), f.owner).succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::paused);
   REQUIRE(s.pending);
   CHECK(s.pending->kind == ChangeKind::partner);
   CHECK(s.pending->partner == newPartner);
   CHECK(s.partner == f.partner);
   CHECK(!f.works(f.owner));
   // The partner to be has no say yet.
   CHECK(f.t.from(newPartner).to<AuthService>().confirm(f.alice).failed(notPartner));

   SECTION("after the pause")
   {
      f.advance(day + 60);
      s = f.status();
      CHECK(s.state == AccountState::normal);
      CHECK(s.partner == newPartner);
      CHECK(!s.pending);
      // The old partner has no say any more.
      REQUIRE(f.push(f.as.pause(), f.owner).succeeded());
      CHECK(f.t.from(f.partner).to<AuthService>().endPause(f.alice).failed(notPartner));
      CHECK(f.t.from(newPartner).to<AuthService>().endPause(f.alice).succeeded());
   }
   SECTION("confirmed by the current partner")
   {
      REQUIRE(f.t.from(f.partner).to<AuthService>().confirm(f.alice).succeeded());
      s = f.status();
      CHECK(s.state == AccountState::normal);
      CHECK(s.partner == newPartner);
      CHECK(f.works(f.active));
   }
   SECTION("rejected by the current partner")
   {
      CHECK(f.t.from(f.other).to<AuthService>().reject(f.alice).failed(notPartner));
      REQUIRE(f.t.from(f.partner).to<AuthService>().reject(f.alice).succeeded());
      s = f.status();
      CHECK(s.state == AccountState::normal);
      CHECK(s.partner == f.partner);
      CHECK(!s.pending);
      CHECK(f.works(f.active));
      // Nor does it take effect later.
      f.advance(2 * day);
      CHECK(f.status().partner == f.partner);
   }
   SECTION("to no partner at all")
   {
      REQUIRE(f.t.from(f.partner).to<AuthService>().reject(f.alice).succeeded());
      REQUIRE(f.push(f.as.requestPartnerChange(std::nullopt), f.owner).succeeded());
      CHECK(f.status().pending->kind == ChangeKind::partner);
      CHECK(!f.status().pending->partner);
      f.advance(day + 60);
      CHECK(!f.status().partner);
   }
}

TEST_CASE("auth-sig: a rejected owner key change does not happen")
{
   Fixture f;
   Key     newOwner, newActive;
   REQUIRE(f.push(f.as.requestOwnerChange(newOwner.spec(), newActive.spec()), f.owner).succeeded());
   REQUIRE(f.t.from(f.partner).to<AuthService>().reject(f.alice).succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(!s.pending);
   CHECK(s.owner.key == f.owner.pub);
   CHECK(s.priorOwners.empty());
   f.advance(2 * day);
   CHECK(f.status().owner.key == f.owner.pub);
   CHECK(f.works(f.active));
   CHECK(!f.works(newOwner));
}

TEST_CASE("auth-sig: a change of the delays is itself delayed")
{
   Fixture f;

   CHECK(f.push(f.as.requestDelays(60, 7 * day), f.owner).failed("pause length out of range"));
   CHECK(f.push(f.as.requestDelays(day, 60), f.owner).failed("freeze window out of range"));
   CHECK(f.push(f.as.requestDelays(day, 4000 * day), f.owner).failed("freeze window out of range"));

   // Shortening both as far as allowed
   REQUIRE(f.push(f.as.requestDelays(hour, day), f.owner).succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::paused);
   REQUIRE(s.pending);
   CHECK(s.pending->kind == ChangeKind::delays);
   CHECK(s.pending->pauseSeconds == hour);
   CHECK(s.pending->freezeSeconds == day);
   // The old values still hold: this very pause lasts the old length.
   CHECK(s.pauseSeconds == day);
   CHECK(s.freezeSeconds == 7 * day);
   f.advance(2 * hour);
   CHECK(f.status().state == AccountState::paused);

   f.advance(day);
   s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(s.pauseSeconds == hour);
   CHECK(s.freezeSeconds == day);

   // And they govern what comes next.
   Key newOwner, newActive;
   REQUIRE(f.push(f.as.requestOwnerChange(newOwner.spec(), newActive.spec()), f.owner).succeeded());
   auto until = f.now() + Seconds{hour};
   CHECK(*f.status().stateUntil == until);
   f.advance(hour + 60);
   s = f.status();
   CHECK(s.owner.key == newOwner.pub);
   REQUIRE(s.priorOwners.size() == 1);
   CHECK(s.priorOwners[0].expires == until + Seconds{day});
}

TEST_CASE("auth-sig: a frozen account is released only by its recovery partner")
{
   Fixture f;
   Key     newOwner, newActive, k;

   // Not while it is not frozen
   CHECK(f.push(f.as.proposeRecovery(newOwner.spec(), newActive.spec()), f.owner)
             .failed("account is not frozen"));
   CHECK(f.t.from(f.partner)
             .to<AuthService>()
             .unfreezeWith(f.alice, newOwner.spec(), newActive.spec())
             .failed("account is not frozen"));

   REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());

   // Only proposeRecovery is authorized, and only with an owner key.
   CHECK(!f.works(f.owner));
   CHECK(f.push(f.as.setActive(k.spec()), f.owner).failed(denied));
   CHECK(f.push(f.as.requestOwnerChange(k.spec(), k.spec()), f.owner).failed(denied));
   CHECK(f.push(f.as.proposeRecovery(k.spec(), k.spec()), f.active).failed(denied));
   CHECK(f.push(f.as.proposeRecovery(k.spec(), k.spec()), k).failed(denied));

   auto proposed = f.push(f.as.proposeRecovery(newOwner.spec(5), newActive.spec(6)), f.owner);
   REQUIRE(proposed.succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::frozen);
   REQUIRE(s.recoveryRequests.size() == 1);
   auto request = s.recoveryRequests[0];
   CHECK(request.account == f.alice);
   CHECK(request.owner.key == newOwner.pub);
   CHECK(request.owner.seq == 5);
   CHECK(request.active.key == newActive.pub);
   CHECK(request.signedBy.key == f.owner.pub);
   // Still frozen: a proposal installs nothing.
   CHECK(!f.works(newOwner));

   SECTION("unfreeze installs the proposed keys")
   {
      CHECK(f.t.from(f.other).to<AuthService>().unfreeze(f.alice, request.id).failed(notPartner));
      CHECK(f.t.from(f.partner)
                .to<AuthService>()
                .unfreeze(f.alice, request.id + 1)
                .failed("recovery request not found"));
      REQUIRE(f.t.from(f.partner).to<AuthService>().unfreeze(f.alice, request.id).succeeded());
      s = f.status();
      CHECK(s.state == AccountState::normal);
      CHECK(s.owner.key == newOwner.pub);
      CHECK(s.owner.seq == 5);
      CHECK(s.active.key == newActive.pub);
      CHECK(s.active.seq == 6);
      CHECK(s.priorOwners.empty());
      CHECK(s.recoveryRequests.empty());
      CHECK(f.works(newActive));
      CHECK(f.works(newOwner));
      // The keys from before the freeze are gone, with no window.
      CHECK(!f.works(f.owner));
      CHECK(!f.works(f.active));
      CHECK(f.push(f.as.freeze(), f.owner).failed(denied));
   }
   SECTION("a request can be dropped, and keys installed without one")
   {
      CHECK(f.t.from(f.other).to<AuthService>().rejectRecovery(f.alice, request.id).failed(notPartner));
      REQUIRE(f.t.from(f.partner).to<AuthService>().rejectRecovery(f.alice, request.id).succeeded());
      CHECK(f.status().recoveryRequests.empty());
      CHECK(f.status().state == AccountState::frozen);
      CHECK(f.t.from(f.partner)
                .to<AuthService>()
                .unfreeze(f.alice, request.id)
                .failed("recovery request not found"));

      Key o, a;
      CHECK(f.t.from(f.other)
                .to<AuthService>()
                .unfreezeWith(f.alice, o.spec(), a.spec())
                .failed(notPartner));
      REQUIRE(
          f.t.from(f.partner).to<AuthService>().unfreezeWith(f.alice, o.spec(), a.spec()).succeeded());
      s = f.status();
      CHECK(s.state == AccountState::normal);
      CHECK(s.owner.key == o.pub);
      CHECK(s.active.key == a.pub);
      CHECK(f.works(a));
      CHECK(!f.works(f.owner));
   }
   SECTION("the requests of an account are bounded")
   {
      std::uint32_t last = request.id;
      for (int i = 0; i < 10; ++i)
      {
         Key o, a;
         auto r = f.push(f.as.proposeRecovery(o.spec(), a.spec()), f.owner);
         REQUIRE(r.succeeded());
      }
      s = f.status();
      CHECK(s.recoveryRequests.size() == AuthService::maxRecoveryRequests);
      // The oldest gave way.
      for (auto& r : s.recoveryRequests)
      {
         CHECK(r.id > last);
         last = std::max(last, r.id);
      }
   }
}

TEST_CASE("auth-sig: replaced owner keys clear at an unfreeze and may propose recovery")
{
   Fixture f;
   Key     newOwner, newActive;
   f.changeOwner(f.owner, newOwner, newActive);
   // The real owner, who has the old key, answers the change with a freeze
   REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
   // long before going to the partner: no window runs out while frozen.
   f.advance(30 * day);
   REQUIRE(f.status().priorOwners.size() == 1);

   Key o, a;
   REQUIRE(f.push(f.as.proposeRecovery(o.spec(), a.spec()), f.owner).succeeded());
   auto s = f.status();
   REQUIRE(s.recoveryRequests.size() == 1);
   // The partner sees which key asked.
   CHECK(s.recoveryRequests[0].signedBy.key == f.owner.pub);
   // The holder of the current owner key may ask too.
   Key o2, a2;
   REQUIRE(f.push(f.as.proposeRecovery(o2.spec(), a2.spec()), newOwner).succeeded());
   s = f.status();
   REQUIRE(s.recoveryRequests.size() == 2);
   CHECK(s.recoveryRequests[1].signedBy.key == newOwner.pub);

   REQUIRE(f.t.from(f.partner).to<AuthService>().unfreeze(f.alice, s.recoveryRequests[0].id).succeeded());
   s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(s.owner.key == o.pub);
   CHECK(s.priorOwners.empty());
   CHECK(s.recoveryRequests.empty());
   CHECK(f.works(a));
   for (const Key* old : {&f.owner, &newOwner})
   {
      CHECK(f.push(f.as.freeze(), *old).failed(denied));
      CHECK(f.push(f.as.pause(), *old).failed(denied));
   }
   CHECK(!f.works(newActive));
}

TEST_CASE("auth-sig: an account with no recovery partner stays frozen")
{
   Fixture f;
   Key     one;
   REQUIRE(f.t.from(f.other).to<AuthService>().setKeys(one.spec(), one.spec()).succeeded());
   REQUIRE(f.t.from(f.other).to<Accounts>().setAuthServ(AuthService::service).succeeded());
   transactor<AuthService> as{f.other, AuthService::service};

   // A pause still ends by itself.
   REQUIRE(f.push(as.pause(), one).succeeded());
   CHECK(f.t.from(f.partner).to<AuthService>().endPause(f.other).failed(notPartner));
   f.advance(day + 60);
   CHECK(f.status(f.other).state == AccountState::normal);

   REQUIRE(f.push(as.freeze(), one).succeeded());
   Key o, a;
   REQUIRE(f.push(as.proposeRecovery(o.spec(), a.spec()), one).succeeded());
   auto id = f.status(f.other).recoveryRequests.at(0).id;
   for (auto who : {f.partner, f.alice, f.other})
   {
      INFO(who.str());
      // alice and the account itself need signatures they cannot give here;
      // whoever asks, nobody is the partner.
      if (who == f.partner)
      {
         CHECK(f.t.from(who).to<AuthService>().unfreeze(f.other, id).failed(notPartner));
         CHECK(f.t.from(who)
                   .to<AuthService>()
                   .unfreezeWith(f.other, o.spec(), a.spec())
                   .failed(notPartner));
      }
   }
   transactor<AuthService> asAlice{f.alice, AuthService::service};
   CHECK(f.push(asAlice.unfreeze(f.other, id), f.owner).failed(notPartner));
   CHECK(f.push(as.unfreeze(f.other, id), one).failed(denied));
   f.advance(1000 * day);
   CHECK(f.status(f.other).state == AccountState::frozen);
   CHECK(f.push(f.nop(f.other), one).failed(denied));
}

TEST_CASE("auth-sig: clocks do not run while the account is paused")
{
   Fixture f;
   Key     newOwner, newActive;
   f.changeOwner(f.owner, newOwner, newActive);
   auto expires = f.status().priorOwners.at(0).expires;

   // Less than a day of the old key's window is left when the account is paused.
   f.advance(6 * day + 3600);
   REQUIRE(f.status().priorOwners.size() == 1);
   REQUIRE(f.push(f.as.pause(), newOwner).succeeded());
   auto pausedAt = f.now();
   // The window is extended by the pause.
   CHECK(f.status().priorOwners.at(0).expires == expires + Seconds{day});

   SECTION("a pause that runs its length")
   {
      f.advance(day + 60);
      CHECK(f.status().state == AccountState::normal);
      // Without the rule the window would have ended during the pause. It
      // has as much left as when the pause began.
      REQUIRE(f.status().priorOwners.size() == 1);
      CHECK(f.status().priorOwners[0].expires == expires + Seconds{day});
      CHECK(f.now() > expires);
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      CHECK(f.status().state == AccountState::frozen);
   }
   SECTION("a pause the partner ends early costs the window only its length")
   {
      f.advance(hour);
      REQUIRE(f.t.from(f.partner).to<AuthService>().endPause(f.alice).succeeded());
      auto ended = f.now();
      REQUIRE(f.status().priorOwners.size() == 1);
      CHECK(f.status().priorOwners[0].expires == expires + (ended - pausedAt));
      // and then it does run out.
      f.advance(2 * day);
      CHECK(f.status().priorOwners.empty());
      CHECK(f.push(f.as.freeze(), f.owner).failed(denied));
   }
   SECTION("a pending change waits for its own pause, not for an earlier clock")
   {
      // The pause above is standalone. Once it is over, a change requested
      // then takes a whole pause from its request.
      f.advance(day + 60);
      Key o, a;
      REQUIRE(f.push(f.as.requestOwnerChange(o.spec(), a.spec()), newOwner).succeeded());
      auto requested = f.now();
      CHECK(*f.status().stateUntil == requested + Seconds{day});
      f.advance(day - 600);
      CHECK(f.status().owner.key == newOwner.pub);
      f.advance(1200);
      CHECK(f.status().owner.key == o.pub);
   }
}

TEST_CASE("auth-sig: transitions that are due are applied when the record is next changed")
{
   Fixture f;
   Key     newOwner, newActive, next;
   REQUIRE(f.push(f.as.requestOwnerChange(newOwner.spec(), newActive.spec()), f.owner).succeeded());
   f.advance(day + 60);
   // Nothing has written the record since the request. The new owner key acts
   // on the record as it is now.
   REQUIRE(f.push(f.as.setActive(next.spec()), newOwner).succeeded());
   auto s = f.status();
   CHECK(s.state == AccountState::normal);
   CHECK(s.owner.key == newOwner.pub);
   CHECK(s.active.key == next.pub);
   CHECK(s.priorOwners.size() == 1);
   CHECK(f.works(next));

   // refresh writes the record as it is; anyone may call it and nothing that
   // the queries report changes.
   REQUIRE(f.push(f.as.pause(), newOwner).succeeded());
   f.advance(day + 60);
   auto before = psio::to_ijson(f.status());
   REQUIRE(f.t.from(f.other).to<AuthService>().refresh(f.alice).succeeded());
   CHECK(psio::to_ijson(f.status()) == before);
   CHECK(f.status().state == AccountState::normal);
}

TEST_CASE("auth-sig: accounts by recovery partner, paginated")
{
   Fixture f;
   // A few hundred accounts with one partner, and some with another
   const int     count = 230;
   Key           key;
   std::set<AccountNumber> expected{f.alice};
   transactor<AuthService> create{f.partner, AuthService::service};
   for (int i = 0; i < count;)
   {
      std::vector<Action> actions;
      for (int j = 0; j < 23 && i < count; ++j, ++i)
      {
         auto name = AccountNumber{"acct" + std::to_string(1000 + i)};
         expected.insert(name);
         actions.push_back(create.newAccount(name, key.spec(), key.spec(), f.partner));
      }
      REQUIRE(f.push(std::move(actions), {}).succeeded());
   }
   transactor<AuthService> createOther{f.other, AuthService::service};
   REQUIRE(f.push({createOther.newAccount(AccountNumber{"elsewhere1"}, key.spec(), key.spec(),
                                          f.other),
                   createOther.newAccount(AccountNumber{"elsewhere2"}, key.spec(), key.spec(),
                                          f.other)},
                  {})
               .succeeded());

   // A partner's accounts are the partner's to list: each asks as itself,
   // signed in to auth-sig's own host.
   std::map<AccountNumber, std::string> sessions{
       {f.partner, f.t.login(f.partner, AuthService::service)},
       {f.other, f.t.login(f.other, AuthService::service)}};
   auto pageQuery = [&](std::string_view queryName, AccountNumber partner, int first,
                        const std::optional<std::string>& after)
   {
      auto afterArg = after ? std::format(R"(, after: "{}")", *after) : std::string{};
      return std::format(
          R"(query {{ {}(partner: "{}", first: {}{}) {{ edges {{ node {{ {} }} }} pageInfo {{ hasNextPage endCursor }} }} }})",
          queryName, partner.str(), first, afterArg, statusFields);
   };
   auto page = [&](std::string_view queryName, AccountNumber partner, int first,
                   const std::optional<std::string>& after)
   {
      return f.graphqlAs(pageQuery(queryName, partner, first, after), sessions.at(partner));
   };

   const int               pageSize = 40;
   std::set<AccountNumber> seen;
   std::optional<std::string> cursor;
   int                     pages = 0;
   while (true)
   {
      auto reply = psio::from_ijson<ByPartnerReply>(
          page("accountsByPartner", f.partner, pageSize, cursor));
      auto& connection = reply.data.accountsByPartner;
      ++pages;
      CHECK(connection.edges.size() <= pageSize);
      for (auto& edge : connection.edges)
      {
         CHECK(edge.node.partner == f.partner);
         // No account twice
         CHECK(seen.insert(edge.node.account).second);
      }
      if (!connection.pageInfo.hasNextPage)
         break;
      CHECK(connection.edges.size() == pageSize);
      cursor = connection.pageInfo.endCursor;
      REQUIRE(cursor.has_value());
      REQUIRE(pages < 100);
   }
   CHECK(seen == expected);
   CHECK(pages == (count + 1 + pageSize - 1) / pageSize);

   // The other partner's accounts are its own.
   auto others = psio::from_ijson<ByPartnerReply>(page("accountsByPartner", f.other, 10, {}))
                     .data.accountsByPartner;
   REQUIRE(others.edges.size() == 2);
   CHECK(others.edges[0].node.account == AccountNumber{"elsewhere1"});
   CHECK(!others.pageInfo.hasNextPage);

   // What is waiting for the partner: nothing, until some of them need it.
   auto waiting = [&](AccountNumber partner)
   {
      return psio::from_ijson<WaitingReply>(page("requestsForPartner", partner, 50, {}))
          .data.requestsForPartner.edges;
   };
   CHECK(waiting(f.partner).empty());

   auto paused  = AccountNumber{"acct1007"};
   auto pending = AccountNumber{"acct1100"};
   auto frozen  = AccountNumber{"acct1222"};
   Key  o, a;
   REQUIRE(f.push(transactor<AuthService>{paused, AuthService::service}.pause(), key).succeeded());
   REQUIRE(f.push(transactor<AuthService>{pending, AuthService::service}.requestOwnerChange(
                      o.spec(), a.spec()),
                  key)
               .succeeded());
   REQUIRE(f.push(transactor<AuthService>{frozen, AuthService::service}.freeze(), key).succeeded());
   REQUIRE(f.push(transactor<AuthService>{frozen, AuthService::service}.proposeRecovery(
                      o.spec(), a.spec()),
                  key)
               .succeeded());
   // One of the other partner's accounts too
   REQUIRE(f.push(transactor<AuthService>{AccountNumber{"elsewhere2"}, AuthService::service}.pause(),
                  key)
               .succeeded());

   // The list is in the order of the account numbers, which is not the order
   // of the names: acct1100 is 0x0b1fc1622a000000, acct1222 0x0b1fc1674e000000
   // and acct1007 0x0b1fc16ff6000000.
   auto list = waiting(f.partner);
   REQUIRE(list.size() == 3);
   CHECK(list[0].node.account == pending);
   CHECK(list[0].node.state == AccountState::paused);
   REQUIRE(list[0].node.pending);
   CHECK(list[0].node.pending->kind == ChangeKind::ownerKeys);
   // When it takes effect by itself
   CHECK(*list[0].node.stateUntil == list[0].node.pending->requested + Seconds{day});
   CHECK(list[1].node.account == frozen);
   CHECK(list[1].node.state == AccountState::frozen);
   REQUIRE(list[1].node.recoveryRequests.size() == 1);
   CHECK(list[1].node.recoveryRequests[0].owner.key == o.pub);
   CHECK(list[2].node.account == paused);
   CHECK(list[2].node.state == AccountState::paused);
   CHECK(!list[2].node.pending);

   // WHO IS TOLD (gofractally/psibase#2532): the partner alone. A request
   // with no session, another account's session, and a request made
   // through another app's host, whoever is signed in there, are refused
   // and told no account: neither the partner's accounts nor those that
   // wait for it.
   //
   // THE REFUSAL IS AN ANSWER (gofractally/psibase#3275): the request is
   // not aborted. It is answered with a GraphQL response whose list is
   // null and which names that one field as failed, in the service's
   // words. (A request that aborted would be answered with the node's
   // refusal of a failed request, which has no `data`.)
   const std::string refusal = "permission denied: the accounts of the recovery partner '" +
                               f.partner.str() + "' are answered to '" + f.partner.str() +
                               "' only, signed in to auth-sig";
   struct Asker
   {
      std::string_view                who;
      std::optional<std::string_view> token;
      std::optional<AccountNumber>    through;
   };
   for (auto queryName : {"accountsByPartner", "requestsForPartner"})
      for (auto asker :
           {Asker{"nobody", std::nullopt, std::nullopt},
            Asker{"another account", sessions.at(f.other), std::nullopt},
            Asker{"nobody, through another app", std::nullopt, AccountNumber{"tokens"}},
            Asker{"the partner, through another app", sessions.at(f.partner),
                  AccountNumber{"tokens"}}})
      {
         auto reply = f.graphqlAs(pageQuery(queryName, f.partner, 50, {}), asker.token, asker.through);
         INFO(queryName << ", " << asker.who << ": " << reply);
         auto response = psio::from_ijson<psio::json_value>(
             std::span<const char>{reply.data(), reply.size()});
         auto data = response.find("data");
         REQUIRE(data != nullptr);
         auto field = data->find(queryName);
         REQUIRE(field != nullptr);
         CHECK(field->is_null());
         auto errors = response.find("errors");
         REQUIRE(errors != nullptr);
         REQUIRE(errors->as_array() != nullptr);
         REQUIRE(errors->as_array()->size() == 1);
         auto message = (*errors->as_array())[0].find("message");
         REQUIRE(message != nullptr);
         REQUIRE(message->as_string() != nullptr);
         CHECK(*message->as_string() == refusal);
         CHECK(reply.find("acct1") == std::string::npos);
         CHECK(reply.find("alicealice") == std::string::npos);
      }

   auto otherList = waiting(f.other);
   REQUIRE(otherList.size() == 1);
   CHECK(otherList[0].node.account == AccountNumber{"elsewhere2"});

   // The partner deals with them and the list empties.
   REQUIRE(f.t.from(f.partner).to<AuthService>().endPause(paused).succeeded());
   REQUIRE(f.t.from(f.partner).to<AuthService>().confirm(pending).succeeded());
   REQUIRE(f.t.from(f.partner)
               .to<AuthService>()
               .unfreeze(frozen, list[1].node.recoveryRequests[0].id)
               .succeeded());
   CHECK(waiting(f.partner).empty());
}

// WHAT AN ACCOUNT COSTS THE CHAIN'S STATE (gofractally/psibase#2476): its
// record, and a row of each of three indexes: by its active key, by its
// recovery partner and by the partner it waits for (the account that made
// or invited an account is its recovery partner, and finds its accounts
// through the last two). The index by owner key is gone, with the query
// that was all that read it.
TEST_CASE("auth-sig: an account is its record and three index rows")
{
   Fixture f;
   // Every row of auth-sig's table of accounts, by its key: the index a
   // row is of, and the bytes of its key and value.
   struct Rows
   {
      std::map<int, int> count;
      std::size_t        bytes = 0;
   };
   auto rows = [&]
   {
      Rows result;
      auto prefix = psibase::tablePrefix(AuthService::service, 0);
      auto key    = prefix;
      while (auto value = f.t.kvGreaterEqualRaw(DbId::service, key, prefix.size()))
      {
         key.resize(psibase::tester::raw::getKey(nullptr, 0));
         psibase::tester::raw::getKey(key.data(), key.size());
         ++result.count[static_cast<unsigned char>(key[prefix.size()])];
         result.bytes += key.size() + value->size();
         key.push_back(0);
      }
      return result;
   };
   auto before = rows();
   Key  owner, active;
   f.create(AccountNumber{"bobbobbob"}, owner, active);
   auto after = rows();
   CHECK(after.count[0] == before.count[0] + 1);
   CHECK(after.count[1] == before.count[1] + 1);
   CHECK(after.count[2] == before.count[2] + 1);
   CHECK(after.count[3] == before.count[3] + 1);
   CHECK(after.count.size() == 4);
   INFO("bytes of key and value for one account with two keys: " << after.bytes - before.bytes);
   // (With two secp256k1 keys and a recovery partner: 484. A row's key
   // begins with the table's 10 bytes and the index's 1.
   //   The record, 352: 19 of key (the account, 8) and 333 of value. A
   //   stored key is 136 of them: 4 of header, the 32 bytes of the hash of
   //   its checker, 4 of offset, 8 of sequence number and the key's own
   //   88. The rest is 61: 4 of header, 49 of members and offsets, and the
   //   partner's 8.
   //   The index by active key, 60: 51 of key (a hash of the key, 32, and
   //   the account) and as its value the 9 bytes a record's key has after
   //   the table's.
   //   The two partner indexes, 36 each: 27 of key (two accounts) and the
   //   same 9.
   // No index holds a checker: its 32 bytes are in the record alone, once
   // a key.)
   CHECK(after.bytes - before.bytes <= 484);
   // The partner's two lookups are there; the query by owner key is not.
   auto fields = f.t.post(AuthService::service, "/graphql",
                          GraphQLBody{std::string("{ __schema { queryType { fields { name } } } }")});
   auto text   = std::string(fields.body.begin(), fields.body.end());
   CHECK(text.find("\"accWithKey\"") != std::string::npos);
   for (auto query : {"accountsByPartner", "requestsForPartner"})
      CHECK(text.find(std::string("\"") + query + "\"") != std::string::npos);
   CHECK(text.find("\"accWithOwnerKey\"") == std::string::npos);
}

TEST_CASE("auth-sig: the active key cannot reach a control action through another route")
{
   Fixture f;
   Key     k;
   transactor<Accounts>       accounts{f.alice, Accounts::service};
   transactor<Transact>       transact{f.alice, Transact::service};
   transactor<StagedTxService> staged{f.alice, StagedTxService::service};

   auto unchanged = [&]
   {
      auto s = f.status();
      return s.active.key == f.active.pub && s.owner.key == f.owner.pub &&
             s.state == AccountState::normal && !s.pending &&
             f.t.from(f.other).to<Accounts>().getAuthOf(f.alice).returnVal() ==
                 AuthService::service;
   };

   SECTION("transact::runAs as oneself")
   {
      // transact asks nobody when an account runs an action as itself.
      for (auto action :
           {f.as.setActive(k.spec()), f.as.requestOwnerChange(k.spec(), k.spec()), f.as.freeze(),
            accounts.setAuthServ(AuthAny::service)})
      {
         CHECK(f.push(runAs(transact, action, {}), f.active).failed(denied));
         CHECK(unchanged());
      }
      // The owner key may, since it may send the action itself.
      CHECK(f.push(runAs(transact, f.as.setActive(k.spec()), {}), f.owner).succeeded());
      CHECK(f.status().active.key == k.pub);
   }
   SECTION("a staged transaction")
   {
      // An ordinary action staged and accepted with the active key runs.
      Action mint{.sender  = f.alice,
                  .service = UserService::Nft::service,
                  .method  = MethodNumber{"mint"},
                  .rawData = psio::to_pssz(std::tuple())};
      REQUIRE(f.push(staged.propose(std::vector<Action>{mint}, true), f.active).succeeded());

      // A control action does not, whichever key staged it: the approval of
      // a staged transaction does not say which key gave it.
      for (auto action :
           {f.as.setActive(k.spec()), f.as.requestOwnerChange(k.spec(), k.spec()), f.as.pause(),
            f.as.freeze(), f.as.requestPartnerChange(f.other),
            accounts.setAuthServ(AuthAny::service), runAs(transact, f.as.setActive(k.spec()), {})})
      {
         for (const Key* key : {&f.active, &f.owner})
         {
            f.t.startBlock();
            auto proposed = f.t.from(f.alice)
                                .with({key->pair()})
                                .to<StagedTxService>()
                                .propose(std::vector<Action>{action}, true);
            // Staged, perhaps, but never executed
            CHECK(unchanged());
            if (proposed.succeeded())
            {
               // Accepting it again and asking for it to run change nothing.
               auto id   = proposed.returnVal();
               auto txid = f.t.from(f.other)
                               .to<StagedTxService>()
                               .get_staged_tx(id)
                               .returnVal()
                               .txid;
               CHECK(f.push(staged.execute(id, txid), *key).failed(""));
               CHECK(unchanged());
            }
         }
      }
      // Another account's acceptance is no better.
      transactor<StagedTxService> byOther{f.other, StagedTxService::service};
      f.t.startBlock();
      auto proposed = f.t.from(f.other).to<StagedTxService>().propose(
          std::vector<Action>{f.as.setActive(k.spec())}, true);
      REQUIRE(proposed.succeeded());
      CHECK(unchanged());
      // Alice accepting it with her active key does not run it either.
      auto id   = proposed.returnVal();
      auto txid = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
      (void)f.push(staged.accept(id, txid), f.active);
      CHECK(unchanged());
      (void)f.push(staged.accept(id, txid), f.owner);
      CHECK(unchanged());
   }
   SECTION("a staged transaction does not run for a paused account")
   {
      Action mint{.sender  = f.alice,
                  .service = UserService::Nft::service,
                  .method  = MethodNumber{"mint"},
                  .rawData = psio::to_pssz(std::tuple())};
      transactor<StagedTxService> byOther{f.other, StagedTxService::service};
      // Staged by somebody else while alice is normal, so that it waits for her
      f.t.startBlock();
      auto proposed =
          f.t.from(f.other).to<StagedTxService>().propose(std::vector<Action>{mint}, false);
      REQUIRE(proposed.succeeded());
      auto id   = proposed.returnVal();
      auto txid = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
      REQUIRE(f.push(staged.accept(id, txid), f.active).succeeded());
      REQUIRE(f.push(f.as.pause(), f.owner).succeeded());
      CHECK(f.push({byOther.execute(id, txid)}, {}).failed(""));
   }
}

// An account owned through auth-delg by an account under auth-sig: that is
// how a package and an app make their service accounts. The control rule is
// the owning account's: what alice's active key may not do as alice, it may
// not do as an account alice owns, by whichever road
// (gofractally/psibase#2666).
TEST_CASE("auth-sig: the active key cannot change the auth service of an account it owns "
          "through auth-delg")
{
   Fixture f;
   auto    app = AccountNumber{"ownedapp"};
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(app, f.alice, NewAccountMode::requireNew)
               .succeeded());
   transactor<Accounts>        asApp{app, Accounts::service};
   transactor<StagedTxService> staged{f.alice, StagedTxService::service};
   auto authOfApp = [&]
   { return f.t.from(f.other).to<Accounts>().getAuthOf(app).returnVal(); };
   auto leave = asApp.setAuthServ(AuthAny::service);

   SECTION("sent as the owned account: the owner key, not the active key")
   {
      CHECK(f.push(leave, f.active).failed(denied));
      CHECK(authOfApp() == AuthDelegate::service);
      CHECK(f.push(leave, f.owner).succeeded());
      CHECK(authOfApp() == AuthAny::service);
   }
   // (Issue 2666, the staged road: the check below fails at d0cc2ccd7c.
   // staged-tx asks auth-delg, which finds alice among the accepters;
   // auth-sig is not asked whether alice's acceptance is enough for this
   // action.)
   SECTION("staged by the owning account with the active key: not run")
   {
      f.t.startBlock();
      auto proposed = f.t.from(f.alice)
                          .with({f.active.pair()})
                          .to<StagedTxService>()
                          .propose(std::vector<Action>{leave}, true);
      // Staged, perhaps, but never executed
      CHECK(authOfApp() == AuthDelegate::service);
      if (proposed.succeeded() && authOfApp() == AuthDelegate::service)
      {
         // Accepting it again and asking for it to run change nothing.
         auto id   = proposed.returnVal();
         auto txid = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
         (void)f.push(staged.accept(id, txid), f.active);
         (void)f.push(staged.execute(id, txid), f.active);
         CHECK(authOfApp() == AuthDelegate::service);
      }
   }
   // An acceptance does not say which key gave it: the owner key stages
   // no control action of the owned account either. (It is sent as the
   // account with the owner key, the first section, or by auth-delg::actAs.)
   SECTION("staged by the owning account with the owner key: not run either")
   {
      f.t.startBlock();
      auto proposed = f.t.from(f.alice)
                          .with({f.owner.pair()})
                          .to<StagedTxService>()
                          .propose(std::vector<Action>{leave}, true);
      CHECK(proposed.succeeded());
      CHECK(authOfApp() == AuthDelegate::service);
   }
   SECTION("an ordinary action of the owned account, staged with the active key, runs")
   {
      REQUIRE(f.push(staged.propose(std::vector<Action>{f.nop(app)}, true), f.active).succeeded());
   }
}

// An account that is owned through auth-delg accepts a staged transaction
// itself (what it sends is its owner's: here alice's keys sign for it). Its
// acceptance is its owner's acceptance: it counts for the accounts that
// name it, for what alice's active key may do and for nothing else
// (gofractally/psibase#2666).
TEST_CASE("auth-sig: an acceptance by an account owned through auth-delg is its owner's")
{
   Fixture f;
   auto    app = AccountNumber{"ownedapp"};
   auto    sub = AccountNumber{"ownedsub"};
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(app, f.alice, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(sub, app, NewAccountMode::requireNew)
               .succeeded());
   transactor<Accounts>        asSub{sub, Accounts::service};
   // Sent as app, signed with a key of alice's
   auto propose = [&](Action action, const Key& key)
   {
      f.t.startBlock();
      return f.t.from(app)
          .with({key.pair()})
          .to<StagedTxService>()
          .propose(std::vector<Action>{std::move(action)}, true);
   };
   auto authOfSub = [&]
   { return f.t.from(f.other).to<Accounts>().getAuthOf(sub).returnVal(); };
   auto staged = [&](std::uint32_t id)
   { return f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).succeeded(); };

   SECTION("an ordinary action of an account it owns runs on its acceptance")
   {
      auto proposed = propose(f.nop(sub), f.active);
      REQUIRE(proposed.succeeded());
      // Run and gone
      CHECK(!staged(proposed.returnVal()));
   }
   SECTION("a control action of an account it owns does not")
   {
      for (const Key* key : {&f.active, &f.owner})
      {
         auto proposed = propose(asSub.setAuthServ(AuthAny::service), *key);
         CHECK(authOfSub() == AuthDelegate::service);
         if (proposed.succeeded())
            CHECK(staged(proposed.returnVal()));
      }
   }
}

// The sign-in page builds owner-key transactions itself: it has the query
// service pack an action's arguments from JSON. This is the JSON it writes.
// A response to a staged transaction counts only while the responder's
// authSequence is what it was when the response was given
// (gofractally/psibase#2671): a key that is replaced takes the acceptances
// it gave with it. Each case stages two ordinary actions, one of alice and
// one of bob; alice accepts with her active key; a key of hers is replaced;
// bob accepts. The transaction must not run on alice's old acceptance.
TEST_CASE("auth-sig: an acceptance of a staged transaction ends when a key of the account "
          "is replaced")
{
   Fixture       f;
   Key           bobOwner, bobActive, k1, k2;
   AccountNumber bob{"bobbobbob"};
   f.create(bob, bobOwner, bobActive);
   transactor<StagedTxService> asAlice{f.alice, StagedTxService::service};
   transactor<StagedTxService> asBob{bob, StagedTxService::service};
   transactor<AuthService>     bobs{bob, AuthService::service};

   f.t.startBlock();
   auto id = f.t.from(f.other)
                 .to<StagedTxService>()
                 .propose(std::vector<Action>{f.nop(f.alice), f.nop(bob)}, true)
                 .returnVal();
   auto txid   = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
   auto staged = [&]
   { return f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).succeeded(); };
   auto sequenceOf = [&](AccountNumber account)
   { return f.t.from(f.other).to<Accounts>().getAccount(account).returnVal()->authSequence; };

   REQUIRE(f.push(asAlice.accept(id, txid), f.active).succeeded());
   REQUIRE(staged());
   const auto before = sequenceOf(f.alice);
   // What alice signs with after the change, where that is another key
   const Key* aliceNow = &f.active;

   SECTION("the active key is replaced")
   {
      REQUIRE(f.push(f.as.setActive(k1.spec()), f.owner).succeeded());
      aliceNow = &k1;
   }
   SECTION("the owner key is changed and the recovery partner confirms")
   {
      REQUIRE(f.push(f.as.requestOwnerChange(k1.spec(), k2.spec()), f.owner).succeeded());
      REQUIRE(f.unsignedPush(f.byPartner.confirm(f.alice)).succeeded());
      aliceNow = &k2;
   }
   SECTION("the account is frozen and the recovery partner gives it new keys")
   {
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      REQUIRE(f.unsignedPush(f.byPartner.unfreezeWith(f.alice, k1.spec(), k2.spec())).succeeded());
      aliceNow = &k2;
   }
   SECTION("the account is frozen and the recovery partner takes a proposed recovery")
   {
      REQUIRE(f.push(f.as.freeze(), f.owner).succeeded());
      auto proposed = f.push(f.as.proposeRecovery(k1.spec(), k2.spec()), f.owner);
      REQUIRE(proposed.succeeded());
      auto request = f.status().recoveryRequests.back().id;
      REQUIRE(f.unsignedPush(f.byPartner.unfreeze(f.alice, request)).succeeded());
      aliceNow = &k2;
   }
   SECTION("the owner key is changed and the change takes effect by time")
   {
      REQUIRE(f.push(f.as.requestOwnerChange(k1.spec(), k2.spec()), f.owner).succeeded());
      // The acceptance ended with the request: the owner key decided the
      // change then, and no action runs when it takes effect.
      CHECK(sequenceOf(f.alice) > before);
      f.advance(day + 600);
      REQUIRE(f.status().state == AccountState::normal);
      REQUIRE(f.status().active.key == k2.pub);
      aliceNow = &k2;
   }
   CHECK(sequenceOf(f.alice) > before);

   // bob's acceptance is the last one missing, if alice's still counted.
   REQUIRE(f.push(asBob.accept(id, txid), bobActive).succeeded());
   const bool held = staged();
   CHECK(held);

   // An acceptance given after the change counts: with it the transaction
   // runs.
   if (held)
   {
      REQUIRE(f.push(asAlice.accept(id, txid), *aliceNow).succeeded());
      CHECK(!staged());
   }
}

// ---- Found reading 776fab923c as an attacker (PR 2694). By reading: the
// two cases below are compiled and NOT run. Each check marked RED is
// expected to fail at 776fab923c.

// The rule of gofractally/psibase#2671 through an owned account. What an
// account owned through auth-delg sends is signed with its OWNER's keys,
// and since #2666 its acceptance is its owner's acceptance
// (AuthDelegate.cpp, isAuthSys: the owner's service is asked for the
// owner alone). staged-tx keeps a response with the authSequence of the
// account that gave it, which a key change of its owner does not raise.
// So the acceptance outlives the key that gave it: alice replaces her
// active key, and what that key accepted as the owned account still runs.
TEST_CASE("auth-sig: an acceptance by an account owned through auth-delg ends when a key of "
          "its owner is replaced")
{
   Fixture       f;
   Key           bobOwner, bobActive, k1;
   AccountNumber bob{"bobbobbob"};
   auto          app = AccountNumber{"ownedapp"};
   auto          sub = AccountNumber{"ownedsub"};
   f.create(bob, bobOwner, bobActive);
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(app, f.alice, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(sub, app, NewAccountMode::requireNew)
               .succeeded());
   transactor<StagedTxService> asApp{app, StagedTxService::service};
   transactor<StagedTxService> asBob{bob, StagedTxService::service};

   // Two ordinary actions are staged: `carried`, which app's acceptance
   // carries, and one of bob's. app accepts, signed with alice's active
   // key; alice replaces that key; bob accepts.
   auto heldAfterTheKeyIsReplaced = [&](Action carried)
   {
      f.t.startBlock();
      auto id     = f.t.from(f.other)
                        .to<StagedTxService>()
                        .propose(std::vector<Action>{std::move(carried), f.nop(bob)}, true)
                        .returnVal();
      auto txid   = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
      auto staged = [&]
      { return f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).succeeded(); };

      REQUIRE(f.push(asApp.accept(id, txid), f.active).succeeded());
      REQUIRE(staged());
      REQUIRE(f.push(f.as.setActive(k1.spec()), f.owner).succeeded());
      // bob's acceptance is the last one missing, if app's still counted.
      REQUIRE(f.push(asBob.accept(id, txid), bobActive).succeeded());
      return staged();
   };

   // (New with #2666's fix: at d0cc2ccd7c an owned account's acceptance
   // carried no action of its own.)
   SECTION("for an action of its own")
   {
      CHECK(heldAfterTheKeyIsReplaced(f.nop(app)));  // RED
   }
   // (Older than the fix: expected to fail at d0cc2ccd7c too.)
   SECTION("for an action of an account it owns")
   {
      CHECK(heldAfterTheKeyIsReplaced(f.nop(sub)));  // RED
   }
}

// The same through a chain of owners: sub is owned by app, app by alice.
// What sub sends is signed with alice's keys, two owners up.
TEST_CASE("auth-sig: an acceptance by an account owned through a chain of owners ends when a "
          "key at the end of the chain is replaced")
{
   Fixture       f;
   Key           bobOwner, bobActive, k1;
   AccountNumber bob{"bobbobbob"};
   auto          app = AccountNumber{"ownedapp"};
   auto          sub = AccountNumber{"ownedsub"};
   f.create(bob, bobOwner, bobActive);
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(app, f.alice, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(sub, app, NewAccountMode::requireNew)
               .succeeded());
   transactor<StagedTxService> asSub{sub, StagedTxService::service};
   transactor<StagedTxService> asBob{bob, StagedTxService::service};

   f.t.startBlock();
   auto id = f.t.from(f.other)
                 .to<StagedTxService>()
                 .propose(std::vector<Action>{f.nop(sub), f.nop(bob)}, true)
                 .returnVal();
   auto txid   = f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).returnVal().txid;
   auto staged = [&]
   { return f.t.from(f.other).to<StagedTxService>().get_staged_tx(id).succeeded(); };

   REQUIRE(f.push(asSub.accept(id, txid), f.active).succeeded());
   REQUIRE(staged());
   SECTION("the key is replaced: the acceptance is gone")
   {
      REQUIRE(f.push(f.as.setActive(k1.spec()), f.owner).succeeded());
      REQUIRE(f.push(asBob.accept(id, txid), bobActive).succeeded());
      CHECK(staged());
      // Given again with the new key, it counts.
      REQUIRE(f.push(asSub.accept(id, txid), k1).succeeded());
      CHECK(!staged());
   }
   SECTION("no key is replaced: it counts")
   {
      REQUIRE(f.push(asBob.accept(id, txid), bobActive).succeeded());
      CHECK(!staged());
   }
}

// auth-delg::setOwner hands an owned account to another owner: it changes
// who controls the account as accounts::setAuthServ does, and is on
// neither list of control actions (auth-sig's isControlAction, auth-multi's
// is_control). PR 2694 names it as seen and not changed. It is an open
// road today: the owner's ACTIVE key gives the account away, in one
// action sent as the account, or staged.
TEST_CASE("auth-sig: the active key cannot give away an account it owns through auth-delg")
{
   Fixture f;
   auto    app = AccountNumber{"ownedapp"};
   REQUIRE(f.t.from(f.other)
               .to<AuthDelegate>()
               .newAccount(app, f.alice, NewAccountMode::requireNew)
               .succeeded());
   transactor<AuthDelegate> asApp{app, AuthDelegate::service};
   auto ownerOfApp = [&] { return f.t.from(f.other).to<AuthDelegate>().getOwner(app).returnVal(); };
   auto give       = asApp.setOwner(f.other);

   SECTION("sent as the owned account")
   {
      CHECK(f.push(give, f.active).failed(denied));  // RED
      CHECK(ownerOfApp() == f.alice);                // RED
   }
   SECTION("staged by the owning account with the active key")
   {
      f.t.startBlock();
      (void)f.t.from(f.alice)
          .with({f.active.pair()})
          .to<StagedTxService>()
          .propose(std::vector<Action>{give}, true);
      CHECK(ownerOfApp() == f.alice);  // RED
   }
}

// (The same rule for the keys of an account that auth-sig holds but that
// does not use it: nothing is counted for it and nothing aborts.)
TEST_CASE("auth-sig: setting the keys of an account that does not use the service changes no "
          "sequence")
{
   Fixture f;
   Key     k1, k2;
   transactor<AuthService> asOther{f.other, AuthService::service};
   auto before =
       f.t.from(f.other).to<Accounts>().getAccount(f.other).returnVal()->authSequence;
   REQUIRE(f.unsignedPush(asOther.setKeys(k1.spec(), k2.spec())).succeeded());
   CHECK(f.t.from(f.other).to<Accounts>().getAccount(f.other).returnVal()->authSequence ==
         before);
}

TEST_CASE("auth-sig: packing the control actions from JSON")
{
   Fixture f;
   Key     a, b;
   struct RawJson
   {
      std::string       text;
      std::string       contentType() const { return "application/json"; }
      std::vector<char> body() const { return {text.begin(), text.end()}; }
   };
   auto pack = [&](const std::string& method, const std::string& json)
   {
      INFO(method << " " << json);
      auto reply = f.t.http(AuthService::service)
                       .header("Origin", "https://supervisor.psibase.io")
                       .post<HttpReply>("/pack_action/" + method, RawJson{json});
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == "application/octet-stream");
      // The supervisor's page may read it.
      bool allowed = false;
      for (auto& h : reply.headers)
         if (h.matches("access-control-allow-origin"))
            allowed = h.value == "*" || h.value == "https://supervisor.psibase.io";
      CHECK(allowed);
      return reply.body;
   };
   // A key is its PEM text, as everywhere in JSON; a JSON string holds it
   // with its line feeds escaped.
   auto pem = [](const Key& key)
   {
      std::string text = AuthSig::SubjectPublicKeyInfoText::text(key.pub);
      std::string out  = "\"";
      for (char c : text)
         out += c == '\n' ? std::string{"\\n"} : std::string{c};
      return out + "\"";
   };
   auto verifier = verifierFor(a.pub.data)->str();

   // A KeySpec is {"key": PEM, "seq": number or decimal string, "verifier": name or null,
   // or left out}.
   // The packed values hold freshly generated keys. The comparisons are wrapped in
   // parentheses so a result is reported as true or false: writing out the two byte
   // vectors has thrown std::length_error for some key bytes (#2299).
   auto expected = psio::to_pssz(std::tuple{KeySpec{a.pub, 9, {}}});
   CHECK((pack("setActive", "{\"active\":{\"key\":" + pem(a) + ",\"seq\":9}}") == expected));
   CHECK((pack("setActive", "{\"active\":{\"key\":" + pem(a) + ",\"seq\":\"9\"}}") == expected));
   CHECK((pack("setActive",
              "{\"active\":{\"key\":" + pem(a) + ",\"seq\":9,\"verifier\":null}}") == expected));
   CHECK((pack("setActive", "{\"active\":{\"key\":" + pem(a) +
                               ",\"seq\":\"18446744073709551615\",\"verifier\":\"" + verifier +
                               "\"}}") ==
         psio::to_pssz(std::tuple{KeySpec{a.pub, 18446744073709551615ull, AccountNumber{verifier}}})));

   auto both = "{\"owner\":{\"key\":" + pem(a) + ",\"seq\":1},\"active\":{\"key\":" + pem(b) +
               ",\"seq\":2}}";
   auto bothPacked = psio::to_pssz(std::tuple{KeySpec{a.pub, 1, {}}, KeySpec{b.pub, 2, {}}});
   CHECK((pack("requestOwnerChange", both) == bothPacked));
   CHECK((pack("proposeRecovery", both) == bothPacked));

   CHECK(pack("requestPartnerChange", "{\"partner\":\"somebody\"}") ==
         psio::to_pssz(std::tuple{std::optional{AccountNumber{"somebody"}}}));
   CHECK(pack("requestPartnerChange", "{\"partner\":null}") ==
         psio::to_pssz(std::tuple{std::optional<AccountNumber>{}}));
   CHECK(pack("requestPartnerChange", "{}") ==
         psio::to_pssz(std::tuple{std::optional<AccountNumber>{}}));

   CHECK(pack("requestDelays", "{\"pauseSeconds\":172800,\"freezeSeconds\":1209600}") ==
         psio::to_pssz(std::tuple{std::uint32_t{172800}, std::uint32_t{1209600}}));

   CHECK(pack("pause", "{}") == psio::to_pssz(std::tuple{}));
   CHECK(pack("freeze", "{}") == psio::to_pssz(std::tuple{}));

   // What is packed is what the action takes: a transaction built from it works.
   Action act{.sender  = f.alice,
              .service = AuthService::service,
              .method  = MethodNumber{"setActive"},
              .rawData = pack("setActive", "{\"active\":{\"key\":" + pem(a) + ",\"seq\":9}}")};
   REQUIRE(f.push(act, f.owner).succeeded());
   CHECK(f.status().active.key == a.pub);
   CHECK(f.status().active.seq == 9);
}
