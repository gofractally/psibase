#include <psibase/DefaultTestChain.hpp>

#include <psibase/fileUtil.hpp>
#include <psibase/package.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/verifier.hpp>
#include <psio/wrappers.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Producers.hpp>
#include <services/system/SetCode.hpp>
#include "TestChainSchemas.hpp"

#include <algorithm>
#include <cstdint>
#include <string>
#include <tuple>
#include <utility>
#include <variant>
#include <vector>

using namespace psibase;
using namespace SystemService;
using namespace UserService;

namespace
{
   // These are the services that MUST be installed at genesis
   // - Anything that is used in the genesis block: Transact, and
   //   Producers, which is sent the chain's first producers there
   //   (getGenesisBlockActions)
   // - SetCode to install the remaining services at the beginning
   //   of the next block.
   // (The three of EssentialServices::with_key, rust/psibase/src/package.rs.)
   //
   // Every verifier that is being installed goes into the genesis block
   // too. The set of verify services is part of the consensus state: after
   // genesis it changes one block at a time, and a change cannot begin
   // while another is pending, so verifiers installed by separate
   // transactions of a boot would be refused.
   const std::vector<AccountNumber> essentialServices = []
   {
      std::vector<AccountNumber> result{Transact::service, Producers::service, SetCode::service};
      for (auto type : keyTypes)
         for (auto service : allowedVerifiers(type))
            result.push_back(service);
      return result;
   }();

   // Returns the number of leading packages up to and including
   // the last one containing an essential service.
   std::size_t countEssentialPackages(std::span<PackagedService> packages)
   {
      auto iter = packages.rbegin();
      auto end  = packages.rend();
      for (; iter != end; ++iter)
      {
         for (auto account : iter->meta.services)
         {
            if (std::ranges::contains(essentialServices, account))
            {
               return end - iter;
            }
         }
      }
      return end - iter;
   }

   void pushGenesisTransaction(TestChain&                 chain,
                               std::span<PackagedService> service_packages,
                               std::size_t                priority_count)
   {
      std::vector<GenesisService> services;
      for (auto& s : service_packages.subspan(0, priority_count))
      {
         s.genesis(services);
      }

      auto trace = chain.pushTransaction(  //
          chain.makeTransaction(           //
              {                            //
               // TODO: set sender,service,method in a way that's helpful to block explorers
               Action{.sender  = AccountNumber{"foo"},  // ignored
                      .service = AccountNumber{"bar"},  // ignored
                      .method  = {},
                      .rawData = psio::to_pssz(
                          // A debug chain, until the packages have release
                          // builds (services that do not import
                          // writeConsole): host-api.md, section 6.
                          GenesisActionData{.services = std::move(services), .debug = true})}}),
          {});

      check(psibase::show(false, trace) == "", "Failed to deploy genesis services");
   }

   // What the chain's FIRST BLOCK holds between the genesis transaction and
   // `startBoot`, as one transaction (the twin of genesis_block_actions in
   // rust/psibase/src/boot.rs, in its order): the registration and the
   // postinstall of the package that holds transact, then THE CHAIN'S
   // FIRST PRODUCERS.
   //
   // `producers` takes `setProducers` while the chain has no producers and
   // refuses it after that ("the producers are changed by their own
   // decisions"). A chain whose first block names none is given that
   // block's own producer by the node, in office from its second block.
   // So the action is the first block's and no later block's. (The fault:
   // sent among the actions of the blocks after it, it was refused, and
   // every boot ended there.)
   std::vector<Action> getGenesisBlockActions(std::span<PackagedService> service_packages)
   {
      std::vector<Action> actions;
      for (auto& s : service_packages)
      {
         if (s.hasService(Transact::service))
         {
            s.regServer(actions);
            s.postinstall(actions, service_packages);
         }
      }

      transactor<Producers> psys{Producers::service, Producers::service};
      std::vector<Producer> producerConfig = {{"firstprod"_a, {}}};
      actions.push_back(psys.setProducers(producerConfig));
      return actions;
   }

   // Ranges [first, last) of a list of actions that are each ONE
   // transaction's: the switch of a site kept in Files (its path, the
   // app's code entry and the file store's follow publish nothing apart:
   // PackagedService::storeSite).
   using Whole = std::vector<std::pair<std::size_t, std::size_t>>;

   // `whole`: the ranges of the answer that no transaction may split.
   std::vector<Action> getInitialActions(std::span<PackagedService> service_packages,
                                         std::size_t                priority_count,
                                         bool                       installUI,
                                         Whole&                     whole)
   {
      transactor<Accounts> asys{Accounts::service, Accounts::service};
      transactor<Transact> tsys{Transact::service, Transact::service};
      std::vector<Action>  actions;
      bool                 has_packages = false;

      for (auto& s : service_packages.subspan(priority_count))
      {
         s.installCode(actions);
      }

      for (auto& s : service_packages)
      {
         s.setSchema(actions);
      }

      for (auto& s : service_packages)
      {
         for (auto account : s.accounts())
         {
            if (account == Packages::service)
            {
               has_packages = true;
            }
            if (!s.hasService(account))
            {
               if (account.isHashed() && !account.subaccount())
                  actions.push_back(asys.newNamed(s.accountNames.at(account), AuthDelegate::service,
                                                  NewAccountMode::matchExisting));
               else
                  actions.push_back(asys.newAccount(account, AuthDelegate::service,
                                                    NewAccountMode::matchExisting));
            }
         }

         s.regServer(actions);

         if (installUI || s.needsUI())
         {
            s.storeData(actions);
         }

         s.postinstall(actions, service_packages);
      }

      // The sites kept in Files, after every package's code is set and
      // every postinstall has run: a site's need for the file store orders
      // only this step (rust/psibase/src/package.rs, order_services), so a
      // package the file store itself needs can keep its site there. The
      // switch of each site is one transaction's (`whole`), as in the boot
      // the Rust tools make (rust/psibase/src/boot.rs, get_initial_actions).
      for (auto& s : service_packages)
      {
         if (installUI || s.needsUI())
            s.storeSite(actions, whole);
      }

      auto producer = "firstprod"_a;
      actions.push_back(
          transactor<Accounts>{producer, Accounts::service}.setAuthServ(AuthAny::service));

      auto root = AccountNumber{"root"};
      actions.push_back(asys.newAccount(root, AuthAny::service, NewAccountMode::requireNew));

      // If a package sets an auth service for an account, we should not override it
      std::vector<AccountNumber> accountsWithAuth;
      for (const auto& act : actions)
      {
         if (act.service == Accounts::service && act.method == MethodNumber{"setAuthServ"})
         {
            accountsWithAuth.push_back(act.sender);
         }
      }
      std::ranges::sort(accountsWithAuth);

      for (auto& s : service_packages)
      {
         for (auto account : s.accounts())
         {
            if (!std::ranges::binary_search(accountsWithAuth, account))
            {
               actions.push_back(
                   transactor<AuthDelegate>{account, AuthDelegate::service}.setOwner(root));
            }
         }
      }

      if (has_packages)
      {
         for (auto& s : service_packages)
         {
            s.commitInstall(actions, root);
         }
      }

      actions.push_back(tsys.finishBoot());

      return actions;
   }

   // The actions in groups of about 1 MiB of action data, each to be one
   // transaction. A cut falls between two UNITS, never inside one: a unit
   // is one action, or a whole range of `whole` (the twin of a group
   // pushed to TransactionBuilder in rust/psibase/src/transaction_builder.rs).
   std::vector<std::vector<Action>> groupActions(std::vector<Action>&& actions, const Whole& whole)
   {
      std::vector<std::vector<Action>> groups;
      std::vector<Action>              group;
      std::size_t                      size  = 0;
      const std::size_t                limit = 1024 * 1024;
      auto                             flush = [&]
      {
         groups.push_back(std::move(group));
         group.clear();
         size = 0;
      };
      for (std::size_t i = 0; i < actions.size();)
      {
         // The unit that begins at i, and the bytes of its actions.
         std::size_t end = i + 1;
         for (const auto& [first, last] : whole)
            if (first == i && last > end)
               end = last;
         std::size_t bytes = 0;
         for (auto j = i; j < end; ++j)
            bytes += actions[j].rawData.size();
         // A large action (a UI's biggest file is several MiB) goes into a
         // transaction of its own. Added to a group already near the limit
         // it made a transaction of group + action, which with the largest
         // files was just under a block's size and went over it, into a
         // block no node would replay, when a package grew by a few bytes.
         if (!group.empty() && size + bytes > limit)
            flush();
         size += bytes;
         for (; i < end; ++i)
            group.push_back(std::move(actions[i]));
         if (size >= limit)
            flush();
      }
      if (!group.empty())
         flush();
      return groups;
   }

   std::vector<SignedTransaction> makeTransactions(TestChain&            chain,
                                                   std::vector<Action>&& actions,
                                                   const Whole&          whole)
   {
      auto groups = groupActions(std::move(actions), whole);
      // Boot pushes one of these per block, a second apart: the last one must
      // not have expired when its turn comes.
      auto expireSeconds = static_cast<int>(groups.size()) + 30;
      std::vector<SignedTransaction> result;
      for (auto& g : groups)
      {
         result.push_back(SignedTransaction{
             psio::shared_pssz<Transaction>{chain.makeTransaction(std::move(g), expireSeconds)}});
      }
      return result;
   }

   DefaultTestChain& defaultChainInstance()
   {
      static DefaultTestChain result{DefaultTestChain::defaultPackages(), false, {}, false};
      return result;
   }

   // WHAT `producers.propose` TAKES: one change of the kinds the producers
   // decide. The service's own declaration is the Rust one
   // (rust/psibase/src/services/producers.rs, `Change`), and the C++
   // declaration of Producers does not have the producers' decisions yet
   // (doc/consensus/cpp-follows.md). Until it has, the kinds are declared
   // here, in the order of their numbers, for the packing alone: this
   // tester asks for one kind, the whole set. A set names 128 accounts
   // at most, and that bound is part of how it is packed. The bytes of
   // one proposal are held by the test
   // `a_proposal_of_a_set_is_these_bytes` of packages/system/Producers/core.
   struct ProducersSet
   {
      bool                              bft;
      psio::bounded<AccountNumber, 128> producers;
      PSIO_REFLECT(ProducersSet, bft, producers)
   };
   // (Kind 1 is an account too: it is declared as the number an account
   // is, which packs the same, so that no two kinds have one C++ type.)
   using ProducersChange = std::variant<AccountNumber,   // 0: a candidate joins
                                        std::uint64_t,   // 1: a producer leaves
                                        ProducersSet,    // 2: the whole set, and its form
                                        std::uint8_t,    // 3: the most producers
                                        std::uint32_t>;  // 4: the time between snapshots

   std::vector<AccountNumber> producerNames(const ConsensusData& data)
   {
      return std::visit(
          [](const auto& consensus)
          {
             std::vector<AccountNumber> names;
             for (const auto& producer : consensus.producers)
                names.push_back(producer.name);
             return names;
          },
          data);
   }

}  // namespace

std::string TestChain::defaultPackageDir()
{
   auto packageRoot = std::getenv("PSIBASE_DATADIR");
   check(!!packageRoot, "Cannot find package directory: PSIBASE_DATADIR not defined");
   return std::string(packageRoot) + "/packages";
}

void TestChain::boot(const std::vector<std::string>& names, bool installUI)
{
   auto registry = DirectoryRegistry(defaultPackageDir());
   auto packages = registry.resolve(names, essentialServices);
   setAutoBlockStart(false);
   startBlock();
   auto numEssential = countEssentialPackages(packages);
   pushGenesisTransaction(*this, packages, numEssential);
   // (the first block's own actions, the producers among them: before
   // `startBoot`, as the Rust boot orders its first block)
   {
      auto trace = pushTransaction(makeTransaction(getGenesisBlockActions(packages)), {});
      if (auto error = psibase::show(false, trace); error != "")
         abortMessage("Failed to boot: " + error);
   }
   Whole                    whole;
   auto                     actions = getInitialActions(packages, numEssential, installUI, whole);
   auto                     transactions = makeTransactions(*this, std::move(actions), whole);
   std::vector<Checksum256> transactionIds;
   for (const auto& trx : transactions)
   {
      transactionIds.push_back(sha256(trx.transaction.data(), trx.transaction.size()));
   }
   auto trace = pushTransaction(
       makeTransaction(
           {transactor<Transact>{Transact::service, Transact::service}.startBoot(transactionIds)}),
       {});
   if (auto error = psibase::show(false, trace); error != "")
         abortMessage("Failed to boot: " + error);
   for (const auto& trx : transactions)
   {
      startBlock();
      auto trace = pushTransaction(trx);
      if (auto error = psibase::show(false, trace); error != "")
         abortMessage("Failed to boot: " + error);
   }
   setAutoBlockStart(true);
   startBlock();
   // THE BOOT ENDS WITH NO CHANGE OF CONSENSUS WAITING
   // (gofractally/psibase#3472). The chain's producers are named in its
   // first block (getGenesisBlockActions). That block commits itself and
   // the start of the block after it puts them in office: they are in
   // office from the chain's second block, before the first of the
   // transactions pushed above, however many those are and wherever
   // their bytes are cut. (While one of those transactions asked for the
   // producers, which one it was depended on the bytes that followed
   // `setProducers`. Where it was the last, the change was still waiting
   // in the block after the boot, a test's first: setcode refused a
   // verify service there, and the change took office one block into the
   // test.)
   //
   // So the loop below starts no block for the producers. It holds the
   // boot to its heading: a change that a transaction pushed above left
   // waiting is waited for here, and one that stays waiting ends the boot
   // in these words.
   //
   // The bound is not reached on a right node. A block made here names the
   // block before it as committed (startBlock), so a change asked for in
   // the boot's last block B is waiting in B+1, the block open at this
   // line, and is in office in B+2: one more block at most. The bound is
   // more than one so that a node on which a change stays waiting ends the
   // boot here, in these words, and is not waited for.
   constexpr int maxBlocksUntilInOffice = 4;
   for (int waited = 0; status && status->consensus.next; ++waited)
   {
      if (waited == maxBlocksUntilInOffice)
         abortMessage("Failed to boot: the change of consensus asked for in block " +
                      std::to_string(status->consensus.next->blockNum) + " is still waiting " +
                      std::to_string(maxBlocksUntilInOffice) + " blocks after the boot's last");
      startBlock();
   }
}

void TestChain::install(const PackagedService& package, bool installUI)
{
   TestChainSchemas oldSchemas;
   PackageSchemas   newSchemas{{&package, 1}};

   AccountNumber root{"root"};

   std::vector<Action> actions;
   // The ranges of `actions` that no transaction may split: the switch of
   // each of the package's sites (the twin of the groups the test chain of
   // rust/psibase/src/tester.rs pushes: Chain::install).
   Whole whole;

   transactor<AuthDelegate> auth(root, AuthDelegate::service);

   // A subaccount is preapproved by its base account, which must exist by then
   for (bool subaccounts : {false, true})
   {
      for (auto account : package.accounts())
      {
         if ((account.subaccount() != 0) != subaccounts)
            continue;
         auto approver = subaccounts ? account.base() : Accounts::service;
         actions.push_back(
             transactor<Accounts>(approver, Accounts::service).preapproveAcc(account));
         // A hashed primary is made by its spelling, as boot makes it.
         if (account.isHashed() && !account.subaccount())
            actions.push_back(auth.newNamed(package.accountNames.at(account), root,
                                            NewAccountMode::matchExisting));
         else
            actions.push_back(auth.newAccount(account, root, NewAccountMode::matchExisting));
      }
   }

   package.installCode(actions);
   package.setSchema(actions);

   package.regServer(actions);

   if (installUI || package.needsUI())
   {
      package.storeData(actions);
      package.storeSite(actions, whole);
   }

   package.postinstall(actions,
                       [&](AccountNumber service)
                       {
                          if (auto result = newSchemas(service))
                             return result;
                          return oldSchemas(service);
                       });
   package.commitInstall(actions, root);

   // One transaction per block, as boot does, and each made when its turn
   // comes. Boot's are all made beforehand, to expire after their number in
   // seconds and 30 more, and are held to no limit while a chain boots. On
   // a booted chain a transaction may expire at most Transact's hashWindow
   // after its block's time, and one made that way is refused ("submitted
   // too early").
   for (auto& group : groupActions(std::move(actions), whole))
   {
      startBlock();
      auto trace = pushTransaction(makeTransaction(std::move(group)));
      if (auto error = psibase::show(false, trace); error != "")
         abortMessage("Failed to install: " + error);
   }
}

std::vector<std::string> DefaultTestChain::defaultPackages()
{
   // VirtualServer is named for itself: tests on the default chain rely on
   // billing being in force, and this list had it only through the list of
   // Explorer's package, which names more than Explorer needs
   // (gofractally/psibase#3646).
   return {"Accounts",  "AuthAny",  "AuthDelegate", "AuthNone",   "AuthSig",
           "CommonApi", "CpuLimit", "Credentials",  "Events",     "Explorer",
           "Nft",       "Packages", "Producers",    "HttpServer", "Sites",
           "SetCode",   "StagedTx", "Tokens",       "Transact",   "VirtualServer"};
}

// A DefaultTestChain is a TEST NODE's chain: its vault is unlocked as
// --insecure-test-mode unlocks one, so the tester's connection (the node's
// socket) is an admin's and the node's services have their keys. A test of
// a node nobody signed in to, or of one a passkey unlocked, uses TestChain.
DefaultTestChain::DefaultTestChain() : TestChain(defaultChainInstance(), true)
{
   unlockVault();
   startBlock();
}

DefaultTestChain::DefaultTestChain(const std::vector<std::string>& names,
                                   bool                            installUI,
                                   const DatabaseConfig&           dbconfig,
                                   bool                            pub,
                                   bool                            testNode)
    : TestChain(dbconfig, pub)
{
   if (testNode)
      unlockVault();
   boot(names, installUI);
}

AccountNumber DefaultTestChain::addAccount(
    AccountNumber acc,
    AccountNumber authService /* = AccountNumber("auth-any") */,
    bool          show /* = false */)
{
   transactor<Accounts> asys(Accounts::service, Accounts::service);

   auto trace = pushTransaction(  //
       makeTransaction({asys.newAccount(acc, authService, NewAccountMode::requireNew)}));

   check(psibase::show(show, trace) == "", "Failed to add account");

   return acc;
}

AccountNumber DefaultTestChain::addAccount(
    const char*   acc,
    AccountNumber authService /* = AccountNumber("auth-any")*/,
    bool          show /* = false */)
{
   AccountNumber id{acc};
   if (!id.isHashed() || id.subaccount())
      return addAccount(id, authService, show);
   transactor<Accounts> accounts(Accounts::service, Accounts::service);
   auto trace = pushTransaction(makeTransaction({
       accounts.newNamed(acc, authService, NewAccountMode::requireNew)}));
   check(psibase::show(show, trace) == "", "Failed to add account");
   return id;
}

AccountNumber DefaultTestChain::addAccount(AccountNumber                        name,
                                           const AuthSig::SubjectPublicKeyInfo& public_key,
                                           bool                                 show /* = false */)
{
   transactor<Accounts>         accounts(Accounts::service, Accounts::service);
   transactor<AuthSig::AuthSig> authsig(AuthSig::AuthSig::service, AuthSig::AuthSig::service);

   auto trace = pushTransaction(makeTransaction({
       accounts.newAccount(name, AuthAny::service, NewAccountMode::requireNew),
       authsig.from(name).setKeys(AuthSig::KeySpec::of(public_key),
                                  AuthSig::KeySpec::of(public_key)),
       accounts.from(name).setAuthServ(AuthSig::AuthSig::service),
   }));

   check(psibase::show(show, trace) == "", "Failed to add authenticated account");
   return name;
}  // addAccount()

AccountNumber DefaultTestChain::addAccount(const char*                          name,
                                           const AuthSig::SubjectPublicKeyInfo& public_key,
                                           bool                                 show /* = false */)
{
   AccountNumber id{name};
   if (!id.isHashed() || id.subaccount())
      return addAccount(id, public_key, show);
   transactor<Accounts>         accounts(Accounts::service, Accounts::service);
   transactor<AuthSig::AuthSig> authsig(AuthSig::AuthSig::service, AuthSig::AuthSig::service);
   auto trace = pushTransaction(makeTransaction({
       accounts.newNamed(name, AuthAny::service, NewAccountMode::requireNew),
       authsig.from(id).setKeys(AuthSig::KeySpec::of(public_key), AuthSig::KeySpec::of(public_key)),
       accounts.from(id).setAuthServ(AuthSig::AuthSig::service),
   }));
   check(psibase::show(show, trace) == "", "Failed to add authenticated account");
   return id;
}

AccountNumber DefaultTestChain::addService(AccountNumber acc,
                                           const char*   filename,
                                           bool          show /* = false */)
{
   addAccount(acc, AuthAny::service, show);

   transactor<SetCode> scsys{acc, SetCode::service};

   const auto stated = notCompressed(readWholeFile(filename));
   auto       trace  = pushTransaction(
       makeTransaction({{scsys.setCode(acc, 0, 0, stated.inflatedSize, stated.code)}}));

   check(psibase::show(show, trace) == "", "Failed to create service");

   return acc;
}  // addService()

AccountNumber DefaultTestChain::addService(AccountNumber acc,
                                           const char*   filename,
                                           std::uint64_t flags,
                                           bool          show /* = false */)
{
   addAccount(acc, AuthAny::service, show);

   transactor<SetCode> scsys{acc, SetCode::service};
   auto setFlags = transactor<SetCode>{SetCode::service, SetCode::service}.setFlags(acc, flags);

   const auto stated = notCompressed(readWholeFile(filename));
   auto       trace  = pushTransaction(makeTransaction(
       {{scsys.setCode(acc, 0, 0, stated.inflatedSize, stated.code), setFlags}}));

   check(psibase::show(show, trace) == "", "Failed to create service");

   return acc;
}  // addService()

AccountNumber DefaultTestChain::addService(const char* acc,
                                           const char* filename,
                                           bool        show /* = false */)
{
   return addService(AccountNumber(acc), filename, show);
}

void DefaultTestChain::setProducers(const std::vector<AccountNumber>& names, bool bft)
{
   auto statusNow = [&] { return kvGet<StatusRow>(StatusRow::db, statusKey()).value(); };
   // Finishes blocks until no change of the producers is waiting
   auto settle = [&]
   {
      for (int i = 0; i < 20; ++i)
      {
         if (!statusNow().consensus.next)
            return;
         startBlock();
      }
      abortMessage("a change of the producers did not end in 20 blocks");
   };

   settle();
   const auto inForce = producerNames(statusNow().consensus.current.data);
   check(!inForce.empty(), "the chain has no producers");
   for (auto name : names)
   {
      if (std::ranges::find(inForce, name) != inForce.end())
         continue;
      if (!from(name).to<Producers>().getCandidate(name).returnVal())
         expect(from(name)
                    .to<Producers>()
                    .regCandidate(std::string{}, Claim{}, std::vector<char>{})
                    .trace());
   }

   // The C++ declaration of Producers has no `propose` yet: the action
   // is sent by its name, with its one argument packed as declared above.
   const ProducersChange change{std::in_place_index<2>,
                                ProducersSet{bft, psio::bounded<AccountNumber, 128>(names)}};
   const auto            proposal = psio::to_pssz(std::tuple(change));
   for (auto proposer : inForce)
   {
      if (statusNow().consensus.next)
         break;
      expect(pushTransaction(makeTransaction({Action{.sender  = proposer,
                                                     .service = Producers::service,
                                                     .method  = MethodNumber{"propose"},
                                                     .rawData = proposal}})));
   }

   settle();
   const auto now = statusNow().consensus.current.data;
   check(producerNames(now) == names && std::holds_alternative<BftConsensus>(now) == bft,
         "the producers' set was not decided");
}
