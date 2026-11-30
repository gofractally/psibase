#pragma once

#include <psibase/BucketSet.hpp>
#include <psibase/ExecutionContext.hpp>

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
      uint32_t kvGetTransactionUsage();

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

      // Plain files of the calling node-local service (FileStore.hpp)
      std::int32_t  fileAppend(std::span<const char> name, std::span<const char> data);
      std::int32_t  fileCommit(std::span<const char> pending, std::span<const char> name);
      std::int32_t  fileRemove(std::span<const char> name, std::uint32_t pending);
      std::uint32_t fileSize(std::span<const char> name, std::uint32_t pending);
      std::uint32_t fileRead(std::span<const char> name, std::uint64_t offset, std::uint32_t length);
   };  // NativeFunctions
}  // namespace psibase
