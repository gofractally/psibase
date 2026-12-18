#include <algorithm>
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <psibase/uiEventsSeen.hpp>
#include <services/system/AccountsUi.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthDelegateUi.hpp>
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
      REQUIRE(alice.to<Accounts>().setManager(AuthDelegate::service).succeeded());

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
         REQUIRE(bob.to<Accounts>().setManager(AuthDelegate::service).succeeded());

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

   // accounts::setManager(auth-any) sent as `sender`: for an owner under
   // auth-sig, an action that only its OWNER key authorizes.
   Action leaveAs(AccountNumber sender)
   {
      return Action{.sender  = sender,
                    .service = Accounts::service,
                    .method  = "setManager"_m,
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
   REQUIRE(t.from(alice).to<Accounts>().setManager(AuthSig::AuthSig::service).succeeded());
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
      REQUIRE(t.from(shop).with(signInKey).to<Accounts>().setManager(AuthAny::service).failed(""));
      // Through actAs: refused the same, in words.
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{leaveAs(shop)})
                  .failed("the owner's authorization does not cover accounts::setmanager"));
      REQUIRE(asAlice.to<AuthDelegate>()
                  .actAs(shop, std::vector<Action>{mintAs(shop), leaveAs(shop)})
                  .failed("the owner's authorization does not cover accounts::setmanager"));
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
                  .failed("the owner's authorization does not cover accounts::setmanager"));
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

// The UI events of auth-delg and the list form of its `owner` query
// (gofractally/psibase#2593).
namespace
{
   using Events = std::vector<SeenUiEvent>;
   using OwnerSet = AuthDelegateUi::OwnerSet;
}  // namespace

// The same vector as rust/psibase/tests/account_ui_events.rs: the Rust
// service emits these bytes under this number.
TEST_CASE("auth-delg UI events: their numbers and bytes")
{
   CHECK(uiEvent(OwnerSet{"alice"_a, "bob"_a}, {}) ==
         SeenUiEvent{0, {}, "1000b82a1b83aedf040029a41b0b345e05"});
}

TEST_CASE("auth-delg UI events: an owner that was set is told to the account, the owner and the "
          "owner before")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   auto             carol = t.addAccount("carol"_a);
   auto             delg  = [&](AccountNumber sender) { return t.from(sender).to<AuthDelegate>(); };
   // What a service emitted since this was last asked
   std::vector<EmittedEvent> taken;
   auto take = [&]
   {
      t.startBlock();
      taken = t.takeEvents();
   };
   auto seen = [&] { return uiEventsOf(AuthDelegate::service, taken); };
   take();

   // The first owner: nobody held the account before
   REQUIRE(delg(alice).setOwner(bob).succeeded());
   take();
   CHECK(seen() == Events{uiEvent(OwnerSet{alice, bob}, {alice, bob})});

   // Another owner: the one that had it sees it go
   REQUIRE(delg(alice).setOwner(carol).succeeded());
   take();
   CHECK(seen() == Events{uiEvent(OwnerSet{alice, carol}, {alice, carol, bob})});

   // THE OWNER IT HAS ALREADY: the action succeeds, nobody is told
   REQUIRE(delg(alice).setOwner(carol).succeeded());
   take();
   CHECK(seen() == Events{});

   // Refused: nobody is told
   REQUIRE(delg(carol).setOwner(alice).failed("circular ownership"));
   REQUIRE(delg(bob).setOwner(bob).failed("circular ownership"));
   take();
   CHECK(seen() == Events{});

   // An account made with its owner: the account and its owner are told
   // by this service, and by accounts that it was made
   auto shop = "shop0000"_a;
   REQUIRE(delg(bob).newAccount(shop, bob, NewAccountMode::requireNew).succeeded());
   take();
   CHECK(seen() == Events{uiEvent(OwnerSet{shop, bob}, {shop, bob})});
   CHECK(uiEventsOf(Accounts::service, taken) ==
         Events{uiEvent(AccountsUi::Created{shop, AuthDelegate::service},
                        {shop, AuthDelegate::service})});

   // It exists: nothing was made, nobody is told. Refused: nobody is told.
   REQUIRE(delg(bob).newAccount(shop, bob, NewAccountMode::keepExisting).succeeded());
   REQUIRE(delg(bob).newAccount(shop, carol, NewAccountMode::matchExisting).failed("is owned by"));
   REQUIRE(delg(bob).newAccount("kiosk000"_a, "nobodyhere"_a, NewAccountMode::requireNew)
               .failed("owner account does not exist"));
   take();
   CHECK(seen() == Events{});
   CHECK(uiEventsOf(Accounts::service, taken) == Events{});
}

TEST_CASE("auth-delg queries: the owners of a list of accounts, a miss none at its place")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   auto             carol = t.addAccount("carol"_a);
   REQUIRE(t.from(alice).to<AuthDelegate>().setOwner(bob).succeeded());
   REQUIRE(t.from(carol).to<AuthDelegate>().setOwner(alice).succeeded());
   t.startBlock();
   auto graphql = [&](std::string query)
   {
      auto res  = t.post(AuthDelegate::service, "/graphql", GraphQLBody{query});
      auto body = std::string(res.body.begin(), res.body.end());
      std::erase_if(body, [](char c) { return c == ' ' || c == '\n'; });
      return body;
   };
   // In the order asked; bob has no row
   CHECK(graphql(R"(query { owners(accounts: ["carol", "bob", "alice", "carol"]) { account owner } })") ==
         R"({"data":{"owners":[{"account":"carol","owner":"alice"},null,)"
         R"({"account":"alice","owner":"bob"},{"account":"carol","owner":"alice"}]}})");
   // The accounts an owner holds are read through the index by owner
   // (carol set her owner here and kept her own auth service: this
   // service holds neither of her slots)
   CHECK(graphql(R"(query { owned(account: "alice") { edges { node { account owner slots } } } })") ==
         R"({"data":{"owned":{"edges":[{"node":{"account":"carol","owner":"alice","slots":"none"}}]}}})");
   CHECK(graphql(R"(query { owned(account: "carol") { edges { node { account } } } })") ==
         R"({"data":{"owned":{"edges":[]}}})");

   std::string names;
   for (int i = 0; i < 65; ++i)
      names += R"("alice",)";
   CHECK(graphql("query { owners(accounts: [" + names + "]) { owner } }")
             .find("atmost64accountsinonequery") != std::string::npos);
}

TEST_CASE("auth-delg queries: the accounts an owner holds, each with the slots this service holds")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             names = std::vector{"both0000"_a, "manager0"_a, "none0000"_a, "owner000"_a};
   for (auto name : names)
      REQUIRE(t.from(alice)
                  .to<AuthDelegate>()
                  .newAccount(name, alice, NewAccountMode::requireNew)
                  .succeeded());
   auto accounts = [&](AccountNumber name) { return t.from(name).to<Accounts>(); };
   // manager0: this service manages it, another is its owner
   REQUIRE(accounts("manager0"_a).setOwner(AuthAny::service).succeeded());
   // owner000: this service is in its owner row, another manages it
   REQUIRE(accounts("owner000"_a).setOwner(AuthDelegate::service).succeeded());
   REQUIRE(accounts("owner000"_a).setManager(AuthAny::service).succeeded());
   // none0000: it left with both slots; its row here stays
   REQUIRE(accounts("none0000"_a).setOwner(AuthAny::service).succeeded());
   REQUIRE(accounts("none0000"_a).setManager(AuthAny::service).succeeded());
   t.startBlock();
   auto graphql = [&](std::string query)
   {
      auto res  = t.post(AuthDelegate::service, "/graphql", GraphQLBody{query});
      auto body = std::string(res.body.begin(), res.body.end());
      std::erase_if(body, [](char c) { return c == ' ' || c == '\n'; });
      return body;
   };
   CHECK(graphql(R"(query { owned(account: "alice") { edges { node { account slots } } } })") ==
         R"({"data":{"owned":{"edges":[{"node":{"account":"both0000","slots":"both"}},)"
         R"({"node":{"account":"manager0","slots":"manager"}},)"
         R"({"node":{"account":"none0000","slots":"none"}},)"
         R"({"node":{"account":"owner000","slots":"owner"}}]}}})");
   // A page of it
   CHECK(graphql(
             R"(query { owned(account: "alice", first: 1, gt: "both0000") { edges { node { account slots } } } })") ==
         R"({"data":{"owned":{"edges":[{"node":{"account":"manager0","slots":"manager"}}]}}})");
}
