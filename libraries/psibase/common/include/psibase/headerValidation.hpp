#pragma once

#include <algorithm>
// Boost 1.81 (the wasm build's) moves the pairs of makeCodeIndex's map with
// memmove, and clang 20 and later warn about that inside Boost's header
// (later Boost casts the pointer). The warning is off for this one include.
#ifdef __clang__
#pragma clang diagnostic push
#if __has_warning("-Wnontrivial-memcall")
#pragma clang diagnostic ignored "-Wnontrivial-memcall"
#endif
#endif
#include <boost/container/flat_map.hpp>
#ifdef __clang__
#pragma clang diagnostic pop
#endif
#include <psibase/block.hpp>
#include <psibase/check.hpp>
#include <psibase/nativeTables.hpp>
#include <ranges>
#include <set>
#include <vector>

namespace psibase
{
   // What a header's newConsensus may be (doc/consensus/header-v2.md, L5
   // and L6), and the texts a header or a service's write is refused with.
   // The texts are not consensus; they are the Rust node's
   // (rust/node/psinode-native/src/header_validation.rs), so that a test of
   // either node reads the same.
   namespace consensusChange
   {
      // A change of consensus that changes both sides (L5).
      inline constexpr const char changesBoth[] =
          "a change of consensus changes the producers or the verify services, not both";
      // A claim that names code the record's verify services do not list
      // (L5; by the hash of the code: doc/consensus/claims-build.md, 5.2).
      inline constexpr const char claimWithoutService[] =
          "a producer's claim names a verify service the chain does not have yet";
      // A header announces a change while one is pending (L6).
      inline constexpr const char changePending[] = "a change of consensus is pending";
      // A service's write of the status row changes the consensus in
      // office (doc/consensus/claims-build.md, 4.3).
      inline constexpr const char currentNotWritten[] =
          "a service does not write the consensus in office: it asks for a change of it";
      // A verify service that a claim names is taken away (L5: what keeps
      // a change of the services inside the rule).
      inline constexpr const char serviceOfAClaim[] =
          "a producer's claim names this verify service";
      // A service's write is one that is held to the status row (the put or
      // the removal of a code row or of a row of stored code, of which it
      // is asked whether the code under a producer's claim stays), and the
      // state has no status row. The node never makes such a state, and
      // nothing is passed on it.
      inline constexpr const char noStatusRow[] =
          "the state has no status row: the node writes one before any service runs";

      inline const std::vector<Producer>& producersOf(const ConsensusData& data)
      {
         return std::visit(
             [](const auto& c) -> const std::vector<Producer>& { return c.producers; }, data);
      }

      // WHICH ENTRIES OF A LIST ARE LISTED CODE (doc/consensus/claims-build.md,
      // 5.2): those of vmType 0, under a hash that names code. 32 zero bytes
      // name no code, and nothing is listed under them; an entry of another
      // vmType is not listed code. The Rust library's
      // `Consensus::listed_code` (rust/psibase/src/block.rs).
      inline bool isListedCode(const BlockHeaderAuthAccount& entry)
      {
         return entry.vmType == 0 && entry.codeHash != Checksum256{};
      }

      // LISTED CODE, BY ITS HASH: the entry of `services` that is listed
      // code under `hash`, or null. All 32 bytes are compared, and nothing
      // of an entry's account. Where two entries have the hash (two accounts
      // that hold one code), the first in the list's order. The one place
      // that says what a list holds under a hash (`Consensus::listed_in`).
      inline const BlockHeaderAuthAccount* listed(
          const std::vector<BlockHeaderAuthAccount>& services,
          const Checksum256&                         hash)
      {
         for (const auto& entry : services)
            if (isListedCode(entry) && entry.codeHash == hash)
               return &entry;
         return nullptr;
      }

      // THE CODE THE CLAIMS OF `consensus` NAME: of each producer's key, of
      // its key for finality where it has one, and the code of aggregate
      // finality, in that order of the record, each hash once. A claim of 32
      // zero bytes names no code and gives none. The one place that says
      // which claims a record has (`Consensus::claimed_code`): the claims
      // rule below is asked of these, and so is whatever holds the code
      // under a producer's claim in place.
      //
      // What it costs grows with the record and not with its square: a
      // node asks this of a record a peer sent before it has checked any
      // signature.
      inline std::vector<Checksum256> claimedCode(const Consensus& consensus)
      {
         std::vector<Checksum256> named;
         std::set<Checksum256>    seen;
         auto                     name = [&](const Checksum256& hash)
         {
            if (hash != Checksum256{} && seen.insert(hash).second)
               named.push_back(hash);
         };
         for (const auto& producer : producersOf(consensus.data))
         {
            name(producer.auth.verifier);
            if (producer.finality)
               name(producer.finality->verifier);
         }
         if (consensus.aggregateFinality)
            name(*consensus.aggregateFinality);
         return named;
      }

      // Whether the two differ on the side of the producers: their names,
      // claims, order, the algorithm, how finality is proved.
      inline bool producersDiffer(const Consensus& a, const Consensus& b)
      {
         return a.data != b.data || a.aggregateFinality != b.aggregateFinality;
      }

      // Whether the two differ on the side of the verify services: the
      // services, the wasm configuration their code runs under.
      inline bool servicesDiffer(const Consensus& a, const Consensus& b)
      {
         return a.services != b.services || a.wasmConfig != b.wasmConfig;
      }

      // THE CLAIMS RULE (doc/consensus/claims-build.md, 5.2; header-v2.md,
      // L5): every claim of `consensus` names listed code of the record's
      // own list, or names no code (`Consensus::claims_are_listed`). The
      // list is read once, into a set of the hashes it holds code under.
      inline bool claimsAreListed(const Consensus& consensus)
      {
         std::set<Checksum256> held;
         for (const auto& entry : consensus.services)
            if (isListedCode(entry))
               held.insert(entry.codeHash);
         return std::ranges::all_of(claimedCode(consensus),
                                    [&](const auto& hash) { return held.contains(hash); });
      }

      // The claims rule, refused with its text.
      inline void checkClaims(const Consensus& consensus)
      {
         check(claimsAreListed(consensus), claimWithoutService);
      }
   }  // namespace consensusChange

   // header-v2.md, L5: what a header's newConsensus may be, against the
   // consensus `current` it changes from (the one in force for the block,
   // not one that is pending). It changes the producers or the verify
   // services, not both, and every claim names code that its verify
   // services list. The first change of a chain, from the consensus with no
   // producers that a chain starts with, is not held to it. Throws with
   // the text. The vectors: doc/consensus/vectors/consensus-change.json.
   inline void checkConsensusChange(const Consensus& current, const Consensus& announced)
   {
      using namespace consensusChange;
      if (producersOf(current.data).empty())
         return;
      check(!(producersDiffer(current, announced) && servicesDiffer(current, announced)),
            changesBoth);
      checkClaims(announced);
   }

   template <typename Database>
   void writeCode(Database& db, const std::vector<BlockHeaderAuthAccount>& accounts)
   {
      for (const auto& account : accounts)
      {
         CodeRow row{.codeNum   = account.codeNum,
                     .flags     = CodeRow::isVerify,
                     .codeHash  = account.codeHash,
                     .vmType    = account.vmType,
                     .vmVersion = account.vmVersion};
         db.kvPut(CodeRow::db, row.key(), row);
      }
   }

   template <typename Database>
   void updateCode(Database&                                  db,
                   const std::vector<BlockHeaderAuthAccount>& oldServices,
                   const std::vector<BlockHeaderAuthAccount>& services)
   {
      std::vector<AccountNumber> removedAccounts;
      auto codeNumView = std::views::transform([](auto& p) { return p.codeNum; });
      std::ranges::set_difference(oldServices | codeNumView, services | codeNumView,
                                  std::back_inserter(removedAccounts));
      for (AccountNumber account : removedAccounts)
      {
         db.kvRemove(CodeRow::db, codeKey(account));
      }
      writeCode(db, services);
   }

   inline auto makeCodeIndex(const std::vector<BlockHeaderCode>& authCode)
   {
      using K = decltype(codeByHashKey(Checksum256(), 0, 0));
      using R = boost::container::flat_map<K, const BlockHeaderCode*>;
      R::sequence_type seq;
      for (const auto& code : authCode)
      {
         auto codeHash = sha256(code.code.data(), code.code.size());
         auto key      = codeByHashKey(codeHash, code.vmType, code.vmVersion);
         seq.push_back({key, &code});
      }
      R result;
      result.adopt_sequence(std::move(seq));
      return result;
   }

   template <typename Database>
   void copyCodeByHash(Database&                                  dest,
                       Database&                                  src,
                       const std::vector<BlockHeaderAuthAccount>& services)
   {
      auto keys = getCodeKeys(services);
      for (const auto& key : keys)
      {
         if (auto row = src.template kvGet<CodeByHashRow>(CodeByHashRow::db, key))
         {
            dest.kvPut(CodeByHashRow::db, key, *row);
         }
         else
         {
            abortMessage("Missing code for auth service");
         }
      }
   }

   template <typename Database>
   void updateCodeByHash(Database&                                  db,
                         const std::vector<BlockHeaderAuthAccount>& oldServices,
                         const std::vector<BlockHeaderAuthAccount>& newServices,
                         const std::vector<BlockHeaderCode>&        authCode)
   {
      auto               prevKeys = getCodeKeys(oldServices);
      auto               nextKeys = getCodeKeys(newServices);
      decltype(prevKeys) removed, added;
      std::ranges::set_difference(prevKeys, nextKeys, std::back_inserter(removed));
      std::ranges::set_difference(nextKeys, prevKeys, std::back_inserter(added));
      auto code = makeCodeIndex(authCode);
      check(std::ranges::includes(nextKeys, code | std::views::transform([](auto& arg) -> auto&
                                                                         { return arg.first; })),
            "Wrong code");
      for (const auto& r : removed)
      {
         db.kvRemove(CodeByHashRow::db, r);
      }
      for (const auto& a : added)
      {
         const auto& [prefix, index, codeHash, vmType, vmVersion] = a;
         auto iter                                                = code.find(a);
         check(iter != code.end(), "Missing required code");
         // A header carries the code as it is stored, compressed, and not
         // the size it inflates to: that is read from the stream here, so
         // the row is the one the chain's own state holds (which was held
         // to its stated size when it was written). No header byte states
         // a size that could be wrong.
         CodeByHashRow code{.codeHash     = codeHash,
                            .vmType       = vmType,
                            .vmVersion    = vmVersion,
                            .inflatedSize = inflatedSizeOfHeaderCode(iter->second->code),
                            .code         = iter->second->code};
         db.kvPut(CodeByHashRow::db, a, code);
      }
   }

   template <typename Database>
   void writeWasmConfig(Database& dest, const BlockHeaderWasmConfig& wasmConfig)
   {
      WasmConfigRow row{.numExecutionMemories = wasmConfig.numExecutionMemories,
                        .vmOptions            = wasmConfig.vmOptions};
      dest.kvPut(WasmConfigRow::db, row.key(proofWasmConfigTable), row);
   }

   template <typename Database>
   void copyServices(Database&                                  dest,
                     Database&                                  src,
                     const std::vector<BlockHeaderAuthAccount>& services,
                     const BlockHeaderWasmConfig&               wasmConfig)
   {
      copyCodeByHash(dest, src, services);
      writeCode(dest, services);
      writeWasmConfig(dest, wasmConfig);
   }

   template <typename Database>
   void updateServices(Database&                                  db,
                       const std::vector<BlockHeaderAuthAccount>& oldServices,
                       const BlockHeaderWasmConfig&               oldWasmConfig,
                       const std::vector<BlockHeaderAuthAccount>& newServices,
                       const BlockHeaderWasmConfig&               newWasmConfig,
                       const std::vector<BlockHeaderCode>&        authCode)
   {
      updateCodeByHash(db, oldServices, newServices, authCode);
      updateCode(db, oldServices, newServices);
      if (oldWasmConfig != newWasmConfig)
         writeWasmConfig(db, newWasmConfig);
   }
}  // namespace psibase
