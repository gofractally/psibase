#pragma once

#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>

#include <utility>

namespace psibase
{
   /// Which code runs for `service`, and the database its record is in:
   /// the reads every engine makes when it opens a service (creates an
   /// execution context for it), gofractally/psibase#2402.
   ///
   /// The reads, in this order, with what each decides:
   ///
   /// 1. `subjective` only (the modes that run node-local services:
   ///    callbacks and queries, and the calls of a transaction made in
   ///    such a mode): the `CodeRow` at `codeKey(service)` in
   ///    `nativeSubjective`. A row with a code hash makes the service a
   ///    node-local one: its flags are the row's `localServiceFlags` plus
   ///    `ExecutionContext::isLocal`, and its record is looked for in
   ///    `nativeSubjective`. No row, or a row without a hash: go on.
   /// 2. Otherwise the `CodeRow` at `codeKey(service)` in `native`. No row:
   ///    "unknown service account: <service>". No hash: "service account
   ///    has no code". Its flags are the row's `chainServiceFlags`.
   /// 3. Whether the `CodeByHashRow` at `codeByHashKey(codeHash, vmType,
   ///    vmVersion)` exists in the database the row came from. If not:
   ///    "service code record is missing". (The code itself is read only
   ///    by a node that has to compile it; the record must exist all the
   ///    same, so that a node with the module and one without agree.)
   ///
   /// A service is opened once per transaction context and mode; the
   /// reads repeated because every transaction, callback and request is a
   /// context of its own: 113 of the 410 store lookups of a pushed
   /// transfer, 51 of 169 of an idle block, 18 of 54 of a page request,
   /// for rows that change only when code is set.
   ///
   /// What they found is therefore remembered, on the thread that read,
   /// under the epoch the database read at (`Database::codeEpoch`), and
   /// used again by an open on that thread whose database reads at the
   /// same epoch. An epoch names one content of the code tables of one
   /// database: any write of a key of those tables, through any context,
   /// ends it for whoever can see the write, and a state that such a
   /// write did not touch keeps it. So:
   ///
   /// - a write of a code row or record by this transaction, earlier in
   ///   the same action or in an earlier one: the session has no epoch
   ///   from that write on, and every later open reads the store. (A
   ///   service that is already open keeps the code it was opened with
   ///   until its transaction context ends, as before: that is the map of
   ///   execution contexts, which this does not touch.)
   /// - a transaction that is rolled back after such a write: nothing was
   ///   remembered while the write was visible, because the session had no
   ///   epoch; the session has none until its block ends.
   /// - a block that sets code: its state has an epoch of its own; the
   ///   states before it, and the forks beside it, keep theirs.
   /// - a fork switch: a context reads at the epoch of the state it is
   ///   on. States on two forks share an epoch only if no block between
   ///   them and their common ancestor wrote the code tables.
   /// - a speculative run or a query on the head while a block is made on
   ///   another thread: each thread remembers for itself, and the block's
   ///   own writes are visible to nobody else until its state is the head.
   /// - a node-local service installed, changed or removed: the
   ///   publication ends the node-local epoch for every thread; inside the
   ///   section that makes the change there is none from the write on.
   ///
   /// Only a successful open is remembered (and, for step 1, that the
   /// service is no node-local one): every refusal is found by reading.
   /// The errors and their texts are as before. A read is timed but not
   /// metered or billed, so no objective value changes; what a read also
   /// was is one more point at which a run whose time is up stops, and a
   /// remembered open has two or three fewer of those.
   ///
   /// Locks: an open that finds what it remembered takes none (the epoch
   /// of `native` is a field of the revision, that of `nativeSubjective`
   /// one atomic load). An open that reads takes what its reads took
   /// before: the mutex of the published node-local roots once for each
   /// read of `nativeSubjective` made outside a section.
   ///
   /// The whole argument rests on `Database::codeEpoch` (db.hpp).
   std::pair<CodeRow, DbId> openServiceCode(Database&     database,
                                            AccountNumber service,
                                            bool          subjective);
}  // namespace psibase
