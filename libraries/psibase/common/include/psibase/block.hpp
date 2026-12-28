#pragma once

#include <array>
#include <bit>
#include <limits>
#include <psibase/TransactionTree.hpp>
#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/time.hpp>
#include <psio/buffer.hpp>
#include <psio/invariant.hpp>
#include <psio/json.hpp>
#include <psio/mutable_view.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <psio/reflect.hpp>

namespace psibase
{
   using BlockNum = uint32_t;

   // A block's time: whole seconds since 1970 in 32 unsigned bits
   // (TimePointSec32, time.hpp; gofractally/psibase#2581). Everywhere a
   // block's time is carried it is this type: the header, and through it
   // the status row, peer messages and records; index requests; the rows
   // and events of services that keep the time of a block.
   using BlockTime = TimePointSec32;

   // A block's time from a 64-bit count of seconds. No such count becomes
   // a block's time by a cast: a count the 32 bits cannot hold is refused
   // here, not wrapped.
   inline constexpr const char* blockTimeRangeError = "a block's time must be within 1970 to 2106";

   inline BlockTime blockTimeFromSeconds(std::int64_t seconds)
   {
      check(seconds >= 0 && seconds <= std::int64_t{std::numeric_limits<std::uint32_t>::max()},
            blockTimeRangeError);
      return BlockTime{seconds32(static_cast<std::uint32_t>(seconds))};
   }
   inline BlockTime blockTimeFrom(TimePointSec time)
   {
      return blockTimeFromSeconds(time.time_since_epoch().count());
   }

   /// A synchronous call
   ///
   /// An Action represents a synchronous call between services.
   /// It is the argument to [call] and can be fetched using
   /// [getCurrentAction].
   ///
   /// Transactions also contains actions requested by the
   /// transaction authorizers.
   struct Action
   {
      AccountNumber     sender;   ///< Account sending the action
      AccountNumber     service;  ///< Service to execute the action
      MethodNumber      method;   ///< Service method to execute
      std::vector<char> rawData;  ///< Data for the method
      //
      friend bool operator==(const Action&, const Action&) = default;
      // A schema names the type (the custom type "Action"): psibase's
      // schema handlers present it as {sender, service, method, data}.
      PSIO_REFLECT(Action, schemaId("Action"), sender, service, method, rawData)
   };

   struct GenesisService
   {
      AccountNumber     service;
      uint64_t          flags     = 0;
      uint8_t           vmType    = 0;
      uint8_t           vmVersion = 0;
      // What `code` inflates to. `code` is the module as it is stored: one
      // Brotli stream (doc/consensus/claims.md, section 5)
      uint32_t          inflatedSize = 0;
      std::vector<char> code         = {};
      PSIO_REFLECT(GenesisService, service, flags, vmType, vmVersion, inflatedSize, code)
   };

   // The genesis action is the first action of the first transaction of
   // the first block. The action struct's fields are ignored, except
   // rawData, which contains this struct.
   struct GenesisActionData
   {
      std::string                 memo;
      std::vector<GenesisService> services;
      // The chain's debug status (doc/consensus/host-api.md, section 6):
      // set, its services may import writeConsole. Absent is false. It is
      // in the genesis block, so under the chain id, and never changes.
      std::optional<bool> debug;
      PSIO_REFLECT(GenesisActionData, attr(memo, utf8), services, debug)
   };

   struct Claim
   {
      // THE CODE THAT CHECKS THE CLAIM, BY THE HASH OF ITS CODE AS IT IS
      // STORED: all 32 bytes (doc/consensus/claims-build.md, H.2). For a
      // transaction's claim, code the chain holds; for a producer's, code
      // the consensus record lists. 32 zero bytes name no code. No part of
      // the 32 bytes is read by itself, and they are never an account's
      // number. Rust: psibase::Claim::verifier.
      Checksum256       verifier = {};
      std::vector<char> rawData;

      // Whether the claim names no code: its 32 bytes are zero. A producer
      // without a key has such a claim, with the empty proof; a
      // transaction's is refused. Rust: psibase::Claim::names_no_code.
      bool namesNoCode() const { return verifier == Checksum256{}; }

      friend bool operator==(const Claim&, const Claim&) = default;
      PSIO_REFLECT(Claim, verifier, rawData)
   };

   // A claim that names no code (32 zero bytes: what a producer without a
   // key has in the producers' set) has exactly the empty proof
   // (doc/consensus/header-v2.md, section 4, L4): no service is asked,
   // and a proof of one byte or more is refused with this, wherever a
   // proof is held to a claim. Rust: psibase::NO_SERVICE_PROOF.
   inline constexpr std::string_view noServiceProof =
       "a claim that names no service has the empty proof";

   struct ClaimKey
   {
      AccountNumber     service;
      std::vector<char> rawData;
      PSIO_REFLECT(ClaimKey, service, rawData)
   };

   // Rules for TAPOS:
   // * Reference block's number must be either:
   //    * One of the most-recent 128 blocks. For this case, refBlockIndex = blockNum & 0x7f
   //    * A multiple of 8192. For this case, refBlockIndex = (blockNum >> 13) | 0x80
   // * The whole id of that block is part of what the transaction's keys
   //   sign (psibase/claims.hpp, signedHash): a transaction signed for a
   //   block verifies on no chain without that block.
   //
   // The node keeps the whole ids (its record of recent blocks) of:
   // * The most-recent 128 blocks. This allows transactions to depend on other recent transactions.
   // * The most-recent 128 blocks which have block numbers which are a multiple of 8192. This gives
   //   users which sign transactions offline plenty of time to do so.
   //
   // If the blocks are all 1 second apart, then the second case allows up to 12 days to sign and execute
   // a transaction. If the blocks have variable length, then the amount of available time will vary with
   // network activity. If we assume a max sustained block rate of 4 per sec, then this still allows 3 days.
   //
   // A transaction will be rejected if:
   // * It is not sequenced and it is expired, or expires further ahead than
   //   Transact allows (SystemService::hashWindow).
   // * It is sequenced (`sequenced_flag`) and its sequence, carried in
   //   `expiration`, is not above the last one its account used, or is too
   //   far ahead of the block's time, or its reference block is too old
   //   (Transact.hpp; gofractally/psibase#2512).
   // * It references a block that isn't on the current fork, or a block which
   //   is too old. For best results, use the most-recent irreversible block which
   //   meets the criteria.
   struct Tapos
   {
      static constexpr uint16_t do_not_broadcast_flag = 1u << 0;
      // The transaction is SEQUENCED (gofractally/psibase#2512): its
      // `expiration` is not a time but a sequence number of the account
      // that sends its first action, and its lifetime is that of its
      // reference block. Clear: `expiration` is a time. The signer chooses
      // for each transaction. No code may read `expiration` without looking
      // at this flag.
      static constexpr uint16_t sequenced_flag = 1u << 1;
      static constexpr uint16_t valid_flags    = 0x0003;

      TimePointSec expiration;
      uint16_t     flags = 0;
      // The block the transaction names: a slot of the record of recent
      // blocks (psibase/claims.hpp, namedBlock). The block's whole id is
      // part of what a key signs (signedHash), so no part of it is here.
      uint8_t refBlockIndex = 0;
      // The budget for the transaction's proofs: a pattern of the chain's
      // limit (psibase/claims.hpp, claim_gas). 0 where it has no claim.
      uint16_t claimBudget = 0;
      // 13 bytes packed (doc/consensus/claims.md)
      PSIO_REFLECT(Tapos,
                   definitionWillNotChange(),
                   expiration,
                   flags,
                   refBlockIndex,
                   claimBudget)
   };

   // TODO: separate native-defined fields from service-defined fields
   struct Transaction
   {
      Tapos               tapos;
      std::vector<Action> actions;
      std::vector<Claim>  claims;  // TODO: Is there standard terminology that we could use?
      PSIO_REFLECT(Transaction, tapos, actions, claims)
   };

   // TODO: pruning proofs?
   // TODO: compression? There's a time/space tradeoff and it complicates client libraries.
   //       e.g. complication: there are at least 2 different header formats for gzip.
   struct SignedTransaction
   {
      psio::shared_pssz<Transaction> transaction;

      // TODO: Is there standard terminology that we could use?
      std::vector<std::vector<char>> proofs;

      std::optional<std::vector<std::vector<char>>> subjectiveData;
      PSIO_REFLECT(SignedTransaction, transaction, proofs, subjectiveData)
   };

   using TermNum = uint32_t;

   struct BlockHeaderAuthAccount
   {
      AccountNumber codeNum;

      Checksum256 codeHash                                  = {};
      uint8_t     vmType                                    = 0;
      uint8_t     vmVersion                                 = 0;
      friend bool operator==(const BlockHeaderAuthAccount&,
                             const BlockHeaderAuthAccount&) = default;
      PSIO_REFLECT(BlockHeaderAuthAccount, codeNum, codeHash, vmType, vmVersion);
   };

   // The chain's limits on service code. Every limit that decides whether a
   // module is accepted is a member here: admission (admitNativeWasm) enforces
   // each one, the same on every engine, and no engine applies a tighter one
   // of its own. A configuration row is refused if a member exceeds its hard
   // ceiling, the lowest absolute limit of any supported engine for that
   // member: the table is vmOptionCeilings in PsizamPolicy.hpp.
   //
   // The names are the option names of psizam's parser where it has the
   // option (it reads them from this struct by name), and follow that style
   // where it has none. All members are 32-bit; a count limit is the largest
   // count accepted.
   //
   // The record is extensible (no definitionWillNotChange): limits will be
   // added, and the temporary ones removed. It has no variable-size member,
   // so it needs no maxDynamicData.
   struct VMOptions
   {
      static constexpr bool          enable_simd          = true;
      static constexpr bool          enable_bulk_memory   = true;
      static constexpr std::uint32_t stack_usage_for_call = 4096;

      // --- Execution ---
      // Bytes of mutable globals (i32/f32 4, i64/f64 8, v128 16, references 8)
      std::uint32_t max_mutable_global_bytes = 1024;
      // Linear memory, initial and grown, in 64 KiB pages
      std::uint32_t max_pages = 512;  // 32 MiB
      // Table elements, initial and grown
      std::uint32_t max_table_elements = 8192;
      // Stack budget of a transaction, across all the calls it nests. A
      // call takes the function's stack cost from it: the bytes that
      // max_func_local_bytes limits, plus 16. Not an acceptance limit: a
      // function that costs more than is left traps when it is called.
      std::uint32_t max_stack_bytes = 1024 * 1024;

      // --- The module ---
      std::uint32_t max_module_bytes = 8 * 1024 * 1024;
      // Entries per section
      std::uint32_t max_type_section_elements     = 4096;
      std::uint32_t max_import_section_elements   = 256;
      std::uint32_t max_function_section_elements = 20000;
      std::uint32_t max_table_section_elements    = 1;
      std::uint32_t max_memory_section_elements   = 1;
      std::uint32_t max_global_section_elements   = 1024;
      std::uint32_t max_export_section_elements   = 256;
      std::uint32_t max_element_section_elements  = 256;
      std::uint32_t max_data_section_elements     = 16384;
      // Items of one element segment; bytes of one data segment
      std::uint32_t max_element_segment_elements = 65536;
      std::uint32_t max_data_segment_bytes       = 8 * 1024 * 1024;
      // Bytes of an import module name, an import or export name, and a
      // custom section's name
      std::uint32_t max_symbol_bytes = 1024;
      // 1 + over imports and exports: 2 + parameters + results for a
      // function, 1 for anything else
      std::uint32_t max_type_size = 100000;

      // --- A function ---
      std::uint32_t max_function_params  = 64;
      std::uint32_t max_function_results = 16;
      // Parameters plus declared locals
      std::uint32_t max_function_locals = 2048;
      // Bytes of parameters, locals and the deepest operand stack (sizes as
      // for max_mutable_global_bytes): the function's stack cost less 16.
      // This is also the bound on values live at once: a value is at least
      // 4 bytes.
      std::uint32_t max_func_local_bytes = 65536;
      // Bytes of a function body, locals declarations included
      std::uint32_t max_code_bytes = 1024 * 1024;
      std::uint32_t max_br_table_elements = 4096;
      // Blocks, loops and ifs open at once, the function itself included
      std::uint32_t max_nested_structures = 1024;
      // Parameters of a block, loop or if
      std::uint32_t max_block_params = 16;
      // Over the blocks, loops and ifs of a function: (edges into its
      // label) x (locals written inside it + operands the label takes).
      // This bounds the memory a compiler needs for the function, at most
      // about 1 KiB a unit. The definition and the measurements are at
      // vmOptionCeilings (PsizamPolicy.hpp).
      std::uint32_t max_branch_local_pairs = 524'288;

      // --- The module, again ---
      // The sum of that over the functions of a module: what a compiler
      // needs when it compiles them at once
      std::uint32_t max_module_branch_local_pairs = 4'194'304;

      friend auto operator<=>(const VMOptions&, const VMOptions&) = default;
      PSIO_REFLECT(VMOptions,
                   max_mutable_global_bytes,
                   max_pages,
                   max_table_elements,
                   max_stack_bytes,
                   max_module_bytes,
                   max_type_section_elements,
                   max_import_section_elements,
                   max_function_section_elements,
                   max_table_section_elements,
                   max_memory_section_elements,
                   max_global_section_elements,
                   max_export_section_elements,
                   max_element_section_elements,
                   max_data_section_elements,
                   max_element_segment_elements,
                   max_data_segment_bytes,
                   max_symbol_bytes,
                   max_type_size,
                   max_function_params,
                   max_function_results,
                   max_function_locals,
                   max_func_local_bytes,
                   max_code_bytes,
                   max_br_table_elements,
                   max_nested_structures,
                   max_block_params,
                   max_branch_local_pairs,
                   max_module_branch_local_pairs)
   };
   // Every member is a 32-bit integer and nothing else is stored.
   inline constexpr std::size_t vmOptionCount = sizeof(VMOptions) / sizeof(std::uint32_t);
   static_assert(sizeof(VMOptions) == vmOptionCount * sizeof(std::uint32_t));
   /// Every member set to `value`.
   constexpr VMOptions uniformVMOptions(std::uint32_t value)
   {
      std::array<std::uint32_t, vmOptionCount> values;
      values.fill(value);
      return std::bit_cast<VMOptions>(values);
   }

   struct BlockHeaderWasmConfig
   {
      uint32_t    numExecutionMemories = 0;
      VMOptions   vmOptions            = uniformVMOptions(0);
      friend bool operator==(const BlockHeaderWasmConfig&, const BlockHeaderWasmConfig&) = default;
      PSIO_REFLECT(BlockHeaderWasmConfig, numExecutionMemories, vmOptions)
   };

   struct Producer
   {
      AccountNumber name;
      // The key the producer signs blocks with (and, unless `finality` is
      // set, everything else it signs as a producer).
      Claim auth;
      // The key the producer signs for a block's finality with, where that
      // is another key than `auth`: its commit, when the consensus proves
      // finality by one aggregated signature (Consensus::aggregateFinality,
      // gofractally/psibase#2399). Absent: `auth`.
      //
      // A trailing optional: a producer without it has the bytes, and so
      // the consensus the hash, that it had before the member existed.
      std::optional<Claim> finality;

      // The claim that signs for finality
      const Claim& finalityClaim() const { return finality ? *finality : auth; }

      friend bool operator==(const Producer&, const Producer&) = default;
      PSIO_REFLECT(Producer, name, auth, finality);
   };

   struct CftConsensus
   {
      std::vector<Producer> producers;
      friend bool           operator==(const CftConsensus&, const CftConsensus&) = default;
      PSIO_REFLECT(CftConsensus, producers);
   };

   struct BftConsensus
   {
      std::vector<Producer> producers;
      friend bool           operator==(const BftConsensus&, const BftConsensus&) = default;
      PSIO_REFLECT(BftConsensus, producers);
   };

   using ConsensusData = std::variant<CftConsensus, BftConsensus>;

   struct Consensus
   {
      ConsensusData                       data;
      std::vector<BlockHeaderAuthAccount> services;
      BlockHeaderWasmConfig               wasmConfig;
      // How a block's finality is proved (gofractally/psibase#2399).
      //
      // Absent: by one signature of each producer that committed
      // (BlockConfirm::commits), each over its own CommitMessage.
      //
      // Set: by one signature, the sum of the signatures that the producers
      // named by a bitmap each made of the same bytes
      // (AggregateCommitInfo), checked by the listed code of this hash with
      // one call (`verifyAgg`: one signature against several keys): the
      // bare 32 bytes, as a claim names its code
      // (doc/consensus/claims-build.md, H.2). Every producer's
      // finalityClaim() then names this code.
      //
      // It belongs to the consensus, with the producers and the algorithm:
      // a change of it is a change of consensus like any other, through
      // BlockHeader::newConsensus. Whatever makes a Consensus from another
      // one carries it over.
      //
      // A trailing optional: a consensus without it has the bytes and the
      // hash that it had before the member existed.
      std::optional<Checksum256> aggregateFinality;
      friend bool                operator==(const Consensus&, const Consensus&) = default;
      PSIO_REFLECT(Consensus, data, services, wasmConfig, aggregateFinality)
   };

   struct BlockHeaderCode
   {
      uint8_t vmType    = 0;
      uint8_t vmVersion = 0;

      std::vector<uint8_t> code = {};
      PSIO_REFLECT(BlockHeaderCode, vmType, vmVersion, code);
   };

   struct PendingConsensus
   {
      Consensus consensus;
      BlockNum  blockNum;
      PSIO_REFLECT(PendingConsensus, consensus, blockNum)
   };

   // This commits to all the state used to verify block signatures.
   struct JointConsensus
   {
      Consensus                       current;
      std::optional<PendingConsensus> next;
      PSIO_REFLECT(JointConsensus, current, next)
   };

   // TODO: Receipts & Merkles. Receipts need sequence numbers, resource consumption, and events.
   // TODO: Consensus fields
   // TODO: Protocol Activation? Main reason to put here is to support light-client validation.
   // TODO: Are we going to attempt to support light-client validation? Didn't seem to work out easy last time.
   // TODO: Consider placing consensus alg in a service; might affect how header is laid out.
   // Names a state delta: the bytes that take the state after one block to
   // the state after the next (doc/consensus/state-deltas.md, section 4).
   // 40 bytes.
   struct StateDeltaRef
   {
      Checksum256   id   = {};
      std::uint64_t size = 0;
      PSIO_REFLECT(StateDeltaRef, definitionWillNotChange(), id, size)
      friend bool operator==(const StateDeltaRef&, const StateDeltaRef&) = default;
   };

   /// A delta set, as a header reveals it
   /// (doc/consensus/delta-set-attestation.md): the checkpoint it runs
   /// through and its id. 36 bytes, fixed.
   struct DeltaSetRef
   {
      BlockNum    through = 0;
      Checksum256 id      = {};
      friend bool operator==(const DeltaSetRef&, const DeltaSetRef&) = default;
      PSIO_REFLECT(DeltaSetRef, definitionWillNotChange(), through, id)
   };

   /// A producer's commitment to the delta set it has at a checkpoint
   /// (doc/consensus/delta-set-attestation.md, section 3), as a block
   /// includes it. Rust: `psibase::DeltaCommit`.
   struct DeltaCommit
   {
      AccountNumber     producer;
      BlockNum          through = 0;
      Checksum256       commit  = {};
      std::vector<char> proof;
      friend bool       operator==(const DeltaCommit&, const DeltaCommit&) = default;
      PSIO_REFLECT(DeltaCommit, producer, through, commit, proof)
   };

   // `commit` of a DeltaCommit: sha256(set id, producer, through), the
   // producer as the 8 bytes of its number and the checkpoint as 4, both
   // little-endian (44 bytes are hashed). The twin of delta_commit_hash
   // in rust/psibase/src/block.rs.
   Checksum256 deltaCommitHash(const Checksum256& set, AccountNumber producer, BlockNum through);
   // The bytes a DeltaCommit's proof signs: the 16 bytes
   // "psibase.dcommit\0", then producer (8 bytes) and through (4 bytes),
   // both little-endian, and commit (32 bytes): 60 bytes. The first 16
   // keep the signature from being one of anything else the key signs.
   // The verify service is given the sha256 of these, as it is for a
   // block's signature. The twin of delta_commit_signed.
   std::vector<char> deltaCommitSigned(AccountNumber      producer,
                                       BlockNum           through,
                                       const Checksum256& commit);

   // doc/consensus/header-v2.md
   struct BlockHeader
   {
      Checksum256   previous = {};
      BlockNum      blockNum = 0;  // TODO: pack into previous instead?
      BlockTime     time;
      AccountNumber producer;
      TermNum       term = 0;
      BlockNum      commitNum;

      // Holds a sha256 of the current JointConsensus
      Checksum256 consensusState;

      // SHA-256(executionRoot ‖ proofHash): the block's transactions
      // with their subjective data, and their proofs
      // (doc/consensus/block-sections.md, section 2). It does not depend
      // on execution, so that it can be verified early. It is where the
      // Merkle root of the transactions was, and as long.
      Checksum256 trxHash;
      // The merkle root of events generated while processing the block.
      // It is zero-initialized at the start of a block and
      // may be updated by services.
      Checksum256 eventMerkleRoot;

      // If newConsensus is set, activates joint consensus on
      // this block. Joint consensus must not be active already.
      // Joint consensus ends after this block becomes irreversible.
      std::optional<Consensus> newConsensus;
      // This contains the code for authServices
      // It MUST contain all code that was added in this block
      // It MUST NOT contain code that is not in authServices
      // It MAY contain code that is unchanged from the previous block
      // authCode MUST NOT be included when calculating a block hash.
      std::optional<std::vector<BlockHeaderCode>> authCode;
      // The state delta of the block before
      // (doc/consensus/state-deltas.md, section 1): absent in the first
      // block of a chain, present in every other. It IS in the block
      // hash, so the hashed bytes of a header that has it hold the place
      // of authCode (headerWithoutAuthCode).
      std::optional<StateDeltaRef> previousDelta;
      // The delta set this block reveals
      // (doc/consensus/delta-set-attestation.md): absent in every other
      // block, and then the header has the bytes it had.
      std::optional<DeltaSetRef> deltaSet;
      // The root of the deployment tree as this block leaves it
      // (doc/consensus/deployment-directory.md): of every account's code
      // and code entries. It IS in the block hash, in a light record
      // too. The last member, and optional in the bytes, so this type
      // reads and packs a header without it. The rule is a node's: every
      // header of every chain has it, a chain's first block included,
      // and a block whose header has none is refused. (No switch turns
      // the rule on or off. The node program written in C++ does not
      // keep the tree or hold the rule yet: the document says what it
      // lacks.)
      std::optional<Checksum256> deploymentRoot;
      PSIO_REFLECT(BlockHeader,
                   previous,
                   blockNum,
                   time,
                   producer,
                   term,
                   commitNum,
                   consensusState,
                   trxHash,
                   eventMerkleRoot,
                   newConsensus,
                   authCode,
                   previousDelta,
                   deltaSet,
                   deploymentRoot)
   };

   // The bytes a block's id is the hash of, from a header's packed bytes
   // (doc/consensus/header-v2.md, section 2; rule L1: a light-record
   // header is exactly these bytes): the header with authCode absent and
   // every other member as it is. Not "the code cut out": with
   // any later member present the place of authCode stays and
   // holds one byte 00. Nothing is unpacked and packed again: the answer
   // is made of the bytes given. They must be exactly the packing of the
   // header (isExactPssz, L3): a member this program does not know (a
   // place after deploymentRoot) is refused, as a place at the end that holds
   // nothing is. Throws if the bytes are not that.
   // The twin of header_without_auth_code in rust/psibase/src/block_id.rs.
   std::vector<char> headerWithoutAuthCode(std::span<const char> packed);
   // The same bytes without a copy where they are `packed` itself (a
   // header with no place for authCode, as a light record's and the
   // first block's; one whose place holds 00): the answer is `packed` or
   // lies in `storage`.
   std::span<const char> headerWithoutAuthCode(std::span<const char> packed,
                                               std::vector<char>&    storage);
   // The block number of a packed header, and its id (the hash of the
   // bytes above, the number over the first four bytes). L2: this is the
   // id of a header that came as bytes, wherever they lie.
   BlockNum    packedHeaderBlockNum(std::span<const char> packed);
   Checksum256 packedHeaderBlockId(std::span<const char> packed);
   // Where the header's bytes lie in a packed Block (its first member,
   // up to where `transactions` begins), where the block's lie in a
   // packed SignedBlock (up to where `signature` begins), and the
   // header's in a packed SignedBlock. Nothing is copied; the bytes are
   // not held to anything but their own offsets. The twins of
   // packed_block_header_bytes, packed_signed_block_block_bytes and
   // packed_signed_block_header_bytes.
   std::span<const char> packedBlockHeaderBytes(std::span<const char> block);
   std::span<const char> packedSignedBlockBlockBytes(std::span<const char> signedBlock);
   std::span<const char> packedSignedBlockHeaderBytes(std::span<const char> signedBlock);
   // A packed SignedBlock without its auxConsensusData: the block's bytes
   // and the signature's bytes as they lie in `signedBlock`, in a record
   // of those two members (a last member that is absent has no place in
   // the fixed part). For bytes that are exactly a signed block's packing.
   // The twin of packed_signed_block_without_data.
   std::vector<char> packedSignedBlockWithoutData(std::span<const char> signedBlock);

   // The head block of a packed StatusRow as it lies in the row's bytes:
   // the header's bytes and the id the row gives it. Nothing: the row has
   // no head. For bytes that are exactly a status row's packing; nothing
   // is copied but the id. Throws ("the bytes are not those of a status
   // row") where the row's own offsets do not lie in its bytes. The twin
   // of packed_status_head.
   struct PackedStatusHead
   {
      std::span<const char> header;
      Checksum256           blockId;
   };
   std::optional<PackedStatusHead> packedStatusHead(std::span<const char> row);

   // The members of a packed Block as they lie in its bytes
   // (packedBlockParts). Nothing is copied. The twin of PackedBlockParts.
   struct PackedBlockParts
   {
      std::span<const char> header;
      // The packing of the list of transactions
      std::span<const char> transactions;
      // The packing of the list of subjective data
      std::span<const char> subjectiveData;
      std::span<const char> proofHash;
      // The packing of the list of proofs, where the block has the section
      std::optional<std::span<const char>> proofs;
      // The record of failed events, where the block has one
      std::optional<std::span<const char>> failedEvents;
      // The packing of the list of commits to delta sets, where the block
      // has them: what trxHash covers (P of doc/consensus/header-v2.md:
      // the bytes received)
      std::optional<std::span<const char>> deltaCommits;
   };
   // Where the members of a packed Block lie. For bytes that are exactly
   // a block's packing (isExactPssz: members in order, nothing between
   // them); anything else that is found on the way is refused. Nothing is
   // unpacked. The twin of packed_block_parts.
   PackedBlockParts packedBlockParts(std::span<const char> block);

   struct TransactionInfo
   {
      TransactionInfo(const SignedTransaction& trx)
          : transactionId(sha256(trx.transaction.data(), trx.transaction.size())),
            signatureHash(sha256(trx.proofs)),
            subjectiveDataHash((check(!!trx.subjectiveData, "Missing subjective data"),
                                sha256(*trx.subjectiveData)))
      {
      }
      Checksum256 transactionId;
      // TODO: Is there ever a reason to prune an individual signature?
      Checksum256 signatureHash;
      Checksum256 subjectiveDataHash;
      PSIO_REFLECT(TransactionInfo, transactionId, signatureHash, subjectiveDataHash)
   };

   // The hashes of a block's body (doc/consensus/block-sections.md,
   // section 2), fed one transaction at a time in the order the
   // transactions are applied:
   //
   //   executionRoot = the root of the tree of the block's leaves
   //                   (psibase/TransactionTree.hpp): one leaf for each
   //                   transaction, SHA-256(00 id SHA-256(list(S))), then
   //                   one for the record of failed events and one for
   //                   the commits to delta sets, where the block has them
   //   proofHash     = SHA-256(for each: list(P))
   //   trxHash       = SHA-256(executionRoot proofHash)
   //
   // where list(v) is le32(number of items) and then, for each item,
   // le32(its length) and the item, and a transaction's id is the
   // SHA-256 of its packed bytes. The nodes of the tree take the id of
   // the block before (`previous`), so the hashes of a block are made
   // for the place the block has in its chain. The twin of BlockHashes
   // in rust/psibase/src/block_id.rs.
   struct BlockHashes
   {
      // `previous`: the header's, the id of the block before
      explicit BlockHashes(const Checksum256& previous) : tree(previous) {}
      void pushTransaction(std::span<const char>                 transaction,
                           const std::vector<std::vector<char>>& subjectiveData);
      // The same of a packed block: the items are fed from where they
      // lie in its bytes and nothing is unpacked. It feeds what the form
      // above feeds for the list the view unpacks to.
      void pushTransaction(std::span<const char>                           transaction,
                           psio::pssz_view<std::vector<std::vector<char>>> subjectiveData);
      // The block's record of failed events, after its last transaction
      // (doc/consensus/header-v2.md, section 10): a leaf of its own kind.
      // A block without the section has no such leaf.
      void pushFailedEvents(std::span<const char> record);
      // The block's commits to delta sets (the PSSZ of the list), after
      // its last transaction and its record of failed events: a leaf of
      // its own kind. A block without the section has no such leaf.
      void pushDeltaCommits(std::span<const char> packed);
      void pushProofs(const std::vector<std::vector<char>>& proofs);
      // (of a packed block, as pushTransaction)
      void pushProofs(psio::pssz_view<std::vector<std::vector<char>>> proofs);
      // Both, of a transaction that has its subjective data (absent
      // counts as none)
      void        push(const SignedTransaction& trx);
      TreeHash    executionRoot() const { return tree.root(); }
      Checksum256 proofHash() const { return proofs.digest(); }
      Checksum256 trxHash() const { return trxHashOf(executionRoot(), proofHash()); }
      static Checksum256 trxHashOf(const TreeHash& executionRoot, const Checksum256& proofHash)
      {
         return psibase::trxHashOf(executionRoot, proofHash);
      }

     private:
      TransactionTree tree;
      Sha256Stream    proofs;
   };

   // doc/consensus/block-sections.md, section 1. The three sections have
   // one entry for each transaction of the block, in the order the
   // transactions were applied: entry i of each is what a
   // SignedTransaction holds for transaction i.
   struct Block
   {
      BlockHeader header;
      // The packed transactions, as they were signed
      std::vector<psio::shared_pssz<Transaction>> transactions;
      // What each transaction's subjective calls returned, one item a
      // call. Every transaction has an entry: one that made no call has
      // the empty list.
      std::vector<std::vector<std::vector<char>>> subjectiveData;
      // The hash of the proofs section, whether or not it is there
      Checksum256 proofHash = {};
      // One proof for each claim of each transaction. Last and optional:
      // a block without its proofs section is the block's bytes without
      // it.
      std::optional<std::vector<std::vector<std::vector<char>>>> proofs;
      // The block's record of failed events (index requests that an
      // index service did not index): a section of its own, written when
      // the index threads have finished the block. Present exactly when
      // an index request of the block failed. The header's trxHash
      // covers it through the transaction tree (header-v2.md, section 10).
      std::optional<std::vector<char>> failedEvents;
      // The commits to delta sets this block includes
      // (delta-set-attestation.md, C2), in the order the block applies
      // them. Present exactly when the block includes one. The header's
      // trxHash covers the section through the transaction tree, after the
      // record of failed events.
      std::optional<std::vector<DeltaCommit>> deltaCommits;
      PSIO_REFLECT(Block,
                   header,
                   transactions,
                   subjectiveData,
                   proofHash,
                   proofs,
                   failedEvents,
                   deltaCommits)

      // Transaction i as a SignedTransaction (with its subjective data;
      // with its proofs if the block has the section)
      SignedTransaction signedTransaction(std::size_t i) const;
      // The root of the block's tree: over the two sections that are
      // always there and, where the block has them, its record of failed
      // events and its commits to delta sets; under the header's
      // `previous`
      TreeHash executionRoot() const;
      // The hash of a proofs section
      static Checksum256 proofHashOf(const std::vector<std::vector<std::vector<char>>>& proofs);
      // The body check (block-sections.md, section 3 and R7): the three
      // sections have one length, proofHash is the hash of the proofs
      // section if it is there, and the header's trxHash is the hash of
      // the two. Needs nothing but the block.
      bool bodyMatchesHeader() const;
      // The same check of a packed block, read through its view: for
      // bytes that are exactly a block's packing it says what
      // bodyMatchesHeader() says of the block they unpack to, and it
      // unpacks no part of it. Every part is hashed as it lies in the
      // bytes given (P of doc/consensus/header-v2.md): the transactions,
      // the subjective data, the record of failed events and the commits
      // to delta sets, which executionRoot() packs again. A node holds
      // each block it receives to its header with this
      // (received_body_matches_header in the Rust node), and a block of
      // many transactions is not unpacked for it.
      static bool bodyMatchesHeader(psio::pssz_view<Block> packed);
   };

   /// TODO: you have signed block headers, not signed blocks
   struct SignedBlock
   {
      Block             block;  // TODO: shared_view_ptr?
      std::vector<char> signature;
      // Contains additional signatures if required by the consensus algorithm
      std::optional<std::vector<char>> auxConsensusData;
      PSIO_REFLECT(SignedBlock, block, signature, auxConsensusData)
   };

   // What the exactness of a block's bytes is that of (exactPssz.hpp):
   // the block with each transaction as the list of bytes it is on the
   // wire. The inside of a transaction is held to its own validation,
   // and its id and signatures are over its bytes as carried; the lists
   // around the transactions, the header and every other part are held
   // to their packing. Member for member the records above.
   namespace detail
   {
      struct BlockExactShape
      {
         BlockHeader                                                header;
         std::vector<std::vector<char>>                             transactions;
         std::vector<std::vector<std::vector<char>>>                subjectiveData;
         Checksum256                                                proofHash = {};
         std::optional<std::vector<std::vector<std::vector<char>>>> proofs;
         std::optional<std::vector<char>>                           failedEvents;
         std::optional<std::vector<DeltaCommit>>                    deltaCommits;
         PSIO_REFLECT(BlockExactShape,
                      header,
                      transactions,
                      subjectiveData,
                      proofHash,
                      proofs,
                      failedEvents,
                      deltaCommits)
      };
      struct SignedBlockExactShape
      {
         BlockExactShape                  block;
         std::vector<char>                signature;
         std::optional<std::vector<char>> auxConsensusData;
         PSIO_REFLECT(SignedBlockExactShape, block, signature, auxConsensusData)
      };
      static_assert(psio::reflect<BlockExactShape>::member_count ==
                    psio::reflect<Block>::member_count);
      static_assert(psio::reflect<SignedBlockExactShape>::member_count ==
                    psio::reflect<SignedBlock>::member_count);
   }  // namespace detail
   template <>
   struct ExactShape<Block>
   {
      using type = detail::BlockExactShape;
   };
   template <>
   struct ExactShape<SignedBlock>
   {
      using type = detail::SignedBlockExactShape;
   };
   // (a block's transactions as a part of their own: a stored block's)
   template <>
   struct ExactShape<std::vector<psio::shared_pssz<Transaction>>>
   {
      using type = std::vector<std::vector<char>>;
   };

   struct BlockInfo
   {
      BlockHeader header;
      Checksum256 blockId;

      BlockInfo()                 = default;
      BlockInfo(const BlockInfo&) = default;

      BlockInfo(const BlockHeader& h) : header(h), blockId{makeBlockId(header)}
      {
         auto* src  = (const char*)&header.blockNum + sizeof(header.blockNum);
         auto* dest = blockId.data();
         while (src != (const char*)&header.blockNum)
            *dest++ = *--src;
      }

      BlockInfo(const Block& b) : BlockInfo{b.header} {}
      // L2: the header and id of a header that came as bytes (a block's,
      // a stored row's, a record's). The id is the hash of THOSE bytes,
      // with authCode cut out of them if it is there
      // (packedHeaderBlockId); the header is read from them and never
      // packed again. Refused unless the bytes are exactly a packed
      // header (L3). The twin of BlockInfo::from_packed.
      static BlockInfo   fromPacked(std::span<const char> header);
      static Checksum256 makeBlockId(BlockHeader header);
      PSIO_REFLECT(BlockInfo, header, blockId)
   };

   // What every producer signs for a block's finality when the consensus
   // proves it by one aggregated signature (Consensus::aggregateFinality):
   // 36 bytes, `00 ce a8 'F'` and the block's id. The same bytes for every
   // producer, which is what lets their signatures be added up; a
   // CommitMessage, which names its signer, is different for each.
   //
   // What is handed to the verify service is the SHA-256 of these bytes, as
   // for every other signature of a producer.
   struct AggregateCommitInfo
   {
      explicit AggregateCommitInfo(const Checksum256& blockId)
      {
         data[0] = 0x00;
         data[1] = 0xce;
         data[2] = 0xa8;
         data[3] = 'F';
         std::memcpy(data + 4, blockId.data(), blockId.size());
      }
      operator std::span<const char>() const { return data; }
      char data[4 + decltype(BlockInfo::blockId){}.size()];
   };

   struct BlockSignatureInfo
   {
      BlockSignatureInfo(const BlockInfo& info)
      {
         data[0] = 0x00;
         data[1] = 0xce;
         data[2] = 0xa8;
         data[3] = 'B';
         std::memcpy(data + 4, info.blockId.data(), info.blockId.size());
      }
      operator std::span<const char>() const { return data; }
      static_assert(decltype(BlockInfo::blockId){}.size() != 0);
      char data[4 + decltype(BlockInfo::blockId){}.size()];
   };

}  // namespace psibase

// The GraphQL name of the union
namespace psio::graphql
{
   template <typename T>
   struct type_name;
   template <>
   struct type_name<psibase::ConsensusData>
   {
      static constexpr std::string_view value = "ConsensusData";
   };
}  // namespace psio::graphql
