#include <algorithm>
#include <limits>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/NativeAotCache.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/NativeHostFunctions.hpp>
#include <psibase/crypto.hpp>
#include <cstdlib>
#include <filesystem>
#include <tuple>
#include <unistd.h>
#if defined(PSIBASE_VM_LLVM_AOT)
#include <psizam/native_artifact.hpp>
#include "psibase-native-aot-host.hpp"
#endif
#include <psizam/wasmtime_admission.hpp>
#include <stdexcept>

namespace psibase
{
   namespace
   {
      // A process that names no cache shares one per user. An artifact is
      // keyed by the module, every option that shapes its code, and the
      // compiler build, so any process may reuse what another compiled.
      // Without this each test process and each test node compiled the same
      // services again, seconds per service.
      std::filesystem::path userCacheDirectory()
      {
         const char* base = std::getenv("XDG_CACHE_HOME");
         if (base && *base == '/')
            return std::filesystem::path(base) / "psibase" / "native-aot";
         const char* home = std::getenv("HOME");
         if (home && *home == '/')
            return std::filesystem::path(home) / ".cache" / "psibase" / "native-aot";
         return {};
      }

      // Used only when the user has no cache directory: private to the
      // process and removed when it exits.
      std::shared_ptr<NativeAotCache> processNativeAotCache()
      {
         struct Temporary
         {
            std::filesystem::path           path;
            std::shared_ptr<NativeAotCache> cache;
            Temporary()
            {
               std::error_code ignored;
               auto pattern =
                   (std::filesystem::temp_directory_path(ignored) / "psibase-native-aot-XXXXXX")
                       .string();
               if (!ignored && ::mkdtemp(pattern.data()))
               {
                  path  = pattern;
                  cache = std::make_shared<NativeAotCache>(path);
               }
            }
            ~Temporary()
            {
               cache.reset();
               std::error_code ignored;
               if (!path.empty())
                  std::filesystem::remove_all(path, ignored);
            }
         };
         static Temporary temporary;
         return temporary.cache;
      }
   }  // namespace

   std::filesystem::path nativeAotCachePath(const std::filesystem::path& fallback)
   {
      if (const char* path = std::getenv("PSIBASE_NATIVE_AOT_CACHE"); path && *path)
         return path;
      return fallback;
   }

   std::shared_ptr<NativeAotCache> nativeAotCacheFromEnvironment()
   {
      if (auto path = nativeAotCachePath(userCacheDirectory()); !path.empty())
         if (auto cache = std::make_shared<NativeAotCache>(path); cache->usable())
            return cache;
      return processNativeAotCache();
   }

   std::shared_ptr<NativeAotCache> nodeNativeAotCache(storage::cache_root          root,
                                                      const std::filesystem::path& dataDirectory)
   {
      if (auto path = nativeAotCachePath({}); !path.empty())
         return std::make_shared<NativeAotCache>(path);
      // The cache root is opt-in while gofractally/psibase#2268 is open: a
      // node that has not asked for it never opens it, reads it or writes it.
      if (const char* selected = std::getenv("PSIBASE_NATIVE_AOT_CACHE_ROOT");
          selected && std::string_view(selected) == "1")
      {
         std::uint64_t maxBytes = NativeAotDatabase::defaultMaxBytes;
         if (const char* text = std::getenv("PSIBASE_NATIVE_AOT_CACHE_MB"); text && *text)
            maxBytes = std::strtoull(text, nullptr, 10) << 20;
         auto store = std::make_unique<NativeAotDatabase>(std::move(root), maxBytes);
         // Once per process: a node that restarts in place keeps what it has
         // compiled since.
         static bool cleared = false;
         if (const char* clear = std::getenv("PSIBASE_NATIVE_AOT_CACHE_CLEAR");
             clear && std::string_view(clear) == "1" && !cleared)
         {
            cleared = true;
            store->clear();
         }
         auto cache = std::make_shared<NativeAotCache>(std::move(store));
         // A read-only database has no cache root to write.
         if (cache->usable())
            return cache;
      }
      // A directory of the node's own, verified like every directory store.
      auto cache = std::make_shared<NativeAotCache>(dataDirectory / "cache" / "modules");
      // Where that cannot be used, the node still keeps what it compiles,
      // where a process that configures nothing does.
      return cache->usable() ? cache : nativeAotCacheFromEnvironment();
   }

   std::optional<psizam::float_profile> nativeFloatProfile(std::uint8_t vmVersion)
   {
      switch (vmVersion)
      {
         case 0:
            return psizam::float_profile::strict;
         case 1:
            return psizam::float_profile::performance;
         default:
            return std::nullopt;
      }
   }

   NativeVMOptions::NativeVMOptions(const VMOptions& options,
                                    std::shared_ptr<NativeAotCache> artifacts,
                                    std::uint8_t vmVersion)
       : VMOptions(options), nativeArtifacts(std::move(artifacts))
   {
      auto profile = nativeFloatProfile(vmVersion);
      if (!profile)
         throw std::runtime_error("vmVersion is not supported");
      float_profile = *profile;
      const char* only = std::getenv("PSIBASE_NATIVE_AOT_CACHE_ONLY");
      native_aot_cache_only = only && std::string_view(only) == "1";
      if (max_pages > 65536)
         throw std::runtime_error("native WASM policy exceeds memory32 page limit");
      if (max_stack_bytes > std::numeric_limits<std::int32_t>::max())
         throw std::runtime_error("native WASM stack policy exceeds signed code-offset limit");
   }

   std::array<std::uint8_t, 32> NativeVMOptions::native_aot_identity(
       std::span<const std::uint8_t> wasm, std::uint32_t maximumFunctionBytes,
       psizam::max_func_local_bytes_flags_t components, bool backtrace, bool byteStack) const
   {
#if defined(PSIBASE_VM_LLVM_AOT)
      return sha256(std::tuple{
          std::string("psibase-saved-native-aot-v2"), sha256(wasm.data(), wasm.size()),
          static_cast<const VMOptions&>(*this), maximumFunctionBytes, std::uint8_t(components),
          std::uint8_t(fp), std::uint8_t(float_profile), std::uint8_t(memory_mode),
          std::uint8_t(checked_kind),
          gas_metering, limit_table_growth, defer_start, enable_exception_handling,
          enable_atomics, enable_relaxed_simd, enable_tail_calls, enable_simd,
          enable_bulk_memory, max_memory_section_elements, stack_usage_for_call,
          backtrace, byteStack, std::uint32_t(sizeof(void*)), std::uint64_t(::sysconf(_SC_PAGESIZE)),
          std::string(psizam::native_aot_build_identity()), std::string(PSIBASE_NATIVE_AOT_HOST_ID)});
#else
      return {};
#endif
   }

   std::vector<char> NativeVMOptions::load_native_aot(
       const std::array<std::uint8_t, 32>& identity) const
   {
      if (nativeArtifacts)
         if (auto artifact = nativeArtifacts->load(identity)) return std::move(*artifact);
      return {};
   }

   void NativeVMOptions::store_native_aot(const std::array<std::uint8_t, 32>& identity,
                                          std::span<const char> artifact) const noexcept
   {
      if (nativeArtifacts) nativeArtifacts->store(identity, artifact);
   }

   namespace
   {
      struct Reader
      {
         std::span<const std::uint8_t> bytes;
         std::span<const std::uint8_t> take(std::size_t size)
         {
            if (size > bytes.size())
               throw std::runtime_error("truncated native WASM declaration");
            auto result = bytes.first(size);
            bytes       = bytes.subspan(size);
            return result;
         }
         std::uint8_t  byte() { return take(1)[0]; }
         std::uint32_t u32()
         {
            std::uint32_t value = 0;
            for (unsigned shift = 0; shift < 35; shift += 7)
            {
               auto b = byte();
               if (shift == 28 && (b & 0xf0))
                  throw std::runtime_error("native WASM integer overflow");
               value |= std::uint32_t(b & 0x7f) << shift;
               if (!(b & 0x80))
                  return value;
            }
            throw std::runtime_error("invalid native WASM integer");
         }
         void name() { take(u32()); }
      };
   }  // namespace

   void validateNativeWasm(std::span<const std::uint8_t> code, const NativeVMOptions& options)
   {
      Reader                 input{code};
      constexpr std::uint8_t header[] = {0, 'a', 's', 'm', 1, 0, 0, 0};
      auto                   actual   = input.take(sizeof(header));
      if (!std::equal(actual.begin(), actual.end(), std::begin(header)))
         throw std::runtime_error("invalid native WASM header");
      while (!input.bytes.empty())
      {
         auto   id = input.byte();
         Reader section{input.take(input.u32())};
         if (id == 2)
         {
            auto count = section.u32();
            while (count--)
            {
               section.name();
               section.name();
               if (section.byte() != 0)
                  throw std::runtime_error("native WASM permits function imports only");
               section.u32();
            }
         }
         else if (id == 4 || id == 5)
         {
            auto count = section.u32();
            if (count > 1)
               throw std::runtime_error("native WASM permits one table and one memory");
            if (count)
            {
               if (id == 4 && section.byte() != 0x70)
                  throw std::runtime_error("native WASM requires a funcref table");
               auto flags = section.u32();
               if (flags > 1)
                  throw std::runtime_error(
                      "native WASM does not support shared or memory64 resources");
               auto initial = section.u32();
               if (initial > (id == 4 ? options.max_table_elements : options.max_pages))
                  throw std::runtime_error("native WASM initial resource exceeds chain policy");
               if (flags)
               {
                  auto maximum = section.u32();
                  if (maximum < initial || (id == 5 && maximum > 65536))
                     throw std::runtime_error("invalid native WASM resource maximum");
               }
            }
         }
         else if (id == 13)
         {
            throw std::runtime_error("native WASM exception tags are not supported");
         }
      }
   }
   const std::vector<NativeHostFunction>& nativeHostFunctions()
   {
      // psizam derives each wasm signature from the C++ member function, the
      // same way for this table as for the psizam engines' own registration.
      static const std::vector<NativeHostFunction> table = []
      {
         using Derive = psizam::registered_host_functions<NativeFunctions>;
#define PSIBASE_HOST_FUNCTION(name) Derive::add<&NativeFunctions::name>("env", #name);
         PSIBASE_NATIVE_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
         auto&                           derived = Derive::mappings::get();
         std::vector<NativeHostFunction> result;
#define PSIBASE_HOST_FUNCTION(name)                                              \
   {                                                                             \
      const auto& types = derived.host_functions[derived.named_mapping.at({"env", #name})]; \
      result.push_back({"env", #name, types.params, types.ret});                 \
   }
         PSIBASE_NATIVE_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
         return result;
      }();
      return table;
   }

   void checkNativeHostFunction(std::string_view              engine,
                                std::string_view              name,
                                std::span<const std::uint8_t> params,
                                std::span<const std::uint8_t> results)
   {
      for (const auto& function : nativeHostFunctions())
         if (function.name == name)
         {
            if (!std::ranges::equal(function.params, params) ||
                !std::ranges::equal(function.results, results))
               throw std::runtime_error("the " + std::string(engine) +
                                        " engine's signature of host function " +
                                        std::string(name) + " is not the admission table's");
            return;
         }
      throw std::runtime_error("the " + std::string(engine) + " engine registers host function " +
                               std::string(name) + ", which is not in the admission table");
   }

   void checkNativeHostFunctionCount(std::string_view engine, std::size_t registered)
   {
      if (registered != nativeHostFunctions().size())
         throw std::runtime_error("the " + std::string(engine) + " engine registers " +
                                  std::to_string(registered) + " host functions; the admission " +
                                  "table has " + std::to_string(nativeHostFunctions().size()));
   }

   namespace
   {
      // Every import must be a function the node provides, with the node's
      // signature. (validateNativeWasm has already refused imports that are
      // not functions.) Importing a function more than once is allowed.
      void checkImports(const psizam::module& module)
      {
         auto text = [](const std::vector<std::uint8_t>& bytes)
         { return std::string_view(reinterpret_cast<const char*>(bytes.data()), bytes.size()); };
         for (const auto& import : module.imports)
         {
            const auto name = std::string(text(import.module_str)) + "." +
                              std::string(text(import.field_str));
            if (import.kind != psizam::external_kind::Function)
               throw std::runtime_error("native WASM permits function imports only: " + name);
            const NativeHostFunction* found = nullptr;
            for (const auto& function : nativeHostFunctions())
               if (function.module == text(import.module_str) &&
                   function.name == text(import.field_str))
                  found = &function;
            if (!found)
               throw std::runtime_error("native WASM imports " + name +
                                        ", which is not a host function");
            const auto& type = module.types.at(import.type.func_t);
            if (!std::ranges::equal(found->params, type.param_types) ||
                !std::ranges::equal(found->results, type.return_types))
               throw std::runtime_error("native WASM imports " + name +
                                        " with a signature that is not the host function's");
         }
      }
   }  // namespace

   NativeEntryPoints nativeEntryPoints(const psizam::module& module)
   {
      constexpr std::uint8_t i64 = 0x7e;
      struct EntryPoint
      {
         std::string_view                           name;
         std::vector<std::uint8_t>                  params;
         std::optional<std::uint32_t> NativeEntryPoints::* index;
         const char*                                signature;
         // Whether a module without it is refused. None is, yet: making
         // one required is changing its `false` here.
         bool required;
      };
      static const std::vector<EntryPoint> known = {
          {"start", {i64}, &NativeEntryPoints::start, "(i64) -> ()", false},
          {"called", {i64, i64}, &NativeEntryPoints::called, "(i64, i64) -> ()", false},
          {"serve", {}, &NativeEntryPoints::serve, "() -> ()", false},
          {"processTransaction", {}, &NativeEntryPoints::processTransaction, "() -> ()", false},
      };
      NativeEntryPoints result;
      for (const auto& exported : module.exports)
      {
         const std::string_view name(reinterpret_cast<const char*>(exported.field_str.data()),
                                     exported.field_str.size());
         for (const auto& entry : known)
         {
            if (entry.name != name)
               continue;
            const auto refuse = [&]
            {
               throw std::runtime_error("native WASM export " + std::string(name) +
                                        " must be a function " + entry.signature);
            };
            if (exported.kind != psizam::external_kind::Function)
               refuse();
            const auto& type = module.get_function_type(exported.index);
            if (!std::ranges::equal(entry.params, type.param_types) || !type.return_types.empty())
               refuse();
            result.*entry.index = exported.index;
         }
      }
      for (const auto& entry : known)
         if (entry.required && !(result.*entry.index))
            throw std::runtime_error("native WASM must export " + std::string(entry.name) +
                                     ", a function " + entry.signature);
      return result;
   }

   NativeAdmission admitNativeWasm(std::span<const std::uint8_t> code,
                                   const VMOptions&              options,
                                   std::uint8_t                  vmVersion)
   {
      NativeVMOptions policy{options, {}, vmVersion};
      validateNativeWasm(code, policy);
      try
      {
         // The parser takes the module by mutable reference. This is
         // psizam::wasmtime::validate_and_cost, keeping the parsed module
         // long enough to check its imports.
         psizam::wasm_code bytes(code.begin(), code.end());
         psizam::backend<std::nullptr_t, psizam::null_backend, NativeVMOptions> validator(
             bytes, nullptr, policy);
         const auto& module = validator.get_module();
         checkImports(module);
         NativeAdmission result;
         result.entryPoints = nativeEntryPoints(module);
         result.costs.reserve(module.code.size());
         for (const auto& body : module.code)
            result.costs.push_back(body.byte_stack_usage);
         return result;
      }
      catch (const psizam::exception& e)
      {
         // psizam reports the reason separately from the kind of error.
         throw std::runtime_error(std::string(e.what()) + ": " + e.detail());
      }
   }

}  // namespace psibase
