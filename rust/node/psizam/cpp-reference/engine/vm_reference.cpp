// The C++ side of the differential test of psizam's engine (rust/node/psizam): one scenario run on the
// engine stack the C++ node runs services on, printed line for line as
// `psizam::engine::testing::run_scenario` prints it.
//
// What is real here and what is replicated:
//
//   real        psibase::admitNativeWasm / admitNativeModule (PsizamPolicy.cpp,
//               compiled unmodified): the costs handed to the metered compile.
//   real        psizam/wasmtime_backend.hpp: wt::runtime, wt::instance, the
//               host-function thunks, wt::interrupter.
//   real        psibase/WasmtimeHost.hpp: wasmFeatures, serviceNativeStackBytes,
//               the argument_proxy binding.
//   real        the shim, libpsizam_wasmtime_shim.a: by default the library
//               the psibase build tree linked into psinode and psitest.
//   replicated  engineOptions() of ExecutionContextWasmtime.cpp:71-96 (it is
//               in an anonymous namespace of a file that needs the whole node)
//               and the stack handling of ExecutionContextImpl::init / run
//               (:636-732) and NativeFunctions::call (NativeFunctions.cpp:
//               763-769). Each replica is marked below.
//   test only   the host functions: a test double, defined identically in
//               rust/node/psizam/src/engine/testing.rs (see the table there).
//
// The wrapper's wt::instance keeps its store context private and offers only
// statically typed calls. A scenario calls exports whose types are known at
// run time (and v128 results, which the wrapper's value mapping does not
// have), so this file reaches the context through the C ABI the wrapper
// itself uses. The three private members that takes (the store state, the
// instance handle, and `fail`, which turns a shim error into the exception the
// wrapper would throw) are named through explicit template instantiation,
// which may name private members. Nothing in the header is changed.
//
//   vm-reference [--profile strict|performance] [--pool N] [--debug]
//                [--mode module|service|local] [--set member=value]...
//                FILE.wasm [STEP]...

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <exception>
#include <memory>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>
#include <vector>

#include <psibase/NativeHostFunctions.hpp>
#include <psibase/PsizamPolicy.hpp>

#include <psizam/wasmtime_backend.hpp>
#include <psibase/WasmtimeHost.hpp>

#include <atomic>
#include <chrono>
#include <cstdio>
#include <fstream>
#include <functional>
#include <iostream>
#include <iterator>
#include <map>
#include <thread>

namespace wt = psizam::wasmtime;

namespace
{
   struct DoubleError : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };

   // The test double. Member names and C++ signatures are those of
   // psibase::NativeFunctions (NativeFunctions.hpp:29-79), so the wrapper
   // derives each wasm signature as it does for the node.
   struct Double
   {
      std::vector<char>                              console;
      std::vector<char>                              retval;
      std::vector<char>                              result;
      std::vector<char>                              key;
      std::vector<char>                              action;
      std::map<std::vector<char>, std::vector<char>> kv;
      std::uint64_t                                  maxCpuTime = 0;
      std::uint32_t                                  calls      = 0;

      wt::instance<Double>* self = nullptr;
      struct Peer;
      std::unique_ptr<Peer>                    peer;
      std::function<std::unique_ptr<Peer>()>   peerFactory;

      [[noreturn]] static void unimplemented(const char* name)
      {
         throw DoubleError(std::string(name) + ": not implemented by the test double");
      }

      static std::uint32_t copyOut(const std::vector<char>& source,
                                   std::span<char>          dest,
                                   std::uint32_t            offset)
      {
         if (offset < source.size())
         {
            auto n = std::min(dest.size(), source.size() - offset);
            std::memcpy(dest.data(), source.data() + offset, n);
         }
         return static_cast<std::uint32_t>(source.size());
      }

      uint32_t getResult(std::span<char> dest, uint32_t offset)
      {
         return copyOut(result, dest, offset);
      }
      uint32_t getKey(std::span<char> dest) { return copyOut(key, dest, 0); }
      void     writeConsole(std::span<const char> str)
      {
         console.insert(console.end(), str.begin(), str.end());
      }
      void abortMessage(std::span<const char> str)
      {
         throw DoubleError(std::string(str.data(), str.size()));
      }
      int32_t clockTimeGet(uint32_t id, psizam::detail::argument_proxy<uint64_t*> time)
      {
         *time = 0x0123456789abcdefull + id;
         return 0;
      }
      void getRandom(std::span<char> dest)
      {
         for (std::size_t i = 0; i < dest.size(); ++i)
            dest[i] = static_cast<char>(7 * i + 1);
      }
      void     setMaxCpuTime(uint64_t nanoseconds) { maxCpuTime = nanoseconds; }
      uint32_t getCurrentAction()
      {
         result = action;
         return static_cast<uint32_t>(result.size());
      }
      uint32_t call(std::span<const char> data, std::uint64_t flags);
      void     setRetval(std::span<const char> data) { retval.assign(data.begin(), data.end()); }
      uint32_t kvOpen(uint32_t, std::span<const char>, uint32_t) { unimplemented("kvOpen"); }
      uint32_t kvOpenAt(uint32_t, std::span<const char>, uint32_t) { unimplemented("kvOpenAt"); }
      void     kvClose(uint32_t) { unimplemented("kvClose"); }
      void     exportHandles(std::span<const char>) { unimplemented("exportHandles"); }
      uint32_t importHandles() { unimplemented("importHandles"); }
      void     kvPut(uint32_t, std::span<const char> k, std::span<const char> v)
      {
         kv[std::vector<char>(k.begin(), k.end())] = std::vector<char>(v.begin(), v.end());
      }
      void kvRemove(uint32_t, std::span<const char> k)
      {
         kv.erase(std::vector<char>(k.begin(), k.end()));
      }
      uint32_t kvGet(uint32_t, std::span<const char> k)
      {
         auto it = kv.find(std::vector<char>(k.begin(), k.end()));
         if (it == kv.end())
            return 0xffffffffu;
         result = it->second;
         return static_cast<uint32_t>(result.size());
      }
      uint32_t kvGreaterEqual(uint32_t, std::span<const char>, uint32_t)
      {
         unimplemented("kvGreaterEqual");
      }
      uint32_t kvLessThan(uint32_t, std::span<const char>, uint32_t)
      {
         unimplemented("kvLessThan");
      }
      uint32_t kvMax(uint32_t, std::span<const char>) { unimplemented("kvMax"); }
      uint32_t kvGetStorageUsage() { unimplemented("kvGetStorageUsage"); }
      void     checkoutSubjective() { unimplemented("checkoutSubjective"); }
      bool     commitSubjective() { unimplemented("commitSubjective"); }
      void     abortSubjective() { unimplemented("abortSubjective"); }
      int32_t  socketOpen(std::span<const char>) { unimplemented("socketOpen"); }
      int32_t  socketSend(int32_t, std::span<const char>, std::uint32_t)
      {
         unimplemented("socketSend");
      }
      int32_t socketSetFlags(int32_t, std::uint32_t, std::uint32_t)
      {
         unimplemented("socketSetFlags");
      }
      void    emitEvent(std::uint32_t, std::span<const char>) { unimplemented("emitEvent"); }
      int32_t socketSubscribe(int32_t, std::span<const char>) { unimplemented("socketSubscribe"); }
      uint32_t      eventsRegion(std::span<char>) { unimplemented("eventsRegion"); }
      uint32_t      eventsWait(std::span<char>, uint32_t) { unimplemented("eventsWait"); }
      std::uint32_t readFile(std::span<const char>) { unimplemented("readFile"); }
      void sha256(std::span<const char>, psizam::detail::argument_proxy<psibase::Checksum256*>)
      {
         unimplemented("sha256");
      }
      std::uint32_t indexEvent(std::uint64_t,
                               std::uint32_t,
                               std::uint64_t,
                               std::uint32_t,
                               std::uint32_t,
                               std::uint32_t,
                               std::uint32_t,
                               std::uint32_t)
      {
         unimplemented("indexEvent");
      }
      void          indexSetRoot(std::uint32_t, std::uint32_t) { unimplemented("indexSetRoot"); }
      std::uint64_t indexGasStated() { unimplemented("indexGasStated"); }
      std::int32_t  fileAppend(std::span<const char>, std::span<const char>)
      {
         unimplemented("fileAppend");
      }
      std::int32_t fileCommit(std::span<const char>, std::span<const char>)
      {
         unimplemented("fileCommit");
      }
      std::int32_t  fileRemove(std::span<const char>, std::uint32_t) { unimplemented("fileRemove"); }
      std::uint32_t fileSize(std::span<const char>, std::uint32_t) { unimplemented("fileSize"); }
      std::uint32_t fileRead(std::span<const char>, std::uint64_t, std::uint32_t)
      {
         unimplemented("fileRead");
      }
   };

   // REPLICA of ExecutionContextImpl::init (ExecutionContextWasmtime.cpp:
   // 667-670), for an instance that exists: budget, the module's start
   // function, the service's `start` export. A module that is not a service
   // has no `start` export; then only the first two.
   void init(wt::instance<Double>& inst, std::uint32_t stack, std::uint64_t service)
   {
      inst.set_stack_remaining(stack);
      inst.run_start();
      if (inst.has_entry(wt::entry_point::start))
         inst.enter(wt::entry_point::start, service);
   }

   // REPLICA of ExecutionContextImpl::run (:691-716) for an initialized
   // instance: the budget it had is restored however the call ends.
   template <typename F>
   void run(wt::instance<Double>& inst, std::uint32_t stack, F&& f)
   {
      const std::uint32_t previous = inst.stack_remaining();
      struct Restore
      {
         wt::instance<Double>& inst;
         std::uint32_t         previous;
         ~Restore() { inst.set_stack_remaining(previous); }
      } restore{inst, previous};
      inst.set_stack_remaining(stack);
      f();
   }

   struct Double::Peer
   {
      Double               host;
      wt::instance<Double> instance;
      Peer(const wt::runtime<Double>& rt, const wt::module& m, const wt::instance_limits& limits)
          : instance(rt, m, host, limits)
      {
         host.self = &instance;
      }
   };

   uint32_t Double::call(std::span<const char> data, std::uint64_t flags)
   {
      // REPLICA of NativeFunctions::call's stack rule (NativeFunctions.cpp:
      // 763-769), with VMOptions::stack_usage_for_call.
      std::uint32_t remaining = self->stack_remaining();
      if (remaining < psibase::VMOptions::stack_usage_for_call)
         throw DoubleError("stack overflow");
      const std::uint32_t stack = remaining - psibase::VMOptions::stack_usage_for_call;
      std::vector<char>   d(data.begin(), data.end());
      if (d.size() < 24)
         throw DoubleError("call: invalid data format");
      if (flags != 0)
         throw DoubleError("Invalid call flags: " + std::to_string(flags));
      std::uint64_t a, b;
      std::memcpy(&a, d.data() + 8, 8);
      std::memcpy(&b, d.data() + 16, 8);
      ++calls;
      switch (static_cast<unsigned char>(d[0]))
      {
         case 0:
            run(*self, stack, [&] { self->enter(wt::entry_point::called, a, b); });
            result = retval;
            break;
         case 1:
         {
            if (peer)
            {
               std::exception_ptr failed;
               try
               {
                  run(peer->instance, stack,
                      [&] { peer->instance.enter(wt::entry_point::called, a, b); });
               }
               catch (...)
               {
                  failed = std::current_exception();
               }
               if (failed)
                  std::rethrow_exception(failed);
            }
            else
            {
               if (!peerFactory)
                  throw DoubleError("call: no peer");
               auto made = peerFactory();
               // A peer that does not initialize is not kept.
               init(made->instance, stack, 2);
               peer = std::move(made);
               peer->instance.enter(wt::entry_point::called, a, b);
            }
            result = peer->host.retval;
            break;
         }
         default:
            throw DoubleError("call: unknown target");
      }
      return static_cast<uint32_t>(result.size());
   }

   // REPLICA of engineOptions (ExecutionContextWasmtime.cpp:71-96).
   wt::engine_options engineOptions(bool strict, bool debug, std::uint32_t pool)
   {
      wt::engine_options o;
      o.features           = psibase::vm_wasmtime::wasmFeatures;
      o.fp                 = strict ? wt::float_profile::strict : wt::float_profile::performance;
      o.native_stack       = psibase::vm_wasmtime::serviceNativeStackBytes;
      o.epoch_interruption = true;
      if (debug)
      {
         o.backtrace            = true;
         o.backtrace_details    = true;
         o.backtrace_max_frames = 128;
         o.debug_info           = true;
      }
      if (pool)
      {
         o.pool_instances      = pool;
         o.pool_table_elements = 65536;
      }
      return o;
   }

   std::string oneLine(std::string text)
   {
      for (auto& c : text)
         if (c == '\n' || c == '\r' || c == '\t')
            c = ' ';
      return text;
   }

   template <typename Bytes>
   std::string fnv(const Bytes& bytes)
   {
      std::uint64_t h = 0xcbf29ce484222325ull;
      for (auto byte : bytes)
      {
         h ^= static_cast<unsigned char>(byte);
         h *= 0x100000001b3ull;
      }
      char text[32];
      std::snprintf(text, sizeof(text), "%016llx", (unsigned long long)h);
      return text;
   }

   template <typename Bytes>
   std::string hex(const Bytes& bytes)
   {
      std::string out;
      char        text[4];
      for (auto byte : bytes)
      {
         std::snprintf(text, sizeof(text), "%02x", static_cast<unsigned char>(byte));
         out += text;
      }
      return out;
   }

   __int128 parseInt(std::string_view text)
   {
      bool negative = false;
      if (!text.empty() && text[0] == '-')
      {
         negative = true;
         text.remove_prefix(1);
      }
      int base = 10;
      if (text.starts_with("0x"))
      {
         base = 16;
         text.remove_prefix(2);
      }
      __int128 value = 0;
      if (text.empty())
         throw std::invalid_argument("not a number");
      for (char c : text)
      {
         int digit;
         if (c >= '0' && c <= '9')
            digit = c - '0';
         else if (base == 16 && c >= 'a' && c <= 'f')
            digit = c - 'a' + 10;
         else if (base == 16 && c >= 'A' && c <= 'F')
            digit = c - 'A' + 10;
         else
            throw std::invalid_argument("not a number");
         value = value * base + digit;
      }
      return negative ? -value : value;
   }

   std::vector<std::string> split(std::string_view text, char separator)
   {
      std::vector<std::string> parts;
      std::size_t              start = 0;
      for (;;)
      {
         auto end = text.find(separator, start);
         if (end == text.npos)
         {
            parts.emplace_back(text.substr(start));
            return parts;
         }
         parts.emplace_back(text.substr(start, end - start));
         start = end + 1;
      }
   }

   // The shim's type codes: 0 i32, 1 i64, 2 f32, 3 f64, 4 v128.
   struct Value
   {
      std::uint8_t       type;
      wt::abi::PzwtValue raw;
   };

   Value parseValue(const std::string& text)
   {
      auto colon = text.find(':');
      if (colon == text.npos)
         throw std::invalid_argument("argument without a type");
      auto  type  = text.substr(0, colon);
      auto  value = text.substr(colon + 1);
      Value out{};
      std::memset(&out.raw, 0, sizeof(out.raw));
      auto bits = [&](std::size_t digits)
      {
         if (value.size() != digits)
            throw std::invalid_argument("wrong number of hex digits");
         return std::stoull(value, nullptr, 16);
      };
      if (type == "i32")
      {
         out.type    = 0;
         out.raw.i32 = static_cast<std::int32_t>(parseInt(value));
      }
      else if (type == "i64")
      {
         out.type    = 1;
         out.raw.i64 = static_cast<std::int64_t>(parseInt(value));
      }
      else if (type == "f32")
      {
         out.type    = 2;
         out.raw.f32 = static_cast<std::uint32_t>(bits(8));
      }
      else if (type == "f64")
      {
         out.type    = 3;
         out.raw.f64 = bits(16);
      }
      else if (type == "v128")
      {
         out.type = 4;
         if (value.size() != 32)
            throw std::invalid_argument("wrong number of hex digits");
         for (int i = 0; i < 16; ++i)
            out.raw.v128[i] =
                static_cast<std::uint8_t>(std::stoul(value.substr(2 * i, 2), nullptr, 16));
      }
      else
         throw std::invalid_argument("unknown type");
      return out;
   }

   std::string showValue(std::uint8_t type, const wt::abi::PzwtValue& raw)
   {
      char text[64];
      switch (type)
      {
         case 0:
            return "i32:" + std::to_string(raw.i32);
         case 1:
            return "i64:" + std::to_string(raw.i64);
         case 2:
            std::snprintf(text, sizeof(text), "f32:%08x", raw.f32);
            return text;
         case 3:
            std::snprintf(text, sizeof(text), "f64:%016llx", (unsigned long long)raw.f64);
            return text;
         default:
            return "v128:" + hex(std::span<const std::uint8_t>(raw.v128, 16));
      }
   }

   // Access to three private members of wt::instance<Double> (see the top of
   // the file): an explicit instantiation may name them, and defines a friend
   // that hands the member pointer out.
   template <typename Tag, typename Tag::type Member>
   struct Access
   {
      friend typename Tag::type get(Tag) { return Member; }
   };
   struct StateTag
   {
      using type = std::unique_ptr<wt::detail::store_state> wt::instance<Double>::*;
      friend type get(StateTag);
   };
   struct InstanceTag
   {
      using type = std::unique_ptr<wt::abi::PzwtInstance, void (*)(wt::abi::PzwtInstance*)>
          wt::instance<Double>::*;
      friend type get(InstanceTag);
   };
   struct FailTag
   {
      using type = void (wt::instance<Double>::*)(wt::abi::PzwtError&);
      friend type get(FailTag);
   };
   template struct Access<StateTag, &wt::instance<Double>::state_>;
   template struct Access<InstanceTag, &wt::instance<Double>::instance_>;
   template struct Access<FailTag, &wt::instance<Double>::fail>;

   // Any export, with types known at run time: what wt::instance::bind does,
   // through the same two shim functions.
   std::vector<std::string> callDynamic(wt::instance<Double>&     inst,
                                        const std::string&        name,
                                        const std::vector<Value>& args)
   {
      auto*        active = (inst.*get(StateTag{}))->active;
      std::uint8_t params[32], results[32];
      std::size_t  nparams = 0, nresults = 0;
      std::unique_ptr<wt::abi::PzwtFunc, void (*)(wt::abi::PzwtFunc*)> f(
          wt::abi::pzwt_instance_func(active, (inst.*get(InstanceTag{})).get(), name.data(),
                                      name.size(), params, &nparams, results, &nresults, 32),
          wt::abi::pzwt_func_delete);
      if (!f)
         throw wt::error("no callable export named " + name);
      bool matches = nparams == args.size();
      for (std::size_t i = 0; matches && i < nparams; ++i)
         matches = params[i] == args[i].type;
      if (!matches)
         throw wt::error("export " + name + " does not take the given arguments");
      wt::abi::PzwtValue values[32]{};
      for (std::size_t i = 0; i < args.size(); ++i)
         values[i] = args[i].raw;
      wt::abi::PzwtError e{};
      if (wt::abi::pzwt_call(active, f.get(), values, 32, &e))
         (inst.*get(FailTag{}))(e);
      std::vector<std::string> out;
      for (std::size_t i = 0; i < nresults; ++i)
         out.push_back(showValue(results[i], values[i]));
      return out;
   }

   const char* trapName(wt::trap_kind kind)
   {
      switch (kind)
      {
         case wt::trap_kind::other:
            return "other";
         case wt::trap_kind::stack_overflow:
            return "stack_overflow";
         case wt::trap_kind::memory_out_of_bounds:
            return "memory_out_of_bounds";
         case wt::trap_kind::table_out_of_bounds:
            return "table_out_of_bounds";
         case wt::trap_kind::indirect_call_to_null:
            return "indirect_call_to_null";
         case wt::trap_kind::bad_signature:
            return "bad_signature";
         case wt::trap_kind::integer_overflow:
            return "integer_overflow";
         case wt::trap_kind::integer_division_by_zero:
            return "integer_division_by_zero";
         case wt::trap_kind::bad_conversion_to_integer:
            return "bad_conversion_to_integer";
         case wt::trap_kind::unreachable:
            return "unreachable";
         case wt::trap_kind::interrupt:
            return "interrupt";
         case wt::trap_kind::heap_misaligned:
            return "heap_misaligned";
         case wt::trap_kind::atomic_wait_non_shared:
            return "atomic_wait_non_shared";
      }
      return "other";
   }

   // The class of the exception in flight, and its text. `timedOut` is
   // ExecutionContextImpl::run's rule (:728): a call that failed after the
   // context was told to stop is a timeout, whatever it failed with.
   std::string failure(bool timedOut)
   {
      // What it failed with is printed as well: the test compares that too.
      if (timedOut)
         return "timeout\t" + failure(false);
      try
      {
         throw;
      }
      catch (const wt::trap& e)
      {
         return std::string("trap:") + trapName(e.kind) + "\t" + oneLine(e.what());
      }
      catch (const wt::instantiation_error& e)
      {
         return "instantiation\t" + oneLine(e.what());
      }
      catch (const wt::host_memory_error& e)
      {
         return "host\t" + oneLine(e.what());
      }
      catch (const DoubleError& e)
      {
         return "host\t" + oneLine(e.what());
      }
      catch (const wt::error& e)
      {
         std::string_view what = e.what();
         if (what.starts_with("no callable export named") ||
             (what.starts_with("export ") &&
              (what.ends_with("does not have the requested signature") ||
               what.ends_with("does not take the given arguments"))))
            return "no-export\t" + oneLine(e.what());
         return "error\t" + oneLine(e.what());
      }
      catch (const std::exception& e)
      {
         return "error\t" + oneLine(e.what());
      }
   }
}  // namespace

int main(int argc, char** argv)
try
{
   bool               strict = true;
   bool               debug  = false;
   std::uint32_t      pool   = 0;
   std::string        mode   = "module";
   psibase::VMOptions options;
   int                i = 1;
   std::string        file;
   for (; i < argc; ++i)
   {
      const std::string_view arg = argv[i];
      if (arg == "--debug")
         debug = true;
      else if ((arg == "--profile" || arg == "--pool" || arg == "--mode" || arg == "--set") &&
               i + 1 < argc)
      {
         const std::string value = argv[++i];
         if (arg == "--profile")
         {
            if (value != "strict" && value != "performance")
               throw std::invalid_argument("unknown profile");
            strict = value == "strict";
         }
         else if (arg == "--pool")
            pool = static_cast<std::uint32_t>(std::stoul(value));
         else if (arg == "--mode")
         {
            if (value != "module" && value != "service" && value != "local")
               throw std::invalid_argument("unknown mode");
            mode = value;
         }
         else
         {
            const auto equals = value.find('=');
            bool       found  = false;
            for (const auto& entry : psibase::vmOptionCeilings)
               if (equals != value.npos && entry.name == std::string_view(value).substr(0, equals))
               {
                  options.*entry.member =
                      static_cast<std::uint32_t>(parseInt(std::string_view(value).substr(equals + 1)));
                  found = true;
               }
            if (!found)
               throw std::invalid_argument("--set takes member=value");
         }
      }
      else
      {
         file = arg;
         ++i;
         break;
      }
   }
   if (file.empty())
      throw std::invalid_argument("no module");
   std::vector<std::string> steps(argv + i, argv + argc);

   std::ifstream in(file, std::ios::binary);
   if (!in)
      throw std::invalid_argument("cannot read " + file);
   std::vector<std::uint8_t> wasm((std::istreambuf_iterator<char>(in)), {});

   const std::uint8_t         vmVersion = strict ? 0 : 1;
   std::vector<std::uint32_t> costs;
   try
   {
      if (mode == "module")
         costs = psibase::admitNativeModule(wasm, options, vmVersion);
      else
         // "service" is a service of a debug chain: the corpus's host
         // module writes to the console
         costs = psibase::admitNativeWasm(wasm, options, vmVersion,
                                          mode == "local" ? psibase::AdmissionScope::local
                                                          : psibase::AdmissionScope::debugChain)
                     .costs;
   }
   catch (const std::exception& e)
   {
      std::cout << "admit refuse " << oneLine(e.what()) << "\n";
      return 0;
   }
   {
      std::vector<std::uint8_t> bytes;
      for (auto cost : costs)
         for (int b = 0; b < 4; ++b)
            bytes.push_back(static_cast<std::uint8_t>(cost >> (8 * b)));
      std::cout << "admit accept functions=" << costs.size() << " costs=" << fnv(bytes) << "\n";
   }

   wt::runtime<Double> rt{engineOptions(strict, debug, pool)};
   {
      // As Runtimes::Runtimes does (ExecutionContextWasmtime.cpp:805-827):
      // the signature the wrapper derives for each function must be the
      // admission table's.
      std::size_t count = 0;
      auto        check = [](const wt::abi::PzwtImport& import)
      {
         auto encoded = [](const std::uint8_t* types, std::size_t n)
         {
            std::vector<std::uint8_t> out;
            for (std::size_t k = 0; k < n; ++k)
               out.push_back(static_cast<std::uint8_t>(0x7f - types[k]));
            return out;
         };
         psibase::checkNativeHostFunction("vm-reference", {import.name, import.name_len},
                                          encoded(import.params, import.params_len),
                                          encoded(import.results, import.results_len));
      };
#define PSIBASE_HOST_FUNCTION(name)                                          \
   check(wt::detail::make_import<Double, &Double::name>(&Double::name, "env", #name)); \
   ++count;                                                                  \
   rt.add<&Double::name>("env", #name);
      PSIBASE_ALL_HOST_FUNCTIONS(PSIBASE_HOST_FUNCTION)
#undef PSIBASE_HOST_FUNCTION
      psibase::checkNativeHostFunctionCount("vm-reference", count);
      rt.link();
   }

   std::optional<wt::module> module;
   try
   {
      module = rt.compile_metered(wasm, costs);
   }
   catch (const std::exception& e)
   {
      std::cout << "compile error\t" << oneLine(e.what()) << "\n";
      return 0;
   }
   std::cout << "compile ok\n";

   // REPLICA of ExecutionContextWasmtime.cpp:638-641.
   wt::instance_limits limits{
       .max_memory_bytes   = std::uint64_t(options.max_pages) * 65536,
       .max_table_elements = options.max_table_elements,
   };

   Double                               host;
   std::optional<wt::instance<Double>> instance;
   try
   {
      instance.emplace(rt, *module, host, limits);
   }
   catch (...)
   {
      std::cout << "instantiate " << failure(false) << "\n";
      return 0;
   }
   auto& inst = *instance;
   host.self  = &inst;
   host.peerFactory = [&] { return std::make_unique<Double::Peer>(rt, *module, limits); };
   // The entry points are a property of the module; the wrapper answers for
   // an instance, so they are printed once there is one.
   std::cout << "entries start=" << inst.has_entry(wt::entry_point::start)
             << " called=" << inst.has_entry(wt::entry_point::called)
             << " serve=" << inst.has_entry(wt::entry_point::serve)
             << " processTransaction=" << inst.has_entry(wt::entry_point::process_transaction)
             << "\n";
   std::cout << "instantiate ok\n";

   auto              interrupter = inst.make_interrupter();
   std::atomic<bool> timedOut{false};
   std::uint32_t     stack = options.max_stack_bytes;
   std::optional<std::uint64_t> interruptAfter;
   bool              initialized = false;
   for (const auto& step : steps)
   {
      auto        at       = step.find_first_of("=:");
      std::string kind     = step.substr(0, at);
      std::string argument = at == step.npos ? "" : step.substr(at + 1);
      if (kind == "stack")
      {
         stack = static_cast<std::uint32_t>(parseInt(argument));
         continue;
      }
      if (kind == "action")
      {
         host.action.clear();
         for (std::size_t k = 0; k + 1 < argument.size(); k += 2)
            host.action.push_back(
                static_cast<char>(std::stoul(argument.substr(k, 2), nullptr, 16)));
         continue;
      }
      if (kind == "interrupt")
      {
         interruptAfter = static_cast<std::uint64_t>(parseInt(argument));
         continue;
      }
      if (kind == "memory")
      {
         auto memory = inst.memory();
         std::cout << "memory bytes=" << memory.size() << " fnv=" << fnv(memory) << "\n";
         continue;
      }
      if (kind == "state")
      {
         std::cout << "state console=" << hex(host.console) << " retval=" << hex(host.retval)
                   << " calls=" << host.calls << "\n";
         continue;
      }
      if (kind == "clear")
      {
         host.console.clear();
         continue;
      }
      if (kind == "remaining")
      {
         std::cout << "remaining " << inst.stack_remaining() << "\n";
         continue;
      }
      if (kind == "init-budget")
      {
         // The smallest budget with which a new instance initializes, by
         // bisection; every probe is an instance of its own. Returns the
         // failure, empty if there was none.
         auto probe = [&](std::uint32_t budget) -> std::string
         {
            try
            {
               Double               freshHost;
               wt::instance<Double> fresh(rt, *module, freshHost, limits);
               freshHost.self = &fresh;
               init(fresh, budget, 1);
               return "";
            }
            catch (...)
            {
               return failure(false);
            }
         };
         auto top = probe(options.max_stack_bytes);
         if (!top.empty())
         {
            std::cout << "init-budget fails " << top << "\n";
            continue;
         }
         std::uint32_t low = 0, high = options.max_stack_bytes;
         std::string   other;
         while (low < high)
         {
            const std::uint32_t middle  = low + (high - low) / 2;
            const auto          outcome = probe(middle);
            if (outcome.empty())
               high = middle;
            else
            {
               if (!outcome.starts_with("trap:stack_overflow"))
                  other = outcome;
               low = middle + 1;
            }
         }
         if (other.empty())
            std::cout << "init-budget " << low << "\n";
         else
            std::cout << "init-budget " << low << " " << other << "\n";
         continue;
      }
      if (kind != "enter" && kind != "exec" && kind != "call")
         throw std::invalid_argument("unknown step " + step);

      if (!initialized)
      {
         try
         {
            init(inst, stack, 1);
            initialized = true;
         }
         catch (...)
         {
            std::cout << "init " << failure(timedOut) << "\n";
            break;
         }
      }

      std::optional<std::thread> timer;
      if (interruptAfter)
      {
         timer.emplace(
             [&, ms = *interruptAfter]
             {
                std::this_thread::sleep_for(std::chrono::milliseconds(ms));
                // ExecutionContextImpl::asyncTimeout (:908-914).
                timedOut = true;
                interrupter.fire();
             });
         interruptAfter.reset();
      }
      auto                     parts = split(argument, ':');
      std::vector<std::string> results;
      std::string              failed;
      try
      {
         run(inst, stack,
             [&]
             {
                if (kind == "enter")
                {
                   auto number = [&](std::size_t n) -> std::uint64_t
                   {
                      if (n >= parts.size())
                         return 0;
                      try
                      {
                         return static_cast<std::uint64_t>(parseInt(parts[n]));
                      }
                      catch (...)
                      {
                         return 0;
                      }
                   };
                   auto entry = parts[0] == "start"    ? wt::entry_point::start
                                : parts[0] == "called" ? wt::entry_point::called
                                : parts[0] == "serve"  ? wt::entry_point::serve
                                                       : wt::entry_point::process_transaction;
                   inst.enter(entry, number(1), number(2));
                }
                else if (kind == "exec")
                   inst.call<void>(parts[0]);
                else
                {
                   // NAME, or NAME:ARG,ARG... where each ARG has a colon.
                   auto        colon = argument.find(':');
                   std::string name  = argument.substr(0, colon);
                   std::vector<Value> values;
                   if (colon != argument.npos && colon + 1 < argument.size())
                      for (const auto& text : split(argument.substr(colon + 1), ','))
                         values.push_back(parseValue(text));
                   results = callDynamic(inst, name, values);
                }
             });
      }
      catch (...)
      {
         // Whether the context had been told to stop when the call failed,
         // not later: the timer is joined afterwards.
         failed = failure(timedOut);
      }
      if (timer)
         timer->join();
      if (failed.empty())
      {
         std::cout << step << " -> ok";
         for (const auto& value : results)
            std::cout << " " << value;
         std::cout << "\n";
      }
      else
         std::cout << step << " -> " << failed << "\n";
      // An interrupted instance must not be used again.
      if (timedOut)
         break;
   }
   std::cout << "state console=" << hex(host.console) << " retval=" << hex(host.retval)
             << " calls=" << host.calls << "\n";
   std::cout.flush();
   // Destruction order: the peer's instance before the runtime.
   host.peer.reset();
   return 0;
}
catch (const std::exception& e)
{
   std::cerr << "vm-reference: " << e.what() << "\n";
   return 2;
}
