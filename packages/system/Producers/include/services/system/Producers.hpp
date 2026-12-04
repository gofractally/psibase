#pragma once

#include <optional>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/Transact.hpp>

namespace SystemService
{

   struct CandidateInfo
   {
      psibase::AccountNumber account;
      std::string            endpoint;
      psibase::Claim         claim;
      // The key the account signs for a block's finality with, where the
      // consensus proves finality by one aggregated signature
      // (`regFinality`). Its proof of possession was checked when it was
      // registered.
      std::optional<psibase::Claim> finality;
   };
   PSIO_REFLECT(CandidateInfo, account, attr(endpoint, utf8), claim, finality)
   using CandidateInfoTable = psibase::Table<CandidateInfo, &CandidateInfo::account>;
   PSIO_REFLECT_TYPENAME(CandidateInfoTable)

   // Who holds a finality key: one account at most, among all candidates
   // and producers. A proof of possession is public once it has been used,
   // so a second account could present the first one's key with it; this
   // table is what refuses that, when the key is registered.
   struct FinalityKeyRow
   {
      // The SHA-256 of the packed claim (the verify service and the key)
      psibase::Checksum256   key;
      psibase::AccountNumber account;
   };
   PSIO_REFLECT(FinalityKeyRow, key, account)
   using FinalityKeyTable = psibase::Table<FinalityKeyRow, &FinalityKeyRow::key>;
   PSIO_REFLECT_TYPENAME(FinalityKeyTable)

   struct ProdsConfig
   {
      uint8_t maxProds;
   };
   PSIO_REFLECT(ProdsConfig, maxProds)
   using ProdsConfigTable = psibase::Table<ProdsConfig, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(ProdsConfigTable)

   // This service manages the active producers.
   // It must have native write permission
   class Producers : public psibase::Service
   {
     public:
      static constexpr auto service      = psibase::AccountNumber("producers");
      static constexpr auto serviceFlags = psibase::CodeRow::isPrivileged;

      static constexpr uint8_t DEFAULT_MAX_PRODS = 13;

      // Whether `setFinality` takes a service. Not yet: the nodes neither
      // make nor check a proof of finality by one aggregated signature
      // (gofractally/psibase#2399, stage 4). The types, the registration of
      // finality keys and everything `setFinality` checks are in place; the
      // node change turns this on.
      static constexpr bool aggregateFinalityEnabled = false;

      using Tables =
          psibase::ServiceTables<CandidateInfoTable, ProdsConfigTable, FinalityKeyTable>;

      /// `prods-weak` and `prods-strong` are accounts that represent authorization
      /// by the current block producers.  `prods-weak` is a quorum that is sufficient
      /// to guarantee inclusion of at least one honest producer.  i.e, it is one more
      /// than the maximum number of dishonest producers that the current consensus
      /// settings can tolerate. This is useful for actions that cannot conflict or
      /// for which conflicts are resolved by an off-chain process.
      ///
      /// `prods-strong` provides the additional guarantee that if two actions are
      /// both authorized by `prods-strong`, there is at least one honest producer
      /// that authorized both actions. It should generally be preferred over `prods-weak`.
      ///
      /// |        | cft       | bft        |
      /// |--------|-----------|------------|
      /// | weak   | 1         | ⌈n/3⌉      |
      /// | strong | ⌊n/2⌋ + 1 | ⌊2n/3⌋ + 1 |
      static constexpr auto producerAccountWeak   = psibase::AccountNumber("producers+2");
      static constexpr auto producerAccountStrong = psibase::AccountNumber("producers+3");

      void init();

      void setConsensus(psibase::ConsensusData consensus);
      void setProducers(std::vector<psibase::Producer> producers);
      void regCandidate(const std::string& endpoint, psibase::Claim claim);
      void unregCand();

      /// Registers the key the sender signs for a block's finality with
      /// (gofractally/psibase#2399), or, with no key, removes it.
      ///
      /// The sender is a registered candidate. `finality` names a verify
      /// service that proves finality by one signature of several keys
      /// (`verify-bls`) and holds the key; `proof` is the key's proof of
      /// possession, which that service checks here (`verifyPop`), once.
      /// Signatures of several keys can only be added up safely if each
      /// key's holder has shown to hold its private key, so only a key
      /// registered here can be a producer's finality key (`setProducers`,
      /// `setConsensus`).
      ///
      /// A key has one holder: a key that another account has registered is
      /// refused, whatever the proof (a proof is public once used, and can
      /// be copied). Replacing or removing a key frees the old one, once
      /// the consensus no longer names it: a key that the current or the
      /// pending consensus still has for a producer is that producer's.
      ///
      /// A producer may register, replace or remove its key at any time:
      /// the consensus keeps the key it was set with until the producers
      /// are set again, and they can then only be set with the registered
      /// one.
      void regFinality(std::optional<psibase::Claim> finality, std::vector<char> proof);

      /// Chooses how a block's finality is proved: with `service`, by one
      /// signature that is the sum of the producers' (checked by that verify
      /// service); with none, by one signature of each producer.
      ///
      /// A change of consensus, like `setProducers`: it takes effect as the
      /// current block becomes irreversible. With a service, the consensus
      /// is BFT and every producer has a finality key of that service.
      ///
      /// A service is refused for now (`aggregateFinalityEnabled`).
      void setFinality(std::optional<psibase::AccountNumber> service);

      std::optional<CandidateInfo> getCandidate(psibase::AccountNumber account);

      std::vector<psibase::AccountNumber> getProducers();

      /// A maximum size of the producer set producing blocks for the network
      void    setMaxProds(uint8_t maxProds);
      uint8_t getMaxProds();

      uint32_t getThreshold(psibase::AccountNumber account);
      uint32_t antiThreshold(psibase::AccountNumber account);

      // Allows this service to be used as an auth service for `prods-weak` and `prods-strong`.
      bool checkAuthSys(uint32_t                    flags,
                        psibase::AccountNumber      sender,
                        ServiceMethod               action,
                        std::vector<psibase::Claim> claims);
      void canAuthUserSys(psibase::AccountNumber user);

      /// Get the accounts this auth service delegates authority to for a sender.
      std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber sender);

      /// Check whether a specified set of authorizer accounts are sufficient to authorize sending a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being authorized.
      /// * `authorizers`: The set of accounts that have already authorized the execution of the transaction.
      ///
      /// Returns:
      /// * `true`: If the total authorizations from `authorizers` meets sender's threshold
      /// * `false`: Otherwise
      bool isAuthSys(psibase::AccountNumber              sender,
                     std::vector<psibase::AccountNumber> authorizers);

      /// Check whether a specified set of rejecter accounts are sufficient to reject (cancel) a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being rejected.
      /// * `rejecters`: The set of accounts that have already authorized the rejection of the
      ///               transaction.
      ///
      /// Returns:
      /// * `true`: If enough rejecters meet the sender's anti-threshold
      /// * `false`: Otherwise
      bool isRejectSys(psibase::AccountNumber              sender,
                       std::vector<psibase::AccountNumber> rejecters);
   };
   PSIO_REFLECT(Producers,
                method(init),
                method(setConsensus, consensus),
                method(setProducers, producers),
                method(regCandidate, attr(endpoint, utf8), claim),
                method(unregCand),
                method(regFinality, finality, proof),
                method(setFinality, service),
                method(getCandidate, account),
                method(getProducers),
                method(setMaxProds, maxProds),
                method(getMaxProds),
                method(getThreshold, account),
                method(antiThreshold, account),
                method(checkAuthSys, flags, sender, action, claims),
                method(canAuthUserSys, user),
                method(getDlgsSys, sender),
                method(isAuthSys, sender, authorizers),
                method(isRejectSys, sender, rejecters)
                //
   )

   PSIBASE_REFLECT_TABLES(Producers, Producers::Tables)

}  // namespace SystemService
