#include <psibase/stateDeltaPrune.hpp>

#include <psibase/log.hpp>
#include <psibase/stateDeltaMerger.hpp>

#include <boost/log/attributes/constant.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <fstream>
#include <iterator>
#include <thread>

namespace psibase::state_delta::prune
{
   namespace
   {
      std::mutex& registryMutex()
      {
         static std::mutex mutex;
         return mutex;
      }
      std::map<std::filesystem::path, std::shared_ptr<Shared>>& registry()
      {
         static std::map<std::filesystem::path, std::shared_ptr<Shared>> registry;
         return registry;
      }

      int nibble(char ch)
      {
         if (ch >= '0' && ch <= '9')
            return ch - '0';
         if (ch >= 'a' && ch <= 'f')
            return ch - 'a' + 10;
         if (ch >= 'A' && ch <= 'F')
            return ch - 'A' + 10;
         return -1;
      }

      // An id in 64 hexadecimal digits of either case. (What a name or
      // a word must be besides, to name the id, its callers hold it to.)
      std::optional<Checksum256> digestOfHex(std::string_view digits)
      {
         Checksum256 id;
         if (digits.size() != 2 * id.size())
            return std::nullopt;
         for (std::size_t i = 0; i < id.size(); ++i)
         {
            int high = nibble(digits[2 * i]), low = nibble(digits[2 * i + 1]);
            if (high < 0 || low < 0)
               return std::nullopt;
            id[i] = static_cast<Checksum256::value_type>(high * 16 + low);
         }
         return id;
      }

      // The id of the block a block delta's file is named for
      // (blockOfDeltaName: exactly the name the node writes)
      std::optional<Checksum256> blockIdOfName(std::string_view name)
      {
         if (!blockOfDeltaName(name))
            return std::nullopt;
         return digestOfHex(name.substr(0, name.size() - 6));
      }

      // The id a merged delta's file is named for: exactly what the
      // merger writes (fileOf). Any other name names none: a file that
      // is not the node's is left alone, and --check names it.
      std::optional<Checksum256> idOfName(std::string_view name)
      {
         if (!name.ends_with(".delta"))
            return std::nullopt;
         const auto id = digestOfHex(name.substr(0, name.size() - 6));
         if (!id || fileOf({}, *id).filename().string() != name)
            return std::nullopt;
         return id;
      }

      std::optional<std::string> readText(const std::filesystem::path& path)
      {
         std::ifstream file{path, std::ios::binary};
         if (!file)
            return std::nullopt;
         std::string text{std::istreambuf_iterator<char>{file}, std::istreambuf_iterator<char>{}};
         if (file.bad())
            return std::nullopt;
         return text;
      }

      std::set<Checksum256> namesOf(const Schedule& schedule)
      {
         std::set<Checksum256> names;
         for (const auto& entry : schedule.entries)
            names.insert(entry.file.ref.id);
         return names;
      }

      std::filesystem::path setFile(const std::filesystem::path& sets, std::uint32_t checkpoint)
      {
         char name[16];
         std::snprintf(name, sizeof(name), "%08x.set", checkpoint);
         return sets / name;
      }

      // The files of a directory, as they are when it is read
      std::vector<std::filesystem::directory_entry> filesOf(const std::filesystem::path& directory)
      {
         std::vector<std::filesystem::directory_entry> files;
         std::error_code                               ec;
         for (std::filesystem::directory_iterator it{directory, ec}, end; !ec && it != end;
              it.increment(ec))
            files.push_back(*it);
         return files;
      }

      std::uint64_t sizeOf(const std::filesystem::path& path)
      {
         std::error_code ec;
         auto            size = std::filesystem::file_size(path, ec);
         return ec ? 0 : size;
      }
   }  // namespace

   std::shared_ptr<Shared> shared(const std::filesystem::path& deltas)
   {
      std::lock_guard lock{registryMutex()};
      auto&           found = registry()[deltas];
      if (!found)
         found = std::make_shared<Shared>();
      return found;
   }

   void noteIrreversible(const std::filesystem::path& deltas, std::uint32_t number)
   {
      auto            s = shared(deltas);
      std::lock_guard lock{s->mutex};
      s->irreversible = std::max(s->irreversible, number);
   }

   std::uint32_t irreversibleOf(const std::filesystem::path& deltas)
   {
      auto            s = shared(deltas);
      std::lock_guard lock{s->mutex};
      return s->irreversible;
   }

   Held heldOf(const std::filesystem::path& deltas)
   {
      auto            s = shared(deltas);
      std::lock_guard lock{s->mutex};
      return s->held;
   }

   std::string heldText(const std::filesystem::path& deltas)
   {
      Held          held;
      std::uint64_t rate = 0;
      {
         auto            s = shared(deltas);
         std::lock_guard lock{s->mutex};
         held = s->held;
         rate = s->rate;
      }
      return "{\"standingBytes\":" + std::to_string(held.standingBytes) +
             ",\"waitingBytes\":" + std::to_string(held.waitingBytes) +
             ",\"freedBytes\":" + std::to_string(held.freedBytes) +
             ",\"removedFiles\":" + std::to_string(held.removedFiles) +
             ",\"slowestRate\":" + std::to_string(rate) + "}";
   }

   std::vector<Lease> leasesOf(const std::filesystem::path& deltas)
   {
      auto               s = shared(deltas);
      std::lock_guard    lock{s->mutex};
      std::vector<Lease> leases;
      for (const auto& [id, lease] : s->leases)
         leases.push_back(lease);
      return leases;
   }

   LeaseGuard::LeaseGuard(std::shared_ptr<Shared> shared, std::uint64_t id)
       : _shared(std::move(shared)), _id(id)
   {
   }

   LeaseGuard::LeaseGuard(LeaseGuard&& other) noexcept
       : _shared(std::move(other._shared)), _id(other._id)
   {
      other._shared.reset();
   }

   LeaseGuard::~LeaseGuard()
   {
      if (!_shared)
         return;
      std::lock_guard lock{_shared->mutex};
      std::erase_if(_shared->leases, [&](const auto& item) { return item.first == _id; });
   }

   void LeaseGuard::movedTo(const Lease& lease)
   {
      if (!_shared)
         return;
      std::lock_guard lock{_shared->mutex};
      for (auto& [id, mine] : _shared->leases)
         if (id == _id)
            mine = lease;
   }

   LeaseGuard lease(const std::filesystem::path& deltas, const Lease& lease)
   {
      auto          s = shared(deltas);
      std::uint64_t id;
      {
         std::lock_guard lock{s->mutex};
         id = ++s->nextLease;
         s->leases.emplace_back(id, lease);
      }
      return LeaseGuard{std::move(s), id};
   }

   std::optional<Keep> oldSet(std::uint32_t checkpoint, const View& view)
   {
      if (!view.attested)
         return Keep::noAttestedSet;
      if (checkpoint >= *view.attested)
         return Keep::named;
      if (!view.gracePassed(checkpoint))
         return Keep::grace;
      if (std::ranges::any_of(view.leases,
                              [&](const Lease& lease) { return lease.set == std::optional{checkpoint}; }))
         return Keep::served;
      return std::nullopt;
   }

   std::optional<Keep> mergedDelta(const Checksum256& id, const View& view)
   {
      if (!view.attested)
         return Keep::noAttestedSet;
      const auto attested = *view.attested;
      if (view.current->contains(id))
         return Keep::named;
      for (auto it = view.schedules->lower_bound(attested); it != view.schedules->end(); ++it)
         if (it->second.contains(id))
            return Keep::named;
      // An older set that is kept names it: for its grace time, or for
      // the stream that is giving it.
      for (auto it = view.schedules->begin();
           it != view.schedules->end() && it->first < attested; ++it)
      {
         if (it->second.contains(id))
            return oldSet(it->first, view) == std::optional{Keep::served} ? Keep::served : Keep::grace;
      }
      return std::nullopt;
   }

   std::optional<Keep> blockDelta(std::uint32_t number, const View& view)
   {
      if (!view.attested)
         return Keep::noAttestedSet;
      if (number >= *view.attested)
         return Keep::tail;
      // (the tail of an older set that is still kept)
      if (!view.schedules->empty() && number >= view.schedules->begin()->first)
         return Keep::grace;
      if (std::ranges::any_of(view.leases,
                              [&](const Lease& lease)
                              {
                                 return number >= std::min(lease.fromBlock,
                                                           lease.set.value_or(0xffffffffu));
                              }))
         return Keep::served;
      return std::nullopt;
   }

   std::chrono::steady_clock::duration grace(std::uint64_t bytes, std::uint64_t rate)
   {
      using Duration = std::chrono::steady_clock::duration;
      if (rate == 0)
         return Duration::zero();
      const double seconds = static_cast<double>(bytes) * 8.0 / static_cast<double>(rate);
      // (a time no node waits out: a hundred years is as good as any)
      const double most = 100.0 * 365 * 24 * 3600;
      return std::chrono::duration_cast<Duration>(
          std::chrono::duration<double>(std::min(seconds, most)));
   }

   std::map<std::uint32_t, Kept> keptSchedules(const std::filesystem::path& sets)
   {
      std::map<std::uint32_t, Kept> found;
      for (const auto& file : filesOf(sets))
      {
         const auto checkpoint = checkpointOfName(file.path().filename().string(), ".state");
         if (!checkpoint)
            continue;
         const auto text = readText(file.path());
         if (!text)
            continue;
         std::optional<Schedule> schedule;
         try
         {
            schedule = Schedule::fromText(*text);
         }
         catch (Fault&)
         {
            continue;
         }
         if (schedule->checkpoint != checkpoint)
            continue;
         Kept kept;
         kept.names = namesOf(*schedule);
         for (const auto& entry : schedule->entries)
            kept.bytes += entry.file.ref.size;
         const auto directory = setDirectory(schedule->entries);
         kept.id              = sha256(directory.data(), directory.size());
         found.emplace(*checkpoint, std::move(kept));
      }
      return found;
   }

   std::pair<std::vector<Checked>, std::vector<std::filesystem::path>> check(
       const std::filesystem::path& deltas)
   {
      // (the deltas are in the store's directory, which is one below
      // the database's, where the mark is: state/state-deltas. Of a
      // temporary database the two are one.)
      {
         auto above = deltas;
         if (!above.has_filename())
            above = above.parent_path();
         for (int i = 0; i < 2 && above.has_parent_path(); ++i)
         {
            above = above.parent_path();
            refuseUnfinishedJoin(above);
         }
      }
      const auto            sets   = setsDirectory(deltas);
      const auto            merged = mergedDirectory(deltas);
      std::set<Checksum256> named;
      std::vector<Checked>  checked;
      std::set<Checksum256> read;
      auto                  readBytes = [](const std::filesystem::path& path) -> std::optional<Bytes>
      {
         std::ifstream in{path, std::ios::binary};
         if (!in)
            return std::nullopt;
         return Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      };
      for (const auto& [checkpoint, kept] : keptSchedules(sets))
      {
         const auto text = readText(scheduleFile(sets, checkpoint));
         if (!text)
            throw Fault(scheduleFile(sets, checkpoint).string() + ": cannot be read");
         const auto schedule = Schedule::fromText(*text);
         const auto block    = setDirectory(schedule.entries);
         const auto path     = setFile(sets, checkpoint);
         const auto keptSet  = readBytes(path);
         if (!keptSet)
            throw Fault(path.string() + ": cannot be read");
         if (*keptSet != block)
            throw Fault(path.string() + ": not the directory block of the schedule beside it");
         std::uint64_t bytes = 0;
         for (const auto& entry : schedule.entries)
         {
            const auto& ref = entry.file.ref;
            named.insert(ref.id);
            bytes += ref.size;
            if (read.contains(ref.id))
               continue;
            const auto file  = fileOf(merged, ref.id);
            const auto delta = readBytes(file);
            if (!delta)
               throw Fault("the set at block " + std::to_string(checkpoint) + " names " +
                           file.string() + ": cannot be read");
            if (fileId(*delta).ref != ref)
               throw Fault("the set at block " + std::to_string(checkpoint) + " names " +
                           file.string() + ": its bytes are not of that id and size");
            read.insert(ref.id);
         }
         checked.push_back({checkpoint, kept.id, schedule.entries.size(), bytes});
      }
      // What the merge state names besides: the merges that are done
      // before their place.
      if (const auto text = readText(stateFile(deltas)))
      {
         try
         {
            std::set<Checksum256> ready;
            const auto            schedule = Schedule::fromText(
                *text, [&](std::span<const std::string_view> words)
                {
                   if (words[0] == "ready" && words.size() == 6)
                      if (auto id = state_delta::idOfHex(words[3]))
                         ready.insert(*id);
                   return true;
                });
            named.merge(ready);
            named.merge(namesOf(schedule));
         }
         catch (Fault&)
         {
         }
      }
      std::vector<std::filesystem::path> unnamed;
      for (const auto& file : filesOf(merged))
      {
         const auto id = idOfName(file.path().filename().string());
         if (!id || !named.contains(*id))
            unnamed.push_back(file.path());
      }
      std::ranges::sort(unnamed);
      return {std::move(checked), std::move(unnamed)};
   }

   Pruner::Pruner(std::filesystem::path deltas, std::uint64_t rate)
       : rate(rate), _deltas(std::move(deltas)), _shared(shared(_deltas))
   {
      std::lock_guard lock{_shared->mutex};
      _shared->rate = rate;
   }

   std::uint32_t Pruner::irreversible() const
   {
      std::lock_guard lock{_shared->mutex};
      return _shared->irreversible;
   }

   void Pruner::remove(const std::filesystem::path& path,
                       std::uint64_t&               freed,
                       std::uint64_t&               removed)
   {
      const auto bytes = sizeOf(path);
      if (pause)
         std::this_thread::sleep_for(*pause);
      std::error_code ec;
      if (std::filesystem::remove(path, ec) && !ec)
      {
         freed += bytes;
         ++removed;
      }
   }

   bool Pruner::pass(std::optional<std::pair<std::uint32_t, Checksum256>> chain,
                     const std::set<Checksum256>&                         current,
                     const std::set<std::filesystem::path>&               writing,
                     std::uint32_t                                        irreversible,
                     const Canonical&                                     canonical)
   {
      const auto          now     = Clock::now();
      const std::uint32_t through = chain ? chain->first : 0;
      // Not every 100 ms: when the attested set moves, when something
      // waits, and now and then for the forks.
      bool due = true;
      if (_last)
      {
         if (_last->first != through)
            due = true;
         else
            due = (!_waiting.empty() && now - _last->second >= std::chrono::milliseconds(200)) ||
                  now - _last->second >= std::chrono::seconds(5);
      }
      if (!due)
         return false;
      const bool moved = !_last || _last->first != through;
      _last            = std::pair{through, now};
      const auto sets   = setsDirectory(_deltas);
      const auto merged = mergedDirectory(_deltas);
      const auto kept   = keptSchedules(sets);
      // The lock is held for the whole pass: a stream that begins while
      // files go waits for its lease, then finds what is left.
      std::lock_guard lock{_shared->mutex};
      _shared->attested = chain;
      // (i): attested, and this node's set there is the attested one
      std::optional<std::uint32_t> attested;
      if (chain)
      {
         // (no set here: a set from before this node joined; it has
         // nothing older)
         if (auto own = kept.find(chain->first); own != kept.end())
         {
            if (own->second.id == chain->second)
               attested = chain->first;
            else if (moved)
            {
               loggers::common_logger logger;
               logger.add_attribute("Channel",
                                    boost::log::attributes::constant(std::string("chain")));
               PSIBASE_LOG(logger, error)
                   << "The attested delta set at block " << chain->first << " is "
                   << psio::to_hex(chain->second.begin(), chain->second.end())
                   << ", and this node's is "
                   << psio::to_hex(own->second.id.begin(), own->second.id.end())
                   << ": nothing is removed";
            }
         }
      }
      std::map<std::uint32_t, std::set<Checksum256>> schedules;
      for (const auto& [checkpoint, item] : kept)
         schedules.emplace(checkpoint, item.names);
      std::vector<Lease> leases;
      for (const auto& [id, lease] : _shared->leases)
         leases.push_back(lease);
      std::uint64_t freed = 0, removed = 0;
      // (ii): the clock of each older set starts when an attested set
      // above it is first seen
      if (attested)
      {
         const auto size = kept.at(*attested).bytes;
         for (const auto& [checkpoint, item] : kept)
         {
            if (checkpoint >= *attested)
               break;
            _waiting.try_emplace(checkpoint, now + grace(size, rate));
         }
      }
      std::erase_if(_waiting, [&](const auto& item) { return !kept.contains(item.first); });
      const auto waiting     = _waiting;
      auto       gracePassed = [&waiting, now](std::uint32_t checkpoint)
      {
         auto found = waiting.find(checkpoint);
         return found != waiting.end() && found->second <= now;
      };
      auto schedulesLeft = schedules;
      View view{attested, &schedulesLeft, &current, leases, gracePassed};
      // The older sets first: the schedule, then the directory block
      for (const auto& [checkpoint, names] : schedules)
      {
         if (!oldSet(checkpoint, view))
         {
            remove(scheduleFile(sets, checkpoint), freed, removed);
            remove(setFile(sets, checkpoint), freed, removed);
            schedulesLeft.erase(checkpoint);
            _waiting.erase(checkpoint);
         }
      }
      // (a directory block whose schedule went in an earlier life)
      if (attested)
      {
         for (const auto& file : filesOf(sets))
         {
            const auto checkpoint = checkpointOfName(file.path().filename().string(), ".set");
            if (!checkpoint)
               continue;
            std::error_code ec;
            if (*checkpoint < *attested &&
                !std::filesystem::exists(scheduleFile(sets, *checkpoint), ec))
               remove(file.path(), freed, removed);
         }
      }
      std::uint64_t standing = 0, heldWaiting = 0;
      // The merged deltas, and what a merge left
      for (const auto& file : filesOf(merged))
      {
         const auto& path  = file.path();
         const auto  name  = path.filename().string();
         const auto  bytes = sizeOf(path);
         if (name.ends_with(".partial"))
         {
            if (attested && !writing.contains(path))
               remove(path, freed, removed);
            continue;
         }
         const auto id = idOfName(name);
         if (!id)
            continue;
         const auto keep = mergedDelta(*id, view);
         if (!keep)
            remove(path, freed, removed);
         else if (*keep == Keep::grace || *keep == Keep::served)
            heldWaiting += bytes;
         else
            standing += bytes;
      }
      // The blocks' deltas
      for (const auto& file : filesOf(_deltas))
      {
         const auto& path = file.path();
         const auto  name = path.filename().string();
         const auto number = blockOfDeltaName(name);
         if (!number)
            continue;
         const auto bytes = sizeOf(path);
         const auto keep  = blockDelta(*number, view);
         if (!keep)
         {
            remove(path, freed, removed);
            continue;
         }
         if (*keep == Keep::noAttestedSet)
         {
            standing += bytes;
            continue;
         }
         // A block of a fork that was abandoned
         bool foreign = false;
         if (*number <= irreversible)
         {
            if (const auto id = blockIdOfName(name))
               if (const auto own = canonical(*number))
                  foreign = *own != *id;
         }
         if (foreign)
         {
            const auto deadline = _forks.try_emplace(path, now + grace(bytes, rate)).first->second;
            const bool served   = std::ranges::any_of(
                leases, [&](const Lease& lease)
                { return *number >= std::min(lease.fromBlock, lease.set.value_or(0xffffffffu)); });
            if (deadline <= now && !served)
            {
               remove(path, freed, removed);
               _forks.erase(path);
               continue;
            }
            heldWaiting += bytes;
         }
         else if (*keep == Keep::tail)
            standing += bytes;
         else
            heldWaiting += bytes;
      }
      std::erase_if(_forks, [](const auto& item)
                    {
                       std::error_code ec;
                       return !std::filesystem::exists(item.first, ec);
                    });
      _shared->held.standingBytes = standing;
      _shared->held.waitingBytes  = heldWaiting;
      _shared->held.freedBytes += freed;
      _shared->held.removedFiles += removed;
      if (removed != 0)
      {
         loggers::common_logger logger;
         logger.add_attribute("Channel", boost::log::attributes::constant(std::string("chain")));
         PSIBASE_LOG(logger, info)
             << "Delta files removed: " << removed << " files, " << freed
             << " bytes freed (the attested set is at block " << attested.value_or(0) << "); "
             << standing << " bytes stand, " << heldWaiting << " bytes are replaced and wait";
      }
      return removed != 0 || !_waiting.empty();
   }
}  // namespace psibase::state_delta::prune
