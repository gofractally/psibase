#pragma once

// The host functions a service may import: the one list.
//
// Every execution engine registers exactly these, as module "env", from this
// list, and the admission rule (admitNativeWasm) checks a module's imports
// against the table made from it. A module that imports anything else is
// refused when its code is stored, so the list is a consensus rule: adding,
// removing or changing the signature of an entry changes which code every
// node accepts.
//
// X(name) names a member function of NativeFunctions; its wasm signature is
// derived from the C++ one (an integer is i32 or i64 by size). The table of
// record is doc/consensus/host-api.json, which both nodes, both SDKs and
// tools/check-wasm-imports.py read: the names here are its `imports` in its
// order, and a test holds every signature derived here to it
// (PsizamTests.cpp, "The tables of host functions are those of
// doc/consensus/host-api.json").
//
// What a function may do in a given context (subjective or not, privileged
// or not) is decided when it is called, not here.

#include <cstdint>
#include <span>
#include <string_view>
#include <vector>

#define PSIBASE_NATIVE_HOST_FUNCTIONS(X) \
<<<<<<< ours
   X(getResult)                         \
   X(writeConsole)                      \
   X(abortMessage)                      \
   X(clockTimeGet)                      \
   X(getRandom)                         \
   X(setMaxCpuTime)                     \
   X(call)                              \
   X(setRetval)                         \
   X(kvOpen)                            \
   X(kvOpenAt)                          \
   X(kvClose)                           \
   X(exportHandles)                     \
   X(importHandles)                     \
   X(kvPut)                             \
   X(kvRemove)                          \
   X(kvRemoveRange)                     \
   X(kvGet)                             \
   X(kvScan)                            \
   X(kvGetStorageUsage)                 \
   X(checkoutSubjective)                \
   X(commitSubjective)                  \
   X(abortSubjective)                   \
   X(socketOpen)                        \
   X(socketSend)                        \
   X(socketSetFlags)                    \
   X(readFile)                          \
   X(emitEvent)                         \
   X(sha256)                            \
   X(indexEvent)                        \
   X(indexSetRoot)                      \
   X(indexGasStated)                    \
   X(getSequence)
=======
   X(getResult)                          \
   X(getKey)                             \
   X(writeConsole)                       \
   X(abortMessage)                       \
   X(clockTimeGet)                       \
   X(getRandom)                          \
   X(setMaxCpuTime)                      \
   X(getCurrentAction)                   \
   X(call)                               \
   X(setRetval)                          \
   X(kvOpen)                             \
   X(kvOpenAt)                           \
   X(kvClose)                            \
   X(exportHandles)                      \
   X(importHandles)                      \
   X(kvPut)                              \
   X(kvRemove)                           \
   X(kvGet)                              \
   X(kvGreaterEqual)                     \
   X(kvLessThan)                         \
   X(kvMax)                              \
   X(kvGetStorageUsage)                  \
   X(checkoutSubjective)                 \
   X(commitSubjective)                   \
   X(abortSubjective)                    \
   X(socketOpen)                         \
   X(socketSend)                         \
   X(socketSetFlags)                     \
   X(readFile)                           \
   X(emitEvent)                          \
   X(sha256)                             \
   X(verifyWasm)                         \
   X(indexEvent)                         \
   X(indexSetRoot)                       \
   X(indexGasStated)
>>>>>>> theirs

// Host functions that only a node-local service may import. They are not
// part of the chain's rules: a chain service that imports one is refused
// exactly as if the function did not exist, so adding to this list changes
// nothing about which code is valid on chain. Every engine registers them
// beside the list above.
#define PSIBASE_LOCAL_HOST_FUNCTIONS(X) \
   X(fileAppend)                        \
   X(fileCommit)                        \
   X(fileRemove)                        \
   X(fileSize)                          \
   X(fileRead)                          \
   X(socketSubscribe)                   \
   X(eventsRegion)                      \
   X(eventsWait)                        \
   X(vault)

// Everything an engine registers
#define PSIBASE_ALL_HOST_FUNCTIONS(X) \
   PSIBASE_NATIVE_HOST_FUNCTIONS(X)   \
   PSIBASE_LOCAL_HOST_FUNCTIONS(X)

namespace psibase
{
   /// One importable function. Types are WebAssembly value types as they are
   /// encoded in a module (0x7f i32, 0x7e i64, 0x7d f32, 0x7c f64).
   struct NativeHostFunction
   {
      std::string_view          module;
      std::string_view          name;
      std::vector<std::uint8_t> params;
      std::vector<std::uint8_t> results;
   };

   /// The one function of the table that a service of a chain may import
   /// only when the chain's debug status is set (a node-local service
   /// always may): doc/consensus/host-api.md, section 6.
   inline constexpr std::string_view debugHostFunction = "writeConsole";

   /// The table: PSIBASE_NATIVE_HOST_FUNCTIONS with signatures, in list order.
   const std::vector<NativeHostFunction>& nativeHostFunctions();

   /// PSIBASE_LOCAL_HOST_FUNCTIONS with signatures: what a node-local
   /// service may import in addition. Not a consensus rule.
   const std::vector<NativeHostFunction>& localHostFunctions();

   /// An engine reports each function it has registered, and then how many.
   /// Both throw if the engine does not provide exactly the table: a node
   /// whose engine disagrees with the admission rule must not start.
   void checkNativeHostFunction(std::string_view              engine,
                                std::string_view              name,
                                std::span<const std::uint8_t> params,
                                std::span<const std::uint8_t> results);
   void checkNativeHostFunctionCount(std::string_view engine, std::size_t registered);
}  // namespace psibase
