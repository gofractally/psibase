#pragma once

#include <cstddef>
#include <cstdint>
#include <psibase/crypto.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/trace.hpp>

namespace psibase
{
   struct DatabaseConfig;
}

namespace psibase::tester::raw
{

#define TESTER_NATIVE(name) [[clang::import_module("psibase"), clang::import_name(#name)]]

   TESTER_NATIVE(openChain)
   std::uint32_t openChain(const char*                    path,
                           std::uint32_t                  pathlen,
                           std::uint16_t                  oflags,
                           std::uint64_t                  fs_rights_base,
                           const psibase::DatabaseConfig* config);

   TESTER_NATIVE(createChain)
   std::uint32_t createChain(std::uint64_t hot_addr_bits,
                             std::uint64_t warm_addr_bits,
                             std::uint64_t cool_addr_bits,
                             std::uint64_t cold_addr_bits);
   TESTER_NATIVE(cloneChain) std::uint32_t cloneChain(std::uint32_t chain);
   TESTER_NATIVE(getFork) void getFork(std::uint32_t chain, const psibase::Checksum256& id);
   TESTER_NATIVE(destroyChain) void destroyChain(std::uint32_t chain);
   TESTER_NATIVE(finishBlock) void finishBlock(std::uint32_t chain_index);
   /// A block given as the row a block log stores it in: run on the
   /// chain's head and made the head. The block's id (32 bytes) is read
   /// with getResult; returns its size.
   TESTER_NATIVE(pushStoredBlock)
   std::uint32_t pushStoredBlock(std::uint32_t chain_index, const char* row, std::uint32_t row_len);
   /// The events (gofractally/psibase#2311) of the blocks finished since the
   /// last call: a packed std::vector<EmittedEvent>, read with getResult.
   TESTER_NATIVE(takeEvents) std::uint32_t takeEvents(std::uint32_t chain_index);
   /// The size `code` inflates to, where it is one complete Brotli stream
   /// that inflates to at most the limit for a module; otherwise -1, and
   /// the text for why is read with getResult. The tester's decoder
   /// answers (the one both nodes run): a tester program links none.
   TESTER_NATIVE(testerCodeInflatedSize)
   std::int64_t testerCodeInflatedSize(const char* code, std::uint32_t codeLen);
   TESTER_NATIVE(runAction)
   std::uint32_t runAction(std::uint32_t chain_index,
                           RunMode       mode,
                           bool          head,
                           const char*   args_packed,
                           std::uint32_t args_packed_size);
   TESTER_NATIVE(pushTransaction)
   std::uint32_t pushTransaction(std::uint32_t chain_index,
                                 const char*   args_packed,
                                 std::uint32_t args_packed_size);
   TESTER_NATIVE(httpRequest)
   std::int32_t httpRequest(std::uint32_t chain_index,
                            const char*   args_packed,
                            std::uint32_t args_packed_size);
   TESTER_NATIVE(socketRecv) std::uint32_t socketRecv(std::int32_t fd, std::size_t* size);
   // The block's time is a count of SECONDS since 1970 in 32 unsigned bits,
   // as a block's time is (issue 2581). It was a 64-bit count of
   // microseconds: a test module built for that asks for an import of
   // another type, so it is refused when it is loaded and its count is not
   // read as seconds.
   TESTER_NATIVE(startBlock)
   void startBlock(std::uint32_t chain_index,
                   std::uint32_t time_seconds,
                   std::uint64_t producer,
                   TermNum       term,
                   BlockNum      commitNum);

   [[noreturn]]
   TESTER_NATIVE(abortMessage) void abortMessage(const char* message, std::uint32_t len);

   TESTER_NATIVE(getResult)
   std::uint32_t getResult(const char* dest, std::uint32_t destSize, std::uint32_t offset);

   TESTER_NATIVE(getKey) std::uint32_t getKey(const char* dest, std::uint32_t destSize);

   TESTER_NATIVE(kvGet)
   std::uint32_t kvGet(std::uint32_t chain, DbId db, const char* key, std::uint32_t keyLen);

   TESTER_NATIVE(kvGreaterEqual)
   std::uint32_t kvGreaterEqual(std::uint32_t chain,
                                DbId          db,
                                const char*   key,
                                std::uint32_t keyLen,
                                std::uint32_t matchKeySize);

   TESTER_NATIVE(kvLessThan)
   std::uint32_t kvLessThan(std::uint32_t chain,
                            DbId          db,
                            const char*   key,
                            std::uint32_t keyLen,
                            std::uint32_t matchKeySize);

   TESTER_NATIVE(kvMax)
   std::uint32_t kvMax(std::uint32_t chain, DbId db, const char* key, std::uint32_t keyLen);

   // What the tester's own context of the chain has counted; a
   // transaction's count is read by a service inside it.
   TESTER_NATIVE(kvGetStorageUsage)
   std::uint32_t kvGetStorageUsage(std::uint32_t chain);

   TESTER_NATIVE(kvPut)
   void kvPut(std::uint32_t chain,
              psibase::DbId db,
              const char*   key,
              std::uint32_t keyLen,
              const char*   value,
              std::uint32_t valueLen);

   TESTER_NATIVE(kvRemove)
   void kvRemove(std::uint32_t chain, psibase::DbId db, const char* key, std::uint32_t keyLen);

   TESTER_NATIVE(checkoutSubjective) void checkoutSubjective(std::uint32_t chain);
   TESTER_NATIVE(commitSubjective) bool commitSubjective(std::uint32_t chain);
   TESTER_NATIVE(abortSubjective) void abortSubjective(std::uint32_t chain);

   // The chain's vault (rust/node/psinode/VAULT.md, section 9; psitest-rs).
   // A new chain has none, as a node nobody signed in to. Mode 1 makes it
   // the first time and unlocks it as a test node's is (its state says
   // `development`); mode 2 locks it.
   TESTER_NATIVE(testerVault) void testerVault(std::uint32_t chain, std::uint32_t mode);
   // A typed secret of a vault that testerVault unlocked, by its whole
   // label (`<service>.<name>`). An empty value takes it away.
   TESTER_NATIVE(testerVaultSecret)
   void testerVaultSecret(std::uint32_t chain,
                          const char*   label,
                          std::uint32_t labelLen,
                          const char*   value,
                          std::uint32_t valueLen);

   TESTER_NATIVE(commitState)
   void commitState(std::uint32_t chain);

   /// What names the state delta of a block, as the block's entry in the
   /// fork database of the chain holds it
   /// (doc/consensus/state-deltas.md, sections 6 and 6a): a packed
   /// StateDeltaRef, read with getResult. Returns its size, or -1 when
   /// the block has no entry or its entry has no reference.
   TESTER_NATIVE(getDeltaRef)
   std::uint32_t getDeltaRef(std::uint32_t chain, const psibase::Checksum256& id);

   /// commitState for a state that was not made by running its block (a
   /// snapshot): `ref` is the packed StateDeltaRef of the state's head
   /// block. It is written as the reference of the head's entry in the
   /// fork database, with the entry, before the head moves to it
   /// (section 6a, rule 9).
   TESTER_NATIVE(commitStateWithDelta)
   void commitStateWithDelta(std::uint32_t chain, const char* ref, std::uint32_t refLen);

   /// The events databases of index threads 1 to 3 (DbId::events1 to
   /// events3: 17, 18 and 19) are state that only index services write,
   /// so kvPut and kvRemove refuse them. These two are for a state that
   /// is not made by running its blocks: the loader of a snapshot file,
   /// which carries the rows of the three
   /// (rust/node/psinode-native/INDEX-THREADS.md, "Snapshots and the
   /// signed state checksum"). clearEvents leaves the three databases
   /// without a row. putEventsRow writes one row of one of them. Neither
   /// may be called while a block is being built.
   TESTER_NATIVE(clearEvents)
   void clearEvents(std::uint32_t chain);
   TESTER_NATIVE(putEventsRow)
   void putEventsRow(std::uint32_t chain,
                     psibase::DbId db,
                     const char*   key,
                     std::uint32_t keyLen,
                     const char*   value,
                     std::uint32_t valueLen);

   /// Asks that this program, if it does not end with success, leave
   /// nothing of its own at `path`, the place of a database. When the
   /// program has ended and its chains are closed, the directory is
   /// removed if it was not there at this call; if it was, every entry
   /// that was not in it at this call is removed. Call it before a chain
   /// is opened there. A program that ends with success (its main returns
   /// 0) leaves the place as it made it.
   TESTER_NATIVE(removeOnFailure)
   void removeOnFailure(const char* path, std::uint32_t pathLen);

#undef TESTER_NATIVE

}  // namespace psibase::tester::raw

namespace psibase::tester
{
   TransactionTrace pushTransaction(std::uint32_t chain, const SignedTransaction& signedTrx);
   TransactionTrace runAction(std::uint32_t chain, RunMode mode, bool head, const Action& act);
}  // namespace psibase::tester
