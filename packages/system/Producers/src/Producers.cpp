#include <psibase/Table.hpp>
#include <psibase/dispatch.hpp>
#include <ranges>
#include <services/system/Accounts.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/Producers.hpp>
#include <services/system/VerifyBls.hpp>
#include "services/system/Transact.hpp"

using namespace psibase;
using namespace SystemService;

namespace
{
   bool isResMonitoring()
   {
      return to<Transact>().isResMonitoring();
   }

   void skipBilling()
   {
      if (isResMonitoring())
         to<Transact>().skipBilling(1);
   }

   void endSkipBilling()
   {
      if (isResMonitoring())
         to<Transact>().endSkipBilling();
   }

   auto compare_claim = [](const Claim& lhs, const Claim& rhs)
   { return std::tie(lhs.service, lhs.rawData) < std::tie(rhs.service, rhs.rawData); };

   bool satisfiesClaim(const Claim& expected, const std::vector<Claim>& claims_sorted)
   {
      return expected == Claim{} ||
             std::ranges::binary_search(claims_sorted, expected, compare_claim);
   }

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
      check(!status->consensus.next || status->consensus.next->blockNum == status->current.blockNum,
            "Consensus update pending");
      auto aggregateFinality = pendingOrCurrent(*status).aggregateFinality;
      check(!aggregateFinality || std::holds_alternative<BftConsensus>(consensus),
            "Finality by one aggregated signature needs BFT consensus");
      std::visit([&](const auto& c) { checkFinality(c.producers, aggregateFinality); }, consensus);
      status->consensus.next = {{std::move(consensus), status->consensus.current.services,
                                 status->consensus.current.wasmConfig, aggregateFinality},
                                status->current.blockNum};
      skipBilling();
      table.put(*status);
      endSkipBilling();
   }

   void Producers::setProducers(std::vector<psibase::Producer> prods)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto table  = Native::tables().open<StatusRow>();
      auto status = table.get({});
      check(!prods.empty(), "There must be at least one producer");

      uint8_t maxProds = getMaxProds();
      check(prods.size() <= maxProds,
            "Maximum producers (" + std::to_string(maxProds) + ") exceeded");
      checkVerifyServices(prods);
      check(!!status, "Missing status row");
      check(!status->consensus.next || status->consensus.next->blockNum == status->current.blockNum,
            "Consensus update pending");
      auto aggregateFinality = pendingOrCurrent(*status).aggregateFinality;
      checkFinality(prods, aggregateFinality);
      status->consensus.next = {
          {std::visit(
               [&](auto old)
               {
                  old.producers = std::move(prods);
                  return ConsensusData{std::move(old)};
               },
               status->consensus.current.data),
           status->consensus.current.services, status->consensus.current.wasmConfig,
           aggregateFinality},
          status->current.blockNum};
      skipBilling();
      table.put(*status);
      endSkipBilling();
   }

   void Producers::setFinality(std::optional<AccountNumber> service)
   {
      check(getSender() == getReceiver(), "sender must match service account");
      auto table  = Native::tables().open<StatusRow>();
      auto status = table.get({});
      check(!!status, "Missing status row");
      check(!status->consensus.next || status->consensus.next->blockNum == status->current.blockNum,
            "Consensus update pending");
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
      skipBilling();
      table.put(*status);
      endSkipBilling();
   }

   void Producers::regCandidate(const std::string& endpoint, psibase::Claim claim)
   {
      auto table = Tables().open<CandidateInfoTable>();
      // The finality key is registered apart (regFinality) and stays.
      auto finality = table.get(getSender()).and_then([](auto&& row) { return row.finality; });
      table.put(CandidateInfo{getSender(), endpoint, claim, finality});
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

   bool Producers::checkAuthSys(uint32_t                    flags,
                                AccountNumber               sender,
                                ServiceMethod               action,
                                std::vector<psibase::Claim> claims)
   {
      // verify that all claims are valid
      auto expectedClaims = ::getProducers()                          //
                            | std::views::transform(&Producer::auth)  //
                            | std::ranges::to<std::vector>();

      std::ranges::sort(claims, compare_claim);
      auto matching = std::ranges::count_if(expectedClaims, [&](const auto& expected) {  //
         return satisfiesClaim(expected, claims);
      });

      auto threshold = expectedClaims.empty() ? 0 : getThreshold(sender);
      return matching >= threshold;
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
