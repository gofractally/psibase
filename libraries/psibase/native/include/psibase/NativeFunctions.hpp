#pragma once

#include <psibase/BucketSet.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/indexGas.hpp>

#include <psibase/nativeTables.hpp>
#include <psizam/detail/argument_proxy.hpp>
#include <span>

namespace psibase
{
   struct NativeFunctions
   {
      Database&           database;
      TransactionContext& transactionContext;
      const DbMode&       dbMode;
      CodeRow             code               = {};
      ActionContext*      currentActContext  = nullptr;  // Changes during recursion
      ExecutionContext*   currentExecContext = nullptr;

      std::vector<char> result_key;
      std::vector<char> result_value;

      // A (pointer, length) pair of the caller's memory, held to the check
      // that the engine makes of every span argument before a host function
      // runs: for a function that takes such a pair as two integers. Set by
      // the engine that runs the code.
      std::span<const char> (*callerSpan)(NativeFunctions&,
                                          std::uint32_t ptr,
                                          std::uint32_t len) = nullptr;

      // Takes gas from the running instance, for the host calls of an index
      // service (psibase/indexGas.hpp). False, with nothing left, if less
      // is left than is asked; true, with nothing taken, where no gas is
      // counted (the thread of the services that cannot fail). Set by the
      // engine that counts gas.
      bool (*takeGas)(NativeFunctions&, std::uint64_t gas) = nullptr;
      // An index service enters a host function: refused, or paid for.
      void indexEnter(std::string_view name, index_gas::Rule rule);
      // An index service pays `gas`, or its event is out of gas.
      void chargeGas(std::uint64_t gas);
      // An index service pays for the bytes a call reads or writes; nothing
      // for any other execution.
      void chargeBytes(std::uint64_t bytes);

      BucketSet buckets;

      // TODO: delete range. Need some way for system services to enable/disable it
      //       since it's only compatible with some resource models

      uint32_t getResult(std::span<char> dest, uint32_t offset);
      uint32_t getKey(std::span<char> dest);
      void     writeConsole(std::span<const char> str);
      void     abortMessage(std::span<const char> str);
      int32_t  clockTimeGet(uint32_t id, psizam::detail::argument_proxy<uint64_t*> time);
      void     getRandom(std::span<char> dest);
      void     setMaxCpuTime(uint64_t nanoseconds);
      uint32_t getCurrentAction();
      uint32_t call(std::span<const char> data, std::uint64_t flags);
      void     setRetval(std::span<const char> data);
      uint32_t kvOpen(uint32_t db, std::span<const char> prefix, uint32_t mode);
      uint32_t kvOpenAt(uint32_t handle, std::span<const char> prefix, uint32_t mode);
      void     kvClose(uint32_t handle);
      void     exportHandles(std::span<const char> data);
      uint32_t importHandles();
      void     kvPut(uint32_t handle, std::span<const char> key, std::span<const char> value);
      void     kvRemove(uint32_t handle, std::span<const char> key);
      uint32_t kvGet(uint32_t handle, std::span<const char> key);
      uint32_t kvGreaterEqual(uint32_t handle, std::span<const char> key, uint32_t matchKeySize);
      uint32_t kvLessThan(uint32_t handle, std::span<const char> key, uint32_t matchKeySize);
      uint32_t kvMax(uint32_t handle, std::span<const char> key);
      uint32_t kvGetStorageUsage();

      void checkoutSubjective();
      bool commitSubjective();
      void abortSubjective();

      int32_t socketOpen(std::span<const char> args);
      int32_t socketSend(int32_t fd, std::span<const char> msg, std::uint32_t flags);
      int32_t socketSetFlags(int32_t fd, std::uint32_t mask, std::uint32_t value);

      // UI events (gofractally/psibase#2311)
      void    emitEvent(std::uint32_t kind, std::span<const char> event);
      int32_t socketSubscribe(int32_t fd, std::span<const char> subscription);
      // The history indexer (gofractally/psibase#2311): a node-local
      // service registers the region of its memory that the chain thread
      // writes a block's history events into, and waits for them.
      // eventsWait returns how far the region is the block's, or
      // 0xffffffff (the block is over), 0xfffffffe (it was dropped),
      // 0xfffffffd (the contents moved to the front: read from 0 again).
      uint32_t eventsRegion(std::span<char> region);
      uint32_t eventsWait(std::span<char> region, uint32_t consumed);

      std::uint32_t readFile(std::span<const char> path);

      // SHA-256 of `data`, written to the 32 bytes at `out`. For every
      // service in every kind of run: it reads the caller's memory and
      // nothing else. Both ranges are checked against the caller's memory
      // before anything runs; they may overlap, since the digest is complete
      // before it is written. The current result and key are not touched.
      // The Rust node's twin is `sha256` in psinode-native's
      // native_functions.rs (INDEX-THREADS.md, "The sha256 host call").
      void sha256(std::span<const char> data, psizam::detail::argument_proxy<Checksum256*> out);
      std::uint32_t verifyWasm(std::span<const char> wasm,
                               std::span<const char> input,
                               std::uint64_t         fuel);

      // Index requests (psibase/indexRequests.hpp; the Rust node's
      // INDEX-THREADS.md, "Index requests"). A transaction asks for `key`
      // and `value` (with bit 0 of `flags`: a tombstone for `key`) to be
      // given to the index service `service` on index thread `thread`,
      // with `gas` for the work. Returns the request's number among the
      // block's index requests.
      //
      // The two (pointer, length) pairs are integers and not spans: the
      // function holds them to the caller's memory itself (callerSpan), in
      // the order of the Rust node's `index_event`: the numbers first, then
      // the key, then the value, and the value only when it is read.
      std::uint32_t indexEvent(std::uint64_t gas,
                               std::uint32_t thread,
                               std::uint64_t service,
                               std::uint32_t keyPtr,
                               std::uint32_t keyLen,
                               std::uint32_t valuePtr,
                               std::uint32_t valueLen,
                               std::uint32_t flags);
      // An index service that cannot fail reports the root of what it
      // keeps (32 bytes). The root the chain's root service reports is the
      // block's; what another service reports is not kept. The pair is
      // integers for the order of the checks (`index_set_root`).
      void indexSetRoot(std::uint32_t rootPtr, std::uint32_t rootLen);
      // The sum of the gas stated in the index requests of the transaction
      // so far. For a privileged service, in a transaction.
      std::uint64_t indexGasStated();

      // Plain files of the calling node-local service (FileStore.hpp)
      std::int32_t  fileAppend(std::span<const char> name, std::span<const char> data);
      std::int32_t  fileCommit(std::span<const char> pending, std::span<const char> name);
      std::int32_t  fileRemove(std::span<const char> name, std::uint32_t pending);
      std::uint32_t fileSize(std::span<const char> name, std::uint32_t pending);
      std::uint32_t fileRead(std::span<const char> name, std::uint64_t offset, std::uint32_t length);
   };  // NativeFunctions

   // A row of `native` that reaches the store without a block that writes
   // it: a record of a delta or of a set that a joining node applies
   // (state_delta::apply; doc/consensus/state-deltas.md, section 12). The
   // bytes are a peer's, and the node reads these rows afterwards as rows
   // it wrote. So the row is held to what a put by a service is held to
   // in a block, by the table in its key, without the parts that need the
   // block (the row before, the transaction):
   //
   //   1 status              the form (exactly a packing), the key
   //   2 code                the form, the key of its codeNum
   //   3 codeByHash          the form, codeHash is the hash of the code,
   //                         the key
   //   5, 6 wasm config      the form, the key, the limits
   //   7 config              the form, the key, the limits
   //   8 notify              nothing (a put in a block gets no check)
   //   12 scheduledSnapshot  the form, the key
   //   25 deltaCommit        the form, the key (the node alone writes
   //   26 deltaAttest        these; they are state as the others are)
   //   any other             refused
   //
   // Code is not admitted or compiled: a node that joined admits a
   // service's code when it first runs it.
   //
   // Throws std::runtime_error with the write check's own text. The
   // caller says which table (state_delta::apply: "state delta: native
   // table N: " before it).
   void verifyNativeRowOfDelta(std::span<const char> key, std::span<const char> value);
   // The removal of a row of `native` likewise: the key is of one of the
   // tables above.
   void verifyNativeRemovalOfDelta(std::span<const char> key);
}  // namespace psibase
