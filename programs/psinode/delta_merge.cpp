// psibase-delta-merge: the merges and delta sets of a chain's state deltas,
// from a directory of block-delta files (the book, psibase/state-deltas.md,
// "Merging"). The Rust node's tool of the same name prints the same lines
// from the same files: that is the check that both merge alike.
//
//   psibase-delta-merge <dir> [--out <dir>] [--fan-out F] [--lowest-level L] [--rate R]
//
// <dir>/blocks.txt has a line a block, in block order from block 2:
//   <number> <delta id hex> <size>
// and the block's delta is the file of <dir> named <block id hex>.delta,
// found by the block's number (the first 8 hex digits of a block id).
// A line is printed at
// every checkpoint:
//   checkpoint <block> set <set id hex> : <first>-<last> <delta id hex> <size> ...
// Merged deltas are written to the output directory (default <dir>/merged)
// as <delta id hex>.delta.
#include <psibase/stateDelta.hpp>

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <iterator>
#include <map>
#include <sstream>
#include <string>

using namespace psibase;
using namespace psibase::state_delta;

namespace
{
   std::string hex(std::span<const unsigned char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (auto b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   }

   Bytes readFile(const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      if (!in)
         throw std::runtime_error("cannot read " + path.string());
      return Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }
}  // namespace

int main(int argc, char** argv)
{
   try
   {
      std::filesystem::path dir, out;
      Parameters            parameters;
      for (int i = 1; i < argc; ++i)
      {
         std::string arg  = argv[i];
         auto        next = [&]() -> std::string
         {
            if (i + 1 >= argc)
               throw std::runtime_error(arg + " needs a value");
            return argv[++i];
         };
         if (arg == "--out")
            out = next();
         else if (arg == "--fan-out")
            parameters.fanOut = std::stoul(next());
         else if (arg == "--lowest-level")
            parameters.lowestLevel = std::stoul(next());
         else if (arg == "--rate")
            parameters.rate = std::stoull(next());
         else if (dir.empty() && !arg.starts_with("--"))
            dir = arg;
         else
            throw std::runtime_error("unknown argument " + arg);
      }
      if (dir.empty())
      {
         std::cerr << "usage: psibase-delta-merge <dir> [--out <dir>] [--fan-out F] "
                      "[--lowest-level L] [--rate R]\n";
         return 2;
      }
      if (out.empty())
         out = dir / "merged";
      std::filesystem::create_directories(out);

      std::map<Checksum256, std::filesystem::path> files;
      Schedule schedule{parameters,
                        [&](const Checksum256& id) { return readFile(files.at(id)); },
                        [&](const Checksum256& id, const Bytes& delta)
                        {
                           auto path = out / (hex(id) + ".delta");
                           std::ofstream file{path, std::ios::binary | std::ios::trunc};
                           file.write(reinterpret_cast<const char*>(delta.data()), delta.size());
                           if (!file)
                              throw std::runtime_error("cannot write " + path.string());
                           files[id] = path;
                        }};

      std::map<std::uint32_t, std::filesystem::path> byNumber;
      for (const auto& entry : std::filesystem::directory_iterator{dir})
      {
         auto name = entry.path().filename().string();
         if (entry.is_regular_file() && name.ends_with(".delta") && name.size() == 64 + 6)
            byNumber[static_cast<std::uint32_t>(std::stoul(name.substr(0, 8), nullptr, 16))] =
                entry.path();
      }
      std::ifstream list{dir / "blocks.txt"};
      if (!list)
         throw std::runtime_error("cannot read " + (dir / "blocks.txt").string());
      std::string line;
      while (std::getline(list, line))
      {
         if (line.empty())
            continue;
         std::istringstream in{line};
         std::uint32_t      number;
         std::string        name;
         std::uint64_t      size;
         if (!(in >> number >> name >> size))
            throw std::runtime_error("blocks.txt: not `<number> <name> <size>`: " + line);
         if (!byNumber.contains(number))
            throw std::runtime_error("no delta file for block " + std::to_string(number));
         auto path  = byNumber[number];
         auto delta = readFile(path);
         if (delta.size() != size)
            throw std::runtime_error(path.string() + " is " + std::to_string(delta.size()) +
                                     " bytes, blocks.txt says " + std::to_string(size));
         Reader reader{delta};
         if (reader.first() != number || reader.last() != number)
            throw std::runtime_error(path.string() + " is not the delta of block " +
                                     std::to_string(number));
         auto id          = fileId(delta);
         if (hex(id.ref.id) != name)
            throw std::runtime_error(path.string() + " has the id " + hex(id.ref.id) +
                                     ", blocks.txt says " + name);
         files[id.ref.id] = path;
         if (auto set = schedule.block(number, id))
         {
            std::cout << "checkpoint " << number << " set " << hex(setId(*set)) << " :";
            for (const auto& entry : *set)
               std::cout << ' ' << entryName(entry.first, entry.last) << ' '
                         << hex(entry.file.ref.id) << ' ' << entry.file.ref.size;
            std::cout << '\n';
         }
      }
      return 0;
   }
   catch (const std::exception& e)
   {
      std::cerr << "psibase-delta-merge: " << e.what() << '\n';
      return 1;
   }
}
