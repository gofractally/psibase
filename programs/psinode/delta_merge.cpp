// psibase-delta-merge: the delta sets of a chain, from a directory of its
// block deltas alone (doc/consensus/state-deltas.md, sections 10 to 12).
// For comparing two nodes on the same files: the lines it prints and the
// files it writes are a function of the block deltas and the three
// parameters. The Rust node's tool, psinode-rs-delta-merge, prints the
// same lines and writes the same files from the same directory.
//
//   psibase-delta-merge DIR [--fan-out F] [--lowest-level L] [--rate R]
//       [--out DIR]
//
// DIR holds one file for each block's delta, from block 2 on with no
// block missing; a file is a block delta if its name ends in `.delta`,
// and its block is read from its bytes. For each checkpoint the files
// reach, in order, one line on standard output:
//
//   checkpoint <block> set <set id> : <first>-<last> <delta id> <size> ...
//
// with the block and the sizes in decimal, the ids in lower-case hex,
// `<first>-<last>` the entry's name in the set (`%08x-%08x`), the entries
// in the order of their ranges. The merged deltas are written to `--out`
// (default: a directory of this process under the system's temporary
// directory) as `<delta id>.delta`, the directory block of each set as
// `<block, 8 hex digits>.set`, and the schedule at each checkpoint as
// `<block, 8 hex digits>.state`. Nothing in DIR is written.
//
// Defaults: 16, 2 and 100,000,000 (the rate is provisional).
//
//   psibase-delta-merge --check DELTAS
//
// DELTAS is a node's directory of deltas (`state-deltas` in its
// database). Every file the sets it keeps name is read and held to its
// name (state_delta::prune::check). One line a set,
//
//   set <block> <set id> <deltas> <bytes>
//
// then `unnamed <n>`: the merged deltas no kept set and not the merge
// state names (a node that removes replaced files has none for long).
// Status 1 with the reason if a file is missing or is not what its name
// says. The Rust node's tool prints the same lines for the same
// directory.
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaPrune.hpp>

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <iterator>
#include <map>
#include <string>

#include <unistd.h>

using namespace psibase;
using namespace psibase::state_delta;

namespace
{
   Bytes readFile(const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      if (!in)
         throw std::runtime_error(path.string() + ": cannot be read");
      return Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }

   std::uint64_t number(const std::string& name, const std::string& text)
   {
      std::size_t   used  = 0;
      std::uint64_t value = 0;
      try
      {
         value = std::stoull(text, &used);
      }
      catch (std::exception&)
      {
         used = 0;
      }
      if (text.empty() || used != text.size() || text[0] == '-')
         throw std::runtime_error(name + ": a number is missing");
      return value;
   }
}  // namespace

int main(int argc, char** argv)
{
   try
   {
      std::filesystem::path directory, out;
      Parameters            params;
      for (int i = 1; i < argc; ++i)
      {
         std::string arg  = argv[i];
         auto        next = [&](const char* what) -> std::string
         {
            if (i + 1 >= argc)
               throw std::runtime_error(arg + ": " + what + " is missing");
            return argv[++i];
         };
         if (arg == "--out")
            out = next("a directory");
         else if (arg == "--fan-out")
            params.fanOut = static_cast<std::uint32_t>(number(arg, next("a number")));
         else if (arg == "--lowest-level")
            params.lowestLevel = static_cast<std::uint32_t>(number(arg, next("a number")));
         else if (arg == "--rate")
            params.rate = number(arg, next("a number"));
         else if (arg == "--check")
         {
            const auto [sets, unnamed] = prune::check(next("a directory"));
            for (const auto& set : sets)
               std::cout << "set " << set.checkpoint << " " << hexOf(set.id) << " " << set.deltas
                         << " " << set.bytes << "\n";
            std::cout << "unnamed " << unnamed.size() << "\n";
            return 0;
         }
         else if (arg.starts_with("--"))
            throw std::runtime_error(arg + ": not an option");
         else
            directory = arg;
      }
      if (directory.empty())
      {
         std::cerr << "usage: psibase-delta-merge DIR [--fan-out F] [--lowest-level L] "
                      "[--rate R] [--out DIR]\n"
                      "       psibase-delta-merge --check DELTAS\n";
         return 1;
      }
      if (out.empty())
         out = std::filesystem::temp_directory_path() /
               ("psibase-delta-merge-" + std::to_string(::getpid()));
      params.check();

      // The block deltas, by the block their bytes say
      std::map<std::uint32_t, std::filesystem::path> blocks;
      for (const auto& entry : std::filesystem::directory_iterator{directory})
      {
         const auto& path = entry.path();
         if (path.extension() != ".delta")
            continue;
         const auto    delta = readFile(path);
         std::uint32_t first = 0, last = 0;
         try
         {
            Reader reader{delta};
            first = reader.first();
            last  = reader.last();
         }
         catch (std::exception& e)
         {
            throw std::runtime_error(path.string() + ": " + e.what());
         }
         if (first != last)
            throw std::runtime_error(path.string() + ": not the delta of one block");
         if (!blocks.emplace(first, path).second)
            throw std::runtime_error(path.string() + ": a second delta of block " +
                                     std::to_string(first));
      }
      if (blocks.empty())
         throw std::runtime_error("no block delta");
      const auto last = blocks.rbegin()->first;
      for (std::uint64_t number = firstBlock; number <= last; ++number)
         if (!blocks.contains(static_cast<std::uint32_t>(number)))
            throw std::runtime_error("no delta of block " + std::to_string(number));

      Merger merger{params, out, out};
      for (;;)
      {
         const auto next = merger.schedule.nextCheckpoint();
         if (next > last)
            break;
         const auto checkpoint = static_cast<std::uint32_t>(next);
         SetAt      set;
         try
         {
            set = merger.checkpoint(checkpoint,
                                    [&](std::uint32_t number) { return readFile(blocks.at(number)); });
         }
         catch (std::exception& e)
         {
            throw std::runtime_error("checkpoint " + std::to_string(checkpoint) + ": " + e.what());
         }
         std::cout << set.line() << '\n';
      }
      return 0;
   }
   catch (const std::exception& e)
   {
      std::cerr << e.what() << '\n';
      return 1;
   }
}
