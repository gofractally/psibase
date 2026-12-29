#pragma once

#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>

// THE LIMITS A NODE RUNS CODE UNDER, AND WHERE THEY ARE HELD
// (doc/consensus/claims-build.md, 4.1, "The limits for proofs", and 4.3,
// "Where limits are held"). One function says what limits a table may
// hold (limitsRefusal), in the same words wherever a node takes limits
// from: a service's write of a row, a row of a state delta, a header that
// changes the limits for proofs, the state of a snapshot from a peer, and
// the node's own state. The twins are native_functions::check_limits and
// the functions that ask it.
namespace psibase
{
   struct Database;

   /// THE MOST PAGES OF MEMORY A CHAIN'S LIMITS FOR PROOFS MAY ALLOW
   /// (4.1, "Memory"): 32 MiB for the instance of a claim's code. The
   /// limits for transactions keep the ceiling of the engine, 65,536.
   /// The twin is PROOF_PAGES_CEILING.
   inline constexpr std::uint32_t proofPagesCeiling = 512;

   /// THE MOST ELEMENTS A CHAIN'S LIMITS FOR PROOFS MAY ALLOW A TABLE
   /// (4.1, "Tables"): the default of the member. A table's elements are
   /// not charged to a claim's budget, so what a run can be granted of
   /// them is bounded on every chain. The limits for transactions keep the
   /// ceiling of every table, 65,536. The twin is
   /// PROOF_TABLE_ELEMENTS_CEILING.
   inline constexpr std::uint32_t proofTableElementsCeiling = 8192;

   /// THE LIMITS OF `table` ON THIS STATE: its row, and where the chain
   /// holds none WasmConfigRow::defaultFor(table). The one reader of a
   /// missing row: what code is admitted and run under, and what a
   /// block's header says of the limits for proofs. The twin is
   /// native_functions::wasm_config_of.
   WasmConfigRow wasmConfigOf(Database& db, NativeTableNum table);

   /// WHAT LIMITS A TABLE MAY HOLD, WHOEVER WOULD PUT THEM THERE (4.3): at
   /// least one execution memory and no more than every node has room
   /// for, no member above its ceiling, for proofs no more pages and no
   /// more elements of a table than their own ceilings, the stack that an
   /// entry of a run under the table costs at the least, and no more than
   /// the engine's own types hold. The answer is the words of the first
   /// rule that fails, in that order, or nothing; each place that asks
   /// gives them the kind of its own failure.
   std::optional<std::string> limitsRefusal(NativeTableNum table, const WasmConfigRow& row);

   /// A row of limits as bytes, where a service writes it, where a state
   /// delta gives it and where a snapshot holds it: its form, its key,
   /// then limitsRefusal. The words of the first that fails, or nothing.
   std::optional<std::string> wasmConfigRowRefusal(NativeTableNum        table,
                                                   std::span<const char> key,
                                                   std::span<const char> value);

   /// LIMITS FOR PROOFS THAT A CONSENSUS ANNOUNCES ARE HELD TO WHAT A
   /// BLOCK COULD HAVE WRITTEN, WHERE THEY CHANGE (4.3). Limits other
   /// than those in force (`held`) must pass the check of a service's
   /// write of the row of limits for proofs, and are refused in its
   /// words; limits equal to those in force are not checked again. A
   /// chain starts with a consensus that announces none (every member
   /// zero): one that still has those has changed nothing, and one that
   /// goes back to them is a change, and refused. The twin is
   /// header_validation::check_announced_limits.
   std::optional<std::string> announcedLimitsRefusal(const BlockHeaderWasmConfig& held,
                                                     const BlockHeaderWasmConfig& announced);

   /// What a node fails with whose own state holds limits for proofs that
   /// no block could have written; the words of the check follow.
   inline constexpr std::string_view stateLimitsNoBlockWrote =
       "the state holds limits for proofs that no block could have written: ";

   /// THE LIMITS FOR PROOFS OF THIS NODE'S OWN STATE, asked before the
   /// database that block signatures are checked with is made from them
   /// (copyServices): where a state is loaded (BlockAuthState) and where
   /// one is made final. They are held as a change from the consensus a
   /// chain starts with. The rows of a state that blocks made were each
   /// held where a service put them, so what this guards is a state with
   /// rows that came in by a put of the node's own hand: a snapshot's, a
   /// test's. The failure is THE NODE'S OWN (a StoreFailure, with
   /// stateLimitsNoBlockWrote and the words of the check): it says
   /// nothing of any block.
   void checkOwnStateLimits(const BlockHeaderWasmConfig& wasmConfig);

   /// What a snapshot is refused with whose state holds limits that no
   /// block could have written; the words of the check follow.
   inline constexpr std::string_view snapshotLimitsNoBlockWrote =
       "Snapshot holds limits no block could have written: ";

   /// THE LIMITS OF A SNAPSHOT'S STATE, held to what a block could have
   /// written: the two rows of limits, each as the bytes the snapshot has
   /// (wasmConfigRowRefusal; a state with no such row has the default of
   /// that table), and the limits for proofs its consensus announces,
   /// those in office and those of a change that is pending, each as a
   /// change from the limits a chain starts with. Asked of a peer's
   /// snapshot after the state's checksum and before anything of the
   /// snapshot is the node's (ForkDb::apply_snapshot). `database`: the
   /// snapshot's state, with a session open that reads it. The twin is
   /// fork_db::verify_state_limits.
   void verifyStateLimits(Database& database);
}  // namespace psibase
