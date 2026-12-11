#include <psibase/stateDeltaMerger.hpp>

#include <psibase/deltaAttest.hpp>
#include <psibase/log.hpp>
#include <psibase/nativeTables.hpp>

#include <boost/log/attributes/constant.hpp>
#include <psio/to_hex.hpp>

#include <chrono>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <stdexcept>
#include <string>

namespace psibase::state_delta
{
   namespace
   {
      // How much of a long merge is done before the thread looks for a
      // checkpoint again
      constexpr std::size_t step = 4 << 20;

      std::optional<Bytes> readFile(const std::filesystem::path& path)
      {
         std::ifstream in{path, std::ios::binary};
         if (!in)
            return std::nullopt;
         Bytes bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
         if (in.bad())
            throw Fault(path.string() + ": cannot be read");
         return bytes;
      }
   }  // namespace

   std::optional<Finished> Slot::get() const
   {
      std::lock_guard lock{_mutex};
      return _finished;
   }

   std::optional<std::pair<std::uint32_t, Checksum256>> Slot::last() const
   {
      std::lock_guard lock{_mutex};
      if (!_finished)
         return std::nullopt;
      return std::pair{_finished->set.checkpoint, _finished->set.id};
   }

   void Slot::put(Finished finished)
   {
      std::lock_guard lock{_mutex};
      _finished = std::move(finished);
   }

   std::filesystem::path deltasDirectory(const std::filesystem::path& database)
   {
      return database / "state-deltas";
   }
   std::filesystem::path mergedDirectory(const std::filesystem::path& deltas)
   {
      return deltas / "merged";
   }
   std::filesystem::path setsDirectory(const std::filesystem::path& deltas)
   {
      return deltas / "sets";
   }
   std::string setStatus(const std::filesystem::path& deltas)
   {
      std::optional<Schedule> schedule;
      if (std::ifstream in{stateFile(deltas), std::ios::binary})
      {
         const std::string text{std::istreambuf_iterator<char>{in}, {}};
         try
         {
            schedule = Schedule::fromText(text, [](auto) { return true; });
         }
         catch (std::exception&)
         {
         }
      }
      if (!schedule || !schedule->checkpoint)
         return "{\"checkpoint\":null}";
      const auto kind = [](const Rank& rank)
      { return rank.base ? std::string{"\"base\""} : std::to_string(rank.level); };
      const auto range = [&](const auto& entry)
      {
         return "{\"first\":" + std::to_string(entry.first) +
                ",\"last\":" + std::to_string(entry.last) + ",\"kind\":" + kind(entry.rank);
      };
      std::string standing;
      for (const auto& entry : schedule->entries)
      {
         if (!standing.empty())
            standing += ',';
         standing += range(entry) + ",\"id\":\"" + hexOf(entry.file.ref.id) +
                     "\",\"size\":" + std::to_string(entry.file.ref.size) +
                     ",\"reserved\":" + (entry.reserved ? "true" : "false") + "}";
      }
      std::string decided;
      for (const auto& merge : schedule->decided)
      {
         if (!decided.empty())
            decided += ',';
         decided += range(merge) + ",\"place\":" + std::to_string(merge.place) +
                    ",\"bytes\":" + std::to_string(merge.bytes) + "}";
      }
      const auto directory = setDirectory(schedule->entries);
      return "{\"checkpoint\":" + std::to_string(*schedule->checkpoint) + ",\"id\":\"" +
             hexOf(sha256(directory.data(), directory.size())) +
             "\",\"fanOut\":" + std::to_string(schedule->params.fanOut) +
             ",\"lowestLevel\":" + std::to_string(schedule->params.lowestLevel) +
             ",\"rate\":" + std::to_string(schedule->params.rate) + ",\"deltas\":[" + standing +
             "],\"decided\":[" + decided + "]}";
   }

   std::filesystem::path stateFile(const std::filesystem::path& deltas)
   {
      return deltas / "merge-state.txt";
   }
   std::filesystem::path blockDeltaFile(const std::filesystem::path& deltas, const Checksum256& id)
   {
      return deltas / (psio::to_hex(id.begin(), id.end()) + ".delta");
   }

   void keepBlockDelta(const std::filesystem::path& deltas, const Checksum256& id, View delta)
   {
      const auto path = blockDeltaFile(deltas, id);
      std::filesystem::create_directories(deltas);
      auto partial = path;
      partial += ".partial";
      {
         std::ofstream out{partial, std::ios::binary | std::ios::trunc};
         out.write(reinterpret_cast<const char*>(delta.data()), delta.size());
         out.close();
         if (!out)
         {
            // (a block's id begins with its number)
            std::uint32_t number = 0;
            for (std::size_t i = 0; i < 4; ++i)
               number = (number << 8) | static_cast<unsigned char>(id[i]);
            throw std::runtime_error("the state delta of block " + std::to_string(number) +
                                     " cannot be written: " + partial.string());
         }
      }
      std::filesystem::rename(partial, path);
   }

   std::optional<std::filesystem::path> blockDeltaByNumber(const std::filesystem::path& directory,
                                                           std::uint32_t                number)
   {
      std::optional<std::filesystem::path> found;
      std::error_code                      ec;
      for (std::filesystem::directory_iterator it{directory, ec}, end; !ec && it != end;
           it.increment(ec))
      {
         // (exactly a name the node writes: blockOfDeltaName)
         if (blockOfDeltaName(it->path().filename().string()) == std::optional{number})
         {
            if (found)
               return std::nullopt;
            found = it->path();
         }
      }
      return found;
   }

   Parameters parametersOf(std::string_view text)
   {
      std::vector<std::uint64_t> numbers;
      bool                       good = true;
      for (;;)
      {
         auto end  = text.find(',');
         auto word = text.substr(0, end);
         while (!word.empty() && word.front() == ' ')
            word.remove_prefix(1);
         while (!word.empty() && word.back() == ' ')
            word.remove_suffix(1);
         std::uint64_t value = 0;
         if (word.empty())
            good = false;
         for (char ch : word)
         {
            if (ch < '0' || ch > '9' || value > (~std::uint64_t{0} - (ch - '0')) / 10)
            {
               good = false;
               break;
            }
            value = value * 10 + (ch - '0');
         }
         numbers.push_back(value);
         if (end == std::string_view::npos)
            break;
         text = text.substr(end + 1);
      }
      if (!good || numbers.size() != 3 || numbers[0] > 0xffffffffu || numbers[1] > 0xffffffffu)
         throw Fault("state delta merge: `" + std::string(text) +
                     "` is not FAN-OUT,LOWEST-LEVEL,RATE");
      Parameters params{static_cast<std::uint32_t>(numbers[0]),
                        static_cast<std::uint32_t>(numbers[1]), numbers[2]};
      params.check();
      return params;
   }

   MergeThread::MergeThread(SharedDatabase        database,
                            std::filesystem::path deltas,
                            Parameters            params,
                            std::uint64_t         slowestRate,
                            OnStopped             onStopped)
       : _database(std::move(database)),
         _deltas(std::move(deltas)),
         _merger(params, mergedDirectory(_deltas), setsDirectory(_deltas), stateFile(_deltas)),
         _pruner(_deltas, slowestRate),
         _onStopped(std::move(onStopped))
   {
      publish();
      auto late = [](const char* name) -> std::optional<std::chrono::milliseconds>
      {
         const char* text = std::getenv(name);
         if (!text)
            return std::nullopt;
         char*      end = nullptr;
         const auto ms  = std::strtoull(text, &end, 10);
         if (end == text || *end != 0)
            return std::nullopt;
         return std::chrono::milliseconds(ms);
      };
      // For the tests of a stop in the middle of a merge: every merge
      // waits this long with its file written and not yet named
      _merger.pause = late("PSINODE_TEST_STATE_DELTA_MERGE_LATE_MS");
      // For the tests of a stop in the middle of a removal: every file's
      // removal waits this long
      _pruner.pause = late("PSINODE_TEST_STATE_DELTA_PRUNE_LATE_MS");
      _thread = std::thread{[this]
                            {
                               loggers::common_logger logger;
                               logger.add_attribute(
                                   "Channel", boost::log::attributes::constant(std::string("chain")));
                               try
                               {
                                  run();
                               }
                               catch (std::exception& e)
                               {
                                  PSIBASE_LOG(logger, error)
                                      << "The merge thread has stopped: " << e.what();
                                  // Whoever runs the node reads this, or
                                  // is told, and stops the node.
                                  const std::string why = e.what();
                                  {
                                     std::lock_guard lock{_mutex};
                                     _failure = why;
                                  }
                                  _stopped = true;
                                  if (_onStopped)
                                     _onStopped(why);
                               }
                            }};
   }

   std::optional<std::string> MergeThread::failure() const
   {
      std::lock_guard lock{_mutex};
      return _failure;
   }

   MergeThread::~MergeThread()
   {
      {
         std::lock_guard lock{_mutex};
         _stop = true;
      }
      _wake.notify_all();
      if (_thread.joinable())
         _thread.join();
   }

   void MergeThread::publish()
   {
      if (auto set = _merger.set())
         slot->put(Finished{std::move(*set), _merger.stateText()});
   }

   void MergeThread::run()
   {
      loggers::common_logger logger;
      logger.add_attribute("Channel", boost::log::attributes::constant(std::string("chain")));
      // For the tests of a merge thread that ends by itself
      if (std::getenv("PSINODE_TEST_STATE_DELTA_MERGE_FAILS"))
         throw Fault("PSINODE_TEST_STATE_DELTA_MERGE_FAILS is set");
      while (!_stop)
      {
         // What is irreversible, by the head's own header
         const auto next = _merger.schedule.nextCheckpoint();
         bool       done = false;
         {
            Database   reading{_database, _database.getHead()};
            auto       session = reading.startRead();
            const auto status  = reading.kvGet<StatusRow>(StatusRow::db, statusKey());
            // The attested set: the state at the head has it, and the
            // block that reveals it is irreversible on this node's chain
            // by the node's own word (not by a header's).
            const auto irreversible = _pruner.irreversible();
            std::optional<std::pair<std::uint32_t, Checksum256>> attested;
            try
            {
               deltaAttest::DatabaseRows rows{reading};
               const auto                row = deltaAttest::state(rows);
               if (row.attested && row.attestedAt <= irreversible)
                  attested.emplace(row.attested->through, row.attested->id);
            }
            catch (std::exception&)
            {
            }
            if (status && status->head && next <= status->head->header.commitNum)
            {
               const auto& head       = *status->head;
               const auto  checkpoint = static_cast<std::uint32_t>(next);
               bool        missing    = false;
               auto        blockDelta = [&](std::uint32_t number) -> Bytes
               {
                  // The id of block N is what the header of N + 1 builds on
                  std::optional<Checksum256> id;
                  if (number == head.header.blockNum)
                     id = head.blockId;
                  else if (auto header = reading.getBlockHeader(number + 1))
                     id = header->previous;
                  std::optional<Bytes> bytes;
                  if (id)
                     bytes = readFile(blockDeltaFile(_deltas, *id));
                  // A node that joined by deltas has the files of blocks
                  // it never had in its block log
                  else if (auto path = blockDeltaByNumber(_deltas, number))
                     bytes = readFile(*path);
                  if (!bytes)
                  {
                     missing = true;
                     throw Fault("this node does not have the state delta of block " +
                                 std::to_string(number));
                  }
                  return std::move(*bytes);
               };
               try
               {
                  const auto set = _merger.checkpoint(checkpoint, blockDelta);
                  PSIBASE_LOG(logger, info)
                      << "Delta set at block " << checkpoint << ": "
                      << psio::to_hex(set.id.begin(), set.id.end()) << " (" << set.entries.size()
                      << " deltas)";
                  publish();
                  done = true;
               }
               catch (std::exception& e)
               {
                  // (a file that is still being written: looked for again)
                  if (!missing)
                     throw Fault("checkpoint " + std::to_string(checkpoint) + ": " + e.what());
                  PSIBASE_LOG(logger, debug) << "checkpoint " << checkpoint << " waits: " << e.what();
               }
            }
            // What an attested set has replaced is removed. (The id of
            // block N is what the header of N + 1 builds on.)
            _pruner.pass(attested, _merger.names(), _merger.writing(), irreversible,
                         [&](std::uint32_t number) -> std::optional<Checksum256>
                         {
                            try
                            {
                               if (auto header = reading.getBlockHeader(number + 1))
                                  return header->previous;
                            }
                            catch (std::exception&)
                            {
                            }
                            return std::nullopt;
                         });
         }
         if (!done)
         {
            done = _merger.work(step);
            if (done)
               publish();
         }
         if (!done)
         {
            std::unique_lock lock{_mutex};
            _wake.wait_for(lock, std::chrono::milliseconds(100), [this] { return _stop.load(); });
         }
      }
   }
}  // namespace psibase::state_delta
