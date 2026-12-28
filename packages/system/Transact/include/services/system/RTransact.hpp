#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/block.hpp>
#include <psibase/trace.hpp>
#include <services/system/InclusionProof.hpp>
#include <services/system/PushRefusal.hpp>

#include <cstdint>

namespace SystemService
{
   // Does not follow forks. Transactions are added asynchronously and removed
   // at irreversible.
   //
   // This row exists iff there is a PendingTransactionRecord or an
   // UnverifiedTransactionRecord with hasError == false for the id.
   struct TransactionData
   {
      psibase::Checksum256 id;
      // It came from another producer (`recv`), not from a client of this
      // node: this node does not send it to the producers
      // (gofractally/psibase#2478; see RTransact::recv).
      bool                       received = false;
      psibase::SignedTransaction trx;
   };
   PSIO_REFLECT(TransactionData, id, received, trx)

   using TransactionDataTable = psibase::Table<TransactionData, &TransactionData::id>;
   PSIO_REFLECT_TYPENAME(TransactionDataTable)

   // A TransactionData row over a packed transaction that is already in
   // memory: the row is written from the bytes, without unpacking them.
   struct TransactionDataView
   {
      psibase::Checksum256                        id;
      bool                                        received = false;
      psio::pssz_view<psibase::SignedTransaction> trx;
   };
   PSIO_REFLECT(TransactionDataView, id, received, trx)

   // WHEN THE ROWS KEPT FOR A TRANSACTION ARE GIVEN UP, and what is kept of
   // a sequenced transaction's header (gofractally/psibase#2512). `expiration`
   // in the records below is this and not `Tapos::expiration`, which is a
   // time only for a transaction that is not sequenced.
   //
   // Not sequenced: `expiration` is the transaction's; the rest is zero.
   //
   // Sequenced: `sender` is the sender of the first action, `txSequence`
   // the sequence, and `lastHead` the number of the last head the
   // transaction is valid after (its reference block's number plus
   // `sequencedLifetimeBlocks`). `expiration` is the time that head is
   // expected at, a block a second: it orders the rows and is not the rule.
   // A pending sequenced transaction is given up when an irreversible block
   // is above `lastHead`.
   struct TrxLifetime
   {
      psibase::TimePointSec  expiration;
      psibase::AccountNumber sender     = {};
      std::uint32_t          txSequence = 0;
      psibase::BlockNum      lastHead   = 0;

      bool sequenced() const { return lastHead != 0; }
   };

   struct PendingTransactionRecord
   {
      psibase::Checksum256  id;
      // See TrxLifetime
      psibase::TimePointSec expiration;
      psibase::TimePointSec ctime;
      // The place in the order the node is handed transactions in
      std::uint64_t         sequence;
      // What the node's check of the transaction's claims gave its
      // continuation (onVerify): one token for the transaction, kept as
      // it came and handed back to the node (preverify). None for a
      // transaction with no claim.
      std::vector<psibase::RunToken> verifies;
      // If missing, speculative execution succeeded
      std::optional<std::uint64_t> speculative;
      // See TrxLifetime. Zero for a transaction that is not sequenced.
      psibase::AccountNumber sender     = {};
      std::uint32_t          txSequence = 0;
      psibase::BlockNum      lastHead   = 0;
      // It is the one transaction that names the billing service
      // (`isSetBillingService`): see BillingSetRow.
      bool namesBilling = false;

      using CTimeKey      = psibase::CompositeKey<&PendingTransactionRecord::ctime,
                                                  &PendingTransactionRecord::sequence>;
      using ExpirationKey = psibase::CompositeKey<&PendingTransactionRecord::expiration,
                                                  &PendingTransactionRecord::sequence>;
      // One sender's sequenced transactions, in the order of their
      // sequences
      using SenderKey = psibase::CompositeKey<&PendingTransactionRecord::sender,
                                              &PendingTransactionRecord::txSequence,
                                              &PendingTransactionRecord::sequence>;
   };
   PSIO_REFLECT(PendingTransactionRecord,
                id,
                expiration,
                ctime,
                sequence,
                verifies,
                speculative,
                sender,
                txSequence,
                lastHead,
                namesBilling);

   using PendingTransactionTable = psibase::Table<PendingTransactionRecord,
                                                  &PendingTransactionRecord::id,
                                                  &PendingTransactionRecord::sequence,
                                                  PendingTransactionRecord::CTimeKey{},
                                                  PendingTransactionRecord::ExpirationKey{},
                                                  PendingTransactionRecord::SenderKey{}>;
   PSIO_REFLECT_TYPENAME(PendingTransactionTable)

   struct AvailableSequenceRecord
   {
      std::uint64_t nextSequence;
   };
   PSIO_REFLECT(AvailableSequenceRecord, nextSequence);

   using AvailableSequenceTable = psibase::Table<AvailableSequenceRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AvailableSequenceTable)

   struct UnverifiedTransactionRecord
   {
      using VerifyStatus = std::variant<std::uint64_t, psibase::RunToken>;
      psibase::Checksum256      id;
      psibase::TimePointSec     expiration;
      std::vector<VerifyStatus> verifies;
      psibase::Checksum256      verifyId;
      // Indicates that the signatures were successfully verified with
      // any verify state. This is used to track when to broadcast the
      // transaction.
      bool verified;
      // If missing, speculative execution succeeded
      std::optional<std::uint64_t> speculative;
      // See TrxLifetime. Zero for a transaction that is not sequenced.
      psibase::AccountNumber sender     = {};
      std::uint32_t          txSequence = 0;
      psibase::BlockNum      lastHead   = 0;
      // See PendingTransactionRecord: carried to the row that is written
      // when the transaction is queued.
      bool namesBilling = false;

      TrxLifetime lifetime() const { return {expiration, sender, txSequence, lastHead}; }
      PSIO_REFLECT(UnverifiedTransactionRecord,
                   id,
                   expiration,
                   verifies,
                   verifyId,
                   verified,
                   speculative,
                   sender,
                   txSequence,
                   lastHead,
                   namesBilling)
   };

   using UnverifiedTransactionTable =
       psibase::Table<UnverifiedTransactionRecord, &UnverifiedTransactionRecord::id>;
   PSIO_REFLECT_TYPENAME(UnverifiedTransactionTable)

   struct PendingVerifyRecord
   {
      psibase::Checksum256 txid;
      std::uint64_t        runid;
      PSIO_REFLECT(PendingVerifyRecord, txid, runid)
   };

   using PendingVerifyTable = psibase::Table<PendingVerifyRecord, &PendingVerifyRecord::runid>;
   PSIO_REFLECT_TYPENAME(PendingVerifyTable)

   struct ReverifySignaturesRecord
   {
      std::uint64_t        endSequence;
      psibase::Checksum256 verifyId;
      bool                 running;
      PSIO_REFLECT(ReverifySignaturesRecord, endSequence, verifyId, running)
   };
   using ReverifySignaturesTable =
       psibase::Table<ReverifySignaturesRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(ReverifySignaturesTable)

   struct SpeculativeTransactionRecord
   {
      psibase::Checksum256 txid;
      std::uint64_t        runid;
      PSIO_REFLECT(SpeculativeTransactionRecord, txid, runid)
   };
   using SpeculativeTransactionTable =
       psibase::Table<SpeculativeTransactionRecord, &SpeculativeTransactionRecord::runid>;
   PSIO_REFLECT_TYPENAME(SpeculativeTransactionTable)

   // Follows forks
   struct UnappliedTransactionRecord
   {
      std::uint64_t nextSequence;
   };
   PSIO_REFLECT(UnappliedTransactionRecord, nextSequence)

   using UnappliedTransactionTable =
       psibase::Table<UnappliedTransactionRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(UnappliedTransactionTable)

   struct VerifyIdRecord
   {
      std::uint64_t        verifyCodeSequence;
      psibase::Checksum256 verifyId;
      PSIO_REFLECT(VerifyIdRecord, verifyCodeSequence, verifyId)
   };
   using VerifyIdTable = psibase::Table<VerifyIdRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(VerifyIdTable)

   struct ReversibleBlocksRow
   {
      psibase::BlockNum    blockNum;
      psibase::BlockTime   time;
      // The block's id: what a `block` or `final` reply names beside the number
      psibase::Checksum256 id;
   };
   PSIO_REFLECT(ReversibleBlocksRow, blockNum, time, id)

   /// The level a push is answered at (gofractally/psibase#2419; the wire
   /// is PUSH-LEVELS.md beside this service). The query of push_transaction
   /// names one by these words: `wait_for=none|speculative|block|final`.
   enum class PushLevel : std::uint8_t
   {
      /// answered when the push is accepted; nothing was tried
      none = 0,
      /// answered when the trial run has finished; not applied
      speculative = 1,
      /// answered when a block containing the transaction is published
      block = 2,
      /// answered when that block is irreversible
      final = 3,
   };

   /// A block as a reply names it
   struct PushBlock
   {
      psibase::BlockNum number = 0;
      /// 64 lower-case hex digits
      std::string id;
      friend bool operator==(const PushBlock&, const PushBlock&) = default;
   };
   PSIO_REFLECT(PushBlock, number, attr(id, utf8))

   /// The reply to push_transaction once the transaction is accepted
   /// (status 200). `outcome` is "ok" when `level` was reached; otherwise
   /// `level` was not reached and `outcome` says why: "trial_failed",
   /// "failed" (in a block) or "expired".
   struct PushReply
   {
      /// "none", "speculative", "block" or "final"
      std::string level;
      std::string outcome;
      /// The transaction id, 64 lower-case hex digits
      std::string id;
      /// speculative only: the head the trial ran against
      std::optional<PushBlock> head;
      /// block, final: the block the transaction is in
      std::optional<PushBlock> block;
      /// Of the trial (speculative) or of the application in the block
      std::optional<psibase::TransactionTrace> trace;
      /// Present iff outcome is not "ok"
      std::optional<std::string> error;
      /// A failed trial ("trial_failed"): who refused it and with what
      /// (doc/consensus/host-api.md, section 16). The same object as the
      /// body of a status 500, in the JSON reply and in the packed one.
      std::optional<PushRefusal> refusal;
      /// block, final, outcome "ok": the proof that the transaction is in
      /// `block` (InclusionProof.hpp; gofractally/psibase#3278). Absent
      /// where the node could not make it; the reply is the same without.
      std::optional<InclusionProof> proof;
   };
   PSIO_REFLECT(PushReply,
                attr(level, utf8),
                attr(outcome, utf8),
                attr(id, utf8),
                head,
                block,
                trace,
                error,
                refusal,
                proof)

   using ReversibleBlocksTable =
       psibase::Table<ReversibleBlocksRow, &ReversibleBlocksRow::blockNum>;
   PSIO_REFLECT_TYPENAME(ReversibleBlocksTable)

   struct TraceClientInfo
   {
      std::int32_t socket;
      bool         json = true;
      // A PushLevel that waits: speculative, block or final
      uint8_t      waitFor;

      PSIO_REFLECT(TraceClientInfo, socket, json, waitFor)
   };

   struct TraceClientRow
   {
      psibase::Checksum256         id;
      psibase::TimePointSec        expiration;
      std::vector<TraceClientInfo> clients;
      // The trial's trace (packed) and the head it ran against, kept from
      // the end of a trial that passed until the signatures are checked
      // too, for whoever waits for `speculative`. Empty otherwise.
      std::vector<char>        trial;
      std::optional<PushBlock> trialHead;
      // The time of this node's head when it took the first push somebody
      // waits for: where the time the record is kept is counted from
      // (TxKeptRecord)
      psibase::TimePointSec accepted = {};
   };
   PSIO_REFLECT(TraceClientRow, id, expiration, clients, trial, trialHead, accepted)

   using TraceClientTable = psibase::Table<TraceClientRow, &TraceClientRow::id>;
   PSIO_REFLECT_TYPENAME(TraceClientTable)

   // A transaction that was pushed with `after=N` while this node's head
   // was below block N (gofractally/psibase#2368). It is held here, untried:
   // nothing has looked at it but its size. When the head is at or above N
   // it goes the way of any pushed transaction, from the start. Whoever
   // waits for it is in TraceClientTable, as for any transaction.
   //
   // Kept for the session only, like the sockets of those who wait and the
   // timer that gives it up.
   struct HeldTransactionRecord
   {
      psibase::Checksum256 id;
      // The account whose session the push came with. Only a request that
      // says who it is from is held for, and each account for a few.
      psibase::AccountNumber          user;
      psibase::BlockNum               after;
      // When it is given up if the head has not arrived
      psibase::MonotonicTimePointUSec deadline;
      psibase::TimePointSec           expiration;
      std::uint32_t                   size;
      // Set once the head has arrived: the run that tries it (release)
      std::optional<std::uint64_t> run;
      // Set by that run before it looks at the transaction. From then on
      // the transaction is an ordinary pushed one and nobody is told it
      // was not tried; the row stays until the run has ended (onRelease),
      // which is where a run that failed is answered.
      bool tried = false;
   };
   PSIO_REFLECT(HeldTransactionRecord, id, user, after, deadline, expiration, size, run, tried)
   using HeldTransactionTable =
       psibase::Table<HeldTransactionRecord, &HeldTransactionRecord::id>;
   PSIO_REFLECT_TYPENAME(HeldTransactionTable)

   // The bytes of a held transaction
   struct HeldData
   {
      psibase::Checksum256       id;
      psibase::SignedTransaction trx;
   };
   PSIO_REFLECT(HeldData, id, trx)
   using HeldDataTable = psibase::Table<HeldData, &HeldData::id>;
   PSIO_REFLECT_TYPENAME(HeldDataTable)

   // A HeldData row over a packed transaction that is already in memory
   struct HeldDataView
   {
      psibase::Checksum256                        id;
      psio::pssz_view<psibase::SignedTransaction> trx;
   };
   PSIO_REFLECT(HeldDataView, id, trx)

   // How much is held, which is bounded (maxHeld, maxHeldBytes)
   struct HeldTotalsRecord
   {
      std::uint32_t count = 0;
      std::uint64_t bytes = 0;
   };
   PSIO_REFLECT(HeldTotalsRecord, count, bytes)
   using HeldTotalsTable = psibase::Table<HeldTotalsRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(HeldTotalsTable)

   // A transaction somebody began to wait for when this node had it already
   // (gofractally/psibase#2511). Whoever waited when it was applied is
   // answered from the record of that (TxSuccessTable); nobody waiting, no
   // record is made. A push that joins afterwards cannot always tell: the
   // transaction may be applied in a block that is not published yet, which
   // the push does not read. So the transaction is noted here and looked at
   // once, at the end of the next block (onBlock), which reads it.
   struct LateWaitRow
   {
      psibase::Checksum256 id;
   };
   PSIO_REFLECT(LateWaitRow, id)
   using LateWaitTable = psibase::Table<LateWaitRow, &LateWaitRow::id>;
   PSIO_REFLECT_TYPENAME(LateWaitTable)

   // THE TRANSACTION THAT NAMES THE BILLING SERVICE, WAITING TO BE HANDED
   // OUT (gofractally/psibase#3478). A billing service is asked before an
   // ordinary transaction is handed to the node (`canPushTransaction`),
   // and one that aborts in that call, has no code, or says no for good,
   // would hold back the very transaction that takes it away. (One that
   // does not return from it: gofractally/psibase#3507.) So that transaction
   // (exactly one action, `transact::setBillingService`, sent by
   // `transact`: `isSetBillingService`) has an entry here while it waits,
   // and `next` looks here before it asks anybody.
   //
   // AN ENTRY IS WRITTEN WHERE THE TRANSACTION IS QUEUED AND NOWHERE ELSE
   // (`queueTransaction`): after this service's own checks of the push,
   // `Transact::checkFirstAuth`, every signature check, and the trial run
   // where the chain enforces authority. A transaction that fails any of
   // them is never queued and has no entry. The entry is taken away when
   // the transaction is handed out, and with its row in
   // PendingTransactionTable wherever that row is taken away before
   // (expired, superseded, queued again after the verify services
   // changed).
   //
   // Keyed by the place in the order of arrival, which is the `sequence`
   // of the transaction's PendingTransactionRecord: `next` reads the first
   // entry, with no scan of the queue. No row of the chain's state, and
   // nothing here is consensus. What handing out first costs is said at
   // `nextBillingSet` (RTransact.cpp): three limits, the first of them
   // that a hand-out which is lost is not made again by this service.
   struct BillingSetRow
   {
      std::uint64_t        sequence;
      psibase::Checksum256 id;
   };
   PSIO_REFLECT(BillingSetRow, sequence, id)
   using BillingSetTable = psibase::Table<BillingSetRow, &BillingSetRow::sequence>;
   PSIO_REFLECT_TYPENAME(BillingSetTable)

   struct JWTKeyRecord
   {
      std::vector<char> key;
   };
   PSIO_REFLECT(JWTKeyRecord, key)

   using JWTKeyTable = psibase::Table<JWTKeyRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(JWTKeyTable)

   /// A login token that was given up before it expired
   /// (gofractally/psibase#2328): when an app is switched to another account,
   /// or signed out, the token it held is retired, so that a copy of it
   /// (a tab that has not noticed) can no longer act. Kept until the token
   /// would have expired anyway.
   struct RetiredTokenRow
   {
      // Whom the token was for, and its own id.
      std::string  id;
      std::int64_t exp;
   };
   PSIO_REFLECT(RetiredTokenRow, attr(id, utf8), exp)
   using RetiredTokenTable = psibase::Table<RetiredTokenRow, &RetiredTokenRow::id>;
   PSIO_REFLECT_TYPENAME(RetiredTokenTable)

   /// A login token from `loginFor`, with what is needed to retire it
   struct IssuedLogin
   {
      std::string token;
      /// The token's own id
      std::string id;
      /// When it expires, in seconds since 1970
      std::int64_t exp = 0;
   };
   PSIO_REFLECT(IssuedLogin, attr(token, utf8), attr(id, utf8), exp)

   /// A signed login that has been exchanged for a token
   /// (gofractally/psibase#2390): it is good once. Nothing in what is
   /// signed tells one use from the next, so until it expires whoever held
   /// a copy could have exchanged it again. Kept until the login expires.
   struct SpentLoginRow
   {
      // sha256 of the packed login transaction
      psibase::Checksum256 id;
      std::int64_t         exp;
   };
   PSIO_REFLECT(SpentLoginRow, id, exp)
   using SpentLoginTable = psibase::Table<SpentLoginRow, &SpentLoginRow::id>;
   PSIO_REFLECT_TYPENAME(SpentLoginTable)

   struct LoginReply
   {
      std::string access_token;
      std::string token_type = "bearer";
   };
   PSIO_REFLECT(LoginReply, attr(access_token, utf8), attr(token_type, utf8))

   struct TxSuccessRecord
   {
      psibase::Checksum256      id;
      psibase::BlockNum         blockNum;  // The block in which the tx was applied
      psibase::TransactionTrace trace;
      // Until when the node goes on knowing which block the transaction
      // is in, after that block is final (TxKeptRecord)
      std::optional<psibase::TimePointSec> keepUntil;

      using ByBlockNum = psibase::CompositeKey<&TxSuccessRecord::blockNum, &TxSuccessRecord::id>;
      auto byBlockNum() const { return ByBlockNum{}(*this); }
   };
   PSIO_REFLECT(TxSuccessRecord, id, blockNum, trace, keepUntil)
   using TxSuccessTable =
       psibase::Table<TxSuccessRecord, &TxSuccessRecord::id, TxSuccessRecord::ByBlockNum{}>;
   PSIO_REFLECT_TYPENAME(TxSuccessTable)

   struct TxSuccessView
   {
      psibase::Checksum256                        id;
      psibase::BlockNum                           blockNum;
      psio::pssz_view<psibase::TransactionTrace> trace;
      std::optional<psibase::TimePointSec>        keepUntil;
   };
   PSIO_REFLECT(TxSuccessView, id, blockNum, trace, keepUntil)

   /// The most accounts a record keeps of those a transaction's top-level
   /// actions were sent as. One of a transaction sent as more is answered
   /// /tx_proof when it names the block, and not by the id alone.
   inline constexpr std::size_t maxKeptSenders = 16;

   /// WHICH BLOCK A TRANSACTION IS IN, KEPT PAST FINAL
   /// (gofractally/psibase#3278). The record of an application
   /// (TxSuccessRecord) is dropped when its block is final. What is left
   /// of it is this: no trace, the block's number, and the accounts the
   /// transaction was sent as, so that /tx_proof can be asked by the id
   /// alone by one of them. The same node has it that had the record: one
   /// where somebody waited for the transaction. Write-only state: it
   /// follows forks, as the record does.
   ///
   /// Kept until `keepUntil`: for as long again after the transaction's
   /// expiration as it had to live when this node took the push
   /// (keepUntilOf). Rows whose time has passed are removed at the end of
   /// a block, oldest first.
   struct TxKeptRecord
   {
      psibase::Checksum256                id;
      psibase::BlockNum                   blockNum;
      psibase::TimePointSec               keepUntil;
      std::vector<psibase::AccountNumber> senders;

      using ByKeepUntil = psibase::CompositeKey<&TxKeptRecord::keepUntil, &TxKeptRecord::id>;
   };
   PSIO_REFLECT(TxKeptRecord, id, blockNum, keepUntil, senders)
   using TxKeptTable = psibase::Table<TxKeptRecord, &TxKeptRecord::id, TxKeptRecord::ByKeepUntil{}>;
   PSIO_REFLECT_TYPENAME(TxKeptTable)

   /// The body of /tx_proof (PUSH-LEVELS.md, "Asking for the proof")
   struct TxProofQuery
   {
      /// The transaction
      psibase::Checksum256 id;
      /// The block to look in, where this node has no record of the id
      std::optional<psibase::BlockNum> block;
      /// The id of the block the asker's proof is of
      std::optional<psibase::Checksum256> have;
   };
   PSIO_REFLECT(TxProofQuery, id, block, have)

   /// A block as an answer to /tx_proof names it
   struct TxProofBlock
   {
      psibase::BlockNum    number = 0;
      psibase::Checksum256 id     = {};
      friend bool operator==(const TxProofBlock&, const TxProofBlock&) = default;
   };
   PSIO_REFLECT(TxProofBlock, number, id)

   /// The answer to /tx_proof
   struct TxProofAnswer
   {
      /// "proof", "unchanged", "no_proof", "over_limit", "unknown" or
      /// "not_held"
      std::string outcome;
      /// proof, unchanged: the block the transaction is in. no_proof,
      /// over_limit: the block that was looked in, when the asker named it
      /// or (over_limit) the record of the id did.
      std::optional<TxProofBlock> block;
      /// proof, unchanged: whether that block is irreversible on this
      /// node as it answers
      std::optional<bool> final;
      /// proof
      std::optional<InclusionProof> proof;
      friend bool operator==(const TxProofAnswer&, const TxProofAnswer&) = default;
   };
   PSIO_REFLECT(TxProofAnswer, attr(outcome, utf8), block, final, proof)

   struct TxFailedRecord
   {
      psibase::Checksum256      id;
      psibase::TimePointSec     expiration;
      psibase::TransactionTrace trace;

      using ByExpiration = psibase::CompositeKey<&TxFailedRecord::expiration, &TxFailedRecord::id>;
   };
   PSIO_REFLECT(TxFailedRecord, id, expiration, trace)
   using TxFailedTable =
       psibase::Table<TxFailedRecord, &TxFailedRecord::id, TxFailedRecord::ByExpiration{}>;
   PSIO_REFLECT_TYPENAME(TxFailedTable)

   struct TxFailedView
   {
      psibase::Checksum256                        id;
      psibase::TimePointSec                       expiration;
      psio::pssz_view<psibase::TransactionTrace> trace;
   };
   PSIO_REFLECT(TxFailedView, id, expiration, trace)

   struct TxStatsRecord
   {
      uint64_t unprocessed;
      uint64_t total;
      uint64_t failed;
      uint64_t succeeded;
      uint64_t expired;
   };
   PSIO_REFLECT(TxStatsRecord, unprocessed, total, failed, succeeded, expired)

   using TxStatsTable = psibase::Table<TxStatsRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(TxStatsTable)

   // This is used to limit the size of blocks before the chain
   struct BlockSizeRecord
   {
      uint32_t currentBlockSize;
   };
   PSIO_REFLECT(BlockSizeRecord, currentBlockSize)
   using BlockSizeTable = psibase::Table<BlockSizeRecord, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(BlockSizeTable)

   /// Who a request's session token identifies.
   ///
   /// A named account has `user` set. A guest (a passkey-derived key that
   /// has no account yet) has `guest` set to the lowercase hex of the first
   /// 16 bytes of the SHA-256 of its public key. Neither is set when the
   /// request carries no valid token.
   ///
   /// A token that names an account is valid only while the account's
   /// authority is what it was when the token was made
   /// (gofractally/psibase#2817): the token carries the `authSequence` of
   /// the account's row in the accounts service, and is a session while
   /// that number is the row's. After a change of the account's keys the
   /// token names nobody, here and in `visitor`, and the request is
   /// answered as one that came with no token.
   ///
   /// `visitor` answers a different question: not who the request acts as,
   /// but who to bill for it. It comes from a cookie the whole network's
   /// hosts receive, so a page of one app querying another app's host is
   /// attributable. It is never an identity an app may act on: it is the
   /// guest id or account name of whoever signed in on this browser, or
   /// empty. `bearer` is set when `user`/`guest` came from an Authorization
   /// header, which a caller attaches deliberately, rather than a cookie.
   struct SessionInfo
   {
      std::optional<psibase::AccountNumber> user;
      std::string                           guest;
      std::string                           visitor;
      // The id of this browser while nobody is signed in on it (32 hex
      // digits), from the cookie `__Secure-ANON`; empty if it has none. It
      // says nothing about who the request is from or may be billed to:
      // it only tells one unsigned browser from another, for the record of
      // what each used (gofractally/psibase#2328, 4.1).
      std::string                           anon;
      bool                                  bearer = false;
      bool identified() const { return user.has_value() || !guest.empty(); }
      bool billable() const { return identified() || !visitor.empty(); }
   };
   PSIO_REFLECT(SessionInfo, user, attr(guest, utf8), attr(visitor, utf8), attr(anon, utf8), bearer)

   /// What `lookupSession` answers: the session, as `getSession` says it,
   /// and whether a sign-in token the request carried was PASSED OVER
   /// (gofractally/psibase#2817).
   ///
   /// A token that is no session is passed over, and the request is
   /// served as one that came without it. Whoever holds such a token is
   /// told so by the node's HTTP service, on the answer it gives anyway;
   /// this is where that service learns it.
   ///
   /// WHAT COUNTS: a value the request carried as a session, which has
   /// the form of this service's token (three parts, the header of a
   /// token, a payload that reads as this service's token data) and was
   /// not taken: ended with the account's authority, expired, given up,
   /// made for another host name, or signed by another key than this
   /// node's (each node signs with its own, so a token made by another
   /// node that answers for the same name is one of these). The token
   /// that names a browser nobody is signed in on is one too, where a
   /// request carries it as a session: it has the form and is no session.
   ///
   /// WHAT DOES NOT: a value that is no token of this service at all
   /// (other services take bearers of their own on the same header); what
   /// the visitor cookie carries, and what the cookie of a browser nobody
   /// is signed in on carries (`__Secure-ANON`), which are not sign-ins:
   /// those two cookies are never spoken of; a cookie that was not looked
   /// at because the request's bearer was taken.
   ///
   /// The two are told apart because they are not carried alike. A bearer
   /// was attached by the caller. A cookie is sent by a browser with what
   /// a page of another origin asks, and is then not the visitor speaking
   /// (`http_detail::sessionUser`): the caller of this action decides,
   /// from the request, whether a cookie is spoken of.
   struct SessionLookup
   {
      SessionInfo session;
      /// A value of an `Authorization: Bearer` header
      bool bearerPassedOver = false;
      /// A value of the cookie `__Host-SESSION`
      bool cookiePassedOver = false;
   };
   PSIO_REFLECT(SessionLookup, session, bearerPassedOver, cookiePassedOver)

   /// What `getBoundSession` answers (gofractally/psibase#3381): the
   /// session a request's bearer token is, as `getSession` says it, and
   /// what a socket that is held to that token keeps of it:
   /// - `id`: what the token is retired under (RetiredTokenRow). Empty
   ///   where the bearer is no session, and for a token that has no id of
   ///   its own and so cannot be given up;
   /// - `exp`: the second the token expires in (it is a session up to and
   ///   in that second), 0 where the bearer is no session.
   struct BoundSession
   {
      SessionInfo  session;
      std::string  id;
      std::int64_t exp = 0;
   };
   PSIO_REFLECT(BoundSession, session, attr(id, utf8), exp)

   /// There while the node's event service (x-events) may hold a socket to
   /// a token: written when it first asks about one (`getBoundSession`).
   /// A node need not have that service, and a service that is not there
   /// cannot be called: only where this row is there is it told of a
   /// token that is given up.
   struct EventSocketsRow
   {
      bool bound = false;
   };
   PSIO_REFLECT(EventSocketsRow, bound)
   using EventSocketsTable = psibase::Table<EventSocketsRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(EventSocketsTable)

   // Transactions enter this service through the push_transaction endpoint
   // or over p2p (recv). Speculative execution and signature verification
   // are dispatched asynchronously. When they complete, the transaction
   // is pushed onto the queue to be included in blocks.
   // The places in RTransact::Subjective of tables that are no longer in the
   // node's persistent database. Never opened.
#define RTRANSACT_RETIRED_SUBJECTIVE(N)                                              \
   struct RetiredSubjective##N                                                       \
   {                                                                                 \
      std::uint8_t unused = 0;                                                       \
   };                                                                                \
   PSIO_REFLECT(RetiredSubjective##N, unused)                                        \
   using RetiredSubjectiveTable##N =                                                 \
       psibase::Table<RetiredSubjective##N, psibase::SingletonKey{}>;                \
   PSIO_REFLECT_TYPENAME(RetiredSubjectiveTable##N)
   RTRANSACT_RETIRED_SUBJECTIVE(0)
   RTRANSACT_RETIRED_SUBJECTIVE(1)
   RTRANSACT_RETIRED_SUBJECTIVE(4)
   RTRANSACT_RETIRED_SUBJECTIVE(5)
   RTRANSACT_RETIRED_SUBJECTIVE(6)
   RTRANSACT_RETIRED_SUBJECTIVE(7)
   RTRANSACT_RETIRED_SUBJECTIVE(8)
   RTRANSACT_RETIRED_SUBJECTIVE(9)
#undef RTRANSACT_RETIRED_SUBJECTIVE

   class RTransact : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber{"transact+1"};
      // The node's persistent database holds only what must outlive the
      // process: the key the node signs logins with, and the logins and
      // tokens it must go on refusing. A table's place in this list is its
      // number in a node's database, so those three keep their places; the
      // other places belonged to the tables of the transactions waiting for
      // a block, which are in `Session` now, and are not to be used again
      // (a node that ran before may still hold their rows).
      using Subjective = psibase::SubjectiveTables<RetiredSubjectiveTable0,
                                                   RetiredSubjectiveTable1,
                                                   // The next number of the waiting queue. It stays on
                                                   // disk though the queue does not: the chain's own
                                                   // cursor into the queue (UnappliedTransactionRecord)
                                                   // survives a restart and must never be ahead of it.
                                                   AvailableSequenceTable,
                                                   JWTKeyTable,
                                                   RetiredSubjectiveTable4,
                                                   RetiredSubjectiveTable5,
                                                   RetiredSubjectiveTable6,
                                                   RetiredSubjectiveTable7,
                                                   RetiredSubjectiveTable8,
                                                   RetiredSubjectiveTable9,
                                                   // New tables go last.
                                                   RetiredTokenTable,
                                                   SpentLoginTable>;
      // Kept in memory, empty at every start of the node. The transactions
      // waiting for a block are here: one that was accepted and is in no
      // block when the node stops is gone, and whoever sent it sends it
      // again or sees it expire.
      using Session                 = psibase::SessionTables<TraceClientTable,
                                                             HeldTransactionTable,
                                                             HeldDataTable,
                                                             HeldTotalsTable,
                                                             PendingTransactionTable,
                                                             TransactionDataTable,
                                                             TxFailedTable,
                                                             UnverifiedTransactionTable,
                                                             PendingVerifyTable,
                                                             ReverifySignaturesTable,
                                                             SpeculativeTransactionTable,
                                                             TxStatsTable,
                                                             // New tables go last.
                                                             LateWaitTable,
                                                             EventSocketsTable,
                                                             BillingSetTable>;
      using WriteOnly               = psibase::WriteOnlyTables<UnappliedTransactionTable,
                                                               ReversibleBlocksTable,
                                                               TxSuccessTable,
                                                               VerifyIdTable,
                                                               BlockSizeTable,
                                                               // New tables go last.
                                                               TxKeptTable>;

      std::optional<psibase::SignedTransaction>                    next();
      std::optional<std::vector<std::optional<psibase::RunToken>>> preverify(
          psio::pssz_view<psibase::SignedTransaction> transaction);
      // Handles transactions coming over P2P. A transaction that was held
      // for a later block (push_transaction?after=N) is handed on when it
      // is released and not before: `after` does not travel between nodes.
      //
      // Transact is told of no gateway for it (`Gateway`): the gateway of
      // the node it was pushed to has looked at it, and the block that
      // carries it is applied with none named. What a client pushes to
      // THIS node (push_transaction) is asked about as a gateway's, with
      // nobody signed in, at the first look and in the trial.
      void recv(psio::pssz_view<psibase::SignedTransaction> transaction);
      // Takes a transaction from this node's own sign-up service (x-signup),
      // which had the node's sponsor key sign it, and handles it as recv
      // handles one from another node: it is validated, verified, run and
      // queued like any pushed transaction, and nobody waits for its trace.
      //
      // Only x-signup may call this. A transaction otherwise enters through
      // push_transaction, where the request is identified, bounded and
      // billed by the HTTP service; a method open to any service would let
      // code running on chain feed the queue from inside a transaction,
      // around all of that. x-signup is node-local code that the operator
      // installed, it is reached only through its own HTTP routes, and no
      // chain account can have its name (accounts refuses the `x-` prefix).
      // No gateway is named for it either: no request chose its sender.
      void submit(psio::pssz_view<psibase::SignedTransaction> transaction);
      // The head has changed, or a held transaction's time is up (x-timer)
      void onHeld(std::uint64_t timer);
      // Puts a held transaction through what a pushed one goes through,
      // asked about as a pushed one is: a gateway's, with nobody signed in
      void release(const psibase::Checksum256& id);
      void onRelease(std::uint64_t id, psio::pssz_view<psibase::TransactionTrace> trace);
      // Callbacks used to track successful/expired transactions
      void onTrx(const psibase::Checksum256& id, psio::pssz_view<psibase::TransactionTrace> trace);
      // Callback run when after signature verification
      void onVerify(std::uint64_t                               id,
                    psio::pssz_view<psibase::TransactionTrace> trace,
                    std::optional<psibase::RunToken>            token);
      // Callback run after speculative transaction
      void onSpecTrx(std::uint64_t id, psio::pssz_view<psibase::TransactionTrace> trace);
      void requeue();
      void onRequeue(std::uint64_t id, psio::pssz_view<psibase::TransactionTrace> trace);
      void onBlock();
      // The request is read where it lies: the body of push_transaction is
      // a packed SignedTransaction, which is validated and read through a
      // view, never unpacked.
      auto serveSys(psio::pssz_view<psibase::HttpRequest> request,
                    std::optional<std::int32_t>           socket,
                    std::optional<psibase::AccountNumber> user)
          -> std::optional<psibase::HttpReply>;
      // Returns a login token for the sender. A service can use
      // this to allow a custom authentication scheme.
      //
      // The token carries the `authSequence` of the sender's own row in
      // the accounts service, read when it is made, and names the sender
      // only while that number is the row's (gofractally/psibase#2817). A
      // service of the node itself has no account: its token carries no
      // number, and names it while it has no account.
      std::string login(std::string rootHost);
      /// Like login, for a token that lasts `seconds` (at most the 30 days
      /// of login), and returns its id with it so that the sender can
      /// have it retired (gofractally/psibase#2395).
      IssuedLogin loginFor(std::string rootHost, std::uint32_t seconds);
      /// Retires a token that loginFor gave the sender: from now on it
      /// names nobody. `exp` is the token's expiry, until when the
      /// retirement is kept. Only x-admin may call this: it is what ends
      /// the chain token of an admin session that was signed out.
      void retireLogin(std::string id, std::int64_t exp);

      std::optional<psibase::AccountNumber> getUser(psibase::HttpRequest request);
      /// Like getUser, but also reports guest sessions. Apps are never told
      /// about guests; this is for the request gate and usage accounting.
      SessionInfo getSession(psibase::HttpRequest request);
      /// The same lookup, which says besides whether a sign-in token the
      /// request carried was passed over (SessionLookup). For the node's
      /// HTTP service, which says so on the answer.
      SessionLookup lookupSession(psibase::HttpRequest request);
      /// The same lookup for the bearer token of `request`, with what a
      /// socket that is held to the token keeps of it (BoundSession).
      /// Only the node's event service (x-events) may call this: from
      /// then on it is told when a token is given up (`retireToken`,
      /// `retireLogin`) and closes the sockets it holds to that token.
      BoundSession getBoundSession(psibase::HttpRequest request);
      /// Retires the login token `request` carries as its bearer token:
      /// from now on it names nobody. Called by the http service, which
      /// alone sees the token, for `POST /logout` on this service's host.
      void retireToken(psibase::HttpRequest request);
      /// A token for a browser that is not signed in, carrying a new random
      /// id, to be set as the cookie `__Secure-ANON` for the network's
      /// hosts. The http service asks for one when it answers such a
      /// browser that has none.
      std::string newAnonToken(std::string rootHost);
   };
   PSIO_REFLECT(RTransact,
                method(next),
                method(preverify, transaction),
                method(recv, transaction),
                method(onHeld, timer),
                method(release, id),
                method(onRelease, id, trace),
                method(onTrx, id, trace),
                method(onBlock),
                method(onVerify, id, trace, token),
                method(onSpecTrx, id, trace),
                method(requeue),
                method(onRequeue, id, trace),
                method(serveSys, request, socket, user),
                method(login, rootHost),
                method(loginFor, rootHost, seconds),
                method(retireLogin, id, exp),
                method(getUser, request),
                method(getSession, request),
                method(lookupSession, request),
                method(getBoundSession, request),
                method(retireToken, request),
                method(newAnonToken, rootHost),
                method(submit, transaction))
   PSIBASE_REFLECT_TABLES(RTransact,
                          RTransact::Subjective,
                          RTransact::Session,
                          RTransact::WriteOnly)
}  // namespace SystemService
