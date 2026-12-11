// Removing the delta files an attested set has replaced
// (doc/consensus/delta-set-attestation.md, section 11): the rules, the
// leases, and passes over the files of a node. The twins of the tests in
// rust/node/psinode-native/src/state_delta_prune.rs, case for case.

#include <psibase/stateDeltaMerger.hpp>
#include <psibase/stateDeltaPrune.hpp>

#include <catch2/catch_all.hpp>

#include <unistd.h>
#include <algorithm>
#include <filesystem>
#include <fstream>
#include <map>
#include <set>
#include <string>
#include <vector>

using namespace psibase;
using namespace psibase::state_delta;
using namespace psibase::state_delta::prune;

namespace
{
   using Result = std::optional<Keep>;
   const Result goes;

   Checksum256 id(std::uint8_t n)
   {
      return sha256(&n, 1);
   }

   std::set<Checksum256> names(std::initializer_list<std::uint8_t> ids)
   {
      std::set<Checksum256> result;
      for (auto n : ids)
         result.insert(id(n));
      return result;
   }

   // Sets at 7, 11 and 15; 15 is attested. `id(1)` is named by 7 alone,
   // `id(2)` by 7 and 11, `id(3)` by all, `id(4)` by 15 and by a newer set
   // at 19.
   struct Case
   {
      std::optional<std::uint32_t>                   attested  = 15;
      std::map<std::uint32_t, std::set<Checksum256>> schedules = {{7, names({1, 2, 3})},
                                                                  {11, names({2, 3})},
                                                                  {15, names({3, 4})},
                                                                  {19, names({4, 5})}};
      std::set<Checksum256>                          current   = names({5, 6});
      std::vector<Lease>                             leases;
      bool                                           passed = true;

      prune::View view() const
      {
         return prune::View{attested, &schedules, &current, leases,
                            [passed = passed](std::uint32_t) { return passed; }};
      }
      Result set(std::uint32_t checkpoint) const { return oldSet(checkpoint, view()); }
      Result merged(std::uint8_t n) const { return mergedDelta(id(n), view()); }
      Result block(std::uint32_t number) const { return prune::blockDelta(number, view()); }
   };

   void write(const std::filesystem::path& path, const std::string& bytes)
   {
      std::ofstream out{path, std::ios::binary | std::ios::trunc};
      out.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
      out.close();
      REQUIRE(out.good());
   }

   // The files of a node: sets at 7, 11, 15 and 19 as in Case, the deltas
   // they name, the deltas of blocks 5 to 20, and what a merge left.
   struct Files
   {
      std::filesystem::path deltas;

      explicit Files(const std::string& name)
      {
         deltas = std::filesystem::temp_directory_path() /
                  ("psibase-prune-" + name + "-" + std::to_string(::getpid()));
         std::filesystem::remove_all(deltas);
         const auto merged = mergedDirectory(deltas);
         const auto sets   = setsDirectory(deltas);
         std::filesystem::create_directories(merged);
         std::filesystem::create_directories(sets);
         for (std::uint8_t n = 1; n <= 6; ++n)
            write(fileOf(merged, id(n)), std::string(1000, static_cast<char>(n)));
         write(merged / "00000002-00000007.partial", "left");
         const std::vector<std::pair<std::uint32_t, std::vector<std::uint8_t>>> kept = {
             {7, {1, 2, 3}}, {11, {2, 3}}, {15, {3, 4}}, {19, {4, 5}}};
         for (const auto& [checkpoint, ids] : kept)
         {
            Schedule      schedule{Parameters{}};
            std::uint32_t first = 2;
            for (std::size_t index = 0; index < ids.size(); ++index)
            {
               const auto last = index + 1 == ids.size() ? checkpoint : first;
               schedule.entries.push_back(Standing{first, last, Rank::of(0),
                                                   fileIdOf(Ref{id(ids[index]), 1000}, 1000),
                                                   false});
               first = last + 1;
            }
            schedule.checkpoint = checkpoint;
            keepSchedule(sets, schedule);
            char set[16];
            std::snprintf(set, sizeof(set), "%08x.set", checkpoint);
            write(sets / set, "directory");
         }
         for (std::uint32_t number = 5; number <= 20; ++number)
            write(deltas / block(number, 0), std::string(100, '\0'));
      }
      ~Files()
      {
         std::error_code ec;
         std::filesystem::remove_all(deltas, ec);
      }
      Files(const Files&)            = delete;
      Files& operator=(const Files&) = delete;

      // The name of the delta of a block `number` (`fork`: of another
      // block of that number)
      static std::string block(std::uint32_t number, std::uint8_t fork)
      {
         char head[16], byte[4];
         std::snprintf(head, sizeof(head), "%08X", number);
         std::snprintf(byte, sizeof(byte), "%02X", fork);
         std::string name = head;
         for (int i = 0; i < 28; ++i)
            name += byte;
         return name + ".delta";
      }
      static Checksum256 blockId(std::uint32_t number, std::uint8_t fork)
      {
         Checksum256 result;
         result[0] = static_cast<std::uint8_t>(number >> 24);
         result[1] = static_cast<std::uint8_t>(number >> 16);
         result[2] = static_cast<std::uint8_t>(number >> 8);
         result[3] = static_cast<std::uint8_t>(number);
         for (std::size_t i = 4; i < result.size(); ++i)
            result[i] = fork;
         return result;
      }
      Checksum256 attestedId(std::uint32_t checkpoint) const
      {
         return keptSchedules(setsDirectory(deltas)).at(checkpoint).id;
      }
      bool pass(Pruner& pruner, std::optional<std::pair<std::uint32_t, Checksum256>> chain) const
      {
         pruner.forget();
         return pruner.pass(chain, names({5, 6}), {}, 20,
                            [](std::uint32_t n) { return std::optional{blockId(n, 0)}; });
      }
      // What is there: the sets, the merged deltas (by their number), the
      // blocks, the rest
      std::string there() const
      {
         auto list = [](const std::filesystem::path& directory, std::string_view suffix)
         {
            std::vector<std::string> found;
            for (const auto& file : std::filesystem::directory_iterator{directory})
            {
               auto name = file.path().filename().string();
               if (name.ends_with(suffix))
                  found.push_back(std::move(name));
            }
            std::ranges::sort(found);
            return found;
         };
         auto number = [](const std::string& name)
         { return std::to_string(std::stoul(name.substr(0, 8), nullptr, 16)); };
         auto numbers = [&](const std::vector<std::string>& found)
         {
            std::string text;
            for (const auto& name : found)
               text += (text.empty() ? "" : ",") + number(name);
            return text;
         };
         const auto  sets   = setsDirectory(deltas);
         const auto  merged = mergedDirectory(deltas);
         std::string mergedThere;
         for (std::uint8_t n = 1; n <= 9; ++n)
            if (std::filesystem::exists(fileOf(merged, id(n))))
               mergedThere += (mergedThere.empty() ? "" : ",") + std::to_string(n);
         const auto  blocks = list(deltas, ".delta");
         std::string blocksThere =
             blocks.empty() ? "none"
                            : number(blocks.front()) + ".." + number(blocks.back()) + " (" +
                                  std::to_string(blocks.size()) + ")";
         return "schedules " + numbers(list(sets, ".state")) + "; sets " +
                numbers(list(sets, ".set")) + "; merged " + mergedThere + "; partial " +
                std::to_string(list(merged, ".partial").size()) + "; blocks " + blocksThere;
      }
   };

   const std::string all =
       "schedules 7,11,15,19; sets 7,11,15,19; merged 1,2,3,4,5,6; partial 1; blocks 5..20 (16)";
   const std::string pruned =
       "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 15..20 (6)";
}  // namespace

// Every condition holds: the older sets, what they alone name and the
// blocks below them go; nothing else does.
TEST_CASE("delta prune: what goes when every condition holds", "[state-delta][prune]")
{
   Case c;
   CHECK(c.set(7) == goes);
   CHECK(c.set(11) == goes);
   // the attested set
   CHECK(c.set(15) == Result{Keep::named});
   // a newer set, not attested yet
   CHECK(c.set(19) == Result{Keep::named});
   // A merged delta goes when no kept schedule names it: with the older
   // sets still kept it waits for them.
   CHECK(c.merged(1) == Result{Keep::grace});
   Case after;
   after.schedules.erase(7);
   after.schedules.erase(11);
   CHECK(after.merged(1) == goes);
   CHECK(after.merged(2) == goes);
   // of the attested set
   CHECK(after.merged(3) == Result{Keep::named});
   CHECK(after.merged(4) == Result{Keep::named});
   // of a newer set
   CHECK(after.merged(5) == Result{Keep::named});
   // the merge thread's
   CHECK(after.merged(6) == Result{Keep::named});
   // named by nothing
   CHECK(after.merged(9) == goes);
   // Blocks: below the attested checkpoint and every kept set.
   CHECK(after.block(14) == goes);
   // the attested set's last block
   CHECK(after.block(15) == Result{Keep::tail});
   // the head's
   CHECK(after.block(40) == Result{Keep::tail});
   CHECK(c.block(6) == goes);
   // the tail of an older set that is kept
   CHECK(c.block(7) == Result{Keep::grace});
}

// (i) alone: nothing is attested.
TEST_CASE("delta prune: with no attested set nothing goes", "[state-delta][prune]")
{
   Case c;
   c.attested.reset();
   c.schedules.erase(7);
   c.schedules.erase(11);
   CHECK(c.set(7) == Result{Keep::noAttestedSet});
   CHECK(c.merged(1) == Result{Keep::noAttestedSet});
   CHECK(c.merged(9) == Result{Keep::noAttestedSet});
   CHECK(c.block(3) == Result{Keep::noAttestedSet});
}

// (i) alone, the other way: the set that is attested is an older one;
// what a newer, unattested set replaced stays.
TEST_CASE("delta prune: what only an unattested set replaced stays", "[state-delta][prune]")
{
   Case c;
   c.attested = 11;
   CHECK(c.set(11) == Result{Keep::named});
   CHECK(c.set(7) == goes);
   c.schedules.erase(7);
   // id(2) is of the attested set at 11, though the set at 15 has replaced it.
   CHECK(c.merged(2) == Result{Keep::named});
   CHECK(c.block(12) == Result{Keep::tail});
   CHECK(c.block(10) == goes);
}

// (ii) alone: the grace time has not passed.
TEST_CASE("delta prune: within the grace time nothing goes", "[state-delta][prune]")
{
   Case c;
   c.passed = false;
   CHECK(c.set(7) == Result{Keep::grace});
   CHECK(c.set(11) == Result{Keep::grace});
   CHECK(c.merged(1) == Result{Keep::grace});
   CHECK(c.merged(2) == Result{Keep::grace});
   CHECK(c.block(8) == Result{Keep::grace});
   // the book's example: about 11 hours
   CHECK(grace(75'000'000'000, defaultRate) == std::chrono::seconds(40'000));
   CHECK(grace(1 << 30, 0) == std::chrono::steady_clock::duration::zero());
}

// (iii) alone: a stream is giving the set at 7 to a joiner.
TEST_CASE("delta prune: what a stream is giving stays", "[state-delta][prune]")
{
   Case c;
   c.leases = {Lease{7, 7}};
   CHECK(c.set(7) == Result{Keep::served});
   CHECK(c.set(11) == goes);
   CHECK(c.merged(1) == Result{Keep::served});
   // With the set at 11 gone, id(2) is still of the set being given.
   c.schedules.erase(11);
   CHECK(c.merged(2) == Result{Keep::served});
   // The blocks' deltas a stream is at: from its block on.
   Case tail;
   tail.schedules.erase(7);
   tail.schedules.erase(11);
   tail.leases = {Lease{std::nullopt, 9}};
   CHECK(tail.block(9) == Result{Keep::served});
   CHECK(tail.block(12) == Result{Keep::served});
   CHECK(tail.block(8) == goes);
}

// The registry: a lease is there until its guard goes.
TEST_CASE("delta prune: a lease is held until the stream ends", "[state-delta][prune]")
{
   const auto dir = std::filesystem::temp_directory_path() /
                    ("psibase-prune-lease-" + std::to_string(::getpid()));
   {
      auto guard = lease(dir, Lease{3, 3});
      REQUIRE(leasesOf(dir).size() == 1);
      guard.movedTo(Lease{std::nullopt, 4});
      REQUIRE(leasesOf(dir).size() == 1);
      CHECK(leasesOf(dir)[0] == Lease{std::nullopt, 4});
      // (a guard that is moved is the same lease)
      auto moved = std::move(guard);
      CHECK(leasesOf(dir).size() == 1);
   }
   CHECK(leasesOf(dir).empty());
   // What the node says is irreversible never goes back
   noteIrreversible(dir, 9);
   noteIrreversible(dir, 4);
   CHECK(irreversibleOf(dir) == 9);
}

// On the files: nothing goes with no attested set, nor when the attested
// id is not this node's; with it, exactly what the older sets alone named.
TEST_CASE("delta prune: a pass over the files", "[state-delta][prune]")
{
   Files  files{"pass"};
   Pruner pruner{files.deltas, 0};
   CHECK(!files.pass(pruner, std::nullopt));
   CHECK(files.there() == all);
   // the attested id is not this node's
   CHECK(!files.pass(pruner, std::pair{15u, id(99)}));
   CHECK(files.there() == all);
   // this node has no set at the attested checkpoint
   CHECK(!files.pass(pruner, std::pair{16u, id(99)}));
   CHECK(files.there() == all);
   auto held = heldOf(files.deltas);
   CHECK(held.standingBytes == 6000 + 1600);
   CHECK(held.waitingBytes == 0);
   CHECK(held.freedBytes == 0);
   CHECK(files.pass(pruner, std::pair{15u, files.attestedId(15)}));
   CHECK(files.there() == pruned);
   held = heldOf(files.deltas);
   CHECK(held.standingBytes == 4000 + 600);
   CHECK(held.waitingBytes == 0);
   CHECK(held.removedFiles == 4 + 2 + 1 + 10);
   // Again: nothing more.
   CHECK(!files.pass(pruner, std::pair{15u, files.attestedId(15)}));
   CHECK(files.there() == pruned);
   // As the admin read of the attested set has it (its member `files`)
   CHECK(heldText(files.deltas) == "{\"standingBytes\":4600,\"waitingBytes\":0,\"freedBytes\":" +
                                       std::to_string(held.freedBytes) +
                                       ",\"removedFiles\":17,\"slowestRate\":0}");
   CHECK(held.freedBytes > 0);
   // (a directory nothing has looked at)
   CHECK(heldText(files.deltas / "none") ==
         "{\"standingBytes\":0,\"waitingBytes\":0,\"freedBytes\":0,\"removedFiles\":0,"
         "\"slowestRate\":0}");
}

// The grace time on the files: within it everything stays and is counted
// as replaced and waiting.
TEST_CASE("delta prune: a pass within the grace time", "[state-delta][prune]")
{
   Files files{"grace"};
   // 2000 bytes at 1 bit a second: more than four hours.
   Pruner pruner{files.deltas, 1};
   // something waits
   CHECK(files.pass(pruner, std::pair{15u, files.attestedId(15)}));
   // (what a merge left, and the blocks below every kept set, go at once)
   CHECK(files.there() ==
         "schedules 7,11,15,19; sets 7,11,15,19; merged 1,2,3,4,5,6; partial 0; blocks 7..20 (14)");
   const auto held = heldOf(files.deltas);
   CHECK(held.standingBytes == 4000 + 600);
   CHECK(held.waitingBytes == 2000 + 800);
   // (the rate the grace time is counted with is said with them)
   CHECK(heldText(files.deltas) == "{\"standingBytes\":4600,\"waitingBytes\":2800,\"freedBytes\":" +
                                       std::to_string(held.freedBytes) + ",\"removedFiles\":" +
                                       std::to_string(held.removedFiles) + ",\"slowestRate\":1}");
}

// A stream on the files: the set it gives and what that set names stay
// until the stream ends.
TEST_CASE("delta prune: a pass while a stream gives an old set", "[state-delta][prune]")
{
   Files  files{"lease"};
   Pruner pruner{files.deltas, 0};
   {
      auto       stream = lease(files.deltas, Lease{7, 7});
      const auto chain  = std::pair{15u, files.attestedId(15)};
      files.pass(pruner, chain);
      CHECK(files.there() ==
            "schedules 7,15,19; sets 7,15,19; merged 1,2,3,4,5,6; partial 0; blocks 7..20 (14)");
      // The stream is past the set, at the blocks from 12 on.
      stream.movedTo(Lease{std::nullopt, 12});
      files.pass(pruner, chain);
      CHECK(files.there() ==
            "schedules 15,19; sets 15,19; merged 3,4,5,6; partial 0; blocks 12..20 (9)");
   }
   files.pass(pruner, std::pair{15u, files.attestedId(15)});
   CHECK(files.there() == pruned);
}

// A stop at any point of a removal: the node that starts again neither
// needs a file that went nor keeps one whose schedule went.
TEST_CASE("delta prune: a stop in the middle of a removal", "[state-delta][prune]")
{
   // What a full pass removes, in its order
   auto order = [](const Files& files)
   {
      const auto sets   = setsDirectory(files.deltas);
      const auto merged = mergedDirectory(files.deltas);
      std::vector<std::filesystem::path> order = {
          scheduleFile(sets, 7),
          sets / "00000007.set",
          scheduleFile(sets, 11),
          sets / "0000000b.set",
          merged / "00000002-00000007.partial",
          fileOf(merged, id(1)),
          fileOf(merged, id(2)),
      };
      for (std::uint32_t number = 5; number < 15; ++number)
         order.push_back(files.deltas / Files::block(number, 0));
      return order;
   };
   std::size_t count;
   {
      Files files{"stop-count"};
      count = order(files).size();
   }
   REQUIRE(count == 17);
   for (std::size_t stoppedAfter = 0; stoppedAfter <= count; ++stoppedAfter)
   {
      INFO("stopped after " << stoppedAfter);
      Files      files{"stop-" + std::to_string(stoppedAfter)};
      const auto paths = order(files);
      for (std::size_t i = 0; i < stoppedAfter; ++i)
         REQUIRE(std::filesystem::remove(paths[i]));
      // Every schedule that is kept has every file it names.
      const auto merged = mergedDirectory(files.deltas);
      for (const auto& [checkpoint, kept] : keptSchedules(setsDirectory(files.deltas)))
         for (const auto& name : kept.names)
         {
            INFO("the set at " << checkpoint);
            CHECK(std::filesystem::exists(fileOf(merged, name)));
         }
      // The node starts again: a pruner that knows nothing.
      Pruner pruner{files.deltas, 0};
      files.pass(pruner, std::pair{15u, files.attestedId(15)});
      CHECK(files.there() == pruned);
   }
}

// The delta of a block of an abandoned fork goes once the chain is
// irreversible past it; this chain's block of that number stays.
TEST_CASE("delta prune: the delta of an abandoned fork's block", "[state-delta][prune]")
{
   Files files{"fork"};
   write(files.deltas / Files::block(17, 0xAB), std::string(100, '\0'));
   write(files.deltas / Files::block(25, 0xAB), std::string(100, '\0'));
   Pruner pruner{files.deltas, 0};
   // With no attested set it stays, as everything does.
   files.pass(pruner, std::nullopt);
   CHECK(std::filesystem::exists(files.deltas / Files::block(17, 0xAB)));
   files.pass(pruner, std::pair{15u, files.attestedId(15)});
   CHECK(!std::filesystem::exists(files.deltas / Files::block(17, 0xAB)));
   // this chain's block 17
   CHECK(std::filesystem::exists(files.deltas / Files::block(17, 0)));
   // block 25 is not irreversible
   CHECK(std::filesystem::exists(files.deltas / Files::block(25, 0xAB)));
}

// A file whose name is not exactly what this node writes is not a file of
// the node's: no number is read out of it, and it is left alone. (A
// reader of numbers took "+0000007.state" for the schedule of block 7,
// and a name of seventy bytes that begins "+0000006" for the delta of
// block 6, which was removed as one.)
TEST_CASE("delta prune: a name that is not exactly the digits names nothing",
          "[state-delta][prune][names]")
{
   CHECK(checkpointOfName("00000007.state", ".state") == std::optional{7u});
   CHECK(checkpointOfName("0000001f.set", ".set") == std::optional{31u});
   CHECK(checkpointOfName("ffffffff.set", ".set") == std::optional{0xffffffffu});
   for (std::string name :
        {"+0000007.state", "-0000007.state", "7.state", "000000007.state", "0000001F.state",
         " 0000007.state", "00000007.set", "00000007.state.state", "0000000g.state", ".state", ""})
   {
      INFO(name);
      CHECK(!checkpointOfName(name, ".state"));
   }
   const auto block = Files::block(6, 0);
   CHECK(block.size() == 70);
   CHECK(blockOfDeltaName(block) == std::optional{6u});
   CHECK(blockOfDeltaName(Files::block(0xABCDEF01u, 0xFE)) == std::optional{0xABCDEF01u});
   const auto plus = "+" + block.substr(1);
   auto       lower = Files::block(0xA, 0xAB);
   REQUIRE(blockOfDeltaName(lower) == std::optional{10u});
   for (auto& ch : lower)
      if (ch >= 'A' && ch <= 'F')
         ch = static_cast<char>(ch - 'A' + 'a');
   // Seventy bytes, and the eighth is in the middle of a letter
   const auto letter = "0000000\xC3\xA9" + block.substr(9);
   CHECK(letter.size() == 70);
   for (const auto& name : {plus, lower, letter, block.substr(1), block + ".delta",
                            block.substr(0, 64), std::string{}})
   {
      INFO(name);
      CHECK(!blockOfDeltaName(name));
   }

   Files      files{"names"};
   const auto sets   = setsDirectory(files.deltas);
   const auto merged = mergedDirectory(files.deltas);
   // The sets directory: a schedule under another name is no schedule
   REQUIRE(keptSchedules(sets).contains(7));
   REQUIRE(scheduleBefore(sets, 11).has_value());
   std::filesystem::rename(sets / "00000007.state", sets / "+0000007.state");
   CHECK(!keptSchedules(sets).contains(7));
   CHECK(!scheduleBefore(sets, 11).has_value());
   write(sets / "+000000b.set", "directory");
   // The merged deltas: exactly the name the merger writes
   const auto written = fileOf({}, id(3)).filename().string();
   const std::vector<std::string> others = {"+" + written.substr(1), written.substr(1),
                                            " " + written};
   for (const auto& name : others)
      write(merged / name, std::string(1000, '\3'));
   // (in upper case it is another file where the file system tells the
   // two apart: there it is no merged delta, though its digits are the
   // id's. Where it does not, as on this project's Macs, the name is the
   // merged delta's own.)
   auto upper = written;
   for (auto& ch : upper)
      if (ch >= 'a' && ch <= 'f')
         ch = static_cast<char>(ch - 'a' + 'A');
   const bool upperIsAnother = upper != written && !std::filesystem::exists(merged / upper);
   if (upperIsAnother)
      write(merged / upper, std::string(1000, '\3'));
   // The blocks' deltas
   write(files.deltas / plus, std::string(100, '\0'));
   write(files.deltas / letter, std::string(100, '\0'));

   Pruner pruner{files.deltas, 0};
   CHECK(files.pass(pruner, std::pair{15u, files.attestedId(15)}));
   CHECK(!std::filesystem::exists(files.deltas / Files::block(6, 0)));
   // (a file that is not a block's delta stays)
   CHECK(std::filesystem::exists(files.deltas / plus));
   CHECK(std::filesystem::exists(files.deltas / letter));
   CHECK(std::filesystem::exists(sets / "+0000007.state"));
   CHECK(std::filesystem::exists(sets / "+000000b.set"));
   for (const auto& name : others)
   {
      INFO(name);
      CHECK(std::filesystem::exists(merged / name));
   }
   if (upperIsAnother)
      CHECK(std::filesystem::exists(merged / upper));
   // A block's delta found by its number: by a name the node writes
   CHECK(blockDeltaByNumber(files.deltas, 16) ==
         std::optional{files.deltas / Files::block(16, 0)});
   write(files.deltas / ("00000010" + std::string(56, '+') + ".delta"), "");
   CHECK(blockDeltaByNumber(files.deltas, 16) ==
         std::optional{files.deltas / Files::block(16, 0)});
}

// What a node shows of its set (GET <admin>/state-delta-set, setStatus):
// the merge state file as JSON, byte for byte what the Rust node writes
// (state_delta_set_status in rust/node/psinode/src/http.rs).
TEST_CASE("the set a node shows", "[state-delta][schedule][shows]")
{
   // (as the other cases of this file name their directories)
   struct Dir
   {
      Dir()
          : path(std::filesystem::temp_directory_path() /
                 ("psibase-prune-shows-" + std::to_string(::getpid())))
      {
         std::filesystem::remove_all(path);
         std::filesystem::create_directories(path);
      }
      ~Dir()
      {
         std::error_code ec;
         std::filesystem::remove_all(path, ec);
      }
      std::filesystem::path path;
   } dir;
   const std::string none  = "{\"checkpoint\":null}";
   const auto        write = [&](std::string_view text)
   {
      std::filesystem::create_directories(stateFile(dir.path).parent_path());
      std::ofstream out{stateFile(dir.path), std::ios::binary | std::ios::trunc};
      out.write(text.data(), static_cast<std::streamsize>(text.size()));
   };
   // No file; a file that is no merge state; a state before the first
   // checkpoint
   CHECK(setStatus(dir.path) == none);
   write("something else\n");
   CHECK(setStatus(dir.path) == none);
   write("state-delta-merge 1\nparams 4 1 30\ncheckpoint none\n");
   CHECK(setStatus(dir.path) == none);
   // The state of "the schedule as text" (StateDeltaTests.cpp), with a
   // line of the merger's own
   const std::string text =
       "state-delta-merge 1\n"
       "params 4 1 30\n"
       "checkpoint 47\n"
       "entry 2 31 base abababababababababababababababababababababababababababababababab "
       "2000000 "
       "2000123 1\n"
       "entry 32 47 2 0101010101010101010101010101010101010101010101010101010101010101 400 400 "
       "0\n"
       "decided 2 31 base 75 2000000\n"
       "decided 32 47 3 4294967295 18446744073709551615\n";
   write(text + "ready 1 2 3\n");
   const auto directory = setDirectory(Schedule::fromText(text).entries);
   const auto setId     = sha256(directory.data(), directory.size());
   CHECK(setStatus(dir.path) ==
         "{\"checkpoint\":47,\"id\":\"" + hexOf(setId) +
             "\",\"fanOut\":4,\"lowestLevel\":1,\"rate\":30,\"deltas\":["
             "{\"first\":2,\"last\":31,\"kind\":\"base\",\"id\":"
             "\"abababababababababababababababababababababababababababababababab\","
             "\"size\":2000000,\"reserved\":true},"
             "{\"first\":32,\"last\":47,\"kind\":2,\"id\":"
             "\"0101010101010101010101010101010101010101010101010101010101010101\","
             "\"size\":400,\"reserved\":false}],\"decided\":["
             "{\"first\":2,\"last\":31,\"kind\":\"base\",\"place\":75,\"bytes\":2000000},"
             "{\"first\":32,\"last\":47,\"kind\":3,\"place\":4294967295,"
             "\"bytes\":18446744073709551615}]}");
   // No delta stands and nothing is decided
   write("state-delta-merge 1\nparams 16 2 100000000\ncheckpoint 256\n");
   const auto empty   = setDirectory({});
   const auto emptyId = sha256(empty.data(), empty.size());
   CHECK(setStatus(dir.path) ==
         "{\"checkpoint\":256,\"id\":\"" + hexOf(emptyId) +
             "\",\"fanOut\":16,\"lowestLevel\":2,\"rate\":100000000,\"deltas\":[],"
             "\"decided\":[]}");
}
