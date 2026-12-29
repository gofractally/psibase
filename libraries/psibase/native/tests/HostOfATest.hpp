#pragma once

// A service's host calls, made by a test without a wasm service to make
// them.
//
// A host function takes its bytes as (pointer, length) pairs of the memory
// of the instance that called it (psibase/NativeFunctions.hpp), which it
// reaches through the engine's hook. Here no instance runs: the memory is
// a buffer of the test's, the bytes of a call are placed in it, and the
// call is made with where they are. What the function does with them is
// what it does for a service.
//
//    HostOfATest host{{db, transaction, mode, code, &context}};
//    auto handle = host.kvOpen(db, prefix, mode);
//    host.kvPut(handle, key, value);
//
// The functions below hide the host functions of the same name; one that
// takes no bytes is called as it is. Only the destination form of an
// answer is here (there is no psibase_alloc to call).

#include <psibase/NativeFunctions.hpp>

#include <algorithm>
#include <cstdint>
#include <span>
#include <vector>

struct HostOfATest : psibase::NativeFunctions
{
   // The caller's memory. Its first bytes are never an argument's: no
   // placed span is at 0.
   std::vector<char> memory;

   // Begins a call: the memory holds nothing of the call before.
   void begin()
   {
      callerMemory = +[](psibase::NativeFunctions& self) -> std::span<char>
      { return static_cast<HostOfATest&>(self).memory; };
      memory.assign(8, 0);
   }
   // Places bytes in the memory and returns where
   std::uint32_t place(std::span<const char> bytes)
   {
      const auto at = static_cast<std::uint32_t>(memory.size());
      memory.insert(memory.end(), bytes.begin(), bytes.end());
      return at;
   }
   static std::uint32_t size(std::span<const char> bytes)
   {
      return static_cast<std::uint32_t>(bytes.size());
   }

   std::uint32_t kvOpen(std::uint32_t db, std::span<const char> prefix, std::uint32_t mode)
   {
      begin();
      return NativeFunctions::kvOpen(db, place(prefix), size(prefix), mode);
   }
   std::int64_t kvPut(std::uint32_t         handle,
                      std::span<const char> key,
                      std::span<const char> value,
                      std::uint32_t         flags = 0)
   {
      begin();
      const auto keyAt   = place(key);
      const auto valueAt = place(value);
      return NativeFunctions::kvPut(handle, keyAt, size(key), valueAt, size(value), flags);
   }
   void kvRemove(std::uint32_t handle, std::span<const char> key)
   {
      begin();
      NativeFunctions::kvRemove(handle, place(key), size(key));
   }
   // (more << 32) | rows removed; the keys are of the handle, whole
   std::int64_t kvRemoveRange(std::uint32_t         handle,
                              std::span<const char> lower,
                              std::span<const char> upper,
                              std::uint32_t         maxRows,
                              std::uint32_t         flags = 0)
   {
      begin();
      const auto lowerAt = place(lower);
      const auto upperAt = place(upper);
      return NativeFunctions::kvRemoveRange(handle, lowerAt, size(lower), upperAt, size(upper),
                                            flags, maxRows);
   }
   void emitEvent(std::uint32_t kind, std::span<const char> event)
   {
      begin();
      NativeFunctions::emitEvent(kind, place(event), size(event));
   }
   // What the function returns: the size of the reply, which is the call's
   // result (result_value)
   std::uint32_t vault(std::span<const char> request)
   {
      begin();
      return NativeFunctions::vault(place(request), size(request));
   }
   // The answer of kvGetStorageUsage as a service reads it into a
   // destination of `room` bytes: what was written there, as many bytes as
   // the function says the answer has (at most the room).
   std::vector<char> kvGetStorageUsage(std::uint32_t room = 64)
   {
      begin();
      const auto at   = place(std::vector<char>(room));
      const auto full = NativeFunctions::kvGetStorageUsage(at, static_cast<std::int32_t>(room));
      const auto got  = std::min<std::uint64_t>(static_cast<std::uint64_t>(full), room);
      return {memory.begin() + at, memory.begin() + at + got};
   }
};
