#pragma once

#include <optional>
#include <string_view>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/crypto.hpp>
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
      // Whether the account has shown that it holds the key of `claim`
      // (`regCandidate`, gofractally/psibase#2484). A candidate with a key
      // is only ever stored with its proof checked, so this is false only
      // for a candidate with no key (the empty claim).
      bool proven = false;
   };
   PSIO_REFLECT(CandidateInfo, account, attr(endpoint, utf8), claim, finality, proven)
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
      ///
      /// Who the producers are is proven by their ACCOUNTS
      /// (gofractally/psibase#2536). For a transaction (`checkAuthSys`)
      /// each producer of the consensus in force is asked through its own
      /// account's auth service, with the transaction's claims, and those
      /// that say yes are counted against the threshold; for a staged
      /// transaction (`isAuthSys`, `isRejectSys`) the producers' accounts
      /// among those that accepted or rejected are counted. The key a
      /// producer signs blocks with signs nothing else: its claim in a
      /// transaction counts for nothing, and a producer without one
      /// authorizes no more than its account does.
      static constexpr auto producerAccountWeak   = psibase::AccountNumber("producers+2");
      static constexpr auto producerAccountStrong = psibase::AccountNumber("producers+3");

      void init();

      /// What begins the bytes a candidate's key signs to show that the
      /// account holds it (`regCandidate`). ASCII, no terminator.
      static constexpr std::string_view candidateKeyTag = "psibase:candidate-key:v1";

      /// The digest a candidate's proof is a signature of:
      /// sha256(candidateKeyTag ‖ the account's number as 8 bytes, least
      /// significant first ‖ the PSSZ of the claim). The node that holds
      /// the key makes the same one (`POST /native/admin/keys/prove`,
      /// `psibase prove-key`); doc/consensus/vectors/candidate-key.json has
      /// the bytes of an example.
      static psibase::Checksum256 candidateKeyDigest(psibase::AccountNumber account,
                                                     const psibase::Claim&  claim)
      {
         std::vector<char> bytes(candidateKeyTag.begin(), candidateKeyTag.end());
         for (int i = 0; i < 8; ++i)
            bytes.push_back(static_cast<char>(account.value >> (8 * i)));
         auto packed = psio::to_pssz(claim);
         bytes.insert(bytes.end(), packed.begin(), packed.end());
         return psibase::sha256(bytes.data(), bytes.size());
      }

      /// Sets the consensus algorithm and the whole list of producers.
      /// Sent by this service's own account, so by the producers.
      ///
      /// A producer with a key is either a producer of the current
      /// consensus with that same key, or a registered candidate whose
      /// proven key (`regCandidate`) is that key: no key enters the set
      /// that its holder has not shown to hold. No two producers have the
      /// same key. (The chain's first block, when there are no producers
      /// yet, sets the first ones as they are given: nobody can have
      /// registered.)
      ///
      /// The list is fixed when the action is written, so of two open
      /// proposals the later one undoes the earlier: to add or remove one
      /// producer use `addProducer` and `removeProducer`.
      void setConsensus(psibase::ConsensusData consensus);
      /// Sets the whole list of producers and keeps the algorithm. See
      /// `setConsensus`.
      void setProducers(std::vector<psibase::Producer> producers);

      /// Adds the candidate `name` to the producers, with the key it has
      /// proven and the finality key it has registered, as they are when
      /// the action RUNS. Sent by this service's own account: it is
      /// proposed and voted like any action of the producers.
      ///
      /// It changes the set that is current when it runs (or the set that
      /// a change made earlier in the same block already asked for), so
      /// two open proposals do not undo each other.
      ///
      /// For an account that is a producer already, it replaces the
      /// producer's keys by the ones the candidate has registered since,
      /// and is refused if there is nothing to replace.
      void addProducer(psibase::AccountNumber name);

      /// Removes `name` from the producers; the others stay as they are
      /// when the action RUNS. Sent by this service's own account. The
      /// last producer cannot be removed.
      void removeProducer(psibase::AccountNumber name);

      /// Registers the sender as a candidate, or replaces its registration.
      ///
      /// `claim` names a verify service and holds the public key the
      /// account would sign blocks with. `proof` is the signature of
      /// `candidateKeyDigest(sender, claim)` by that key, in the form the
      /// verify service takes: the service is called here with (digest,
      /// claim, proof) and aborts if it is not one. A key nobody holds
      /// cannot be registered, and a proof made for one account is not a
      /// proof for another.
      ///
      /// Registering the same claim again (another endpoint) needs no
      /// proof. A candidate with no key (the empty claim, for chains whose
      /// producers do not sign) gives no proof and has proven nothing.
      ///
      /// A producer that registers another key keeps the key the consensus
      /// has for it until the producers vote for the new one
      /// (`addProducer`).
      void regCandidate(const std::string& endpoint,
                        psibase::Claim     claim,
                        std::vector<char>  proof);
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
      //
      // `signedIn`: the account whose sign-in the request carries, where a
      // node's gateway asks; otherwise none. It and `flags` are passed on
      // to each producer's own auth service as they came: at a gateway a
      // producer whose account is left to its host is counted under its
      // own sign-in and no other, and in a block as before.
      bool checkAuthSys(uint32_t                              flags,
                        psibase::AccountNumber                sender,
                        ServiceMethod                         action,
                        std::vector<psibase::Claim>           claims,
                        std::optional<psibase::AccountNumber> signedIn);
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
                method(addProducer, name),
                method(removeProducer, name),
                method(regCandidate, attr(endpoint, utf8), claim, proof),
                method(unregCand),
                method(regFinality, finality, proof),
                method(setFinality, service),
                method(getCandidate, account),
                method(getProducers),
                method(setMaxProds, maxProds),
                method(getMaxProds),
                method(getThreshold, account),
                method(antiThreshold, account),
                method(checkAuthSys, flags, sender, action, claims, signedIn),
                method(canAuthUserSys, user),
                method(getDlgsSys, sender),
                method(isAuthSys, sender, authorizers),
                method(isRejectSys, sender, rejecters)
                //
   )

   PSIBASE_REFLECT_TABLES(Producers, Producers::Tables)

}  // namespace SystemService
