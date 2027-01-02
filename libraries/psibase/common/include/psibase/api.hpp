#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/RpcFwd.hpp>
#include <psibase/block.hpp>
#include <psibase/check.hpp>
#include <psibase/db.hpp>
#include <psio/key.hpp>
#include <psio/shapes.hpp>
#include <psio/buffer.hpp>
#include <psio/mutable_view.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <algorithm>
#include <cstring>
#include <optional>
#include <span>
#include <vector>

#ifdef COMPILING_WASM
#define PSIBASE_NATIVE(x) [[clang::import_name(#x)]]
#else
#define PSIBASE_NATIVE(x)
#endif

// THE CONSOLE (doc/consensus/host-api.md, section 6). `writeConsole` is a
// debug import: code that imports it is refused on a chain whose debug
// status is not set. So wasm built in release generates nothing for console
// output and does not declare the import; wasm built in debug
// (PSIBASE_DEBUG_CONSOLE, which the debug build of the SDK defines for all
// that link it) and the tester's own programs have it. The two builds differ
// in nothing else.
#if !defined(COMPILING_WASM) || defined(PSIBASE_DEBUG_CONSOLE) || defined(COMPILING_TESTS)
#define PSIBASE_HAS_CONSOLE 1
#else
#define PSIBASE_HAS_CONSOLE 0
#endif

namespace psibase
{
   using EventNumber = uint64_t;

   template <typename T>
   concept NotOptional = !psio::is_optional<T>::value;

   enum class CallFlags : std::uint64_t
   {
      none = 0,

      /// Switch to RPC mode.
      ///
      /// On the block producer, save the result. On replay, skip execution
      /// and return the same result as the block producer.
      ///
      /// Can only be used in a transaction, and only to call a service whose
      /// code row has the flag `CodeRow::allowSubjectiveMode` ("service may
      /// not be called in subjective mode" otherwise; RPC mode is what
      /// users are told is subjective mode). Only this call is checked: a
      /// service reached by a plain call from inside it runs in the mode
      /// whatever its flags.
      ///
      /// All services called during subjective execution will be instantiated
      /// in a separate namespace. Thus, if a service is called normally and
      /// also during subjective execution, it will be instantiated twice.
      ///
      /// It is unspecified whether services that have been used in earlier
      /// subjective calls in the same transaction will be instantiated again.
      /// A database handle such a service keeps from one call to the next
      /// is held, each time it is used, to what the run mode of that call
      /// allows.
      runModeRpc = 1,

      /// Switch to callback mode.
      ///
      /// On the block producer, save the result. On replay, suppress errors,
      /// ignore the return value, and return the same result as the block
      /// producer.
      ///
      /// Can only be used in a transaction, and only to call a service whose
      /// code row has the flag `CodeRow::allowCallbackMode` ("service may
      /// not be called in callback mode" otherwise).
      ///
      /// All services called during subjective execution will be instantiated
      /// in a separate namespace. Thus, if a service is called normally and
      /// also during subjective execution, it will be instantiated twice.
      ///
      /// It is unspecified whether services that have been used in earlier
      /// subjective calls in the same transaction will be instantiated again.
      runModeCallback = 2,

      /// The run mode `verify`: the node runs the code a hash names, as it
      /// runs the code a transaction's claim names
      /// (doc/consensus/claims-build.md, 3.5). The callee is no account:
      /// the action is an action by hash, `service` 0 and the 32 bytes of
      /// the code's hash before the arguments (`actionByHash`,
      /// psibase/serviceEntry.hpp; H.5).
      ///
      /// Asked through [checkerAccepts] (psibase/checker.hpp) and through
      /// nothing else of the SDK: what such code answered is taken for a
      /// yes only where it is exactly the one byte 01, and no reader of a
      /// returned value here is held to that. So [callInto], and with it
      /// every call of the SDK, aborts where it is handed this value.
      runModeVerify = 3,
   };

   enum class SocketFlags : std::uint32_t
   {
      /// If this flag is set, x-http::close will be called when the
      /// socket is closed.
      notifyClose = 1,
      /// If this flag is set, the socket will be closed as soon as
      /// all closeLocks are released.
      autoClose = 2,
      /// If this flag is set, then a message can be received
      /// through x-http::recv. This flag is automatically unset
      /// before x-http::recv is called.
      recv = 4,
      /// This flag is context-local. The socket will not be closed
      /// as long as any context holds a close lock.
      lockClose = 8,
   };
   constexpr SocketFlags operator|(SocketFlags lhs, SocketFlags rhs)
   {
      return static_cast<SocketFlags>(static_cast<std::uint32_t>(lhs) |
                                      static_cast<std::uint32_t>(rhs));
   }

   // These use mangled names instead of extern "C" to prevent collisions
   // with other libraries.
   namespace raw
   {
      // THE DESTINATION RULE (doc/consensus/host-api.md, section 1). Every
      // call that answers with bytes takes `(dest, destSize)`, `destSize`
      // signed:
      // - `destSize > 0`: the caller's own buffer. At most `destSize` bytes
      //   are written at `dest`, the rest of the buffer is left as it was,
      //   and the call returns the answer's FULL size.
      // - `destSize <= 0`: the node asks the instance's export
      //   `psibase_alloc` for exactly the bytes it writes (`dest` must be
      //   0; `-destSize` is a cap, 0 is none) and returns
      //   `(size << 32) | pointer`.
      // The SDK itself uses the first form only: see `psibase_alloc`
      // (service/src/arguments.cpp) for where the bytes of the second go
      // in a service.

      /// The remainder of the last answer of the current action that is not
      /// a database's and did not fit the destination it was given (a return
      /// value, handles, a file)
      ///
      /// Copies from `offset` by the destination rule and returns the
      /// answer's full size. Database reads neither set nor clear it.
      PSIBASE_NATIVE(getResult)
      std::int64_t getResult(char* dest, std::int32_t destSize, std::uint32_t offset);

#if PSIBASE_HAS_CONSOLE
      /// Write `message` to console
      ///
      /// Message should be UTF8. A DEBUG import: code that imports it is
      /// refused on a chain whose debug status is not set (a node-local
      /// service may import it on any chain). Not declared in a release
      /// build: use [psibase::writeConsole], which is nothing there.
      PSIBASE_NATIVE(writeConsole) void writeConsole(const char* message, uint32_t len);
#endif

      /// Calls `method` of `service` as `sender`, with the packed arguments
      /// `args`
      ///
      /// Returns the size of the callee's return value, which is written by
      /// the destination rule; what did not fit is [getResult]'s.
      ///
      /// If the callee aborted, returns `-size - 1`, `size` being the size
      /// of the bytes it aborted with; they are written in place of a
      /// return value. The transaction can then no longer succeed. All the
      /// caller may still do is abort itself, with bytes of its own or with
      /// the callee's: any other host call (but a UI event) and a return
      /// end the transaction at once with the node's own cause.
      ///
      /// A `sender` other than the calling service is refused unless the
      /// caller is privileged.
      ///
      /// The callee may call back into this service while the call runs:
      /// `dest` must not be a buffer that an entry of this service would
      /// write to.
      PSIBASE_NATIVE(call)
      std::int64_t call(std::uint64_t sender,
                        std::uint64_t service,
                        std::uint64_t method,
                        const char*   args,
                        std::uint32_t argsLen,
                        CallFlags     flags,
                        char*         dest,
                        std::int32_t  destSize);

      /// Set the return value of the currently-executing action
      PSIBASE_NATIVE(setRetval) void setRetval(const char* retval, uint32_t len);

      /// Opens a key-value database
      ///
      /// The prefix will be added automatically to all accesses using the handle.
      ///
      /// Access control is checked at open:
      /// - Native databases can only be opened by privileged services
      /// - For regular databases, the first 8 bytes of the prefix must be the
      ///   caller service (big endian)
      /// - Some databases forbid reading or writing depending on the run mode
      ///
      /// The maximum number of handles that a service can have open
      /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
      /// is exceeded, this function will abort.
      ///
      /// The handle is only usable by the current service. Use `exportHandles`
      /// to pass it to another service.
      PSIBASE_NATIVE(kvOpen)
      KvHandle kvOpen(DbId db, const char* prefix, uint32_t len, KvMode mode);

      /// Opens a subtree of a key-value database
      ///
      /// - The prefix will be appended to any prefix that the source has
      /// - The mode must be at least as restrictive as the source mode
      ///
      /// The maximum number of handles that a service can have open
      /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
      /// is exceeded, this function will abort.
      PSIBASE_NATIVE(kvOpenAt)
      KvHandle kvOpenAt(KvHandle db, const char* prefix, uint32_t len, KvMode mode);

      /// Closes a key-value database
      ///
      /// If the handle was exported, all copies are unaffected and
      /// will remain usable until they are also closed.
      PSIBASE_NATIVE(kvClose) void kvClose(KvHandle handle);

      /// Copies handles across the next call or return.
      ///
      /// If exportHandles is called more than once, the value set by the
      /// last call will be used. The export set is distinct from the import
      /// set. When entering or returning to a service, the export set always
      /// starts empty.
      ///
      /// Handles cannot be exported across a boundary that changes the run mode.
      ///
      /// `handles` must contain a PSSZ-packed `vector<KvHandle>`.
      PSIBASE_NATIVE(exportHandles) void exportHandles(const char* handles, uint32_t len);

      /// Loads handles from the caller or the last callee.
      ///
      /// The answer is a PSSZ-packed `vector<KvHandle>`, written by the
      /// destination rule; the call returns its size. Handles are scoped to
      /// a single service, and their representation in this service is not
      /// the same as the representation in the service that provided them.
      ///
      /// This function clears the import set. Subsequent calls will
      /// return an empty list.
      ///
      /// The maximum number of handles that a service can have open
      /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
      /// is exceeded, this function will abort.
      PSIBASE_NATIVE(importHandles)
      std::int64_t importHandles(char* dest, std::int32_t destSize);

      /// Set a key-value pair
      ///
      /// `flags`: 0 any; 1 insert only; 2 update only. Returns the size of
      /// the value that was there, -1 if there was no row, or -2 where the
      /// node cannot say (a database the service may write but not read;
      /// `flags` must then be 0). Nothing is written when `flags` forbids
      /// it: insert only and a size `>= 0`, update only and -1.
      PSIBASE_NATIVE(kvPut)
      std::int64_t kvPut(KvHandle      db,
                         const char*   key,
                         std::uint32_t keyLen,
                         const char*   value,
                         std::uint32_t valueLen,
                         std::uint32_t flags);

      /// Remove a key-value pair if it exists
      PSIBASE_NATIVE(kvRemove) void kvRemove(KvHandle db, const char* key, uint32_t keyLen);

      /// Remove the rows [kvScan] would return for the same range and
      /// flags, in that order, at most `maxRows` of them
      ///
      /// `maxRows` 0 aborts; one call removes at most 1,024 rows. Returns
      /// `(more << 32) | removed`.
      PSIBASE_NATIVE(kvRemoveRange)
      std::int64_t kvRemoveRange(KvHandle      db,
                                 const char*   lower,
                                 std::uint32_t lowerLen,
                                 const char*   upper,
                                 std::uint32_t upperLen,
                                 std::uint32_t flags,
                                 std::uint32_t maxRows);

      /// Get a value
      ///
      /// Returns the value's FULL size, or -1 if there is no row. Copies
      /// `min(size - offset, destSize)` bytes of it from `offset`, by the
      /// destination rule; an `offset` at or beyond the size copies
      /// nothing. Every call is a fresh lookup: the node keeps nothing of
      /// a row between calls.
      PSIBASE_NATIVE(kvGet)
      std::int64_t kvGet(KvHandle      db,
                         const char*   key,
                         std::uint32_t keyLen,
                         char*         dest,
                         std::int32_t  destSize,
                         std::uint32_t offset);

      /// The rows of `[lower, upper)`, in order
      ///
      /// The bounds and the keys returned are relative to the handle's
      /// prefix. An empty `upper` is the end of the handle's keys.
      ///
      /// `flags`: bit 0 reverse (from the end of the range down); bit 1
      /// `lower` excluded; bit 2 `upper` included.
      ///
      /// `maxRows`: 0 aborts; more than 64 is taken as 64. `maxValue`: each
      /// value is returned as its first `min(size, maxValue)` bytes; 0 asks
      /// for keys only.
      ///
      /// The answer is one packed `ScanResult` ([ScanResultView] reads it),
      /// written by the destination rule; the call returns its size. Whole
      /// rows only: a row is in iff the result with it fits `destSize`.
      /// `more` is set whenever `maxRows` or the room stopped the scan, and
      /// `need` is then the size that holds the rows returned and the row
      /// that did not fit. A `destSize` below 17 aborts.
      ///
      /// To go on: forward, `lower` = the last key with bit 1; in reverse,
      /// `upper` = the last key without bit 2.
      PSIBASE_NATIVE(kvScan)
      std::int64_t kvScan(KvHandle      db,
                          const char*   lower,
                          std::uint32_t lowerLen,
                          const char*   upper,
                          std::uint32_t upperLen,
                          std::uint32_t flags,
                          char*         dest,
                          std::int32_t  destSize,
                          std::uint32_t maxRows,
                          std::uint32_t maxValue);

      /// What this execution has stored and freed so far
      ///
      /// The answer is a packed [StorageUsage] (32 bytes), written by the
      /// destination rule; the call returns its size. Privileged services
      /// only.
      PSIBASE_NATIVE(kvGetStorageUsage)
      std::int64_t kvGetStorageUsage(char* dest, std::int32_t destSize);

      /// Commits to a key and a value, which the node hashes: the
      /// `merkleRoot` of the next block's header covers them
      ///
      /// A `valueLen` of 0xffffffff takes the key out; `value` is then not
      /// read.
      PSIBASE_NATIVE(merkleSet)
      void merkleSet(const char*   key,
                     std::uint32_t keyLen,
                     const char*   value,
                     std::uint32_t valueLen);

      /// Appends a merkle event to the block's, and returns its place among
      /// them
      ///
      /// `emitter`: the calling service; any account where the caller is
      /// the service that `IndexConfigRow::eventRootService` names.
      PSIBASE_NATIVE(merkleEvent)
      std::uint32_t merkleEvent(std::uint64_t emitter,
                                const char*   key,
                                std::uint32_t keyLen,
                                const char*   value,
                                std::uint32_t valueLen);

      /// How many times this transaction called `merkleSet` so far
      PSIBASE_NATIVE(merkleCount)
      std::uint32_t merkleCount();

      /// For a query only: the proof that `key` of the calling service has
      /// this value under the `merkleRoot` of the header in the status row
      /// (`head`)
      ///
      /// A `valueLen` of 0xffffffff: that the key has none. The answer is,
      /// by the destination rule, the event root of the block before that
      /// header (20 bytes), then the proof; at most 3288 bytes in all.
      /// Aborts if that header's root does not hold it. What the last block
      /// wrote is proven by the next block's header.
      PSIBASE_NATIVE(merkleProve)
      std::int64_t merkleProve(const char*   key,
                               std::uint32_t keyLen,
                               const char*   value,
                               std::uint32_t valueLen,
                               char*         dest,
                               std::int32_t  destSize);

      /// Gets the current value of a clock in nanoseconds.
      ///
      /// This function is non-deterministic and is only available in subjective services.
      ///
      /// The following clocks are supported
      /// - `__WASI_CLOCKID_REALTIME` returns wall-clock time since the unix epoch.
      /// - `__WASI_CLOCKID_MONOTONIC` returns monotonic time since an unspecified epoch.
      ///   All uses of CLOCK_MONOTONIC within the same block use the same epoch.
      /// - `__WASI_CLOCKID_PROCESS_CPUTIME_ID` measures CPU time spent executing the
      ///   current transaction.
      ///
      /// Returns 0 on success or an error code on failure.
      ///
      /// Errors:
      /// - `EINVAL`: the clock id is not supported
      int32_t clockTimeGet(uint32_t id, uint64_t* time);

      /// Fills a buffer with random bytes
      ///
      /// This function is non-deterministic and is only available in subjective services.
      PSIBASE_NATIVE(getRandom) void getRandom(void* buf, std::uint32_t len);

      /// Sets the CPU timer to expire after the current transaction/query/callback
      /// context has run for a given number of nanoseconds. When the timer
      /// expires, the current context will be terminated. Setting the timeout
      /// replaces any previous timeout.
      PSIBASE_NATIVE(setMaxCpuTime) void setMaxCpuTime(uint64_t ns);

      /// Loads the subjective database
      ///
      /// - The subjective database may not be accessed without calling this first
      /// - If the subjective database is already checked out, this will create a nested checkout
      /// - If an action checks out the subjective database and does not commit it before
      ///   returning, any changes will be discarded.
      ///
      /// There exists a total ordering of all top-level checkouts. Every read of the subjective
      /// database returns the most recent write in the current checkout or in previous checkouts
      /// that were successfully committed.
      ///
      /// The following state is controlled by checkoutSubjective
      /// - DbId::subjective
      /// - Socket auto-close
      ///
      /// State that is not affected includes
      /// - Databases that follow forks
      /// - WASM linear memory
      /// - Socket messages sent
      PSIBASE_NATIVE(checkoutSubjective) void checkoutSubjective();
      /// Attempts to commit changes to the subjective database
      ///
      /// - If changes were committed successfully, returns true and closes the subjective database
      /// - If changes were not successfully committed, returns false and reloads the subjective database, starting a new checkout
      /// - It is an error if the current action did not check out the subjective database
      ///
      /// If there were no writes to the subjective database or if this is a nested checkout, commit always succeeds.
      PSIBASE_NATIVE(commitSubjective) bool commitSubjective();
      /// Closes the current checkout and discards any changes made to
      /// the subjective database
      PSIBASE_NATIVE(abortSubjective) void abortSubjective();

      /// Starts a new HTTP request
      ///
      /// Returns a socket on success or a negative error code on failure
      ///
      /// Errors:
      /// - `ENOSYS`: the host does not support sockets
      PSIBASE_NATIVE(socketOpen)
      std::int32_t socketOpen(const void* data, std::size_t size);

      /// Send a message to a socket
      ///
      /// Returns 0 on success or an error code on failure
      ///
      /// The interpretation of flags depends on the type of the socket
      ///
      /// Errors:
      /// - `EBADF`: fd is not a valid file descriptor
      /// - `ENOTSOCK`: fd is not a socket
      PSIBASE_NATIVE(socketSend)
      std::int32_t socketSend(std::int32_t  fd,
                              const void*   data,
                              std::size_t   size,
                              std::uint32_t flags);

      /// Change flags on a socket. The mask determines which flags are set.
      ///
      /// If this function is called within a subjectiveCheckout, it will only take
      /// effect if the top-level commit succeeds. If another context changes the
      /// flags, subjectiveCommit may fail.
      ///
      /// Returns 0 on success or an error code on failure.
      ///
      /// Errors:
      /// - `EBADF`: fd is not a valid file descriptor
      /// - `ENOTSUP`: The socket does not support the requested flags
      /// - `ENOTSOCK`: fd is not a socket
      /// - `EACCES`: The socket is owned by another context
      PSIBASE_NATIVE(socketSetFlags)
      std::int32_t socketSetFlags(std::int32_t fd, SocketFlags mask, SocketFlags value);

      /// The contents of a file, written by the destination rule
      ///
      /// Returns the file's size, or -1 if the file cannot be opened for
      /// any reason.
      PSIBASE_NATIVE(readFile)
      std::int64_t readFile(const char*   name,
                            std::uint32_t len,
                            char*         dest,
                            std::int32_t  destSize);

      /// Emits an event (gofractally/psibase#2311). `kind` is an
      /// [EventKind]; `event` is a packed [UiEvent].
      ///
      /// Nothing is returned and nothing a service can observe depends on
      /// what the node does with the event: a node that serves no UI drops
      /// it. An event that is malformed is dropped as well, by the nodes
      /// that would have delivered it. Only a transaction may emit; what a
      /// transaction that fails emitted is forgotten. An event is at most
      /// `maxUiEventSize` bytes, and a block may emit
      /// `ConfigRow::maxUiEvents` UI events and
      /// `ConfigRow::maxHistoryEvents` history events; a transaction that
      /// would take it over either does not fit.
      PSIBASE_NATIVE(emitEvent)
      void emitEvent(std::uint32_t kind, const char* event, std::uint32_t size);

      /// Writes the SHA-256 of the `size` bytes at `data` to the 32 bytes at
      /// `out`. The node computes it; a service may call it in every kind of
      /// run. The two ranges may overlap.
      ///
      /// A service that imports this is refused by a node that does not have
      /// the function, so `psibase::sha256` does not call it.
      PSIBASE_NATIVE(sha256)
      void sha256(const char* data, std::uint32_t size, char* out);

      /// Asks for `key` and `value` to be given to the index service
      /// `service` on index thread `thread` (1 to 3), with `gas` for the
      /// work (rust/node/psinode-native/INDEX-THREADS.md, "Index
      /// requests"). Bit 0 of `flags` makes the request a tombstone for
      /// `key`: `value` is then not read. Returns the request's number among
      /// the block's index requests. Only a transaction may ask, and what a
      /// transaction that fails asked for is forgotten. `key` is at most
      /// `maxIndexKey` bytes and `value` at most `maxUiEventSize`; thread 1
      /// is for the index services that cannot fail, with `gas` 0.
      ///
      /// A service that imports this, or either of the two below, is refused
      /// by a node that does not have the function.
      PSIBASE_NATIVE(indexEvent)
      std::uint32_t indexEvent(std::uint64_t gas,
                               std::uint32_t thread,
                               std::uint64_t service,
                               const char*   key,
                               std::uint32_t keySize,
                               const char*   value,
                               std::uint32_t valueSize,
                               std::uint32_t flags);

      /// For a privileged service, in a transaction: the sum of the gas
      /// stated in the transaction's index requests so far.
      PSIBASE_NATIVE(indexGasStated)
      std::uint64_t indexGasStated();

      /// A number that no other call returns in the life of the chain:
      /// the time of the block being produced, in whole seconds, in bits
      /// 63..32, the database root the caller writes in bits 31..24 (0: the main
      /// state) and, in bits 23..0, how many calls the block answered
      /// before this one. For a transaction only: a query, a subjective
      /// callback and the checking of a proof are refused.
      PSIBASE_NATIVE(getSequence)
      std::uint64_t getSequence();

      /// The accounts this execution has called so far in its own run
      /// mode, the caller's among them
      ///
      /// The answer is 8 bytes for each account, its number with the low
      /// byte first, the lowest number first, written by the destination
      /// rule; the call returns its size, at most 512 (64 names). Not
      /// among them: a service called only in another run mode, and code
      /// asked by its hash. Privileged services only; refused for code
      /// named by its hash and for an index service.
      PSIBASE_NATIVE(getCalledServices)
      std::int64_t getCalledServices(char* dest, std::int32_t destSize);

      /// For node-local services: sets which UI events a WebSocket is sent
      /// (gofractally/psibase#2311). `subscription` is a packed
      /// [UiSubscription]; it replaces the socket's previous one, and with
      /// no filters it ends it. The caller has verified the account in it.
      /// The node then writes to the socket itself (see UiEvent.hpp for
      /// the messages).
      ///
      /// Returns 0, or an error:
      /// - `ENOSYS`: this node does not serve UI events
      /// - `EBADF`: fd is not a valid file descriptor
      /// - `ENOTSUP`: the socket is not a WebSocket
      PSIBASE_NATIVE(socketSubscribe)
      std::int32_t socketSubscribe(std::int32_t fd, const char* subscription, std::uint32_t size);

      /// For the node-local history indexer: registers the region of this
      /// service's memory that the node writes a block's history events
      /// into, as records `[u32 size][u64 service][packed UiEvent]`. The
      /// region must not move until the call that registered it returns.
      PSIBASE_NATIVE(eventsRegion)
      std::uint32_t eventsRegion(char* region, std::uint32_t size);
      /// Waits for more of them. `consumed`: how far the caller has read.
      /// Returns how far the region is the block's now, or 0xffffffff (the
      /// block is over and everything was read), 0xfffffffe (the block was
      /// dropped), 0xfffffffd (what was unread moved to the front: read
      /// from 0 again).
      PSIBASE_NATIVE(eventsWait)
      std::uint32_t eventsWait(char* region, std::uint32_t size, std::uint32_t consumed);

      /// Asks the node's vault (doc/consensus/host-api.md, section 17).
      /// Node-local services only, and only during subjective execution:
      /// for any other caller the call fails. `request` is a packed
      /// [VaultRequest] (vault.hpp); the node puts the caller's account
      /// and a `.` before its `name`, so a service reaches only what is
      /// its own.
      ///
      /// The packed [VaultReply] is the call's result (`getResult`);
      /// returns its size. A vault that is locked, a node that has none
      /// and a name with nothing under it are said in the reply's
      /// `error`: the call does not fail for them.
      PSIBASE_NATIVE(vault)
      std::uint32_t vault(const char* request, std::uint32_t size);

      /// Plain files of the calling node-local service
      /// (gofractally/psibase#2312). A name is 1 to 128 characters of a-z
      /// and 0-9. A file is written front to back under one name and then
      /// committed under another; nothing can be read before the commit.
      ///
      /// Adds `data` to the file being written under `name`, starting it if
      /// there is none. Returns 0, or -1 on failure.
      PSIBASE_NATIVE(fileAppend)
      std::int32_t fileAppend(const char* name,
                              uint32_t    nameLen,
                              const char* data,
                              uint32_t    dataLen);
      /// Makes the file being written under `pending` readable as `name`.
      /// If `name` exists it is kept and what was written is dropped.
      /// Returns 0, or -1 on failure.
      PSIBASE_NATIVE(fileCommit)
      std::int32_t fileCommit(const char* pending,
                              uint32_t    pendingLen,
                              const char* name,
                              uint32_t    nameLen);
      /// Removes a committed file, or (`pending` non-zero) one being written.
      PSIBASE_NATIVE(fileRemove)
      std::int32_t fileRemove(const char* name, uint32_t nameLen, uint32_t pending);
      /// The size of a committed file, or (`pending` non-zero) of one being
      /// written. Returns -1 if there is no such file.
      PSIBASE_NATIVE(fileSize)
      std::int64_t fileSize(const char* name, uint32_t nameLen, uint32_t pending);
      /// Bytes of a committed file from `offset`, written by the
      /// destination rule: the room of the destination is the length asked
      /// for, and one call returns at most 8 MiB. Returns their number, or
      /// -1 if there is no such file.
      PSIBASE_NATIVE(fileRead)
      std::int64_t fileRead(const char*   name,
                            uint32_t      nameLen,
                            uint64_t      offset,
                            char*         dest,
                            std::int32_t  destSize);
   }  // namespace raw

   namespace internal
   {
      // ONE BUFFER FOR WHAT THE NODE ANSWERS. `free` does nothing in a
      // service linked the default way (service/src/simple_malloc.cpp), so
      // the SDK does not ask the node to allocate an answer and does not
      // allocate one itself for each read: every read that is over before
      // anything else can run (a point read, a scan; not `call`, which the
      // callee can re-enter) is written into this one buffer of the
      // instance and copied from there to where the caller keeps it. It
      // grows only when an answer says what it needs (`need` of a scan);
      // it never shrinks. What is in it is good until the next such read.
      inline constexpr std::uint32_t answerBufferSize = 1024;
      inline char                    firstAnswerBuffer[answerBufferSize];
      inline char*                   answerBuffer   = firstAnswerBuffer;
      inline std::uint32_t           answerCapacity = answerBufferSize;

      inline std::span<char> answerRoom()
      {
         return {answerBuffer, answerCapacity};
      }

      /// Makes the buffer hold `need` bytes. The old one is not given back
      /// (it may be the first, which is not the heap's): sizes double so
      /// that what is left behind is less than what is in use.
      inline void growAnswerRoom(std::uint32_t need)
      {
         auto capacity = answerCapacity;
         while (capacity < need)
            capacity *= 2;
         answerBuffer   = new char[capacity];
         answerCapacity = capacity;
      }

      /// Whether `p` points into the buffer the next answer is written to
      inline bool inAnswerRoom(const char* p)
      {
         return reinterpret_cast<std::uintptr_t>(p) -
                    reinterpret_cast<std::uintptr_t>(answerBuffer) <
                answerCapacity;
      }

      /// The action an entry of this instance is running: what the node
      /// entered `called` with. One for each entry that has not returned
      /// (a service may be called while it is calling), innermost first.
      struct RunningAction
      {
         AccountNumber         sender;
         AccountNumber         service;
         MethodNumber          method;
         std::span<const char> args;
         const RunningAction*  outer;
      };
      inline const RunningAction* running = nullptr;
   }  // namespace internal

   /// The remainder of the last answer of the current action that is not a
   /// database's, from `offset`
   ///
   /// A return value, handles or a file that did not fit the destination
   /// it was given. Database reads have none.
   inline std::vector<char> getResult(std::uint32_t size, std::uint32_t offset = 0)
   {
      std::vector<char> result(size);
      if (size)
         raw::getResult(result.data(), size, offset);
      return result;
   }

   /// The whole of the last answer of the current action that is not a
   /// database's
   inline std::vector<char> getResult()
   {
      char first[64];
      auto size = static_cast<std::uint32_t>(raw::getResult(first, sizeof(first), 0));
      std::vector<char> result(size);
      std::memcpy(result.data(), first, std::min<std::size_t>(size, sizeof(first)));
      if (size > sizeof(first))
         raw::getResult(result.data() + sizeof(first), size - sizeof(first), sizeof(first));
      return result;
   }

   /// Get the currently-executing action.
   ///
   /// This function unpacks the data into the [Action] struct. For large
   /// data, [getCurrentActionView] can be more efficient.
   ///
   /// The node keeps no copy of an action: this is what the SDK's dispatch
   /// was entered with (`called`). If the service, while handling action A,
   /// calls itself with action B:
   /// * Before the call to B, `getCurrentAction()` returns A.
   /// * While B runs, `getCurrentAction()` returns B.
   /// * After B returns, `getCurrentAction()` returns A.
   Action getCurrentAction();

   /// Get the currently-executing action.
   ///
   /// This function packs the action into one buffer and returns a view of
   /// it. See [getCurrentAction].
   psio::shared_pssz<Action> getCurrentActionView();

   /// Get the currently-executing action, packed.
   ///
   /// Like [getCurrentActionView], but the caller owns the bytes: a service
   /// that passes the action on can rewrite it in place
   /// (`psio::as_mutable_view`) instead of unpacking and repacking it.
   psio::pssz_buffer<Action> getCurrentActionPacked();

   /// The packed arguments of the currently-executing action
   ///
   /// The bytes the node placed for this entry. They are good until the
   /// action returns.
   inline std::span<const char> getCurrentArgs()
   {
      return internal::running ? internal::running->args : std::span<const char>{};
   }

   /// Calls a service: the one call under every other call of the SDK
   ///
   /// Returns what [raw::call] returns: the size of the return value, of
   /// which the first `dest.size()` bytes are in `dest` (the rest is
   /// [getResult]'s), or `-size - 1` if the callee aborted, with the bytes
   /// it aborted with in `dest`. `dest` must not be empty.
   ///
   /// After an abort the service can only abort: see [raw::call]. This
   /// puts back what an entry of this service that never returned has left
   /// behind (its stack, its arguments, the action it was running), so
   /// that the caller has the room to word its own abort.
   ///
   /// Aborts where `flags` is [CallFlags::runModeVerify]: that run mode is
   /// asked through [checkerAccepts] (psibase/checker.hpp) alone.
   std::int64_t callInto(AccountNumber         sender,
                         AccountNumber         service,
                         MethodNumber          method,
                         std::span<const char> args,
                         CallFlags             flags,
                         std::span<char>       dest);

   /// What a service does, by default, when a service it called aborts.
   /// `false`: it aborts with no bytes of its own, so nothing of what
   /// happened below is passed up by a service that did not choose to.
   /// `true` (the SDK and the service built with PSIBASE_PASS_ABORT_ON):
   /// it aborts with the callee's bytes, unchanged.
   ///
   /// The twin of the Rust SDK's `PASS_ABORT_ON` (feature `pass-abort-on`,
   /// rust/psibase/src/native.rs): one default for both SDKs until the
   /// rule is decided. The Rust SDK passes all of the bytes; this one
   /// passes what the call's destination holds, which is all of them up to
   /// `passedAbortSize`: after an abort no host call can read the rest.
#ifdef PSIBASE_PASS_ABORT_ON
   inline constexpr bool passAbortOn = true;
#else
   inline constexpr bool passAbortOn = false;
#endif
   /// The destination of a call whose return value is not wanted is this
   /// large when [passAbortOn], for the bytes of an abort
   inline constexpr std::uint32_t passedAbortSize = 256;

   /// Calls a service that must return: if it aborted, this service aborts
   /// too, by [passAbortOn] with the callee's bytes or with none
   ///
   /// Every call the SDK makes for a service goes through here; a service
   /// that wants to say something about the failure uses [callInto] and
   /// reads the error.
   ///
   /// Returns the size of the return value: see [callInto].
   inline std::uint32_t callOrAbort(AccountNumber         sender,
                                    AccountNumber         service,
                                    MethodNumber          method,
                                    std::span<const char> args,
                                    CallFlags             flags,
                                    std::span<char>       dest)
   {
      auto size = callInto(sender, service, method, args, flags, dest);
      if (size < 0) [[unlikely]]
      {
         if (passAbortOn)
         {
            auto errorSize = static_cast<std::uint64_t>(-(size + 1));
            raw::abortMessage(dest.data(), static_cast<std::uint32_t>(
                                               std::min<std::uint64_t>(errorSize, dest.size())));
         }
         raw::abortMessage(nullptr, 0);
      }
      return static_cast<std::uint32_t>(size);
   }

   /// Calls a service and returns its return value
   ///
   /// If the callee aborted, this service aborts too: see [callOrAbort].
   std::vector<char> call(AccountNumber         sender,
                          AccountNumber         service,
                          MethodNumber          method,
                          std::span<const char> args,
                          CallFlags             flags = CallFlags::none);

   /// Calls a service that returns nothing, or whose return value is not
   /// wanted
   ///
   /// If the callee aborted, this service aborts too: see [callOrAbort].
   void callIgnoringResult(AccountNumber         sender,
                           AccountNumber         service,
                           MethodNumber          method,
                           std::span<const char> args,
                           CallFlags             flags = CallFlags::none);

   /// Call a service and return its result
   std::vector<char> call(const Action& action, CallFlags flags = CallFlags::none);

   /// Call a service and return its result
   ///
   /// `action` must contain a packed [Action].
   std::vector<char> call(const char* action, uint32_t len, CallFlags flags = CallFlags::none);

   /// Call a service and return its result
   ///
   /// `action` must contain a packed [Action].
   std::vector<char> call(std::span<const char> action, CallFlags flags = CallFlags::none);

   /// Set the return value of the currently-executing action
   template <typename T>
   void setRetval(const T& retval)
   {
      auto data = psio::to_pssz(retval);
      raw::setRetval(data.data(), data.size());
   }

   /// Set the return value of the currently-executing action
   inline void setRetvalBytes(std::span<const char> s)
   {
      raw::setRetval(s.data(), s.size());
   }

   /// Opens a key-value database
   ///
   /// The prefix will be added automatically to all accesses using the handle.
   ///
   /// Access control is checked at open:
   /// - Native databases can only be opened by privileged services
   /// - For regular databases, the first 8 bytes of the prefix must be the
   ///   caller service (big endian)
   /// - Some databases forbid reading or writing depending on the run mode
   ///
   /// The maximum number of handles that a service can have open
   /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
   /// is exceeded, this function will abort.
   ///
   /// The handle is only usable by the current service. Use `exportHandles`
   /// to pass it to another service.
   inline KvHandle kvOpen(DbId db, std::span<const char> prefix, KvMode mode)
   {
      return raw::kvOpen(db, prefix.data(), prefix.size(), mode);
   }

   /// Opens a subtree of a key-value database
   ///
   /// - The prefix will be appended to any prefix that the source has
   /// - The mode must be at least as restrictive as the source mode
   ///
   /// The maximum number of handles that a service can have open
   /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
   /// is exceeded, this function will abort.
   inline KvHandle kvOpen(KvHandle handle, std::span<const char> prefix, KvMode mode)
   {
      return raw::kvOpenAt(handle, prefix.data(), prefix.size(), mode);
   }

   /// Closes a key-value database
   inline void kvClose(KvHandle handle)
   {
      raw::kvClose(handle);
   }

   /// Copies handles across the next call or return.
   ///
   /// If exportHandles is called more than once, the value set by the
   /// last call will be used. The export set is distinct from the import
   /// set. When entering or returning to a service, the export set always
   /// starts empty.
   ///
   /// Handles cannot be exported across a boundary that changes the run mode.
   inline void exportHandles(std::span<const KvHandle> handles)
   {
      auto packed = psio::to_pssz(handles);
      raw::exportHandles(packed.data(), packed.size());
   }

   /// Loads handles from the caller or the last callee.
   ///
   /// Handles are scoped to a single service, and their representation
   /// in this service is not the same as the representation in the service
   /// that provided them.
   ///
   /// This function clears the import set. Subsequent calls will
   /// return an empty list.
   ///
   /// The maximum number of handles that a service can have open
   /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
   /// is exceeded, this function will abort.
   inline std::vector<KvHandle> importHandles()
   {
      // A packed list of handles is 4 bytes for each
      char first[64 * sizeof(KvHandle)];
      auto size = static_cast<std::uint32_t>(raw::importHandles(first, sizeof(first)));
      if (size <= sizeof(first))
         return psio::from_pssz<std::vector<KvHandle>>(std::span<const char>{first, size});
      std::vector<char> packed(size);
      std::memcpy(packed.data(), first, sizeof(first));
      raw::getResult(packed.data() + sizeof(first), size - sizeof(first), sizeof(first));
      return psio::from_pssz<std::vector<KvHandle>>(std::span<const char>{packed});
   }

   /// `flags` of [raw::kvPut]
   inline constexpr std::uint32_t putInsertOnly = 1;
   inline constexpr std::uint32_t putUpdateOnly = 2;

   /// What [raw::kvPut] found where it wrote, or did not write
   struct PutWas
   {
      std::int64_t answer;
      /// A row was there
      bool existed() const { return answer >= 0; }
      /// No row was there
      bool absent() const { return answer == -1; }
      /// The node cannot say (a database the service may write but not read)
      bool unknown() const { return answer == -2; }
   };

   /// Set a key-value pair
   ///
   /// If key already exists, then replace the existing value.
   inline PutWas kvPutRaw(KvHandle              db,
                          std::span<const char> key,
                          std::span<const char> value,
                          std::uint32_t         flags = 0)
   {
      return {raw::kvPut(db, key.data(), key.size(), value.data(), value.size(), flags)};
   }

   /// Set a key-value pair
   ///
   /// If key already exists, then replace the existing value.
   template <typename K, NotOptional V>
   PutWas kvPut(KvHandle db, const K& key, const V& value)
   {
      return kvPutRaw(db, psio::encode(psio::key{}, key), psio::to_pssz(value));
   }

   /// Remove a key-value pair if it exists
   inline void kvRemoveRaw(KvHandle db, std::span<const char> key)
   {
      raw::kvRemove(db, key.data(), key.size());
   }

   /// Remove a key-value pair if it exists
   template <typename K>
   void kvRemove(KvHandle db, const K& key)
   {
      kvRemoveRaw(db, psio::encode(psio::key{}, key));
   }

   /// `flags` of [raw::kvScan] and [raw::kvRemoveRange]
   inline constexpr std::uint32_t scanReverse       = 1;
   inline constexpr std::uint32_t scanLowerExcluded = 2;
   inline constexpr std::uint32_t scanUpperIncluded = 4;

   /// What [kvRemoveRangeRaw] did
   struct RangeRemoved
   {
      std::uint32_t removed;  ///< The rows removed by this call
      bool          more;     ///< The range has rows left
   };

   /// Remove the rows of `[lower, upper)`, at most `maxRows` of them and at
   /// most 1,024 a call; `flags` as [raw::kvScan]'s
   inline RangeRemoved kvRemoveRangeRaw(KvHandle              db,
                                        std::span<const char> lower,
                                        std::span<const char> upper,
                                        std::uint32_t         flags   = 0,
                                        std::uint32_t         maxRows = 1024)
   {
      auto answer = raw::kvRemoveRange(db, lower.data(), lower.size(), upper.data(), upper.size(),
                                       flags, maxRows);
      return {static_cast<std::uint32_t>(answer), (answer >> 32) != 0};
   }

   /// Get size of stored value, if any
   ///
   /// Nothing of the value is copied.
   inline std::optional<uint32_t> kvGetSizeRaw(KvHandle db, std::span<const char> key)
   {
      // An offset beyond every value: the size is returned, no byte is copied
      char nothing;
      auto size = raw::kvGet(db, key.data(), key.size(), &nothing, 1, 0xffff'ffffu);
      if (size < 0)
         return std::nullopt;
      return static_cast<std::uint32_t>(size);
   }

   /// Get size of stored value, if any
   template <typename K>
   inline std::optional<uint32_t> kvGetSize(KvHandle db, const K& key)
   {
      return kvGetSizeRaw(db, psio::encode(psio::key{}, key));
   }

   /// Get a value into a container the caller keeps (a `std::vector<char>`)
   ///
   /// Returns false, and leaves `value` as it was, if there is no row.
   /// `key` must not be the bytes of `value`; it may be a key the last
   /// search found, still in the SDK's answer buffer.
   ///
   /// One read for a value that fits the SDK's answer buffer (see
   /// `internal::answerBuffer`); the rest of a longer one is read straight
   /// into `value` by a second.
   template <typename C>
   bool kvGetInto(KvHandle db, std::span<const char> key, C& value)
   {
      auto room = internal::answerRoom();
      // A key that is in the answer buffer would be written over by the
      // value before the second read: the first then takes one byte,
      // elsewhere, and the size.
      char one;
      if (internal::inAnswerRoom(key.data())) [[unlikely]]
         room = {&one, 1};
      auto size = raw::kvGet(db, key.data(), key.size(), room.data(), room.size(), 0);
      if (size < 0)
         return false;
      value.resize(size);
      if (static_cast<std::uint64_t>(size) <= room.size())
      {
         std::memcpy(value.data(), room.data(), size);
      }
      else
      {
         std::memcpy(value.data(), room.data(), room.size());
         raw::kvGet(db, key.data(), key.size(), reinterpret_cast<char*>(value.data()) + room.size(),
                    size - room.size(), room.size());
      }
      return true;
   }

   /// Get a value, if any
   inline std::optional<std::vector<char>> kvGetRaw(KvHandle db, std::span<const char> key)
   {
      std::optional<std::vector<char>> result{std::in_place};
      if (!kvGetInto(db, key, *result))
         result.reset();
      return result;
   }

   /// Get a value, if any
   template <typename V, typename K>
   inline std::optional<V> kvGet(KvHandle db, const K& key)
   {
      auto v = kvGetRaw(db, psio::encode(psio::key{}, key));
      if (!v)
         return std::nullopt;
      // TODO: validate (allow opt-in or opt-out)
      return psio::from_pssz<V>(psio::trusted{*v});
   }

   /// Get a value, or the default if not found
   template <typename V, typename K>
   inline V kvGetOrDefault(KvHandle db, const K& key)
   {
      auto obj = kvGet<V>(db, key);
      if (obj)
         return std::move(*obj);
      return {};
   }

   /// A reader of what [raw::kvScan] wrote: one packed `ScanResult`
   ///
   /// ```
   /// ScanResult   (definitionWillNotChange)
   ///    more       : bool
   ///    need       : u32
   ///    valueSizes : BoundedList<u32, 64>                     the TRUE size of each value
   ///    keys       : BoundedList<BoundedBytes<128>, 64>       without the handle's prefix
   ///    values     : BoundedList<BoundedBytes<15728640>, 64>  no element when maxValue is 0
   /// ```
   ///
   /// The bytes are the node's own packing
   /// (doc/consensus/host-api-vectors/scan-result.json); nothing is copied
   /// and nothing is checked here. A view is good as long as the bytes are.
   class ScanResultView
   {
     public:
      /// The bytes of a result with no rows
      static constexpr std::uint32_t fixedSize = 17;

      ScanResultView() = default;
      explicit ScanResultView(std::span<const char> packed) : packed(packed) {}

      /// The row limit or the room stopped the scan; false when the range is done
      bool more() const { return packed[0] != 0; }
      /// When a row did not fit: the size that holds the rows returned and that row
      std::uint32_t need() const { return u32(1); }
      /// The number of rows
      std::uint32_t size() const { return (u32(9) - u32(5)) / 4; }
      bool          empty() const { return size() == 0; }
      /// Whether the rows have values (false for a scan that asked for keys only)
      bool hasValues() const { return u32(13) != packed.size(); }
      /// The true size of row `i`'s value, whatever was copied of it
      std::uint32_t valueSize(std::uint32_t i) const { return u32(u32(5) + 4 * i); }
      /// Row `i`'s key, without the handle's prefix
      std::span<const char> key(std::uint32_t i) const
      {
         auto base  = u32(9);
         auto begin = u16(base + 2 * i);
         auto end   = i + 1 < size() ? u16(base + 2 * (i + 1)) : u32(13) - base;
         return packed.subspan(base + begin, end - begin);
      }
      /// Row `i`'s value: its first `min(valueSize(i), maxValue)` bytes
      std::span<const char> value(std::uint32_t i) const
      {
         auto base  = u32(13);
         auto begin = u32(base + 4 * i);
         auto end   = i + 1 < size() ? u32(base + 4 * (i + 1))
                                     : static_cast<std::uint32_t>(packed.size()) - base;
         return packed.subspan(base + begin, end - begin);
      }
      std::span<const char> bytes() const { return packed; }

     private:
      std::uint32_t u32(std::uint32_t pos) const
      {
         std::uint32_t result;
         std::memcpy(&result, packed.data() + pos, sizeof(result));
         return result;
      }
      std::uint16_t u16(std::uint32_t pos) const
      {
         std::uint16_t result;
         std::memcpy(&result, packed.data() + pos, sizeof(result));
         return result;
      }
      std::span<const char> packed;
   };

   /// [raw::kvScan] into the SDK's answer buffer
   ///
   /// The view returned reads that buffer: it is good until the next read
   /// the SDK makes (see `internal::answerBuffer`), so take what is to be
   /// kept out of it first. If not even the first row fits the buffer, the
   /// buffer grows to what the node says it needs and the scan is made
   /// again: a result with `more()` set always has a row.
   ///
   /// The bounds may be keys of the last result, still in the buffer (how
   /// a walk goes on): the node reads them before it writes, a result
   /// with no row is its `fixedSize` bytes, which end before the first key
   /// of any result, and a buffer left behind is not written again.
   inline ScanResultView kvScanRaw(KvHandle              db,
                                   std::span<const char> lower,
                                   std::span<const char> upper,
                                   std::uint32_t         flags,
                                   std::uint32_t         maxRows,
                                   std::uint32_t         maxValue)
   {
      for (;;)
      {
         auto room = internal::answerRoom();
         auto size = raw::kvScan(db, lower.data(), lower.size(), upper.data(), upper.size(), flags,
                                 room.data(), room.size(), maxRows, maxValue);
         ScanResultView result{std::span<const char>{room.data(), static_cast<std::size_t>(size)}};
         if (!result.empty() || !result.more() || result.need() <= room.size())
            return result;
         internal::growAnswerRoom(result.need());
      }
   }

   /// A row a search found, in the SDK's answer buffer: see [kvScanRaw] for
   /// how long it is good
   struct KvRowView
   {
      std::span<const char> key;        ///< Without the handle's prefix
      std::span<const char> value;      ///< Empty if the search asked for no values
      std::uint32_t         valueSize;  ///< The value's true size
   };

   namespace internal
   {
      /// The first key after every key that starts with `prefix`, written
      /// to `out` (which holds `prefix.size()` bytes): the end of the range
      /// of those keys. Empty, which is no bound, when there is no such key.
      inline std::span<const char> prefixEnd(std::span<const char> prefix, char* out)
      {
         auto size = prefix.size();
         while (size > 0 && static_cast<unsigned char>(prefix[size - 1]) == 0xff)
            --size;
         if (size == 0)
            return {};
         std::memcpy(out, prefix.data(), size);
         ++out[size - 1];
         return {out, size};
      }

      /// Room for a bound that is no longer than a key may be
      struct KeyRoom
      {
         explicit KeyRoom(std::size_t size) : data(size <= sizeof(fixed) ? fixed : new char[size])
         {
         }
         char  fixed[128];
         char* data;
      };

      inline std::optional<KvRowView> oneRow(KvHandle              db,
                                             std::span<const char> lower,
                                             std::span<const char> upper,
                                             std::uint32_t         flags,
                                             std::uint32_t         maxValue)
      {
         auto found = kvScanRaw(db, lower, upper, flags, 1, maxValue);
         if (found.empty())
            return std::nullopt;
         return KvRowView{found.key(0),
                          found.hasValues() ? found.value(0) : std::span<const char>{},
                          found.valueSize(0)};
      }
   }  // namespace internal

   /// The first row of `[lower, upper)`; an empty `upper` is no bound
   ///
   /// `maxValue` as [raw::kvScan]'s: 0 for the key and the value's size
   /// alone.
   inline std::optional<KvRowView> kvFirstRaw(KvHandle              db,
                                              std::span<const char> lower,
                                              std::span<const char> upper,
                                              std::uint32_t         maxValue = 0xffff'ffffu)
   {
      return internal::oneRow(db, lower, upper, 0, maxValue);
   }

   /// The last row of `[lower, upper)`; an empty `upper` is no bound
   inline std::optional<KvRowView> kvLastRaw(KvHandle              db,
                                             std::span<const char> lower,
                                             std::span<const char> upper,
                                             std::uint32_t         maxValue = 0xffff'ffffu)
   {
      return internal::oneRow(db, lower, upper, scanReverse, maxValue);
   }

   /// The first row at or after `key` whose key starts with the first
   /// `matchKeySize` bytes of `key`
   ///
   /// `afterKey`: the first row AFTER `key` instead.
   inline std::optional<KvRowView> kvGreaterEqualRow(KvHandle              db,
                                                     std::span<const char> key,
                                                     std::uint32_t         matchKeySize,
                                                     std::uint32_t maxValue = 0xffff'ffffu,
                                                     bool          afterKey = false)
   {
      check(matchKeySize <= key.size(), "matchKeySize is larger than key");
      internal::KeyRoom room{matchKeySize};
      auto              upper = internal::prefixEnd(key.first(matchKeySize), room.data);
      return internal::oneRow(db, key, upper, afterKey ? scanLowerExcluded : 0, maxValue);
   }

   /// The last row before `key` whose key starts with the first
   /// `matchKeySize` bytes of `key`
   inline std::optional<KvRowView> kvLessThanRow(KvHandle              db,
                                                 std::span<const char> key,
                                                 std::uint32_t         matchKeySize,
                                                 std::uint32_t         maxValue = 0xffff'ffffu)
   {
      check(matchKeySize <= key.size(), "matchKeySize is larger than key");
      // Nothing is before the empty key (and an empty upper bound is none)
      if (key.empty())
         return std::nullopt;
      return internal::oneRow(db, key.first(matchKeySize), key, scanReverse, maxValue);
   }

   /// The last row whose key starts with `key`
   inline std::optional<KvRowView> kvMaxRow(KvHandle              db,
                                            std::span<const char> key,
                                            std::uint32_t         maxValue = 0xffff'ffffu)
   {
      internal::KeyRoom room{key.size()};
      auto              upper = internal::prefixEnd(key, room.data);
      return internal::oneRow(db, key, upper, scanReverse, maxValue);
   }

   namespace internal
   {
      inline std::optional<std::vector<char>> valueOf(const std::optional<KvRowView>& row)
      {
         if (!row)
            return std::nullopt;
         return std::vector<char>(row->value.begin(), row->value.end());
      }
   }  // namespace internal

   /// Get the first key-value pair which is greater than or equal to the provided
   /// key
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value. [kvGreaterEqualRow]
   /// gives the key as well.
   inline std::optional<std::vector<char>> kvGreaterEqualRaw(KvHandle              db,
                                                             std::span<const char> key,
                                                             uint32_t              matchKeySize)
   {
      return internal::valueOf(kvGreaterEqualRow(db, key, matchKeySize));
   }

   /// Get the first key-value pair which is greater than or equal to the provided
   /// key
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value.
   template <typename V, typename K>
   inline std::optional<V> kvGreaterEqual(KvHandle db, const K& key, uint32_t matchKeySize)
   {
      auto v = kvGreaterEqualRaw(db, psio::encode(psio::key{}, key), matchKeySize);
      if (!v)
         return std::nullopt;
      // TODO: validate (allow opt-in or opt-out)
      return psio::from_pssz<V>(psio::trusted{*v});
   }

   /// Get the key-value pair immediately-before provided key
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value. [kvLessThanRow]
   /// gives the key as well.
   inline std::optional<std::vector<char>> kvLessThanRaw(KvHandle              db,
                                                         std::span<const char> key,
                                                         uint32_t              matchKeySize)
   {
      return internal::valueOf(kvLessThanRow(db, key, matchKeySize));
   }

   /// Get the key-value pair immediately-before provided key
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value.
   template <typename V, typename K>
   inline std::optional<V> kvLessThan(KvHandle db, const K& key, uint32_t matchKeySize)
   {
      auto v = kvLessThanRaw(db, psio::encode(psio::key{}, key), matchKeySize);
      if (!v)
         return std::nullopt;
      // TODO: validate (allow opt-in or opt-out)
      return psio::from_pssz<V>(psio::trusted{*v});
   }

   /// What the writes of the current execution have added to and removed
   /// from the billed databases so far. Privileged services only (the
   /// transaction service reads it before and after a transaction's
   /// actions). See doc/consensus/storage-billing.md.
   inline StorageUsage getStorageUsage()
   {
      char packed[32];
      auto size = raw::kvGetStorageUsage(packed, sizeof(packed));
      check(size == sizeof(packed), "kvGetStorageUsage: not a StorageUsage");
      return psio::from_pssz<StorageUsage>(std::span<const char>{packed});
   }

   /// Commits to `key` and `value` (none: the key is taken out). The
   /// `merkleRoot` of the next block's header covers them; the value itself
   /// is kept nowhere.
   inline void merkleSet(std::span<const char>                key,
                         std::optional<std::span<const char>> value)
   {
      raw::merkleSet(key.data(), static_cast<std::uint32_t>(key.size()),
                     value ? value->data() : nullptr,
                     value ? static_cast<std::uint32_t>(value->size()) : 0xffffffffu);
   }

   /// Appends a merkle event of `emitter` to the block's and returns its
   /// place among them. Another service than the calling one: privileged
   /// services only.
   inline std::uint32_t merkleEvent(AccountNumber         emitter,
                                    std::span<const char> key,
                                    std::span<const char> value)
   {
      return raw::merkleEvent(emitter.value, key.data(), static_cast<std::uint32_t>(key.size()),
                              value.data(), static_cast<std::uint32_t>(value.size()));
   }

   /// How many times this transaction called `merkleSet` so far
   inline std::uint32_t merkleCount()
   {
      return raw::merkleCount();
   }

   /// For a query: the bytes of [raw::merkleProve] for `key` and `value`
   /// (none: that the key has none)
   inline std::vector<char> merkleProve(std::span<const char>                key,
                                        std::optional<std::span<const char>> value)
   {
      std::vector<char> answer(3288);
      answer.resize(
          raw::merkleProve(key.data(), static_cast<std::uint32_t>(key.size()),
                           value ? value->data() : nullptr,
                           value ? static_cast<std::uint32_t>(value->size()) : 0xffffffffu,
                           answer.data(), static_cast<std::int32_t>(answer.size())));
      return answer;
   }

   /// Get the maximum key-value pair which has key as a prefix
   ///
   /// If one is found, then returns the value. [kvMaxRow] gives the key as
   /// well.
   inline std::optional<std::vector<char>> kvMaxRaw(KvHandle db, std::span<const char> key)
   {
      return internal::valueOf(kvMaxRow(db, key));
   }

   /// Get the maximum key-value pair which has key as a prefix
   ///
   /// If one is found, then returns the value.
   template <typename V, typename K>
   inline std::optional<V> kvMax(KvHandle db, const K& key)
   {
      auto v = kvMaxRaw(db, psio::encode(psio::key{}, key));
      if (!v)
         return std::nullopt;
      // TODO: validate (allow opt-in or opt-out)
      return psio::from_pssz<V>(psio::trusted{*v});
   }

   /// Write `message` to console
   ///
   /// Message should be UTF8. Nothing in a service built in release: see
   /// PSIBASE_HAS_CONSOLE.
   inline void writeConsole([[maybe_unused]] const std::string_view& sv)
   {
#if PSIBASE_HAS_CONSOLE
      raw::writeConsole(sv.data(), sv.size());
#endif
   }

   using raw::abortSubjective;
   using raw::checkoutSubjective;
   using raw::commitSubjective;

   struct SubjectiveTransaction
   {
      SubjectiveTransaction() { psibase::checkoutSubjective(); }
      ~SubjectiveTransaction()
      {
         if (!done)
         {
            psibase::abortSubjective();
         }
      }
      void commit()
      {
         if (!done)
         {
            done = psibase::commitSubjective();
         }
      }
      bool done = false;
   };

   /// The `PSIBASE_SUBJECTIVE_TX` macro creates a scope in which
   /// the subjective database can be written. It takes the write
   /// lock of the node-local databases when it starts and holds it
   /// until it ends, so it should be short.
   ///
   /// A read needs no scope: outside one it is a read of what was
   /// committed last, and takes no lock. Reads outside a scope are
   /// each of the latest state, not of one moment; rows that have
   /// to agree with each other are read inside a scope.
   ///
   /// ```
   /// PSIBASE_SUBJECTIVE_TX stmt
   /// ```
   ///
   /// The statement will be executed one or more times until
   /// it is successfully committed. It is never run again because
   /// of another writer, but it is when a change to a socket that
   /// it made cannot be applied. It must therefore give the same
   /// result when it is repeated: it must not append to, count in
   /// or move from anything declared outside it, and must not send.
   ///
   /// Unstructured control flow that exits the statement, including break,
   /// return, and exceptions, will discard any changes made to the
   /// subjective database.
#define PSIBASE_SUBJECTIVE_TX \
   for (::psibase::SubjectiveTransaction _psibase_s_tx; !_psibase_s_tx.done; _psibase_s_tx.commit())

   struct IPV4Endpoint;
   struct IPV6Endpoint;
   struct LocalEndpoint;
   struct TLSInfo;
   std::int32_t socketOpen(const HttpRequest& request);
   std::int32_t socketOpen(const HttpRequest& request, const std::optional<TLSInfo>& tls);
   std::int32_t socketOpen(
       const HttpRequest&                                                            request,
       const std::optional<TLSInfo>&                                                 tls,
       const std::optional<std::variant<IPV4Endpoint, IPV6Endpoint, LocalEndpoint>>& endpoint);

   /// Send a message to a socket
   ///
   /// Returns 0 on success. On failure returns -1 and sets errno.
   ///
   /// The interpretation of flags depends on the type of the socket
   ///
   /// Errors:
   /// - `EBADF`: fd is not a valid file descriptor
   /// - `ENOTSOCK`: fd is not a socket
   inline int socketSend(int fd, std::span<const char> data, std::uint32_t flags = 0)
   {
      if (auto err = raw::socketSend(fd, data.data(), data.size(), flags))
      {
         errno = err;
         return -1;
      }
      return 0;
   }
   static constexpr int producer_multicast = 0;

   /// Change flags on a socket. The mask determines which flags are set.
   ///
   /// If this function is called within a subjectiveCheckout, it will only take
   /// effect if the top-level commit succeeds. If another context changes the
   /// flags, subjectiveCommit may fail.
   ///
   /// Returns 0 on success. On failure returns -1 and sets errno.
   ///
   /// Errors:
   /// - `EBADF`: fd is not a valid file descriptor
   /// - `ENOTSUP`: The socket does not support the requested flags
   /// - `ENOTSOCK`: fd is not a socket
   /// - `EACCES`: The socket is owned by another context
   inline std::int32_t socketSetFlags(std::int32_t fd, SocketFlags mask, SocketFlags value)
   {
      if (auto err = raw::socketSetFlags(fd, mask, value))
      {
         errno = err;
         return -1;
      }
      return 0;
   }

   /// A number that is unique for the life of the chain and costs no read
   /// or write (gofractally/psibase#2580): an id for a row or an event.
   /// Later calls in a block return larger numbers, and a later block's are
   /// larger than an earlier block's, so the numbers sort in the order they
   /// were given. The high 32 bits are the time of the block being
   /// produced, in whole seconds since 1970; nothing else about the value has a meaning a service may
   /// rely on: every service's calls take from the same count, so a
   /// service's own numbers are not consecutive.
   ///
   /// For a transaction only. A query, a subjective callback and a verify
   /// service checking a proof are refused. A transaction that is tried
   /// before it is in a block is given another number than the block will
   /// give it.
   inline std::uint64_t getSequence()
   {
      return raw::getSequence();
   }

   enum class EventKind : std::uint32_t;

   /// Emits an event of the calling service (gofractally/psibase#2311):
   /// `type` is the one bit (of the low 56) that says which of its events
   /// this is, `data` its packed arguments. `readers` are the accounts
   /// that may see it; none means nobody, which for a history event means
   /// it is stored and not streamed. See also [emitPublicEvent].
   void emitEvent(EventKind                      kind,
                  std::uint64_t                  type,
                  std::span<const AccountNumber> readers,
                  std::span<const char>          data);
   /// Emits an event that anybody who can reach the node's API may see.
   void emitPublicEvent(EventKind kind, std::uint64_t type, std::span<const char> data);

   /// emitEvent for a UI event
   void emitUiEvent(std::uint64_t                  type,
                    std::span<const AccountNumber> audience,
                    std::span<const char>          data);
   /// emitUiEvent with the notify mark (gofractally/psibase#2853): the node
   /// may also tell the accounts of `audience` of the event when no page
   /// of theirs is open, within the time of the how-soon step `soon` (0 to
   /// 15, psibase::eventSoonSeconds).
   ///
   /// Only the accounts named here can be told, and each of them only if
   /// they turned the service's notifications on for a device of theirs:
   /// the mark makes the event eligible and decides nothing else. There
   /// is no marked form of a public event: the node drops the mark from
   /// one.
   ///
   /// Aborts, as the Rust SDK's emit_ui_event_notify does and in its
   /// order: a `type` that is not one bit of the low 56 (a type that
   /// already carries a mark is not given another), more than 64
   /// accounts, more than 2048 bytes, a step above 15.
   void emitUiEventNotify(std::uint64_t                  type,
                          std::span<const AccountNumber> audience,
                          std::span<const char>          data,
                          unsigned                       soon);
   /// Emits a UI event that anybody who can reach the node's API may see.
   void emitPublicUiEvent(std::uint64_t type, std::span<const char> data);

   inline std::int32_t socketSubscribe(std::int32_t fd, std::span<const char> subscription)
   {
      if (auto err = raw::socketSubscribe(fd, subscription.data(), subscription.size()))
      {
         errno = -err;
         return -1;
      }
      return 0;
   }

   /// The contents of a file, if it can be opened
   inline std::optional<std::vector<char>> readFile(std::string_view path)
   {
      auto room = internal::answerRoom();
      auto size = raw::readFile(path.data(), path.size(), room.data(), room.size());
      if (size < 0)
         return std::nullopt;
      std::vector<char> result(size);
      std::memcpy(result.data(), room.data(), std::min<std::uint64_t>(size, room.size()));
      if (static_cast<std::uint64_t>(size) > room.size())
         raw::getResult(result.data() + room.size(), size - room.size(), room.size());
      return result;
   }
}  // namespace psibase

#undef PSIBASE_NATIVE
