#pragma once

#include <psibase/AccountNumber.hpp>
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
#include <span>

#ifdef COMPILING_WASM
#define PSIBASE_NATIVE(x) [[clang::import_name(#x)]]
#else
#define PSIBASE_NATIVE(x)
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
      /// Copy `min(destSize, resultSize - offset)` bytes from
      /// `result + offset` into `dest` and return `resultSize`
      ///
      /// If `offset >= resultSize`, then skip the copy.
      ///
      /// Other functions set or clear result. `getResult`, [getKey], and
      /// [writeConsole] are the only raw functions which leave the current
      /// result and key intact.
      PSIBASE_NATIVE(getResult)
      uint32_t getResult(const char* dest, uint32_t destSize, uint32_t offset);

      /// Copy `min(destSize, key_size)` bytes of the most-recent key into
      /// dest and return `key_size`
      ///
      /// Other functions set or clear the key. [getResult], `getKey`, and
      /// [writeConsole] are the only raw functions which leave the current
      /// result and key intact.
      PSIBASE_NATIVE(getKey) uint32_t getKey(const char* dest, uint32_t destSize);

      /// Write `message` to console
      ///
      /// Message should be UTF8.
      PSIBASE_NATIVE(writeConsole) void writeConsole(const char* message, uint32_t len);

      /// Store the currently-executing action into result and return the result size
      ///
      /// The result contains a packed [Action]; use [getResult] to get it.
      ///
      /// If the service, while handling action A, calls itself with action B:
      /// * Before the call to B, `getCurrentAction()` returns A.
      /// * After the call to B, `getCurrentAction()` returns B.
      /// * After B returns, `getCurrentAction()` returns A.
      ///
      /// Note: The above only applies if the service uses [call]. [Actor] uses [call].
      PSIBASE_NATIVE(getCurrentAction) uint32_t getCurrentAction();

      /// Call a service, store the return value into result, and return the result size
      ///
      /// `action` must contain a packed [Action].
      ///
      /// Use [getResult] to get result.
      PSIBASE_NATIVE(call) uint32_t call(const char* action, uint32_t len, CallFlags flags);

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
      /// The result is a PSSZ-packed `vector<KvHandle>`. Handles are
      /// scoped to a single service, and their representation in this
      /// service is not the same as the representation in the service
      /// that provided them.
      ///
      /// This function clears the import set. Subsequent calls will
      /// return an empty list.
      ///
      /// The maximum number of handles that a service can have open
      /// simultaneously is `WasmConfigRow::maxHandles`. If the limit
      /// is exceeded, this function will abort.
      ///
      /// Use [getResult] to get result.
      PSIBASE_NATIVE(importHandles) uint32_t importHandles();

      /// Set a key-value pair
      ///
      /// If key already exists, then replace the existing value.
      PSIBASE_NATIVE(kvPut)
      void kvPut(KvHandle    db,
                 const char* key,
                 uint32_t    keyLen,
                 const char* value,
                 uint32_t    valueLen);

      /// Remove a key-value pair if it exists
      PSIBASE_NATIVE(kvRemove) void kvRemove(KvHandle db, const char* key, uint32_t keyLen);

      /// Get a key-value pair, if any
      ///
      /// If key exists, then sets result to value and returns size. If key does not
      /// exist, returns `-1` and clears result. Use [getResult] to get result.
      PSIBASE_NATIVE(kvGet) uint32_t kvGet(KvHandle db, const char* key, uint32_t keyLen);

      /// Get the first key-value pair which is greater than or equal to the provided
      /// key
      ///
      /// If one is found, and the first `matchKeySize` bytes of the found key
      /// matches the provided key, then sets result to value and returns size. Also
      /// sets key. Otherwise returns `-1` and clears result. Use [getResult] to get
      /// result and [getKey] to get found key.
      PSIBASE_NATIVE(kvGreaterEqual)
      uint32_t kvGreaterEqual(KvHandle db, const char* key, uint32_t keyLen, uint32_t matchKeySize);

      /// Get the key-value pair immediately-before provided key
      ///
      /// If one is found, and the first `matchKeySize` bytes of the found key
      /// matches the provided key, then sets result to value and returns size.
      /// Also sets key. Otherwise returns `-1` and clears result. Use [getResult]
      /// to get result and [getKey] to get found key.
      PSIBASE_NATIVE(kvLessThan)
      uint32_t kvLessThan(KvHandle db, const char* key, uint32_t keyLen, uint32_t matchKeySize);

      /// Get the maximum key-value pair which has key as a prefix
      ///
      /// If one is found, then sets result to value and returns size. Also sets key.
      /// Otherwise returns `-1` and clears result. Use [getResult] to get result
      /// and [getKey] to get found key.
      PSIBASE_NATIVE(kvMax) uint32_t kvMax(KvHandle db, const char* key, uint32_t keyLen);

      /// What this execution has stored and freed so far
      ///
      /// Sets result to a packed [StorageUsage] (32 bytes) and returns its
      /// size. Use [getResult] to get it. Privileged services only.
      PSIBASE_NATIVE(kvGetStorageUsage) uint32_t kvGetStorageUsage();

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

      /// Sets result to the contents of the file and returns the size.
      ///
      /// Returns -1 if the file cannot be opened for any reason
      PSIBASE_NATIVE(readFile)
      std::uint32_t readFile(const char* name, std::uint32_t len);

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

      /// Runs a fresh, metered child in proof verification only, once per proof.
      /// The module and input are each limited to 64 KiB. The child sees input
      /// through getCurrentAction and getResult and may call sha256 and setRetval.
      /// Returns the number of output bytes available through getResult (at most
      /// 4096). An invalid request or failed execution rejects the proof.
      PSIBASE_NATIVE(verifyWasm)
      std::uint32_t verifyWasm(const char*   code,
                               std::uint32_t codeSize,
                               const char*   input,
                               std::uint32_t inputSize,
                               std::uint64_t fuel);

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

      /// For an index service that cannot fail, while it indexes: reports
      /// the root (32 bytes) of what it keeps. The root the chain's root
      /// service reports is the block's.
      PSIBASE_NATIVE(indexSetRoot)
      void indexSetRoot(const char* root, std::uint32_t size);

      /// For a privileged service, in a transaction: the sum of the gas
      /// stated in the transaction's index requests so far.
      PSIBASE_NATIVE(indexGasStated)
      std::uint64_t indexGasStated();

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
      /// Sets result to the size of the file as 8 little-endian bytes and
      /// returns 8. Returns -1 if there is no such file.
      PSIBASE_NATIVE(fileSize)
      uint32_t fileSize(const char* name, uint32_t nameLen, uint32_t pending);
      /// Sets result to at most `length` bytes of a committed file from
      /// `offset` and returns their number. Returns -1 if there is no such
      /// file. One call returns at most 8 MiB.
      PSIBASE_NATIVE(fileRead)
      uint32_t fileRead(const char* name, uint32_t nameLen, uint64_t offset, uint32_t length);
   }  // namespace raw

   /// Get result
   ///
   /// Other functions set result.
   std::vector<char> getResult();

   /// Get result when size is known
   ///
   /// Other functions set result.
   ///
   /// Caution: this does not verify size.
   std::vector<char> getResult(uint32_t size);

   /// Get key
   ///
   /// Other functions set the key.
   std::vector<char> getKey();

   /// Get the currently-executing action
   ///
   /// This function unpacks the data into the [Action] struct. For large
   /// data, [getCurrentActionView] can be more efficient.
   ///
   /// If the service, while handling action A, calls itself with action B:
   /// * Before the call to B, `getCurrentAction()` returns A.
   /// * After the call to B, `getCurrentAction()` returns B.
   /// * After B returns, `getCurrentAction()` returns A.
   ///
   /// Note: The above only applies if the service uses [call]. [Actor] uses [call].
   Action getCurrentAction();

   /// Get the currently-executing action
   ///
   /// This function creates a view, which can save time for large data. For small
   /// data, [getCurrentAction] can be more efficient.
   ///
   /// If the service, while handling action A, calls itself with action B:
   /// * Before the call to B, `getCurrentAction()` returns A.
   /// * After the call to B, `getCurrentAction()` returns B.
   /// * After B returns, `getCurrentAction()` returns A.
   ///
   /// Note: The above only applies if the service uses [call]. [Actor] uses [call].
   psio::shared_pssz<Action> getCurrentActionView();

   /// Get the currently-executing action, packed, in a buffer of the caller
   ///
   /// Like [getCurrentActionView], but the caller owns the bytes: a service
   /// that forwards the action may overwrite its fixed-size members in place
   /// (`psio::as_mutable_view`) instead of packing it again.
   psio::pssz_buffer<Action> getCurrentActionPacked();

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
      auto size = raw::importHandles();
      if (size == -1)
         return {};
      return psio::from_pssz<std::vector<KvHandle>>(getResult(size));
   }

   /// Set a key-value pair
   ///
   /// If key already exists, then replace the existing value.
   inline void kvPutRaw(KvHandle db, std::span<const char> key, std::span<const char> value)
   {
      raw::kvPut(db, key.data(), key.size(), value.data(), value.size());
   }

   /// Set a key-value pair
   ///
   /// If key already exists, then replace the existing value.
   template <typename K, NotOptional V>
   void kvPut(KvHandle db, const K& key, const V& value)
   {
      kvPutRaw(db, psio::encode(psio::key{}, key), psio::to_pssz(value));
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

   /// Get size of stored value, if any
   inline std::optional<uint32_t> kvGetSizeRaw(KvHandle db, std::span<const char> key)
   {
      auto size = raw::kvGet(db, key.data(), key.size());
      if (size == -1)
         return std::nullopt;
      return size;
   }

   /// Get size of stored value, if any
   template <typename K>
   inline std::optional<uint32_t> kvGetSize(KvHandle db, const K& key)
   {
      return kvGetSizeRaw(db, psio::encode(psio::key{}, key));
   }

   /// Get a key-value pair, if any
   inline std::optional<std::vector<char>> kvGetRaw(KvHandle db, std::span<const char> key)
   {
      auto size = raw::kvGet(db, key.data(), key.size());
      if (size == -1)
         return std::nullopt;
      return getResult(size);
   }

   /// Get a key-value pair, if any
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

   /// Get the first key-value pair which is greater than or equal to `key`
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value. Use [getKey] to
   /// get the found key.
   inline std::optional<std::vector<char>> kvGreaterEqualRaw(KvHandle           db,
                                                             std::span<const char> key,
                                                             uint32_t           matchKeySize)
   {
      auto size = raw::kvGreaterEqual(db, key.data(), key.size(), matchKeySize);
      if (size == -1)
         return std::nullopt;
      return getResult(size);
   }

   /// Get the first key-value pair which is greater than or equal to `key`
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value. Use [getKey] to
   /// get the found key.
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
   /// matches the provided key, then returns the value. Use [getKey] to
   /// get the found key.
   inline std::optional<std::vector<char>> kvLessThanRaw(KvHandle           db,
                                                         std::span<const char> key,
                                                         uint32_t           matchKeySize)
   {
      auto size = raw::kvLessThan(db, key.data(), key.size(), matchKeySize);
      if (size == -1)
         return std::nullopt;
      return getResult(size);
   }

   /// Get the key-value pair immediately-before provided key
   ///
   /// If one is found, and the first `matchKeySize` bytes of the found key
   /// matches the provided key, then returns the value. Use [getKey] to
   /// get the found key.
   template <typename V, typename K>
   inline std::optional<V> kvLessThan(KvHandle db, const K& key, uint32_t matchKeySize)
   {
      auto v = kvLessThanRaw(db, psio::encode(psio::key{}, key), matchKeySize);
      if (!v)
         return std::nullopt;
      // TODO: validate (allow opt-in or opt-out)
      return psio::from_pssz<V>(psio::trusted{*v});
   }

   /// What this execution has stored and freed so far, in billed bytes
   ///
   /// The node counts every write of the databases `service` and `native`
   /// (one pair) and of `writeOnly` (a second pair) as it is made; the
   /// numbers start at zero with the execution and only grow. A row is
   /// counted as [storageCost] of its key's and its value's size: one
   /// fixed function, the same on every chain. Privileged services only.
   inline StorageUsage getStorageUsage()
   {
      auto size = raw::kvGetStorageUsage();
      return psio::from_pssz<StorageUsage>(getResult(size));
   }

   /// Get the maximum key-value pair which has key as a prefix
   ///
   /// If one is found, then returns the value. Use [getKey] to
   /// get the found key.
   inline std::optional<std::vector<char>> kvMaxRaw(KvHandle db, std::span<const char> key)
   {
      auto size = raw::kvMax(db, key.data(), key.size());
      if (size == -1)
         return std::nullopt;
      return getResult(size);
   }

   /// Get the maximum key-value pair which has key as a prefix
   ///
   /// If one is found, then returns the value. Use [getKey] to
   /// get the found key.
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
   /// Message should be UTF8.
   inline void writeConsole(const std::string_view& sv)
   {
      raw::writeConsole(sv.data(), sv.size());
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

   /// Calls a service and returns the size of its result, for [getResult].
   ///
   /// Where the node gives an abort to the caller, `raw::call` returns
   /// `-size(error) - 1` for a call that aborted (gofractally/psibase#2311):
   /// the transaction is failed, and all the caller can still do is abort
   /// with an error of its own. This does that, with no error: nothing of
   /// what happened below is passed up by a service that did not choose to.
   /// Every call in the SDK goes through here. A service that wants to say
   /// something about the failure uses `raw::call` and reads the error.
   inline std::uint32_t callOrAbort(const char* action, std::uint32_t len, CallFlags flags)
   {
      auto size = raw::call(action, len, flags);
      if (static_cast<std::int32_t>(size) < 0) [[unlikely]]
         raw::abortMessage(nullptr, 0);
      return size;
   }

   inline std::optional<std::vector<char>> readFile(std::string_view path)
   {
      auto sz = raw::readFile(path.data(), path.size());
      if (sz == -1)
         return std::nullopt;
      return getResult(sz);
   }
}  // namespace psibase

#undef PSIBASE_NATIVE
