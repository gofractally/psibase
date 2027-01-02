#pragma once

#include <cstdint>
#include <cstring>
#include <psibase/block.hpp>
#include <psio/key.hpp>
#include <vector>

namespace psibase::snapshot
{
   struct SnapshotHeader
   {
      std::uint32_t magic   = 0x7388cf00;
      std::uint32_t version = 0;
   };

   constexpr std::uint8_t primaryIndex = 0x0;

   // The KvMerkle root of every row of each events database
   // (doc/consensus/state-deltas.md, section 14, 8), as serviceRoot is of
   // service, in the order of the index threads. Every row the state
   // holds counts: an erased row of the table of failed events is state
   // until a block removes it. The root of a database without a row is
   // 32 zero bytes.
   struct EventsRoots
   {
      Checksum256 events1                                            = {};
      Checksum256 events2                                            = {};
      Checksum256 events3                                            = {};
      friend bool operator==(const EventsRoots&, const EventsRoots&) = default;
      PSIO_REFLECT(EventsRoots, definitionWillNotChange(), events1, events2, events3)
   };

   // What producers sign for a state (doc/consensus/state-deltas.md,
   // section 6a)
   struct StateChecksum
   {
      static constexpr std::uint16_t table = 0;
      auto        key() const { return psio::to_key(std::tuple{table, primaryIndex}); }
      Checksum256 serviceRoot = {};
      Checksum256 nativeRoot  = {};
      // The state root over what can be proven (the merkle rows): with the
      // event root in `native` it gives the merkleRoot of the next header
      // (doc/consensus/provable-state.md)
      std::array<std::uint8_t, 20> stateRoot = {};
      // The roots of the databases of index threads 1 to 3. Absent when
      // all three have no row, and only then (isCanonical): a chain that
      // makes no index request signs the bytes it signed before. events0
      // (writeOnly) is not covered: it is not the same on every node.
      std::optional<EventsRoots> eventsRoots;
      // What names the state delta of the block this is the state of:
      // what the header of the next block carries as previousDelta. A
      // state does not hold it, so a snapshot carries it here, under the
      // producers' signatures. Present on every chain whose headers
      // carry previousDelta, which is every chain a node runs; a node
      // refuses a snapshot without it.
      std::optional<StateDeltaRef> headDelta;
      // The one form of a state's checksum: eventsRoots is not there
      // with the three roots of databases without a row. A checksum that
      // is not in it is refused wherever one is taken from outside.
      bool isCanonical() const { return !eventsRoots || *eventsRoots != EventsRoots{}; }
      friend bool operator==(const StateChecksum&, const StateChecksum&) = default;
      PSIO_REFLECT(StateChecksum, serviceRoot, nativeRoot, stateRoot, eventsRoots, headDelta);
   };

   struct StateSignature
   {
      static constexpr std::uint16_t table = 1;
      AccountNumber                  account;
      Claim                          claim;
      std::vector<char>              rawData;
      auto key() const { return psio::to_key(std::tuple{table, primaryIndex, account}); }
      PSIO_REFLECT(StateSignature, account, claim, rawData)
   };

   struct StateSignatureInfo
   {
      StateSignatureInfo(const StateChecksum& info)
      {
         data[0]   = 0x00;
         data[1]   = 0xce;
         data[2]   = 0xa8;
         data[3]   = 'C';
         auto hash = sha256(info);
         std::memcpy(data + 4, hash.data(), hash.size());
      }
      operator std::span<const char>() const { return data; }
      char data[4 + Checksum256{}.size()];
   };

   struct SnapshotFooter
   {
      static constexpr std::uint32_t id = 0xffffffffu;
      std::optional<StateChecksum>   hash;
      std::vector<StateSignature>    signatures;
   };
}  // namespace psibase::snapshot
