#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <ranges>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Producers.hpp>
#include <services/system/VerifyBls.hpp>
#include <services/system/VerifyK1.hpp>
#include "services/system/Transact.hpp"

using namespace psibase;
using namespace SystemService;

namespace
{
   auto compare_claim = [](const Claim& lhs, const Claim& rhs)
   { return std::tie(lhs.service, lhs.rawData) < std::tie(rhs.service, rhs.rawData); };

   // Whether checkAuthSys is asking the producers' accounts. The question
   // can come back to this service (a producer's account whose authority
   // ends at the producers): it is answered "no" while this is set.
   bool askingProducers = false;

   std::size_t getThreshold(const CftConsensus& cft, AccountNumber account)
   {
      if (account == SystemService::Producers::producerAccountWeak)
         return 1;
      else
         return cft.producers.size() / 2 + 1;
   }

   std::size_t getThreshold(const BftConsensus& bft, AccountNumber account)
   {
      if (account == SystemService::Producers::producerAccountWeak)
         return (bft.producers.size() + 2) / 3;
      else
         return bft.producers.size() * 2 / 3 + 1;
   }

   std::size_t getNrProds()
   {
      return std::visit([&](const auto& c) { return c.producers.size(); },
                        getStatus().consensus.current.data);
   }

   std::vector<Producer> getProducers()
   {
      return std::visit([](const auto& c) -> std::vector<Producer>
                        { return std::move(c.producers); }, getStatus().consensus.current.data);
   }

   std::vector<Producer> getNextProducers()
   {
      auto status = getStatus();
      if (!status.consensus.next)
         return {};
      return std::visit([](const auto& c) -> std::vector<Producer>
                        { return std::move(c.producers); }, status.consensus.next->consensus.data);
   }

   std::size_t countOverlapping(const std::vector<AccountNumber>& producers,
                                const std::vector<AccountNumber>& authorizers)
   {
      return std::ranges::count_if(
          producers, [&](const auto& p) { return std::ranges::contains(authorizers, p); });
   }

}  // namespace

namespace SystemService
{
   void Producers::init()
   {
      check(getSender() == getReceiver(), "sender must match service account");

      auto producers = ::getProducers();
      check(!producers.empty(), "no producers");

      for (const auto& prod : producers)
      {
         psibase::from(Accounts::service)
             .to<Accounts>()
             .newAccount(prod.name, AuthDelegate::service, NewAccountMode::requireNew);
      }
   }

   // Verifies that all the auth services have the correct flags set
   static void checkVerifyServices(const std::vector<psibase::Producer>& producers,
                                   std::optional<AccountNumber>          aggregateFinality = {})
   {
      std::vector<AccountNumber> accounts;
      for (const auto& prod : producers)
      {
         if (prod.auth != Claim{})
         {
            accounts.push_back(prod.auth.service);
         }
         if (prod.finality)
         {
            accounts.push_back(prod.finality->service);
         }
      }
      if (aggregateFinality)
         accounts.push_back(*aggregateFinality);
      std::sort(accounts.begin(), accounts.end());
      accounts.erase(std::unique(accounts.begin(), accounts.end()), accounts.end());
      auto codeTable = Native::tables(KvMode::read).open<CodeTable>();
      for (AccountNumber account : accounts)
      {
         auto code = codeTable.get(account);
         check(!!code, "Unknown service account: " + account.str());
         check(code->flags & CodeRow::isVerify,
               "Service account " + account.str() + " cannot be used for block production");
      }
   }

   // The finality keys of a set of producers (gofractally/psibase#2399):
   // - a producer's finality key is the one it registered, whose proof of
   //   possession was checked then (regFinality);
   // - no two producers have the same one: the holder of a key would
   //   otherwise sign for both;
   // - where finality is proved by one aggregated signature, every producer
   //   has one, of the service that checks the proof.
   static void checkFinality(const std::vector<psibase::Producer>& producers,
                             const std::optional<AccountNumber>&   aggregateFinality)
   {
      auto candidates =
          Producers::Tables{Producers::service, KvMode::read}.open<CandidateInfoTable>();
      std::vector<Claim> keys;
      for (const auto& prod : producers)
      {
         if (prod.finality)
         {
            auto candidate = candidates.get(prod.name);
            check(candidate && candidate->finality == prod.finality,
                  "The finality key of " + prod.name.str() + " is not the one it registered");
            keys.push_back(*prod.finality);
         }
         if (aggregateFinality)
         {
            check(prod.finality && prod.finality->service == *aggregateFinality,
                  "Producer " + prod.name.str() + " has no finality key of " +
                      aggregateFinality->str());
         }
      }
      std::ranges::sort(keys, compare_claim);
      check(std::ranges::adjacent_find(keys) == keys.end(),
            "Two producers have the same finality key");
   }

   // The keys producers sign blocks with (gofractally/psibase#2484):
   // - a producer with a key is a producer of the current consensus with
   //   that same key, or a registered candidate whose proven key it is
   //   (regCandidate): no key enters the set that its holder has not shown
   //   to hold, so a set that cannot sign is not announced by a mistake in
   //   a key;
   // - no two producers have the same key.
   // A producer with no key (the empty claim) has nothing to prove.
   //
   // `current` is the consensus in force. While it has no producers (the
   // chain's first block, which sets the first ones) nobody can have
   // registered, and the producers are taken as they are given.
   static void checkKeys(const std::vector<psibase::Producer>& producers, const Consensus& current)
   {
      const auto& inForce =
          std::visit([](const auto& c) -> const std::vector<Producer>& { return c.producers; },
                     current.data);
      bool first = inForce.empty();
      auto candidates =
          Producers::Tables{Producers::service, KvMode::read}.open<CandidateInfoTable>();
      std::vector<Claim> keys;
      for (const auto& prod : producers)
      {
         if (prod.auth == Claim{})
            continue;
         keys.push_back(prod.auth);
         if (first)
            continue;
         auto same = [&](const Producer& p) { return p.name == prod.name && p.auth == prod.auth; };
         if (std::ranges::any_of(inForce, same))
            continue;
         auto candidate = candidates.get(prod.name);
         check(candidate && candidate->proven && candidate->claim == prod.auth,
               "The key of " + prod.name.str() + " is not one it registered with a proof");
      }
      std::ranges::sort(keys, compare_claim);
      check(std::ranges::adjacent_find(keys) == keys.end(), "Two producers have the same key");
   }

   // The rules of the node for a change of consensus, as far as a service
   // can see them, in the node's words (doc/consensus/header-v2.md, L5 and
   // L6). `status` is the status row; `producers` the set asked for.
   // - One change at a time: none while a change announced by an earlier
   //   block is pending. (A change asked for earlier in this block is not
   //   announced yet: this one replaces it.)
   // - A change is of the producers or of the verify services, not both:
   //   what is written here keeps the verify services of the current
   //   consensus, and is refused if this block already asked for others.
   // - Every claim names a verify service that the current consensus has.
   // The chain's first block is held to none of them: it sets both sides.
   static void checkChange(const StatusRow& status, const std::vector<psibase::Producer>& producers)
   {
      check(!status.consensus.next || status.consensus.next->blockNum == status.current.blockNum,
            "a change of consensus is pending");
      const auto& current = status.consensus.current;
      bool        first =
          std::visit([](const auto& c) { return c.producers.empty(); }, current.data);
      if (first)
         return;
      if (status.consensus.next)
      {
         const auto& asked = status.consensus.next->consensus;
         check(asked.services == current.services && asked.wasmConfig == current.wasmConfig,
               "a change of consensus changes the producers or the verify services, not both");
      }
      auto has = [&](const Claim& claim)
      {
         return claim == Claim{} ||
                std::ranges::contains(current.services, claim.service,
                                      &BlockHeaderAuthAccount::codeNum);
      };
      for (const auto& prod : producers)
         check(has(prod.auth) && (!prod.finality || has(*prod.finality)),
               "a producer's claim names a verify service the chain does not have yet");
   }

   // What a change of consensus made in this block starts from: the change
   // already made in this block, if there is one, or else the current
   // consensus. (setConsensus and setProducers replace `data`; they keep
   // the form of the finality proof, as setFinality keeps the producers.)
   static const Consensus& pendingOrCurrent(const StatusRow& status)
   {
      if (status.consensus.next && status.consensus.next->blockNum == status.current.blockNum)
         return status.consensus.next->consensus;
      return status.consensus.current;
   }

   void Producers::setConsensus(psibase::ConsensusData consensus)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto table  = Native::tables().open<StatusRow>();
      auto status = table.get({});

      auto maxProds = getMaxProds();
      std::visit(
          [maxProds](const auto& c)
          {
             check(!c.producers.empty(), "There must be at least one producer");
             check(c.producers.size() <= maxProds,
                   "Maximum producers (" + std::to_string(maxProds) + ") exceeded");
             checkVerifyServices(c.producers);
          },
          consensus);
      check(!!status, "Missing status row");
      std::visit([&](const auto& c) { checkChange(*status, c.producers); }, consensus);
      auto aggregateFinality = pendingOrCurrent(*status).aggregateFinality;
      check(!aggregateFinality || std::holds_alternative<BftConsensus>(consensus),
            "Finality by one aggregated signature needs BFT consensus");
      std::visit(
          [&](const auto& c)
          {
             checkFinality(c.producers, aggregateFinality);
             checkKeys(c.producers, status->consensus.current);
          },
          consensus);
      status->consensus.next = {{std::move(consensus), status->consensus.current.services,
                                 status->consensus.current.wasmConfig, aggregateFinality},
                                status->current.blockNum};
      table.put(*status);
   }

   // Asks for the producers `prods`, with the algorithm of `from` (the
   // current consensus, or the change this block already asked for).
   static void putProducers(StatusRow&                     status,
                            const ConsensusData&           from,
                            std::vector<psibase::Producer> prods,
                            uint8_t                        maxProds)
   {
      check(!prods.empty(), "There must be at least one producer");
      check(prods.size() <= maxProds,
            "Maximum producers (" + std::to_string(maxProds) + ") exceeded");
      checkVerifyServices(prods);
      checkChange(status, prods);
      auto aggregateFinality = pendingOrCurrent(status).aggregateFinality;
      checkFinality(prods, aggregateFinality);
      checkKeys(prods, status.consensus.current);
      status.consensus.next = {
          {std::visit(
               [&](auto old)
               {
                  old.producers = std::move(prods);
                  return ConsensusData{std::move(old)};
               },
               from),
           status.consensus.current.services, status.consensus.current.wasmConfig,
           aggregateFinality},
          status.current.blockNum};
      Native::tables().open<StatusRow>().put(status);
   }

   void Producers::setProducers(std::vector<psibase::Producer> prods)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto status = Native::tables().open<StatusRow>().get({});
      check(!!status, "Missing status row");
      putProducers(*status, status->consensus.current.data, std::move(prods), getMaxProds());
   }

   // The producers a change made by addProducer or removeProducer starts
   // from: those of the current consensus, or of the change this block
   // already asked for. A change announced by an earlier block is pending,
   // and nothing is added to it or taken from it.
   static std::vector<psibase::Producer> producersToChange(const StatusRow& status)
   {
      check(!status.consensus.next || status.consensus.next->blockNum == status.current.blockNum,
            "a change of consensus is pending");
      return std::visit([](const auto& c) { return c.producers; }, pendingOrCurrent(status).data);
   }

   void Producers::addProducer(psibase::AccountNumber name)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto status = Native::tables().open<StatusRow>().get({});
      check(!!status, "Missing status row");
      auto prods     = producersToChange(*status);
      auto candidate = Tables{getReceiver(), KvMode::read}.open<CandidateInfoTable>().get(name);
      check(!!candidate, name.str() + " is not a registered candidate");
      // (A candidate's key is stored only with its proof checked.)
      check(candidate->proven || candidate->claim == Claim{},
            name.str() + " has not proven its key");
      Producer prod{name, candidate->claim, candidate->finality};
      if (auto pos = std::ranges::find(prods, name, &Producer::name); pos != prods.end())
      {
         check(*pos != prod, name.str() + " is already a producer, with the keys it has registered");
         *pos = std::move(prod);
      }
      else
         prods.push_back(std::move(prod));
      putProducers(*status, pendingOrCurrent(*status).data, std::move(prods), getMaxProds());
   }

   void Producers::removeProducer(psibase::AccountNumber name)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto status = Native::tables().open<StatusRow>().get({});
      check(!!status, "Missing status row");
      auto prods = producersToChange(*status);
      check(std::erase_if(prods, [&](const Producer& p) { return p.name == name; }) != 0,
            name.str() + " is not a producer");
      check(!prods.empty(), "The last producer cannot be removed");
      putProducers(*status, pendingOrCurrent(*status).data, std::move(prods), getMaxProds());
   }

   void Producers::setFinality(std::optional<AccountNumber> service)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto table  = Native::tables().open<StatusRow>();
      auto status = table.get({});
      check(!!status, "Missing status row");
      check(!status->consensus.next || status->consensus.next->blockNum == status->current.blockNum,
            "a change of consensus is pending");
      Consensus next = pendingOrCurrent(*status);
      if (service)
      {
         // Nothing proves or checks finality in that form yet: a consensus
         // that said so would be hashed into headers while every node still
         // proved with one signature of each producer.
         check(aggregateFinalityEnabled,
               "Finality by one aggregated signature cannot be chosen yet: no node proves or "
               "checks it");
         check(std::holds_alternative<BftConsensus>(next.data),
               "Finality by one aggregated signature needs BFT consensus");
      }
      std::visit(
          [&](const auto& c)
          {
             checkVerifyServices(c.producers, service);
             checkFinality(c.producers, service);
          },
          next.data);
      next.services          = status->consensus.current.services;
      next.wasmConfig        = status->consensus.current.wasmConfig;
      next.aggregateFinality = service;
      status->consensus.next = {std::move(next), status->current.blockNum};
      table.put(*status);
   }

   void Producers::regCandidate(const std::string& endpoint,
                                psibase::Claim     claim,
                                std::vector<char>  proof)
   {
      auto sender   = getSender();
      auto table    = Tables().open<CandidateInfoTable>();
      auto existing = table.get(sender);
      // The finality key is registered apart (regFinality) and stays.
      auto finality = existing.and_then([](auto&& row) { return row.finality; });
      bool proven   = false;
      if (claim == Claim{})
      {
         // No key: nothing to prove, and nothing is proven.
         check(proof.empty(), "A candidate with no key has nothing to prove");
      }
      else if (existing && existing->proven && existing->claim == claim)
      {
         // The key it has proven already: another endpoint.
         proven = true;
      }
      else
      {
         auto code = Native::tables(KvMode::read).open<CodeTable>().get(claim.service);
         check(code && (code->flags & CodeRow::isVerify),
               "Service account " + claim.service.str() + " cannot be used for block production");
         // The proof that the account holds the key: the key's signature
         // of a digest made here, for this account and this claim. The
         // verify service aborts if it is not one.
         Actor<VerifyK1>{getReceiver(), claim.service}.verifySys(candidateKeyDigest(sender, claim),
                                                                 claim, std::move(proof));
         proven = true;
      }
      table.put(CandidateInfo{sender, endpoint, std::move(claim), std::move(finality), proven});
   }

   static Checksum256 finalityKeyId(const Claim& claim)
   {
      return sha256(psio::to_pssz(claim));
   }

   void Producers::regFinality(std::optional<psibase::Claim> finality, std::vector<char> proof)
   {
      auto   sender = getSender();
      Tables tables;
      auto   table     = tables.open<CandidateInfoTable>();
      auto   keys      = tables.open<FinalityKeyTable>();
      auto   candidate = table.get(sender);
      check(!!candidate, "Not a registered candidate");
      if (candidate->finality == finality)
         return;

      if (finality)
      {
         auto code = Native::tables(KvMode::read).open<CodeTable>().get(finality->service);
         check(code && (code->flags & CodeRow::isVerify),
               "Service account " + finality->service.str() +
                   " cannot be used for block production");
         // One holder for a key. (The sender's own key is not found here:
         // registering it again returned above.)
         auto id = finalityKeyId(*finality);
         if (auto holder = keys.get(id))
            abortMessage("Finality key already registered by " + holder->account.str());
         // Nor a key that the consensus still names for another account: a
         // producer that registered another key freed this one here, and
         // signs with it until the producers are set again.
         for (const auto& set : {::getProducers(), ::getNextProducers()})
            for (const auto& prod : set)
               if (prod.name != sender && prod.finality == finality)
                  abortMessage("Finality key is still the key of producer " + prod.name.str());
         // The proof of possession, made for this account. The service
         // aborts if it is not one.
         Actor<VerifyBls>{getReceiver(), finality->service}.verifyPop(sender, finality->rawData,
                                                                      std::move(proof));
         keys.put({id, sender});
      }
      if (candidate->finality)
         keys.erase(finalityKeyId(*candidate->finality));
      candidate->finality = std::move(finality);
      table.put(*candidate);
   }

   void Producers::unregCand()
   {
      auto sender = getSender();

      auto producers = ::getProducers();
      check(!std::ranges::contains(producers, sender, &Producer::name),
            "Cannot unregister: account is an active producer");

      auto nextProducers = ::getNextProducers();
      check(!std::ranges::contains(nextProducers, sender, &Producer::name),
            "Cannot unregister: account is scheduled to become a producer");

      Tables tables;
      auto   table = tables.open<CandidateInfoTable>();
      // Its finality key is free for another account
      if (auto candidate = table.get(sender); candidate && candidate->finality)
         tables.open<FinalityKeyTable>().erase(finalityKeyId(*candidate->finality));
      table.erase(sender);
   }

   std::optional<CandidateInfo> Producers::getCandidate(psibase::AccountNumber account)
   {
      return Tables{getReceiver(), KvMode::read}.open<CandidateInfoTable>().get(account);
   }

   std::vector<psibase::AccountNumber> Producers::getProducers()
   {
      return ::getProducers()                          //
             | std::views::transform(&Producer::name)  //
             | std::ranges::to<std::vector>();
   }

   void Producers::setMaxProds(uint8_t maxProds)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto table = Tables().open<ProdsConfigTable>();
      table.put(ProdsConfig{maxProds});
   }

   uint8_t Producers::getMaxProds()
   {
      auto table  = Tables().open<ProdsConfigTable>();
      auto config = table.get({});
      if (!config)
         return DEFAULT_MAX_PRODS;
      return config->maxProds;
   }

   uint32_t Producers::getThreshold(AccountNumber account)
   {
      check(account == producerAccountWeak || account == producerAccountStrong, "Invalid account");
      auto threshold = std::visit([&](const auto& c) { return ::getThreshold(c, account); },
                                  getStatus().consensus.current.data);

      return threshold;
   }

   uint32_t Producers::antiThreshold(AccountNumber account)
   {
      return ::getNrProds() - getThreshold(account) + 1;
   }

   // The producers' authority over a transaction is proven by the
   // producers' ACCOUNTS (gofractally/psibase#2536). Each producer of the
   // consensus in force is asked through its own account's auth service,
   // with the transaction's claims, as transact asks the auth service of
   // any sender; those that say yes are counted against the threshold of
   // `sender` (one of the two accounts of the producers).
   //
   // - A key that signs blocks signs nothing else: a producer's claim
   //   (`Producer::auth`) is not looked at, and neither is its absence. A
   //   producer with no block key authorizes what its account's auth
   //   service authorizes, like any other (gofractally/psibase#2538).
   // - A producer whose name is no account's is not counted.
   // - Asking stops when the threshold is met.
   // - The question can come back here, where a producer's account is
   //   itself the producers' (auth-delegate, owned by `root`, say). Asked
   //   while it is asking, this service says no: such an account proves
   //   nothing, and does not stop the other producers from deciding.
   //   Any other chain of accounts that does not end is cut by the chain's
   //   limit of nested calls, as it is for any sender: the transaction
   //   fails.
   // - A change of the producers that is pending changes nothing here:
   //   the producers in force decide until it is.
   //
   // While the chain has no producers (its first block, which sets the
   // first ones) nothing is needed.
   bool Producers::checkAuthSys(uint32_t                    flags,
                                AccountNumber               sender,
                                ServiceMethod               action,
                                std::vector<psibase::Claim> claims)
   {
      if (askingProducers)
         return false;

      auto producers = ::getProducers();
      if (producers.empty())
         return true;
      std::size_t threshold = getThreshold(sender);

      askingProducers = true;
      std::size_t agreeing = 0;
      {
         auto reentry = recurse();
         for (const auto& prod : producers)
         {
            auto account = to<Accounts>().getAccount(prod.name);
            if (!account)
               continue;
            // THE QUESTION KEEPS ITS LEVEL (gofractally/psibase#2593): a
            // producer is asked as the transaction service asks an account.
            // As an owner: its owner (its manager, where it set none). As a
            // manager: its manager; only after its no, its owner, if it set
            // one, as an owner.
            bool agrees;
            if (flags & AuthInterface::ownerFlag)
            {
               auto owner = to<Accounts>().getOwnerRow(prod.name);
               agrees     = Actor<AuthInterface>{service, owner ? *owner : account->authService}
                            .checkAuthSys(flags, prod.name, action, claims);
            }
            else
            {
               agrees = Actor<AuthInterface>{service, account->authService}.checkAuthSys(
                   flags, prod.name, action, claims);
               if (!agrees)
               {
                  if (auto owner = to<Accounts>().getOwnerRow(prod.name))
                     agrees = Actor<AuthInterface>{service, *owner}.checkAuthSys(
                         flags | AuthInterface::ownerFlag, prod.name, action, claims);
               }
            }
            if (agrees && ++agreeing >= threshold)
               break;
         }
      }
      askingProducers = false;
      return agreeing >= threshold;
   }

   void Producers::canAuthUserSys(AccountNumber user)
   {
      check(user == producerAccountStrong || user == producerAccountWeak,
            "Can only authorize predefined accounts");
   }

   std::vector<AccountNumber> Producers::getDlgsSys(AccountNumber sender)
   {
      return getProducers();
   }

   bool Producers::isAuthSys(AccountNumber sender, std::vector<AccountNumber> authorizers)
   {
      auto producers = ::getProducers()                          //
                       | std::views::transform(&Producer::name)  //
                       | std::ranges::to<std::vector>();

      auto threshold = producers.empty() ? 0 : getThreshold(sender);
      return countOverlapping(producers, authorizers) >= threshold;
   }

   bool Producers::isRejectSys(AccountNumber sender, std::vector<AccountNumber> rejecters)
   {
      auto producers = ::getProducers()                          //
                       | std::views::transform(&Producer::name)  //
                       | std::ranges::to<std::vector>();

      if (producers.empty())
         return false;

      auto threshold = antiThreshold(sender);
      return countOverlapping(producers, rejecters) >= threshold;
   }

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Producers)
