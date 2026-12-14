// The C++ side of the differential test of psizam's admission (rust/node/psizam): the node's own
// admission, called exactly as the node calls it, one verdict per module.
//
//   admission-reference [--mode module|service|local] [--vm-version N]
//                       [--set <member>=<value>]... [--ceiling] <file.wasm>...
//   admission-reference ... --stream
//
// Modes (PsizamPolicy.hpp):
//   service  psibase::admitNativeWasm(code, options, vmVersion, false): the
//            chain's rule for service code, what a transaction that sets code
//            is checked with. The default.
//   local    the same with allowLocal = true (node-local services).
//   module   psibase::admitNativeModule(code, options, vmVersion): admission
//            without the rules for a service (imports, entry points). What
//            the test VmAdmissionCorpus runs.
//
// --set gives a member of VMOptions a value other than its default; --ceiling
// starts from vmOptionsAtCeiling() instead of the defaults. --costs prints,
// after the line of a module that is admitted, " costs: c0 c1 ..." (the stack
// byte cost of each function the module defines, which is what the node
// passes to wasmtime's metered compile) and " pairs: p0 p1 ..." in full.
//
// One line per module:
//   accept functions=<n> costs=<fnv1a-64 of the costs, hex> pairs=<fnv1a-64 of what
//          max_branch_local_pairs limits, per function> start=<i|-> called=<i|->
//          serve=<i|-> processTransaction=<i|->      (entry points: service modes only)
//   refuse <the exception's message, newlines replaced>
// With file arguments the line ends with a tab and the file name.
//
// --stream reads modules from standard input instead, so that a few hundred
// thousand can be judged by one process: each is a record
//   u32 little-endian  number of settings
//   for each setting:  u32 member index (order of vmOptionCeilings), u32 value
//   u32 little-endian  length, then the bytes
// and its line is flushed before the next record is read. Settings apply to
// that record only, on top of the command line's.
//
// --members prints the members of VMOptions in index order with default and
// ceiling, which is how the Rust crate's table is checked against the C++
// one.

#include <psibase/PsizamPolicy.hpp>
#include <psibase/NativeHostFunctions.hpp>
#include <psizam/exceptions.hpp>

#include <cstdint>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <iterator>
#include <string>
#include <string_view>
#include <vector>

namespace
{
   enum class Mode
   {
      service,
      local,
      module
   };

   std::string oneLine(std::string text)
   {
      for (auto& c : text)
         if (c == '\n' || c == '\r' || c == '\t')
            c = ' ';
      return text;
   }

   // FNV-1a over the values' little-endian bytes.
   template <typename T>
   std::string fnv(const std::vector<T>& values)
   {
      std::uint64_t h = 0xcbf29ce484222325ull;
      for (auto value : values)
         for (unsigned i = 0; i < sizeof(T); ++i)
         {
            h ^= (value >> (8 * i)) & 0xff;
            h *= 0x100000001b3ull;
         }
      char text[32];
      std::snprintf(text, sizeof(text), "%016llx", (unsigned long long)h);
      return text;
   }

   std::string entry(const std::optional<std::uint32_t>& index)
   {
      return index ? std::to_string(*index) : "-";
   }

   // With `list`, the accept line goes on with every function's stack cost
   // and measure in full, not only their hashes.
   std::string judge(std::span<const std::uint8_t> code,
                     const psibase::VMOptions&     options,
                     Mode                          mode,
                     std::uint8_t                  vmVersion,
                     bool                          list = false)
   {
      try
      {
         std::vector<std::uint32_t> costs;
         std::string                entries;
         if (mode == Mode::module)
            costs = psibase::admitNativeModule(code, options, vmVersion);
         else
         {
            auto admitted = psibase::admitNativeWasm(
                code, options, vmVersion,
                mode == Mode::local ? psibase::AdmissionScope::local : psibase::AdmissionScope::chain);
            costs         = std::move(admitted.costs);
            entries       = " start=" + entry(admitted.entryPoints.start) +
                            " called=" + entry(admitted.entryPoints.called) +
                            " serve=" + entry(admitted.entryPoints.serve) +
                            " processTransaction=" + entry(admitted.entryPoints.processTransaction);
         }
         // What max_branch_local_pairs limits, for each function. Admission
         // computes it and keeps only whether it is within the limits; this
         // is the same computation with the two limits not applied.
         auto pairs = psibase::nativeBranchLocalPairs(code, options, vmVersion);
         std::string full;
         if (list)
         {
            full = " costs:";
            for (auto cost : costs)
               full += " " + std::to_string(cost);
            full += " pairs:";
            for (auto measure : pairs.functions)
               full += " " + std::to_string(measure);
         }
         return "accept functions=" + std::to_string(costs.size()) + " costs=" + fnv(costs) +
                " pairs=" + fnv(pairs.functions) + entries + full;
      }
      catch (const psizam::exception& e)
      {
         // Not reached through the public functions (admit() rethrows these
         // as std::runtime_error); kept so that nothing escapes.
         return "refuse " + oneLine(std::string(e.what()) + ": " + e.detail());
      }
      catch (const std::exception& e)
      {
         return "refuse " + oneLine(e.what());
      }
   }

   bool readExact(std::istream& in, void* data, std::size_t size)
   {
      in.read(static_cast<char*>(data), std::streamsize(size));
      return std::size_t(in.gcount()) == size;
   }
   bool readU32(std::istream& in, std::uint32_t& value)
   {
      unsigned char b[4];
      if (!readExact(in, b, 4))
         return false;
      value = std::uint32_t(b[0]) | std::uint32_t(b[1]) << 8 | std::uint32_t(b[2]) << 16 |
              std::uint32_t(b[3]) << 24;
      return true;
   }
}  // namespace

int main(int argc, char** argv)
{
   Mode               mode      = Mode::service;
   std::uint8_t       vmVersion = 0;
   bool               stream    = false;
   bool               list      = false;
   psibase::VMOptions options;
   std::vector<std::string> files;
   for (int i = 1; i < argc; ++i)
   {
      const std::string_view arg = argv[i];
      if (arg == "--mode" && i + 1 < argc)
      {
         const std::string_view value = argv[++i];
         if (value == "service")
            mode = Mode::service;
         else if (value == "local")
            mode = Mode::local;
         else if (value == "module")
            mode = Mode::module;
         else
         {
            std::cerr << "--mode " << value << ": not service, local or module\n";
            return 2;
         }
      }
      else if (arg == "--vm-version" && i + 1 < argc)
         vmVersion = std::uint8_t(std::stoul(argv[++i]));
      else if (arg == "--ceiling")
         options = psibase::vmOptionsAtCeiling();
      else if (arg == "--stream")
         stream = true;
      else if (arg == "--costs")
         list = true;
      else if (arg == "--members")
      {
         for (const auto& entry : psibase::vmOptionCeilings)
            std::cout << entry.name << " " << psibase::VMOptions{}.*entry.member << " "
                      << entry.ceiling << "\n";
         return 0;
      }
      else if (arg == "--host-functions")
      {
         const auto print = [](const char* list, const psibase::NativeHostFunction& f)
         {
            std::cout << list << " " << f.module << " " << f.name << " (";
            for (auto type : f.params)
               std::printf("%02x", type);
            std::cout << ")->(";
            for (auto type : f.results)
               std::printf("%02x", type);
            std::cout << ")\n";
            std::cout.flush();
         };
         std::cout.flush();
         for (const auto& f : psibase::nativeHostFunctions())
            print("consensus", f);
         for (const auto& f : psibase::localHostFunctions())
            print("local", f);
         return 0;
      }
      else if (arg == "--set" && i + 1 < argc)
      {
         const std::string_view setting = argv[++i];
         const auto             equals  = setting.find('=');
         bool                   found   = false;
         for (const auto& entry : psibase::vmOptionCeilings)
            if (equals != setting.npos && entry.name == setting.substr(0, equals))
            {
               options.*entry.member = std::uint32_t(std::stoul(std::string(setting.substr(equals + 1))));
               found                 = true;
            }
         if (!found)
         {
            std::cerr << "--set " << setting << ": not <member of VMOptions>=<value>\n";
            return 2;
         }
      }
      else if (arg.starts_with("--"))
      {
         std::cerr << "unknown option " << arg << "\n";
         return 2;
      }
      else
         files.emplace_back(arg);
   }

   if (stream)
   {
      std::ios::sync_with_stdio(false);
      std::vector<std::uint8_t> code;
      for (;;)
      {
         std::uint32_t settings = 0;
         if (!readU32(std::cin, settings))
            break;
         auto local = options;
         for (std::uint32_t i = 0; i < settings; ++i)
         {
            std::uint32_t member = 0, value = 0;
            if (!readU32(std::cin, member) || !readU32(std::cin, value) ||
                member >= psibase::vmOptionCeilings.size())
            {
               std::cerr << "bad setting in stream\n";
               return 2;
            }
            local.*psibase::vmOptionCeilings[member].member = value;
         }
         std::uint32_t size = 0;
         if (!readU32(std::cin, size))
         {
            std::cerr << "truncated stream\n";
            return 2;
         }
         code.resize(size);
         if (size && !readExact(std::cin, code.data(), size))
         {
            std::cerr << "truncated stream\n";
            return 2;
         }
         std::cout << judge(code, local, mode, vmVersion) << "\n";
         std::cout.flush();
      }
      return 0;
   }

   for (const auto& file : files)
   {
      std::ifstream in(file, std::ios::binary);
      if (!in)
      {
         std::cerr << "cannot read " << file << "\n";
         return 2;
      }
      std::vector<std::uint8_t> code((std::istreambuf_iterator<char>(in)), {});
      std::cout << judge(code, options, mode, vmVersion, list) << "\t" << file << "\n";
   }
   return 0;
}
