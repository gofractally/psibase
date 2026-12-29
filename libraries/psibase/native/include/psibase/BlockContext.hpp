#pragma once

#include <array>
#include <chrono>
#include <concepts>
#include <functional>
#include <map>
#include <optional>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/claims.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/log.hpp>
#include <psibase/trace.hpp>
#include <stdexcept>
#include <string>

namespace psibase
{
   struct UsageRecord;
   // A block producer is not ready to apply a transaction from its queue in
   // the block it has open: the transaction needs service code this node has
   // not compiled (WasmCache::mustDefer). Nothing about the transaction: it
   // has no trace and no result, nobody is told it failed, and it is offered
   // again in a later block.
   struct TransactionDeferred : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };

   // The low 24 bits of a sequence number (getSequence) are the count
   inline constexpr std::uint32_t maxSequenceCount = (std::uint32_t{1} << 24) - 1;
   // How many sequence numbers one execution may take (a transaction, a
   // trial run of one, an index request, a block-end call): its share. The
   // count of a block is everybody's, and a call costs its caller little:
   // without a share one transaction took every number of its block, and
   // every later transaction of that block failed
   // (gofractally/psibase#2655). The call past the share fails the caller's
   // own execution. To use up a block's 2^24 numbers now takes
   // 2^24 / 1024 = 16,384 executions in that block.
   inline constexpr std::uint32_t sequenceShare = 1024;

   struct BlockContext
   {
      ~BlockContext();
      SystemContext&    systemContext;
      Database          db;
      WriterPtr         writer;
      Database::Session session;
      // Usage metering (gofractally/psibase#2270): the record that the work
      // done in this context is charged to, and that is remembered as the
      // origin of every run posted from it. Set by whoever creates the
      // context for a request, a socket message or a posted run. Always
      // null in a context that produces or applies a block: nothing on the
      // consensus path reads or writes it.
      std::shared_ptr<UsageRecord> usage;
      Block             current           = {};
      bool              isProducing       = false;
      bool              isReadOnly        = false;
      bool              isGenesisBlock    = false;
      // In the genesis block: the debug status of the genesis record, once
      // a genesis action has run.
      std::optional<bool> genesisDebug;
      bool              needGenesisAction = false;
      bool              started           = false;
      bool              active            = false;
      // The chain's limit on the transaction bytes in one block (ConfigRow),
      // as of the start of this block, and how many this block holds so far.
      std::uint32_t maxBlockSize     = 0;
      std::uint64_t transactionBytes = 0;

      // What a transaction counts for against maxBlockSize: its packed size
      // plus its proofs. Subjective data is left out; the producer adds it
      // while executing, after it has decided the transaction fits.
      static std::uint64_t blockBytes(const SignedTransaction& trx);
      // Whether the block being produced may take this transaction too. The
      // first transaction always fits.
      bool fits(const SignedTransaction& trx) const;
      // What the block held once it was started: the startBlock transaction
      // every block after genesis begins with. A block the producer fills
      // is therefore never empty when the queue is read.
      std::uint64_t startBytes = 0;
      // Whether any block under the present limit can take this transaction
      // from the queue. One that cannot must be failed, not kept for the
      // next block: it would be offered first there too and nothing behind
      // it would ever run (gofractally/psibase#2319).
      bool fitsAlone(const SignedTransaction& trx) const;
      // The rule a received block must satisfy: its transactions total at
      // most maxBlockSize, unless it holds a single transaction or is the
      // genesis block. Throws otherwise.
      void checkBlockSize() const;
      // Events (gofractally/psibase#2311). The chain's limit for each kind
      // as of the start of this block and how many of each the block has
      // emitted so far. Counted on every node and in every kind of run, so
      // that all nodes agree on what fits; the events themselves are kept
      // only in `uiEvents`, every kind together in the order emitted.
      std::array<std::uint32_t, numEventKinds> maxEvents = {};
      using EventMark                                     = std::array<std::uint32_t, numEventKinds>;
      EventMark eventCount                                = {};
      // Set before start() by whoever executes a block that may become the
      // head (ForkDb): start() then asks the node's hub for a buffer.
      // Otherwise, and on a node that does not serve UI events, there is no
      // buffer and an emit copies nothing.
      bool                          keepUiEvents = false;
      // Where the events of each transaction that succeeded are streamed
      // (the hub that gave the buffer), if anywhere
      UiEventHub* streamTo = nullptr;
      std::unique_ptr<UiEventBlock> uiEvents;
      // The history index of this block (gofractally/psibase#2311): built
      // by the chain's indexer thread from `uiEvents` while the block
      // executes. beginIndexing is called once the block has a buffer
      // (start() does it for a block that keeps events; a tester's block
      // gets its buffer afterwards and calls it then). publishEvents after
      // each transaction that succeeded. writeRevision waits for the index
      // and stores it with the block's state.
      void          beginIndexing();
      void          publishEvents();
      std::uint64_t indexing = 0;  // EventIndexer's name for this block; 0: not indexed
      // Runs an action of the `events` service for the indexer (its own
      // BlockContext, on its own thread)
      bool execIndexerAction(Action&& action);
      // Set by the eventsWait host function when it tells the indexer the
      // block is over
      bool indexerFinished = false;
      // One event of the transaction that began at `transactionStart`.
      // Throws if the block cannot take it.
      void emitEvent(AccountNumber         service,
                     EventKind             kind,
                     std::span<const char> event,
                     const EventMark&      transactionStart);
      // Forgets what was emitted since the mark: the transaction failed.
      void rollbackEvents(const EventMark& mark, const UiEventBlock::Mark& streamed);
      // Where the ring stands, for a transaction to return to
      UiEventBlock::Mark streamedEvents() const;

      // Sequence numbers (getSequence, gofractally/psibase#2580): how many
      // the block has given so far. In memory only: 0 when a block starts,
      // before its block-start transaction, and put back to what it was
      // when a transaction began if that transaction is not in the block,
      // so a node that never ran the transaction counts the same. The
      // largest count a call may return is maxSequenceCount; the call
      // after it fails its transaction.
      // On an index thread the context is the thread's for one block: it
      // has that block's time, counts from 0, and a request that fails puts
      // back what it took (IndexThreads.cpp).
      std::uint32_t sequenceCount = 0;

      // Index requests (indexEvent; psibase/indexRequests.hpp, the Rust
      // node's INDEX-THREADS.md, "Index requests"). How many the block has
      // made: the next one's number. Counted on every node and in every
      // kind of run, like the other events.
      std::uint32_t indexEventCount = 0;
      // What indexEventCount was when the transaction being executed began
      std::uint32_t indexTxStart = 0;
      // The sum of the gas stated in the index requests of the transaction
      // being executed (indexGasStated): what it is billed for them.
      std::uint64_t indexGasStated = 0;
      // The block's index requests so far to the thread of the services
      // that cannot fail, what that was when the transaction being executed
      // began, and the most a block and a transaction may make
      // (IndexConfigRow, as the block before left it).
      std::uint32_t cannotFailCount   = 0;
      std::uint32_t cannotFailTxStart = 0;
      // How many transactions the block has applied (IndexRequest::trxNum)
      std::uint32_t transactionsApplied   = 0;
      std::uint32_t maxCannotFailPerBlock = IndexConfigRow::defaultCannotFailEventsPerBlock;
      std::uint32_t maxCannotFailPerTransaction =
          IndexConfigRow::defaultCannotFailEventsPerTransaction;
      // Which services were index services that cannot fail when the block
      // began, as far as this block has asked.
      std::map<AccountNumber, bool> cannotFailServices;
      // The block's index requests, those of each index thread in the
      // order they were made: what the block's index work runs.
      std::array<std::vector<IndexRequest>, numIndexThreads> indexRequests;
      // An index request of the transaction being executed (indexEvent):
      // numbers it and keeps it for its index thread. Returns its number in
      // the block. Throws if the block cannot take it: the second of the
      // two parts of the rule of which calls are refused (the first is
      // indexRequestRefusal). TransactionDeferred where a producer puts the
      // transaction off instead.
      std::uint32_t emitIndexEvent(AccountNumber                        emitter,
                                   std::uint64_t                        gas,
                                   std::uint32_t                        thread,
                                   AccountNumber                        service,
                                   std::span<const char>                key,
                                   std::optional<std::span<const char>> value);
      // Where the block's index requests stand, for a transaction to
      // return to, and the return: a transaction that is not in the block
      // leaves no request, and its numbers are the next transaction's.
      struct IndexMark
      {
         std::uint32_t                            events     = 0;
         std::uint32_t                            cannotFail = 0;
         std::array<std::size_t, numIndexThreads> requests   = {};
      };
      IndexMark indexMark() const;
      void      rollbackIndexRequests(const IndexMark& mark);
      // The root of the block's index work (indexSetRoot): the chain's
      // root service as the block before left it (IndexConfigRow; none:
      // no root), what it has reported in this block, and whether the
      // index service running now is one that cannot fail.
      std::optional<AccountNumber> indexRootService;
      std::optional<Checksum256>   indexRoot;
      bool                         indexCannotFail = false;
      // The record of failed events a received block came with
      // (Block::failedEvents), read before the block's first transaction
      // and held to at the join: how many index requests it is of, and
      // one bit a request, set for a failed one. No count: the block came
      // without the section, which says that none of its events failed.
      std::optional<std::uint32_t> indexRecordCount;
      std::vector<std::uint64_t>   indexRecordFailed;
      // For a test of the rule: the counts a call finds, as if the block
      // and the transaction had made that many
      void indexCountsForTest(std::uint32_t events,
                              std::uint32_t eventsByTransaction,
                              std::uint32_t cannotFail,
                              std::uint32_t cannotFailByTransaction);
      // The block is the head: its events, for UiEventHub::publish. Null if
      // none were kept.
      std::unique_ptr<UiEventBlock> takeUiEvents(const Checksum256& blockId);
      // Adds the node's own event for this block (BlockEvent) to what is
      // kept, as its last. For a node, before it publishes the block; a
      // test reads only what services emitted.
      static void addBlockEvent(UiEventBlock& events, const BlockHeader& header);
      // That event, packed
      static std::vector<char> blockEvent(const BlockHeader& header, const Checksum256& blockId);

      // Both of these are supersets of the actual values,
      // as they are not reverted when a transaction fails.
      std::set<AccountNumber>     modifiedAuthAccounts;
      std::set<CodeByHashKeyType> removedCode;
      // The block follows the end of a change of consensus, and the verify
      // services of the state are not the ones of the consensus: the block
      // announces them, so it announces no change of the producers
      // (doc/consensus/header-v2.md, L5).
      bool servicesChangeDue = false;

      // The hash of this state's limits for proofs, as the row is stored
      // (claimRunContext). Made on first use: a context that checks
      // claims is at one state.
      std::optional<Checksum256> proofLimitsId;

      // Set by a block producer around a transaction it took from its queue
      // (ForkDb::pushTransaction): the transaction is not to compile service
      // code or wait for a compile, at the write of a code row or at the
      // first execution of a service. If it would, exec throws
      // TransactionDeferred: at once where the code has to be executed, at
      // the end of the transaction where it was only stored (so that one
      // deferral starts the compile of everything the transaction stores).
      // Not set for boot blocks or by the tester, which
      // have no later block to defer to and no speculative run to have
      // compiled anything: they compile where they need the module.
      bool deferUncompiledCode = false;
      // Why the transaction being executed was deferred, set where that is
      // decided: exec tells a deferral from a failure by this and not by
      // the exception, which has passed through the engine by then.
      std::optional<std::string> deferral;

      loggers::common_logger trxLogger;
      // "Transaction succeeded" at info instead of debug. A node counts
      // its transactions and does not tell each one
      // (gofractally/psibase#2401); a tool whose log is the account of a
      // test's transactions (psitest) sets this once, before any thread
      // executes a transaction.
      static inline bool logEveryTransaction = false;

      BlockContext(SystemContext&                  systemContext,
                   std::shared_ptr<const Revision> revision,
                   WriterPtr                       writer,
                   bool                            isProducing);

      BlockContext(SystemContext&                  systemContext,
                   std::shared_ptr<const Revision> revision);  // Read-only mode

      void checkActive() { check(active, "block is not active"); }

      // The head block as a service running in this context sees it (the
      // status row of this context's state). For a query or a posted run
      // that is the block the state was read from; for a block being
      // built, the one before it, until the block is complete (onBlock
      // sees the block itself). Empty before the chain has a block.
      std::optional<BlockStamp> headStamp();

      StatusRow start(std::optional<BlockTime> time     = {},
                      AccountNumber            producer = {},
                      TermNum                  term     = {},
                      BlockNum                 irr      = {});
      // A time of another width or unit is not taken: std::chrono would
      // cut a 64-bit count of seconds to a block's 32 bits without a word
      // (time.hpp). It becomes a block's time by blockTimeFrom or
      // blockTimeFromSeconds (block.hpp), which refuse what does not fit.
      // (This is the one way a block made here gets its time; ForkDb's
      // start_block hands its arguments on to it.)
      template <typename Duration>
         requires(!std::same_as<Duration, BlockTime::duration>)
      StatusRow start(std::chrono::time_point<std::chrono::system_clock, Duration>,
                      AccountNumber = {},
                      TermNum       = {},
                      BlockNum      = {}) = delete;
      void      start(Block&& src);
      void      callStartBlock();
      void      callOnBlock();
      void      callOnTransaction(const Checksum256& id, const TransactionTrace& trace);
      std::optional<SignedTransaction> callNextTransaction();
      // \post The size of the result is the number of proofs in the
      // transaction. Entries that cannot be filled (including due to
      // errors) will be set to zero.
      std::vector<Checksum256>                 callPreverify(const SignedTransaction& trx);
      // False if the row's continuation failed, also when given the
      // outcome alone: the row is then removed, by the node.
      // What the check of a pushed transaction made (checkPushed): the
      // tokens of the claims' runs, 32 bytes each in the order of the
      // claims (none where the transaction was refused, or where none
      // were asked for), how many claims were run, and their time.
      struct PushedChecked
      {
         std::vector<unsigned char> tokens;
         std::uint64_t              runs = 0;
         std::chrono::nanoseconds   time{0};
      };
      // The check a row of the mode verifyTransaction asks for
      // (BlockContext.cpp): checkProofs as a pre-check
      PushedChecked checkPushed(std::span<const char>             packed,
                                std::optional<RunClock::duration> limit,
                                bool                              withTokens,
                                TransactionTrace&                 trace);
      bool callRun(psio::pssz_view<RunRow> row,
                   std::optional<std::chrono::microseconds> proofTimeout = std::nullopt);
      void reportSpeculativeCompile(std::uint64_t run, std::chrono::nanoseconds time);
      // Tests only: what reportSpeculativeCompile reported.
      std::function<void(std::uint64_t, std::chrono::nanoseconds)> speculativeCompileHook;
      void                                     callTimer(psio::pssz_view<TimerRow> row);
      Checksum256                              makeEventMerkleRoot();
      // The hashes of the block's body, fed as transactions join it or
      // are replayed (doc/consensus/block-sections.md, section 2)
      BlockHashes hashes{Checksum256{}};
      // The sections are a block's that was given whole (start(Block&&)):
      // whether it has a proofs section is as it came
      bool receivedBody = false;
      // Attesting delta sets (doc/consensus/delta-set-attestation.md,
      // section 9, "The rules, as a block is applied"). start applies
      // them before the block's first transaction (psibase/deltaAttest.hpp):
      // C8 and C9's record for every block, and for a block that was
      // given (start(Block&&)) its commits to delta sets and the set its
      // header reveals; one that breaks a rule refuses the block. A block
      // made here has what it was offered (attestDeltaSets) and its state
      // takes; one that was offered nothing has neither commits nor a
      // reveal.
      //
      // The block start(Block&&) was given, while it starts
      const Block* receivedForAttest = nullptr;
      // What the block this node makes is offered, until it starts
      struct OfferedForAttest
      {
         std::vector<DeltaCommit> commits;
         std::vector<DeltaSetRef> known;
      };
      std::optional<OfferedForAttest> offeredForAttest;
      // What the block this node makes may include of attesting delta
      // sets: the commits the node holds, of which the block takes those
      // that are valid in it (at most one of a producer:
      // deltaAttest::takeCommits), and the sets the node knows the id
      // of, of which the block reveals the newest that its state lets it
      // (C6: deltaAttest::newestRevealable). Before start. A block made
      // without this includes nothing. The twin of attest_delta_sets in
      // rust/node/psinode-native/src/block_context.rs.
      void attestDeltaSets(std::vector<DeltaCommit> commits, std::vector<DeltaSetRef> known);
      // State deltas (doc/consensus/state-deltas.md). A node sets
      // makeDelta before start: the block's header then names
      // previousDelta, this node's own delta of the block before (none
      // for the first block), a received block whose header names
      // another is refused, and writeRevision leaves the block's own
      // delta in `delta` and what names it in `deltaRef`. Without it
      // (a tester's chain) a header carries what it is given and no
      // delta is made or checked.
      bool                         makeDelta = false;
      std::optional<StateDeltaRef> previousDelta;
      // The root of the deployment tree in the header of the block before
      // this one, and for a chain's first block the root of the tree with
      // no leaf: what the end of this block starts from (start sets it;
      // doc/consensus/deployment-directory.md, 6.3)
      Checksum256                  deploymentPrevious = {};
      std::vector<unsigned char>   delta;
      StateDeltaRef                deltaRef{};
      void                         makeStateDelta();
      // The block's row of the block log. Set before writeRevision: the
      // row the block came in from a peer, written as it came
      // (doc/consensus/block-sections.md, W4). Not set: writeRevision
      // makes the row and leaves it here.
      std::shared_ptr<const std::vector<char>> storedRow;
      void addToBlock(SignedTransaction&& trx);
      std::pair<ConstRevisionPtr, Checksum256> writeRevision(
          const Prover&,
          const Claim&,
          const ConstRevisionPtr& prevAuthServices = nullptr);

      // What the code that checks a claim of `trx` is handed, and what its
      // keys signed (psibase/claims.hpp, signedHash): the hash over the
      // tag, the whole id of the block the transaction names, and the
      // transaction's id. The block's id is the row of the record of
      // recent blocks at the slot `tapos.refBlockIndex`, read from the
      // state this context runs on. No row there: the transaction is
      // refused (namesNoBlock).
      Checksum256 signedHashOf(const SignedTransaction& trx, const Checksum256& id);

      // What a transaction was found to be by the checks made before any
      // code of a claim is run (beforeRuns).
      struct BeforeRuns
      {
         // No claim and no proof, and the budget 0: accepted, with nothing
         // to run. The members below are of a transaction with claims.
         bool noClaim = true;
         // What the keys of its claims signed
         Checksum256 signedHash = {};
         // The pair it is held to, the budget it states, and what that
         // leaves the runs after the setups (`R`)
         claim_gas::Pair pair   = {};
         std::uint16_t   budget = 0;
         std::uint64_t   limit  = 0;
      };
      // WHAT 4.3 ASKS OF A TRANSACTION BEFORE ANY CODE OF A CLAIM IS RUN
      // (doc/consensus/claims-build.md, 4.3), in its order: that this
      // context is one a check is made on (`block is not active`) and
      // that the bytes are a transaction (`invalid transaction: ` and the
      // reader's words); B1 of a transaction with no claim and no proof;
      // of every other B0, B0a, B2 and B2a to B2d. They read the
      // transaction and the chain's state and no proof.
      //
      // THIS IS THE ONE PLACE THAT DECIDES THEIR ORDER AND THEIR WORDS. No
      // door asks any of them before it enters here, so a transaction
      // that fails two of them is refused for the same one at every
      // door. The Rust node's before_runs.
      //
      // `transaction`: the packed Transaction. `id`: its sha-256.
      // `proofs`: how many proofs it came with; none where its block came
      // without its proofs section (no program written in C++ takes such
      // a block yet): there is then nothing to count, a transaction with
      // no claim is one with no proof, and B0a is not asked.
      //
      // B2a to B2d are of the chain's limits for proofs: what the path
      // that loads and enters a claim's code refuses by reading those
      // limits alone, asked here by the functions that path asks with
      // (checkStackSetting, checkRoomForClaimedCode,
      // checkLimitsAdmitCodeByHash, checkStackEntersClaimedCode).
      BeforeRuns beforeRuns(std::span<const char>      transaction,
                            const Checksum256&         id,
                            std::optional<std::size_t> proofs);

      // What the check of all the proofs of a transaction answers where
      // it accepts: the transaction's id, the budget it states, and `gas`,
      // the whole stated amount under the pair it is held to (0 with no
      // claim), which is what its sender is billed.
      //
      // `runs`: for each claim in the order of the claims, what its run
      // left: a put of the transaction that changes the claim gas pair is
      // held to them (4.2, G6). The Rust node's ProofsChecked.
      struct ProofsChecked
      {
         Checksum256                 id     = {};
         std::uint64_t               gas    = 0;
         std::uint16_t               budget = 0;
         std::vector<claim_gas::Run> runs   = {};
      };
      // WHAT THE RUNS OF CLAIMS' CODE COST THIS THREAD, summed since the
      // thread began: the runs the checks of transactions' proofs made
      // here (checkProofs), and the units those runs used of what they
      // were given (all of it, for a run that was over). A statistic, and
      // what holds the bound of doc/consensus/claims-build.md, 4.3 ("What
      // a check costs a node") in the tests. The Rust node's ClaimWork.
      struct ClaimWork
      {
         std::uint64_t runs  = 0;
         std::uint64_t units = 0;

         friend bool operator==(const ClaimWork&, const ClaimWork&) = default;
      };
      static ClaimWork claimWork();
      // For each claim what a pre-check of this node left, zeros for
      // none: the answer of callPreverify.
      using TokensQuestion = std::function<std::vector<Checksum256>()>;
      // THE CHECK OF ALL THE PROOFS OF ONE TRANSACTION
      // (doc/consensus/claims-build.md, 4.3): the one function every door
      // asks, of every transaction, also one with no claim, on a context
      // at the state of the start of the block. A block that is applied
      // (ForkDb::validateTransactionSignatures), a producer's queue
      // (ForkDb::pushTransaction) and the tester's two doors made the
      // check of one claim at a time in loops of their own, and asked the
      // count of proofs themselves first; they ask this now and nothing
      // before it. In its order, the first that fails refusing the
      // transaction: everything beforeRuns asks; then each claim in the
      // order of the claims, its code found and run (runClaim).
      //
      // THE WORK DONE HERE FOR ONE TRANSACTION IS WITHIN THE BUDGET IT
      // STATES (4.3, "What a check costs a node"). B3 and B4 are asked
      // claim by claim, in the order of the claims: a claim's code is
      // found and run, GIVEN WHAT THE RUNS BEFORE IT LEFT OF `R`, and one
      // more, so that it is held to the unit (a run that ends with
      // nothing left is over, whatever else it did). The first run that
      // cannot end in what is left ends the check, and the claims after
      // it are not run. So the runs of one check use `R + 1` units at
      // most, however many claims the transaction has. The verdict is
      // that of running every claim under `R` and adding up afterwards.
      // A run that is over what is left is refused as a run over the
      // budget where it had the whole of `R`, and otherwise as the runs
      // together being over it: whether it is over `R` by itself too is
      // not found out.
      //
      // Each run is counted on the engines that count a claim's gas, and
      // the node draws from the same gas what its calls cost, the `setup`
      // of each code it calls and the page of each 64 KiB of memory its
      // instances hold (4.1). The texts are the library's
      // (claim_gas::Refusal). The Rust node's check_proofs.
      //
      // `tokens`: THE QUESTION of a door that has a pre-check of the node
      // to ask (4.5). It is asked ONCE, AFTER EVERYTHING beforeRuns ASKS
      // HAS PASSED and before the first claim is looked at; not of a
      // transaction that one of those refuses, nor of one with no claim.
      // So nothing is asked or run for a transaction that a count
      // refuses. A FAILURE OF THE QUESTION IS THE NODE'S OWN: it leaves
      // here as it was thrown, no trace is made of it and nobody is told
      // that the transaction was refused.
      //
      // A REFUSAL OF THE TRANSACTION leaves here as the exception that
      // refused it, after its words and who failed it were written into
      // `trace` (failTrace) and `errorContext`, where there is one, was
      // told (callOnTransaction). `trace` has the actions of the claims
      // whose code was run, in their order.
      //
      // `watchdogLimit`: a producer's own time limit for one proof, which
      // decides no block.
      ProofsChecked verifyProofs(const SignedTransaction&          trx,
                                 TransactionTrace&                 trace,
                                 std::optional<RunClock::duration> watchdogLimit,
                                 BlockContext*                     errorContext,
                                 const TokensQuestion&             tokens = {});
      // verifyProofs, for the doors (`preCheck` none) and for a node's own
      // pre-check of a pushed transaction (checkPushed), which counts its
      // runs and their time in `preCheck` and, with `withTokens`, makes
      // the token of each run there. One function, so the rules, their
      // order and their words are the same at both. The Rust node's
      // check_proofs.
      ProofsChecked checkProofs(const SignedTransaction&          trx,
                                TransactionTrace&                 trace,
                                std::optional<RunClock::duration> watchdogLimit,
                                BlockContext*                     errorContext,
                                const TokensQuestion&             tokens,
                                PushedChecked*                    preCheck,
                                bool                              withTokens);
      // What a claim's run is counted under (4.3, B3 and B4): `left`,
      // what the runs before it left of the budget; `over`, what a run
      // that cannot end in that is refused as; `pair`, the pair the
      // transaction is held to, whose draws the node makes from the run.
      struct ClaimCount
      {
         std::uint64_t      left = 0;
         claim_gas::Refusal over = claim_gas::Refusal::runOver;
         claim_gas::Pair    pair = {};
      };
      // The run of the code of claim `i` of `trx`, whose keys signed
      // `signedHash`, in a context of its own in the mode of a
      // transaction's claim: its action is added to `trace`. The failure
      // of the run leaves here as it was thrown.
      //
      // `count`: the run is COUNTED, given `left` and one more (`left`
      // itself where one more does not fit 64 bits). What is answered is
      // what is kept of the run. A run that has nothing left is OVER,
      // whatever else it did (returned, aborted, failed): it is refused
      // in the words of `over`, with the cause of gas. A node's own time
      // limit is told apart: it says nothing of the budget.
      //
      // A COUNTED RUN IS NOT TAKEN BY ITS TOKEN: a claim taken by a token
      // is held to the budget by what its run used, which only a process
      // that remembers the run knows, and this program remembers none
      // yet (doc/consensus/cpp-follows.md). So with a count every claim
      // is run, whatever `token` is. Without one (verifyProof, which no
      // door asks) a `token` that is this run's on this state stands for
      // it, the code is not run and nothing is answered.
      std::optional<claim_gas::Run> runClaim(const SignedTransaction&          trx,
                                             TransactionTrace&                 trace,
                                             std::size_t                       i,
                                             const Checksum256&                signedHash,
                                             const std::optional<ClaimCount>&  count,
                                             std::optional<RunClock::duration> watchdogLimit,
                                             const Checksum256&                token,
                                             PushedChecked*                    preCheck,
                                             bool                              withTokens);

      // THE CHECK OF ONE CLAIM, BY ITSELF: checkActive, B0 and the run of
      // claim `i` (runClaim), with the refusal written and told as
      // verifyProofs does. NO DOOR ASKS IT: it asks neither the count of
      // proofs nor anything of the budget. It stays for the tests that
      // hold one claim's run (PsizamTests, VmConsensusReplay, the tests
      // of libraries/net).
      void verifyProof(const SignedTransaction&                 trx,
                       TransactionTrace&                        trace,
                       size_t                                   i,
                       std::optional<std::chrono::microseconds> watchdogLimit,
                       BlockContext*                            errorContext,
                       const Checksum256&                       token = {});

      // WHAT THE CHECK OF A TRANSACTION'S PROOFS LEFT IS HANDED TO ITS RUN
      // (doc/consensus/claims-build.md, 4.2, G6: a put that changes the
      // claim gas pair is held to the proofs of the transaction that
      // makes it). `checked`: what a door's check of all the proofs of
      // this transaction answered where it accepted them (verifyProofs,
      // on a context at the state of the start of this block). The door
      // hands it to the push as an argument, and the push hands it to
      // the run. A push handed nothing runs the transaction as one whose
      // proofs were not checked, and it changes no pair.
      void pushTransaction(SignedTransaction&&                      trx,
                           TransactionTrace&                        trace,
                           std::optional<std::chrono::microseconds> initialWatchdogLimit,
                           bool                                     enableUndo = true,
                           bool                                     commit     = true,
                           std::optional<ProofsChecked>             checked    = std::nullopt);
      // (`checked`: as pushTransaction is handed it. Its caller writes
      // what it hands, also where that is nothing.)
      void replayTransaction(SignedTransaction&&          trx,
                             TransactionTrace&            trace,
                             std::optional<ProofsChecked> checked);

      // The action has the same database access rules as queries
      void execAsyncAction(Action&& action);
      auto execAsyncExport(std::string_view fn, Action&& action, TransactionTrace& trace)
          -> ActionTrace&;

      // THE BLOCK'S TRANSACTIONS ARE RUN, each in its turn. `checked`:
      // what the check of all the proofs of each answered, one for each
      // transaction in the block's order (validateTransactionSignatures
      // below the class): the run of the transaction at a position takes
      // the answer at that position (G6). They are as many as the block
      // has transactions, or the block is not run. Handed none, every
      // transaction is run as one whose proofs were not checked, and
      // none changes a pair: THE CALLER WRITES WHAT IT HANDS, also where
      // that is nothing, so that no door of a block's transactions
      // leaves the checks out unseen.
      void execAllInBlock(std::optional<std::vector<ProofsChecked>> checked);

      // (`checked`: what the check of this transaction's proofs left,
      // from the push or the run of a block's transactions)
      std::vector<std::vector<char>> exec(
          const SignedTransaction&                 trx,
          TransactionTrace&                        trace,
          std::optional<std::chrono::microseconds> initialWatchdogLimit,
          bool                                     enableUndo,
          bool                                     commit,
          std::optional<ProofsChecked>             checked = std::nullopt);

      // WHAT THE TOKEN OF A CLAIM'S RUN IS MADE OVER BESIDES ITS ACTION
      // (doc/consensus/claims-build.md, 3.2 and 4.5): the hash the claim
      // names, where THIS STATE holds a row of that code which it runs;
      // the hash of this state's limits for proofs, as the row is stored
      // (no row: the limits of a chain that has written none); and
      // whether the run made a call. As the Rust node's claim_run_context
      // makes it; no test holds the two to the same bytes, and none must.
      //
      // None: the hash names no code, or this state holds none of it (the
      // lookup of H.3, codeOfHash). No token is then made or taken.
      //
      // A token is made where a claim's run accepted (a node's own
      // pre-check) and handed back where the transaction is checked for a
      // block, on a LATER state. It stands for the run only where the
      // later state makes the same bytes: the same code held, the same
      // limits. `madeCall` true is the value of a run whose outcome hangs
      // on more than these (the codes it called, the limit of open
      // calls): a check asks with `madeCall` false and so takes no such
      // token, and the claim is run. (The Rust node remembers such a run
      // and what it called, and takes it where all of that is as it was:
      // doc/consensus/cpp-follows.md.)
      //
      // WHEN A RUN IS COUNTED (B3, B4), THE TOKEN ALONE MAY NOT STAND FOR
      // IT: a claim taken by its token is priced by what its run used,
      // which only a process that remembers the run knows, and the token
      // is made of things anyone can work out. A token with no remembered
      // run is then run, as the Rust node does (remembered_run).
      std::optional<Checksum256> claimRunContext(const Checksum256& named, bool madeCall);

      psibase::BlockTime getHeadBlockTime();
   };  // BlockContext

   // THE DOOR OF A BLOCK'S TRANSACTIONS, for a node that applies the block
   // (doc/consensus/claims-build.md, 4.3 and 4.6): all the proofs of each
   // of its transactions, by the one function (BlockContext::verifyProofs),
   // on a context of its own at `revision`, the state the block starts
   // from. IT ANSWERS WHAT EACH CHECK LEFT, one for each transaction in the
   // block's order: the context that then runs the block's transactions
   // takes them by position (BlockContext::execAllInBlock, G6). `bc` is
   // that context: it is asked the node's pre-check (callPreverify) and
   // nothing else. The first transaction that is refused ends it, as the
   // exception that refused it. The Rust node's
   // fork_db::validate_transaction_signatures.
   std::vector<BlockContext::ProofsChecked> validateTransactionSignatures(
       SystemContext&          systemContext,
       BlockContext&           bc,
       const Block&            block,
       const ConstRevisionPtr& revision);
}  // namespace psibase
