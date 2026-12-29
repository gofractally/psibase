#pragma once

// What every use of the psizam wasmtime backend in psibase shares: the node's
// service engine (ExecutionContextWasmtime.cpp) and the tester's engine for
// the test module (programs/psitest). Each has engines of its own, since an
// engine's host functions and options are part of it, but both bind host
// functions the same way and state the same proposal set.

#include <psizam/detail/argument_proxy.hpp>
#include <psizam/wasmtime_backend.hpp>

#include <psibase/block.hpp>
#include <psibase/crypto.hpp>

#include <array>
#include <cstdint>
#include <vector>

// Pointer arguments the host ABI takes through psizam's unaligned proxy: one
// i32 offset into linear memory, checked for sizeof(T) bytes.
template <typename T>
struct psizam::wasmtime::detail::value_traits<psizam::detail::argument_proxy<T*>>
{
   static constexpr std::array<uint8_t, 1> types{type_i32};
   static constexpr bool                   reads_memory = true;
   static psizam::detail::argument_proxy<T*> load(const abi::PzwtValue* v, memory_view m)
   {
      std::uint64_t ptr = static_cast<std::uint32_t>(v->i32);
      if (ptr > m.size || sizeof(T) > m.size - ptr)
         throw host_memory_error("host pointer is outside linear memory");
      return {m.base + ptr};
   }
};

namespace psibase::vm_wasmtime
{
   // The WebAssembly proposals a module may use, for services and for test
   // modules alike. Everything else the engine knows is off (the shim states
   // each one): tail calls, exceptions, memory64, multi-memory, GC, typed
   // function references, shared memories. Wide arithmetic is always on.
   inline constexpr std::uint32_t wasmFeatures =
       psizam::wasmtime::feature::simd | psizam::wasmtime::feature::relaxed_simd |
       psizam::wasmtime::feature::bulk_memory | psizam::wasmtime::feature::sign_extension |
       psizam::wasmtime::feature::saturating_float_to_int |
       psizam::wasmtime::feature::reference_types | psizam::wasmtime::feature::multi_value |
       psizam::wasmtime::feature::threads;

   // Native stack the service engine gives wasm, per executing thread, when
   // a service is the outermost wasm on the thread. A caller that is itself
   // wasm on another engine (the tester's test module) must leave this much
   // below its own frames: a service entered from it runs on the caller's
   // native stack.
   inline constexpr std::uint64_t serviceNativeStackBytes = std::uint64_t(256) << 20;

   // What the compiled code of a service engine counts as it runs. The node
   // has engines of each kind, and the code of one kind is not another's:
   // it is compiled by engines of its own and kept under a key of its own.
   // (The Rust node's `Counts`, rust/node/psinode-native/src/vm_engine.rs.)
   enum class Counts : std::uint8_t
   {
      // Nothing: every run but the two below.
      nothing,
      // The gas of an index thread, by the engine's own table of costs
      // (WasmCache::metered).
      indexGas,
      // The gas of a claim's run, by the node's table of costs: every
      // operator counts, 1 or its weight (WasmCache::forClaims).
      claimGas,
   };

   // The options of the node's service engines (ExecutionContextWasmtime.cpp),
   // for a test that holds the engine itself to vectors and so makes one of
   // its own. `metered`: the engine counts gas (WasmCache::metered).
   psizam::wasmtime::engine_options serviceEngineOptions(psizam::wasmtime::float_profile profile,
                                                         bool                            debug,
                                                         bool                            pooled,
                                                         bool                            metered);

   // THE TABLE OF COSTS OF A CLAIM'S RUN (doc/consensus/claims.md, section 7;
   // doc/consensus/claims-build.md, 4.1), as the entries of the engine's own
   // table that the node sets: 1 for six of the eight operators the engine
   // counts nothing for (nop, drop, block, loop, return, unreachable), the
   // weight of each operator that has one, and nothing for a page or an
   // element of a grow. Every entry not named keeps the engine's own cost:
   // 1 an operator, nothing for else and end (the other two of the eight),
   // 1 for each byte or element of a fill, a copy or an init.
   //
   // EVERY ENTRY IS CONSENSUS: a node that gives the engine another number
   // counts another total for the same run. The table the engine then counts
   // by, whole, is doc/consensus/vectors/claim-gas-costs.json, which the
   // Rust node's engine crate writes from the table it gives its engine
   // (`every_operator_cost`, rust/node/psizam/src/engine/config.rs).
   const std::vector<psizam::wasmtime::operator_cost>& claimOperatorCosts();

   // The options of the engines a claim's code is compiled on
   // (WasmCache::forClaims): those of a service engine that counts gas, and
   // the table above. No other engine of the node is given a table.
   psizam::wasmtime::engine_options claimEngineOptions(psizam::wasmtime::float_profile profile,
                                                       bool                            debug,
                                                       bool                            pooled);

   // What the key of kept code holds of a table of costs: a digest of every
   // entry of it, the operators and the costs by size, each name with its
   // cost, in the engine's order.
   Checksum256 costTableDigest(const psizam::wasmtime::operator_cost_table& table);

   // THE KEY THE NODE KEEPS A COMPILED MODULE UNDER (NativeAotCache): all
   // that determines the compiled code. The service's code, the chain's
   // limits it was admitted and metered under, the engine's proposal set
   // and float profile, the debugging options that change what is compiled,
   // whether the code counts gas, and the wasmtime build.
   //
   // `costs`: the whole table an engine that was given entries counts by
   // (runtime::operator_costs), and nothing for every other engine. The key
   // of code that counts by a table holds the table: code compiled under
   // another table counts otherwise, and is not found under this one's key.
   // The key of every other module is the bytes it was before there was a
   // table.
   std::array<std::uint8_t, 32> artifactKeyOf(const Checksum256&                      hash,
                                              const VMOptions&                        vmOptions,
                                              std::uint8_t                            vmVersion,
                                              const psizam::wasmtime::engine_options& options,
                                              const psizam::wasmtime::operator_cost_table* costs);
}  // namespace psibase::vm_wasmtime
