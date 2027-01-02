#pragma once

#include <psibase/block.hpp>

namespace psibase
{
   /// Identify database to operate on
   ///
   /// Native functions expose a set of databases which serve
   /// various purposes. This enum identifies which database to
   /// use when invoking those functions.
   enum class DbId : uint32_t
   {
      /// Services should store their tables here
      ///
      /// The first 64 bits of the key match the service.
      service,

      /// Data for RPC
      ///
      /// Write-only during transactions, and read-only during RPC.
      /// Individual nodes may modify this database, expire data from this
      /// database, or wipe it entirely at will.
      ///
      /// The first 64 bits of the key match the service.
      writeOnly,

      /// Tables used by native code
      ///
      /// This database enforces constraints during write. Only
      /// writable by privileged services, but readable by all
      /// services.
      ///
      /// Some writes to this database indicate chain upgrades. If a
      /// privileged service writes to a table that an older
      /// node version doesn't know about, or writes new fields
      /// to an existing table that an older node doesn't know about,
      /// then that node will reject the write. If the producers
      /// accepted the write into a block, then the node will stop
      /// following the chain until it's upgraded to a newer version.
      native,

      /// Block log
      ///
      /// Transactions don't have access to this, but RPC does.
      blockLog,

      /// block signatures
      blockProof,

      /// [[doc(hidden)]]
      /// Not accessible to WASM. During joint consensus, this holds a
      /// subset of native as of the last irreversible block. Outside
      /// joint consensus, it is empty.
      prevAuthServices,

      /// What services and the node committed to: a path, 20 bytes, to the
      /// hash of its value, 20 bytes
      ///
      /// Not accessible to WASM: a service adds to it with `merkleSet`. It
      /// is state: in state deltas and in snapshots.
      merkleRows,

      /// The tree over `merkleRows` as a node stores it
      ///
      /// Not accessible to WASM, and in no delta and no snapshot: a node can
      /// make it from the rows.
      merkleTree,

      /// [[doc(hidden)]]
      numChainDatabases,

      /// The `events` database of index thread 1
      ///
      /// Written only by the index services that run on that thread, which
      /// see it as their standard database and never by this number; read
      /// by everything else, by this number, as the block before left it.
      ///
      /// The database of index thread `t` (1 to 3) has the number
      /// `16 + t`. Thread 0 is the history index and its database is
      /// `writeOnly`; 16 is not a database, and not one a service may open.
      events1 = 17,

      /// The `events` database of index thread 2
      events2,

      /// The `events` database of index thread 3
      events3,

      /// [[doc(hidden)]]
      beginIndependent = 64,

      /// Data that is not part of consensus
      ///
      /// Only accessible to subjective services and during RPC. Doesn't
      /// undo from aborting transactions, aborting blocks, or forking
      /// blocks. Individual nodes may modify this database or wipe
      /// it entirely at will. Can only be accessed within
      /// `PSIBASE_SUBJECTIVE_TX`.
      ///
      /// The first 64 bits of the key match the service. Services are
      /// not allowed to read or write keys belonging to other services.
      subjective = beginIndependent,

      /// Subjective tables used by native code
      ///
      /// Not fully implemented yet and not available to services. Doesn't
      /// undo from aborting transactions, aborting blocks, or forking
      /// blocks.
      nativeSubjective,

      /// [[doc(hidden)]]
      endPersistent,

      /// Data that is not part of consensus and is not preserved when the server exits
      session = endPersistent,

      /// Native subjective tables that are not preserved when the server exits
      nativeSession,

      /// [[doc(hidden)]]
      endIndependent,

      /// Subjective tables that are local to the transaction/query/callback
      /// context
      temporary = endIndependent,

      /// [[doc(hidden)]]
      beginNodeRecords = 96,

      /// Node records: proofs that blocks are irreversible
      ///
      /// Written by the node when a block becomes irreversible on it; never
      /// by a service. Not part of consensus and not part of the chain's
      /// state. Readable by privileged services in RPC and callback modes.
      ///
      /// Key: the number of the block a proof is of, as in `blockLog`.
      /// Value: the node's `BlockConfirm` of that block, as it holds it.
      /// A node has a row only for a block it holds a proof of, and drops
      /// rows after a time, except a proof that a producer change rests on.
      blockConfirm = beginNodeRecords,

      /// Node records: one row for each change of the producers
      ///
      /// Key: the number of the block that started the change. Value:
      /// `ProducerChangeRecord`. Kept for good. Written and read as
      /// `blockConfirm` is.
      producerChange,

      /// Node records: the header of the chain's first block (block 2)
      ///
      /// One row; its key is the block's number. Value: the header packed
      /// without `authCode`; its id is the chain id. Written and read as
      /// `blockConfirm` is.
      firstBlock,

      /// Node records: one row for each block that reveals a delta set
      ///
      /// Key: the number of the block whose header has `deltaSet`. Value:
      /// `DeltaRevealRecord`: the headers from that block to one the node
      /// holds a proof of finality of, and the proof. Kept for good
      /// (doc/consensus/delta-set-attestation.md, rule L1). Written and
      /// read as `blockConfirm` is.
      deltaReveal,

      /// [[doc(hidden)]]
      endNodeRecords,
   };
   // The named databases. In text (JSON) a `DbId` is its name; in PSSZ and
   // in a key it is its number. `numChainDatabases` and the range markers
   // are not databases and have no name.
   PSIO_REFLECT_ENUM(DbId,
                     service,
                     writeOnly,
                     native,
                     blockLog,
                     blockProof,
                     prevAuthServices,
                     merkleRows,
                     merkleTree,
                     events1,
                     events2,
                     events3,
                     subjective,
                     nativeSubjective,
                     session,
                     nativeSession,
                     temporary,
                     blockConfirm,
                     producerChange,
                     firstBlock,
                     deltaReveal)

   /// Whether the database is one of the node's records: written by the
   /// node alone, read by privileged services outside blocks.
   constexpr bool isNodeRecord(DbId db)
   {
      return db >= DbId::beginNodeRecords && db < DbId::endNodeRecords;
   }

   inline constexpr uint32_t numChainDatabases = ((uint32_t)DbId::numChainDatabases);
   inline constexpr uint32_t numIndependentDatabases =
       ((std::uint32_t)DbId::endIndependent) - ((std::uint32_t)DbId::beginIndependent);

   std::string to_string(DbId);

   enum class KvMode : std::uint8_t
   {
      none      = 0,
      read      = 1,
      write     = 2,
      readWrite = 3,
   };

   enum KvHandle : std::uint32_t
   {
      invalid = 0xffffffffu,
   };

   /// What an execution has stored and freed so far, in billed bytes
   /// (gofractally/psibase#2437, doc/consensus/storage-billing.md). The node
   /// counts it in kvPut and kvRemove; all four numbers start at zero with
   /// the execution and only grow.
   ///
   /// The objective pair is the databases `service` and `native` together.
   /// The write-only pair is bytes written, not a net: the node never reads
   /// the row a write-only put replaces, so every put adds the row's whole
   /// cost and `writeOnlyRemoved` stays zero.
   struct StorageUsage
   {
      std::uint64_t objectiveAdded   = 0;
      std::uint64_t objectiveRemoved = 0;
      std::uint64_t writeOnlyAdded   = 0;
      std::uint64_t writeOnlyRemoved = 0;

      friend bool operator==(const StorageUsage&, const StorageUsage&) = default;
      PSIO_REFLECT(StorageUsage,
                   definitionWillNotChange(),
                   objectiveAdded,
                   objectiveRemoved,
                   writeOnlyAdded,
                   writeOnlyRemoved)
   };

   enum class EventDb : std::uint8_t
   {
      historyEvent,
      merkleEvent,
   };
}  // namespace psibase
