#include <algorithm>
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/StagedTx.hpp>
#include <services/user/Nft.hpp>

using namespace SystemService;
using namespace UserService;
using namespace psibase;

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
}  // namespace

// Tx can be staged on behalf of an account using auth-delegate
// Tx is executed once the owner accepts it
// Tx is deleted without execution if owner rejects it
SCENARIO("AuthDelegate")
{
   GIVEN("Regular chain")
   {
      DefaultTestChain t;

      auto alice   = t.from(t.addAccount("alice"_a));
      auto bob     = t.from(t.addAccount("bob"_a));
      auto charlie = t.from(t.addAccount("charlie"_a));
      auto dana    = t.from(t.addAccount("dana"_a));

      REQUIRE(alice.to<AuthDelegate>().setOwner("bob"_a).succeeded());
      REQUIRE(alice.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());

      t.setAuth<AuthSig::AuthSig>(dana.id, pub);
      auto keys = KeyList{{pub, priv}};

      auto mintAction = Action{.sender  = alice.id,
                               .service = Nft::service,
                               .method  = "mint"_m,
                               .rawData = psio::to_pssz(std::tuple())

      };
      auto proposed   = std::vector<Action>{mintAction};

      // The nft service lists an account's NFTs for that account alone. A
      // test reads the service's table itself, by its index by owner.
      auto aliceNfts = [&]()
      {
         auto acc = "alice"_a;
         std::size_t count = 0;
         for ([[maybe_unused]] auto nft :
              Nft::Tables{Nft::service}.open<NftTable>().getIndex<1>().subindex(acc))
            ++count;
         return count;
      };

      THEN("Alice has not minted any NFTs")
      {
         CHECK(aliceNfts() == 0);
      }
      THEN("Bob can stage a tx for alice, which auto-executes")
      {
         auto propose = bob.to<StagedTxService>().propose(proposed, true);
         REQUIRE(propose.succeeded());
         REQUIRE(aliceNfts() == 1);
      }
      WHEN("Bob uses auth-sig")
      {
         t.setAuth<AuthSig::AuthSig>(bob.id, pub);

         THEN("Charlie can stage a tx for alice, which does not auto-execute")
         {
            auto propose = charlie.to<StagedTxService>().propose(proposed, true);
            REQUIRE(propose.succeeded());
            REQUIRE(aliceNfts() == 0);
         }
         WHEN("Charlie stages a tx for alice")
         {
            auto id   = charlie.to<StagedTxService>().propose(proposed, true).returnVal();
            auto txid = charlie.to<StagedTxService>().get_staged_tx(id).returnVal().txid;

            THEN("Bob can accept it, executing it")
            {
               auto accept = bob.with(keys).to<StagedTxService>().accept(id, txid);
               REQUIRE(accept.succeeded());
               REQUIRE(aliceNfts() == 1);
            }
            THEN("Bob can reject it, deleting it")
            {
               auto reject = bob.with(keys).to<StagedTxService>().reject(id, txid);
               REQUIRE(reject.succeeded());
               REQUIRE(aliceNfts() == 0);
               REQUIRE(bob.with(keys).to<StagedTxService>().get_staged_tx(id).failed(
                   "Unknown staged tx"));
            }
         }
      }
      AND_WHEN("Bob delegates account to dana")
      {
         REQUIRE(bob.to<AuthDelegate>().setOwner("dana"_a).succeeded());
         REQUIRE(bob.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());

         THEN("Charlie can stage a tx for alice, which does not auto-execute")
         {
            auto propose = charlie.to<StagedTxService>().propose(proposed, true);
            REQUIRE(propose.succeeded());
            REQUIRE(aliceNfts() == 0);
         }
         WHEN("Charlie stages a tx for alice")
         {
            auto id   = charlie.to<StagedTxService>().propose(proposed, true).returnVal();
            auto txid = charlie.to<StagedTxService>().get_staged_tx(id).returnVal().txid;

            THEN("Dana can accept it, executing it")
            {
               auto accept = dana.with(keys).to<StagedTxService>().accept(id, txid);
               REQUIRE(accept.succeeded());
               REQUIRE(aliceNfts() == 1);
            }
            THEN("Dana can reject it, deleting it")
            {
               auto reject = dana.with(keys).to<StagedTxService>().reject(id, txid);
               REQUIRE(reject.succeeded());
               REQUIRE(aliceNfts() == 0);
               REQUIRE(dana.with(keys).to<StagedTxService>().get_staged_tx(id).failed(
                   "Unknown staged tx"));
            }
         }
      }
   }
}

namespace
{
   auto otherPub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEM3slPkmtyksK3oqx2FX8gdIzTGjV\n"
       "rRo8o1cU24xxx8qven95ahpWwKSHvbtQlA54P6pY9Ixm7s+bDnniGPw1iQ==\n"
       "-----END PUBLIC KEY-----\n");
   auto otherPriv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgEbcmTuUFGjyAn0zd\n"
       "7VKhIDZpswsI3m/5bMV+XoBQNTGhRANCAAQzeyU+Sa3KSwreirHYVfyB0jNMaNWt\n"
       "GjyjVxTbjHHHyq96f3lqGlbApIe9u1CUDng/qlj0jGbuz5sOeeIY/DWJ\n"
       "-----END PRIVATE KEY-----\n");

   // A key made for this test only (mallory's).
   auto thirdPub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEXiF6gpcC9JnTSZY5dSbcEyi34rRt\n"
       "Hs2y2SCbgyWTQsscPw7ejykWZFdzDDTqaKl+5/O/hq+5tOldGvc3I1cfnw==\n"
       "-----END PUBLIC KEY-----\n");
   auto thirdPriv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgQMy8aWGkZ459NYx8\n"
       "Htq7ya6mS7rRZgCCXZ8N91aHlG6hRANCAAReIXqClwL0mdNJljl1JtwTKLfitG0e\n"
       "zbLZIJuDJZNCyxw/Dt6PKRZkV3MMNOpoqX7n87+Gr7m06V0a9zcjVx+f\n"
       "-----END PRIVATE KEY-----\n");

   std::size_t nftsOf(AccountNumber account)
   {
      std::size_t count = 0;
      for ([[maybe_unused]] auto nft :
           Nft::Tables{Nft::service}.open<NftTable>().getIndex<1>().subindex(account))
         ++count;
      return count;
   }

   Action mintAs(AccountNumber sender)
   {
      return Action{.sender  = sender,
                    .service = Nft::service,
                    .method  = "mint"_m,
                    .rawData = psio::to_pssz(std::tuple())};
   }

   // accounts::setAuthServ(auth-any) sent as `sender`: for an owner under
   // auth-sig, an action that only its OWNER key authorizes.
   Action leaveAs(AccountNumber sender)
   {
      return Action{.sender  = sender,
                    .service = Accounts::service,
                    .method  = "setAuthServ"_m,
                    .rawData = psio::to_pssz(std::tuple(AuthAny::service))};
   }

   Action actAsAction(AccountNumber sender, AccountNumber account, std::vector<Action> actions)
   {
      return Action{.sender  = sender,
                    .service = AuthDelegate::service,
                    .method  = "actAs"_m,
                    .rawData = psio::to_pssz(std::tuple(account, std::move(actions)))};
   }
}  // namespace

// alice is a person under auth-sig with an owner key (`pub`) and another
// sign-in key (`otherPub`). She owns shop; shop owns kiosk. mallory owns
// nothing.
//
// The faults these are there to catch are named at each.
// A ring of owners of any length is refused where it would close: an
// account in a ring answers to nobody, and whoever asks who stands behind
// it would ask without end (gofractally/psibase#2666).
TEST_CASE("auth-delg: an ownership ring of any length is refused")
{
   DefaultTestChain t;
   auto             a = t.from(t.addAccount("ringa"_a));
   auto             b = t.from(t.addAccount("ringb"_a));
   auto             c = t.from(t.addAccount("ringc"_a));
   auto             d = t.from(t.addAccount("ringd"_a));

   CHECK(a.to<AuthDelegate>().setOwner("ringa"_a).failed("circular ownership"));
   REQUIRE(a.to<AuthDelegate>().setOwner("ringb"_a).succeeded());
   CHECK(b.to<AuthDelegate>().setOwner("ringa"_a).failed("circular ownership"));
   REQUIRE(b.to<AuthDelegate>().setOwner("ringc"_a).succeeded());
   CHECK(c.to<AuthDelegate>().setOwner("ringa"_a).failed("circular ownership"));
   REQUIRE(c.to<AuthDelegate>().setOwner("ringd"_a).succeeded());
   CHECK(d.to<AuthDelegate>().setOwner("ringa"_a).failed("circular ownership"));
   CHECK(d.to<AuthDelegate>().setOwner("ringb"_a).failed("circular ownership"));
   CHECK(!t.from("ringa"_a).to<AuthDelegate>().getOwner("ringd"_a).returnVal());
   // A chain that does not close is as before.
   t.addAccount("ringe"_a);
   CHECK(d.to<AuthDelegate>().setOwner("ringe"_a).succeeded());
}

// setOwner does not ask that the owner exists: an account may name an
// owner that is created afterwards. Creating that name as an account the
// first one owns would close a ring.
TEST_CASE("auth-delg: a new account does not close an ownership ring")
{
   DefaultTestChain t;
   auto             a = t.from(t.addAccount("ringa"_a));
   REQUIRE(a.to<AuthDelegate>().setOwner("ringlater"_a).succeeded());
   CHECK(a.to<AuthDelegate>()
             .newAccount("ringlater"_a, "ringa"_a, NewAccountMode::requireNew)
             .failed("circular ownership"));
   CHECK(!t.from("ringa"_a).to<Accounts>().exists("ringlater"_a).returnVal());
}

// A NUMBERED NAME OF `auth-delg` IS NOT MADE THERE. Accounts holds a
// numbered name to one rule: who asks for it is the name's base, or the
// base approved the name before in the same transaction. auth-delg makes
// an account by asking Accounts as itself, so for a numbered name of ITS
// OWN the first half of that rule would hold for whoever asked.
// WHAT DIFFERS FROM auth-sig AND auth-any: the accounts of a package are
// made THROUGH auth-delg (every install asks it for each account of the
// package, in the mode that takes an account that is there), and this
// service's own query service is `auth-delg+1`. So a numbered name of its
// own THAT IS AN ACCOUNT is met as any account that exists. What is
// refused is MAKING one, in the words Accounts has for a numbered name:
// for anybody, and also where the base approved the name before (this
// service cannot see an approval).
// FAULT: any account has auth-delg make a numbered name of `auth-delg`
// that is no account yet, with an owner of the asker's choice.
TEST_CASE("auth-delg: no numbered name of its own is made")
{
   DefaultTestChain t;
   auto             alice   = t.from(t.addAccount("alice"_a));
   auto             bob     = t.from(t.addAccount("bob"_a));
   const char*      words   = "Subaccounts can only be created by the primary account";
   auto             ownerOf = [&](AccountNumber account)
   { return bob.to<AuthDelegate>().getOwner(account).returnVal(); };

   // THE FAULT: one that is no account is made for nobody, in no mode
   for (int sub : {2, 3, 255})
   {
      const AccountNumber name{AuthDelegate::service, static_cast<AccountNumber::Subaccount>(sub)};
      REQUIRE(name.base() == AuthDelegate::service);
      REQUIRE(name.subaccount() == sub);
      REQUIRE(!bob.to<Accounts>().exists(name).returnVal());
      for (auto mode : {NewAccountMode::requireNew, NewAccountMode::matchExisting,
                        NewAccountMode::keepExisting})
      {
         CHECK(alice.to<AuthDelegate>().newAccount(name, alice.id, mode).failed(words));
         CHECK(bob.to<AuthDelegate>().newAccount(name, alice.id, mode).failed(words));
      }
      CHECK(!bob.to<Accounts>().exists(name).returnVal());
      CHECK(!ownerOf(name));
   }

   // ONE THAT IS AN ACCOUNT (the query service, made with the chain) is
   // met as any account that exists: what an install asks again each time
   // this service's package is installed. Nothing is made, and its owner
   // stays who it was.
   const AccountNumber there{AuthDelegate::service, AccountNumber::Subaccount{1}};
   REQUIRE(bob.to<Accounts>().exists(there).returnVal());
   const auto owner = ownerOf(there);
   REQUIRE(owner.has_value());
   CHECK(alice.to<AuthDelegate>()
             .newAccount(there, *owner, NewAccountMode::matchExisting)
             .returnVal() == false);
   CHECK(alice.to<AuthDelegate>()
             .newAccount(there, alice.id, NewAccountMode::keepExisting)
             .returnVal() == false);
   CHECK(alice.to<AuthDelegate>()
             .newAccount(there, alice.id, NewAccountMode::requireNew)
             .failed("account already exists"));
   CHECK(ownerOf(there) == owner);

   // A numbered name of ANOTHER account that nobody approved: refused by
   // Accounts in the same words, whoever asks, the base itself included
   // (who asks Accounts here is auth-delg, not the base).
   const AccountNumber ofAlice{alice.id, AccountNumber::Subaccount{1}};
   CHECK(bob.to<AuthDelegate>()
             .newAccount(ofAlice, bob.id, NewAccountMode::requireNew)
             .failed(words));
   CHECK(alice.to<AuthDelegate>()
             .newAccount(ofAlice, alice.id, NewAccountMode::requireNew)
             .failed(words));
   CHECK(!bob.to<Accounts>().exists(ofAlice).returnVal());
   CHECK(!ownerOf(ofAlice));

   // (and a name that is no numbered name is made as before)
   REQUIRE(alice.to<AuthDelegate>()
               .newAccount("ownedone"_a, alice.id, NewAccountMode::requireNew)
               .succeeded());
   CHECK(ownerOf("ownedone"_a) == std::optional{alice.id});
}

SCENARIO("An owner acts as an account it owns")
{
   DefaultTestChain t;
   using AuthSig::KeySpec;

   auto ownerKey  = KeyList{{pub, priv}};
   auto signInKey = KeyList{{otherPub, otherPriv}};

   auto alice   = t.addAccount("alice"_a);
   auto mallory = t.addAccount("mallory"_a);
   REQUIRE(t.from(alice)
               .to<AuthSig::AuthSig>()
               .setKeys(KeySpec::of(pub), KeySpec::of(otherPub))
               .succeeded());
   REQUIRE(t.from(alice).to<Accounts>().setAuthServ(AuthSig::AuthSig::service).succeeded());
   // mallory is a person with a key of her own.
   auto malloryKey = KeyList{{thirdPub, thirdPriv}};
   t.setAuth<AuthSig::AuthSig>(mallory, thirdPub);

   auto asAlice   = t.from(alice).with(signInKey);
   auto asOwner   = t.from(alice).with(ownerKey);
   auto asMallory = t.from(mallory).with(malloryKey);

   auto shop  = "shop0000"_a;
   auto kiosk = "kiosk000"_a;
   // One transaction, by the owner herself, makes an account she owns.
   REQUIRE(asAlice.to<AuthDelegate>()
               .newAccount(shop, alice, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(asAlice.to<AuthDelegate>()
               .newAccount(kiosk, shop, NewAccountMode::requireNew)
               .succeeded());
   REQUIRE(asAlice.to<Accounts>().getAuthOf(shop).returnVal() == AuthDelegate::service);

   // FAULT: a transaction sent as an owned account passes without its
   // owner's key, or is refused with it.
   THEN("The owner's key signs a transaction sent as the owned account; another key does not")
   {
      REQUIRE(t.from(shop).with(signInKey).to<Nft>().mint(std::optional<NID>{}).succeeded());
      CHECK(nftsOf(shop) == 1);
      // Unsigned, and signed by somebody who does not own it.
      REQUIRE(t.from(shop).to<Nft>().mint(std::optional<NID>{}).failed(""));
      REQUIRE(t.from(shop).with(malloryKey).to<Nft>().mint(std::optional<NID>{}).failed(""));
      CHECK(nftsOf(shop) == 1);
   }

   // FAULT: actAs does not run the actions as the account, or lets
   // somebody who is not the owner run them.
   THEN("actAs runs the owner's actions as the account, and refuses anybody else in words")
   {
      REQUIRE(asAlice.to<AuthDelegate>().actAs(shop, std::vector<Action>{mintAs(shop)}).succeeded());
      CHECK(nftsOf(shop) == 1);
      CHECK(nftsOf(alice) == 0);
      REQUIRE(asMallory.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{mintAs(shop)})
                  .failed("shop0000 is owned by alice"));
      REQUIRE(asMallory.to<AuthDelegate>()
                  .actAs(mallory, std::vector<Action>{mintAs(mallory)})
                  .failed("account does not have an owning account"));
      // An action of somebody else's is not carried along.
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{mintAs(shop), mintAs(mallory)})
                  .failed("every action must be sent as shop0000"));
      REQUIRE(asAlice.to<AuthDelegate>().actAs(shop, std::vector<Action>{}).failed("nothing to send"));
      CHECK(nftsOf(shop) == 1);
      CHECK(nftsOf(mallory) == 0);
   }

   // FAULT: the owner's SIGN-IN key does through actAs what, in a
   // transaction sent as the owned account, only the owner's OWNER key
   // does (here: move the owned account to another auth service).
   THEN("The sign-in key reaches through actAs what it reaches without it, and no more")
   {
      // Without actAs: refused with the sign-in key.
      REQUIRE(t.from(shop).with(signInKey).to<Accounts>().setAuthServ(AuthAny::service).failed(""));
      // Through actAs: refused the same, in words.
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{leaveAs(shop)})
                  .failed("the owner's authorization does not cover accounts::setauthserv"));
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{mintAs(shop), leaveAs(shop)})
                  .failed("the owner's authorization does not cover accounts::setauthserv"));
      CHECK(nftsOf(shop) == 0);
      CHECK(asAlice.to<Accounts>().getAuthOf(shop).returnVal() == AuthDelegate::service);
      // With the owner key it is done, and then the account is no longer
      // an owned one: its former owner acts as it no more.
      REQUIRE(asOwner.to<AuthDelegate>().actAs(shop, std::vector<Action>{leaveAs(shop)}).succeeded());
      CHECK(asAlice.to<Accounts>().getAuthOf(shop).returnVal() == AuthAny::service);
      REQUIRE(asOwner.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{mintAs(shop)})
                  .failed("shop0000 is no longer an owned account"));
      CHECK(asAlice.to<AuthDelegate>().mayAct(shop, alice).returnVal() == 0);
   }

   // FAULT: two deep (alice > shop > kiosk), the inner actAs is refused
   // though the person owns the way; or the sign-in key reaches there
   // what needs the owner key.
   THEN("An account owned by an owned account is acted as through both")
   {
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{actAsAction(shop, kiosk, std::vector<Action>{mintAs(kiosk)})})
                  .succeeded());
      CHECK(nftsOf(kiosk) == 1);
      CHECK(nftsOf(shop) == 0);
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{actAsAction(shop, kiosk, std::vector<Action>{leaveAs(kiosk)})})
                  .failed("the owner's authorization does not cover accounts::setauthserv"));
      CHECK(asAlice.to<Accounts>().getAuthOf(kiosk).returnVal() == AuthDelegate::service);
      // alice does not own kiosk herself: only through shop.
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(kiosk, std::vector<Action>{mintAs(kiosk)})
                  .failed("kiosk000 is owned by shop0000"));
      REQUIRE(asMallory.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{actAsAction(shop, kiosk, std::vector<Action>{mintAs(kiosk)})})
                  .failed("shop0000 is owned by alice"));
      REQUIRE(asOwner.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{actAsAction(shop, kiosk, std::vector<Action>{leaveAs(kiosk)})})
                  .succeeded());
      CHECK(asAlice.to<Accounts>().getAuthOf(kiosk).returnVal() == AuthAny::service);
      CHECK(nftsOf(kiosk) == 1);
   }

   // FAULT: actAs takes more actions than the supervisor carries in one
   // send (16), or fewer.
   THEN("actAs holds sixteen actions and not seventeen")
   {
      std::vector<Action> sixteen(AuthDelegate::maxActAsActions, mintAs(shop));
      auto                seventeen = sixteen;
      seventeen.push_back(mintAs(shop));
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, seventeen)
                  .failed("too many actions (at most 16)"));
      CHECK(nftsOf(shop) == 0);
      REQUIRE(asAlice.to<AuthDelegate>().actAs(shop, sixteen).succeeded());
      CHECK(nftsOf(shop) == 16);
   }

   // FAULT: mayAct says a person may act as an account that is not
   // theirs; ownedBy names an account of another owner, leaves one out,
   // or does not keep to `from` and `most`.
   THEN("mayAct and ownedBy say who owns what")
   {
      auto ask = asMallory.to<AuthDelegate>();
      CHECK(ask.mayAct(shop, alice).returnVal() == 3);
      CHECK(ask.mayAct(shop, mallory).returnVal() == 0);
      CHECK(ask.mayAct(kiosk, alice).returnVal() == 0);
      CHECK(ask.mayAct(kiosk, shop).returnVal() == 3);
      CHECK(ask.mayAct(alice, alice).returnVal() == 0);

      REQUIRE(asAlice.to<AuthDelegate>()
                  .newAccount("anne0000"_a, alice, NewAccountMode::requireNew)
                  .succeeded());
      REQUIRE(asAlice.to<AuthDelegate>()
                  .newAccount("zoe00000"_a, alice, NewAccountMode::requireNew)
                  .succeeded());
      using Names = std::vector<AccountNumber>;
      // All three, each once, in the order of the service's index.
      auto all    = ask.ownedBy(alice, AccountNumber{}, 64).returnVal();
      auto sorted = all;
      std::ranges::sort(sorted);
      auto expected = Names{"anne0000"_a, shop, "zoe00000"_a};
      std::ranges::sort(expected);
      REQUIRE(sorted == expected);
      CHECK(ask.ownedBy(alice, AccountNumber{}, 2).returnVal() == Names{all[0], all[1]});
      CHECK(ask.ownedBy(alice, all[1], 64).returnVal() == Names{all[1], all[2]});
      CHECK(ask.ownedBy(alice, AccountNumber{}, 0).returnVal() == Names{});
      CHECK(ask.ownedBy(shop, AccountNumber{}, 64).returnVal() == Names{kiosk});
      CHECK(ask.ownedBy(mallory, AccountNumber{}, 64).returnVal() == Names{});
   }
}

// THE GATEWAY CHECK THROUGH AN OWNED ACCOUNT. An account of auth-delg is
// sent as by whoever its owner's auth service lets through. auth-delg
// passes on, unchanged, both facts a node's gateway adds to the question:
// the flag (`AuthInterface::gatewayFlag`) and whose sign-in the request
// carries (`signedIn`). The owner here is of auth-any with host data: left
// to the node that hosts it, and at a gateway its own sign-in's alone. So
// at a gateway the owned account is sent as under the OWNER's sign-in and
// no other: not with none, not under another account's, and not under the
// owned account's own (the owner decides, and the owner is not signed in).
// In a block the answer is the yes it was.
//
// The service is asked directly: no road sets the flag yet.
// FAULT: the sign-in is not passed on, so the owner's service hears "a
// gateway, and nobody signed in", and the owner cannot send as the account
// through any node.
// FAULT: the flag is not passed on (flags 0), so the owner's service
// answers as in a block, and anybody sends as the account through a node.
TEST_CASE("auth-delg: at a gateway an owned account is its owner's sign-in's")
{
   DefaultTestChain t;
   auto             owner   = t.from(t.addAccount("owner"_a));
   auto             owned   = t.from(t.addAccount("owned"_a));
   auto             kiosk   = t.from(t.addAccount("kiosk"_a));
   auto             other   = t.from(t.addAccount("other"_a));
   const auto       gateway = AuthInterface::gatewayFlag;
   const auto       first   = AuthInterface::firstAuthFlag;
   const auto       none    = std::optional<AccountNumber>{};

   // owned is owner's, and kiosk is owned's: two steps to the owner.
   // BOTH LINES OF EACH: addAccount makes an account of auth-any, and
   // setOwner writes who its owner is and no more. It is an owned account
   // once auth-delg is its auth service; until then its own service
   // answers for it. Without setAuthServ here, the question about kiosk
   // went to auth-any about owned, which has no host data: yes to anybody,
   // and nothing was asked about owner (one step and an open account).
   REQUIRE(owned.to<AuthDelegate>().setOwner(owner.id).succeeded());
   REQUIRE(owned.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   REQUIRE(kiosk.to<AuthDelegate>().setOwner(owned.id).succeeded());
   REQUIRE(kiosk.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   REQUIRE(other.to<Accounts>().getAuthOf(owned.id).returnVal() == AuthDelegate::service);

   auto asked =
       [&](std::uint32_t flags, AccountNumber sender, std::optional<AccountNumber> signedIn)
   {
      return other.to<AuthDelegate>()
          .checkAuthSys(flags, sender, ServiceMethod{}, std::vector<Claim>{}, signedIn)
          .returnVal();
   };

   // The owner has no host data: open, and so is what it owns
   for (auto account : {owned.id, kiosk.id})
   {
      CHECK(asked(0, account, none));
      CHECK(asked(gateway, account, none));
      CHECK(asked(gateway, account, other.id));
   }

   REQUIRE(owner.to<AuthAny>().setHost(std::vector<char>{'k'}).succeeded());

   for (auto account : {owned.id, kiosk.id})
   {
      INFO("asked about " << account.str());
      // In a block (no flag): yes, whoever is signed in
      CHECK(asked(0, account, none));
      CHECK(asked(first, account, none));
      CHECK(asked(0, account, other.id));
      // At a gateway: the owner's sign-in, and no other
      CHECK(asked(gateway, account, owner.id));
      CHECK(asked(gateway | first, account, owner.id));
      CHECK(!asked(gateway, account, none));
      CHECK(!asked(gateway | first, account, none));
      CHECK(!asked(gateway, account, other.id));
      CHECK(!asked(gateway, account, account));
   }
   // ... nor the one that stands between
   CHECK(!asked(gateway, kiosk.id, owned.id));
}
