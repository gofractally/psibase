#include <psibase/stateDeltaSync.hpp>

#include <psibase/log.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDeltaMerger.hpp>

#include <psio/to_hex.hpp>

#include <algorithm>
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <thread>

namespace psibase::state_delta
{
   namespace
   {
      std::uint32_t get32(View in, std::size_t at)
      {
         std::uint32_t value = 0;
         for (int i = 0; i < 4; ++i)
            value |= static_cast<std::uint32_t>(in[at + i]) << (8 * i);
         return value;
      }

      // The number of a block is the first four bytes of its id
      BlockNum blockNumOf(const Checksum256& id)
      {
         return (static_cast<BlockNum>(id[0]) << 24) | (static_cast<BlockNum>(id[1]) << 16) |
                (static_cast<BlockNum>(id[2]) << 8) | static_cast<BlockNum>(id[3]);
      }

      std::string upperHex(const Checksum256& id)
      {
         return psio::to_hex(id.begin(), id.end());
      }

      std::optional<BlockInfo> headOf(SharedDatabase& shared)
      {
         Database   database{shared, shared.getHead()};
         auto       reading = database.startRead();
         const auto status  = database.kvGet<StatusRow>(StatusRow::db, statusKey());
         if (!status)
            return std::nullopt;
         return status->head;
      }

      void writeWhole(const std::filesystem::path& path, std::string_view bytes)
      {
         std::ofstream out{path, std::ios::binary | std::ios::trunc};
         out.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
         out.close();
         if (!out)
            throw Fault(path.string() + ": cannot be written");
      }
   }  // namespace

   Join::Join(SharedDatabase shared, JoinOptions options)
       : _shared(std::move(shared)),
         _writer(_shared.createWriter()),
         _store(deltasDirectory(_shared.directory())),
         _merged(mergedDirectory(_store)),
         _options(std::move(options)),
         _localHead(headOf(_shared))
   {
      if (_localHead)
      {
         _result.from = _localHead->header.blockNum;
         _expected    = _localHead->header.blockNum + 1;
      }
   }

   Join::~Join()
   {
      // (a file of a set that was not whole stays under its other name:
      // the next join writes it again, and the node's merger removes
      // what is left)
   }

   std::optional<std::pair<BlockNum, Checksum256>> Join::head() const
   {
      const auto& head = _head ? _head : _localHead;
      if (!head)
         return std::nullopt;
      return std::pair{head->header.blockNum, head->blockId};
   }

   std::optional<Checksum256> Join::blockIdOf(BlockNum number)
   {
      Database database{_shared, _shared.getHead()};
      auto     reading = database.startRead();
      return database.storedBlockId(number);
   }

   std::optional<BlockNum> Join::trustedNum() const
   {
      if (!_options.trustedHead)
         return std::nullopt;
      return blockNumOf(*_options.trustedHead);
   }

   Request Join::request() const
   {
      Request request;
      if (_localHead)
      {
         request.after = _localHead->header.blockNum;
         request.id    = _localHead->blockId;
         return request;
      }
      request.after = 1;
      request.set   = _options.fromSet;
      if (_options.fromSet)
      {
         // (the newest set before the block after the checkpoint)
         if (_options.attested)
            request.before = _options.attested->first + 1;
         else
         {
            request.before = trustedNum();
            if (_options.setBefore && (!request.before || *_options.setBefore < *request.before))
               request.before = _options.setBefore;
         }
      }
      return request;
   }

   void Join::mark()
   {
      if (!_marked)
      {
         markJoin(_shared.root(), _options.trustedHead);
         _marked = true;
      }
   }

   bool Join::isMarked() const
   {
      return joinIsUnfinished(_shared.root());
   }

   void Join::unmark()
   {
      _marked = false;
      unmarkJoin(_shared.root());
   }

   void Join::apply(const OnProgress& progress)
   {
      if (_waiting.empty())
         return;
      // (before the first thing of this join is applied)
      mark();
      std::vector<DeltaWithNext> group;
      group.reserve(_waiting.size());
      for (const auto& waiting : _waiting)
         group.push_back({waiting.delta, &waiting.nextHeader});
      const auto first = group[0].nextHeader->blockNum - 1;
      Joined     joined;
      try
      {
         joined = applyBlockDeltas(_shared, _writer, group, &_store);
      }
      catch (std::exception& e)
      {
         throw Fault("blocks " + std::to_string(first) + " to " +
                     std::to_string(first + static_cast<std::uint32_t>(group.size()) - 1) + ": " +
                     e.what());
      }
      _result.deltas += group.size();
      for (int i = 0; i < 3; ++i)
         _result.records[i] += joined.applied.records[i];
      // (where the block log begins: written with every group, so that a
      // join stopped after any of them leaves a database a node can
      // start on)
      finishJoin(_shared, _writer, joined.head);
      if (progress)
         progress(Progress{.kind       = Progress::group,
                           .checkpoint = joined.head.header.blockNum,
                           .deltas     = _result.deltas});
      _head = std::move(joined.head);
      _waiting.clear();
      _waitingBytes = 0;
   }

   // The header that came with a delta is of the chain as far as this
   // join can tell: it builds on the header before, and if it is of the
   // trusted block's number it is the trusted block. True: it is the
   // trusted block.
   bool Join::link(const DeltaFrame& delta)
   {
      const auto& header = delta.nextHeader;
      const auto  block  = header.blockNum - 1;
      if (_lastHeader && *_lastHeader != header.previous)
         throw Fault("the header of block " + std::to_string(header.blockNum) +
                     " does not build on the header of block " + std::to_string(block));
      // (the hash of the header's bytes as they came)
      const auto& id = delta.nextId;
      if (_options.trustedHead)
      {
         const auto& trusted = *_options.trustedHead;
         const auto  number  = blockNumOf(trusted);
         if (header.blockNum == number && id != trusted)
            throw Fault("block " + std::to_string(number) + " of the peer's chain is " +
                        upperHex(id) + ", not the trusted block " + upperHex(trusted) +
                        ": nothing more of it is applied" + unvouched());
         if (header.blockNum > number)
            throw Fault("the stream is past the trusted block " + upperHex(trusted) +
                        " without having given it" + unvouched());
      }
      _lastHeader = id;
      return _options.trustedHead == std::optional{id};
   }

   // What an error that ends a join says of the state this join applied
   // before it
   std::string Join::unvouched() const
   {
      if (_head && _result.from != std::optional{_head->header.blockNum})
         return " (the state this join applied, to block " +
                std::to_string(_head->header.blockNum) + ", is the peer's word)";
      return {};
   }

   bool Join::frame(View frame, const OnProgress& progress)
   {
      auto tell = [&](const Progress& event)
      {
         if (progress)
            progress(event);
      };
      if (frame.empty())
         throw Fault("not a message of the state delta stream");
      switch (frame[0])
      {
         case frameSet:
         {
            if (_localHead || _taking || _whole || _head || _result.deltas != 0 ||
                !_waiting.empty() || !_options.fromSet || frame.size() < 41)
               throw Fault("a delta set where none comes");
            const auto  checkpoint = get32(frame, 1);
            Checksum256 id;
            std::memcpy(id.data(), frame.data() + 5, 32);
            const auto blockLen = static_cast<std::size_t>(get32(frame, 37));
            if (frame.size() < 41 + blockLen)
               throw Fault("a delta set that is cut short");
            const auto block = frame.subspan(41, blockLen);
            if (_options.attested && *_options.attested != std::pair{checkpoint, id})
               throw Fault("the delta set is the one at block " + std::to_string(checkpoint) +
                           ", " + hexOf(id) + ", not the attested one at block " +
                           std::to_string(_options.attested->first) + ", " +
                           hexOf(_options.attested->second) + ": nothing of it is applied");
            // A set was asked for from before a block (the one at that
            // block was refused): one that is not below it is not what
            // was asked for, whatever the node is. Without this a node
            // that does not heed `before` would be given the refused set
            // again, for ever.
            if (_options.setBefore && checkpoint >= *_options.setBefore)
               throw Fault("the delta set is at block " + std::to_string(checkpoint) +
                           ", which is not below block " + std::to_string(*_options.setBefore) +
                           ", where a set was asked for from before: nothing of it is applied");
            if (sha256(block.data(), block.size()) != id)
               throw Fault("the delta set's block is not the one its id names");
            const auto             rest = frame.subspan(41 + blockLen);
            const std::string_view text{reinterpret_cast<const char*>(rest.data()), rest.size()};
            auto                   schedule = Schedule::fromText(text);
            // Every delta's id, size and place are now known from the
            // block the id names.
            const auto directory = setDirectory(schedule.entries);
            if (schedule.checkpoint != std::optional{checkpoint} || schedule.entries.empty() ||
                !std::ranges::equal(directory, block))
               throw Fault("the delta set's state is not of the set");
            // The headers after the set must lead to the trusted block.
            if (const auto number = trustedNum(); number && checkpoint >= *number)
               throw Fault("the delta set is at block " + std::to_string(checkpoint) +
                           ", which is not below the trusted block " + std::to_string(*number) +
                           ": nothing of it is applied");
            std::error_code ec;
            std::filesystem::create_directories(_merged, ec);
            if (ec)
               throw Fault(_merged.string() + ": " + ec.message());
            _result.set = JoinedSet{.checkpoint = checkpoint,
                                    .id         = id,
                                    .deltas     = schedule.entries.size()};
            tell(Progress{.kind       = Progress::set,
                          .checkpoint = checkpoint,
                          .id         = id,
                          .deltas     = schedule.entries.size()});
            _taking.emplace();
            _taking->schedule  = std::move(schedule);
            _taking->directory = Bytes(block.begin(), block.end());
            return false;
         }
         case frameChunk:
         {
            if (!_taking || frame.size() < 9)
               throw Fault("a piece of a delta set where none comes");
            auto&       taken = *_taking;
            const auto& entry = taken.schedule.entries[taken.entry];
            const auto  index = static_cast<std::size_t>(get32(frame, 1));
            const auto  chunk = static_cast<std::size_t>(get32(frame, 5));
            const auto  bytes = frame.subspan(9);
            std::uint64_t had = 0;
            for (const auto& c : taken.chunks)
               had += c.second;
            const auto left = entry.file.ref.size - had;
            if (index != taken.entry || chunk != taken.chunks.size() ||
                bytes.size() != std::min<std::uint64_t>(left, site_files::chunkSize))
               throw Fault("not the next piece of the delta of blocks " +
                           std::to_string(entry.first) + " to " + std::to_string(entry.last));
            taken.chunks.push_back({sha256(bytes.data(), bytes.size()),
                                    static_cast<std::uint32_t>(bytes.size())});
            auto& set = *_result.set;
            set.bytes += bytes.size();
            if (!taken.file.is_open())
            {
               taken.path = _merged / (entry.name() + ".partial");
               taken.file.open(taken.path, std::ios::binary | std::ios::trunc);
               if (!taken.file)
                  throw Fault(taken.path.string() + ": cannot be written");
            }
            taken.file.write(reinterpret_cast<const char*>(bytes.data()),
                             static_cast<std::streamsize>(bytes.size()));
            if (!taken.file)
               throw Fault(taken.path.string() + ": cannot be written");
            if (had + bytes.size() == entry.file.ref.size)
            {
               // The file is whole: its tree must be the one the set links.
               taken.file.close();
               const bool written = !taken.file.fail();
               taken.file         = std::ofstream{};
               if (fileIdOfChunks(taken.chunks) != entry.file)
               {
                  std::error_code ec;
                  std::filesystem::remove(taken.path, ec);
                  throw Fault("the delta of blocks " + std::to_string(entry.first) + " to " +
                              std::to_string(entry.last) +
                              " is not the one the set names: nothing of the set is applied");
               }
               if (!written)
                  throw Fault(taken.path.string() + ": cannot be written");
               const auto      to = fileOf(_merged, entry.file.ref.id);
               std::error_code ec;
               std::filesystem::rename(taken.path, to, ec);
               if (ec)
                  throw Fault(to.string() + ": " + ec.message());
               taken.chunks.clear();
               ++taken.entry;
            }
            tell(Progress{.kind  = Progress::chunk,
                          .entry = index,
                          .of    = taken.schedule.entries.size(),
                          .bytes = set.bytes});
            if (taken.entry == taken.schedule.entries.size())
            {
               // Every delta of the set is here and checked. They are
               // applied when the delta of the set's last block has come:
               // the head must be one this node can name the delta of.
               const auto checkpoint = set.checkpoint;
               _whole                = std::move(_taking);
               _taking.reset();
               _expected = checkpoint;
               tell(Progress{.kind = Progress::setWhole, .checkpoint = checkpoint});
            }
            return false;
         }
         case frameDelta:
         {
            if (_taking)
               throw Fault("a block's delta before the delta set is whole");
            if (_whole)
            {
               // The delta of the checkpoint's own block: the set's state
               // has it already. It is kept, with what names it, in the
               // publication that makes the set's state the head.
               const auto delta    = readDeltaFrame(frame);
               const auto expected = _expected;
               if (delta.blockNum != expected || delta.nextHeader.blockNum != expected + 1)
                  throw Fault("block " + std::to_string(expected) +
                              ": not the delta of the delta set's last block");
               const bool found = link(delta);
               auto       taken = std::move(*_whole);
               _whole.reset();
               std::vector<Mapped> maps;
               std::vector<View>   slices;
               maps.reserve(taken.schedule.entries.size());
               for (const auto& entry : taken.schedule.entries)
               {
                  maps.emplace_back(fileOf(_merged, entry.file.ref.id));
                  slices.push_back(maps.back().view());
               }
               // (before the first thing of this join is applied)
               mark();
               // The node that starts on this database goes on merging
               // from here: the schedule is its own before the state is
               // (a join stopped between the two has no state and takes
               // a set again, which replaces this).
               const auto      sets = setsDirectory(_store);
               std::error_code ec;
               std::filesystem::create_directories(sets, ec);
               if (ec)
                  throw Fault(sets.string() + ": " + ec.message());
               char name[16];
               std::snprintf(name, sizeof(name), "%08x.set", expected);
               writeWhole(sets / name,
                          {reinterpret_cast<const char*>(taken.directory.data()),
                           taken.directory.size()});
               keepSchedule(sets, taken.schedule);
               const auto state   = stateFile(_store);
               auto       partial = state;
               partial.replace_extension("partial");
               writeWhole(partial, taken.schedule.toText());
               std::filesystem::rename(partial, state, ec);
               if (ec)
                  throw Fault(state.string() + ": " + ec.message());
               Joined joined;
               try
               {
                  joined = applySetWithHeadDelta(
                      _shared, _writer, slices, expected,
                      HeadDelta{delta.delta, &delta.nextHeader, &_store});
               }
               catch (std::exception& e)
               {
                  const std::string why = e.what();
                  if (why.find(setWithinChange) != std::string::npos)
                     _withinChange = expected;
                  // Nothing of the set is applied: the database is as it
                  // was, and has no join in it. What the set wrote before
                  // it was applied goes too, whatever it was refused for:
                  // its directory block, its schedule, the merge state
                  // and the files of its deltas. A node that started on
                  // this database would otherwise give the refused set to
                  // a joiner that asks.
                  if (!_localHead)
                  {
                     slices.clear();
                     maps.clear();
                     std::error_code gone;
                     std::filesystem::remove(sets / name, gone);
                     std::filesystem::remove(scheduleFile(sets, expected), gone);
                     std::filesystem::remove(state, gone);
                     for (const auto& entry : taken.schedule.entries)
                        std::filesystem::remove(fileOf(_merged, entry.file.ref.id), gone);
                     try
                     {
                        unmark();
                     }
                     catch (std::exception&)
                     {
                     }
                  }
                  throw Fault("the delta set at block " + std::to_string(expected) + ": " + why);
               }
               finishJoin(_shared, _writer, joined.head);
               auto& set = *_result.set;
               for (int i = 0; i < 3; ++i)
                  set.records[i] = joined.applied.records[i];
               _head = std::move(joined.head);
               ++_expected;
               _foundTrusted = found;
               tell(Progress{.kind = Progress::setApplied, .checkpoint = expected});
               return found;
            }
            if (_options.attested && !_localHead && !_head)
               throw Fault(
                   "the node gave no delta set where the attested one comes: nothing is applied");
            const auto delta    = readDeltaFrame(frame);
            const auto expected = _expected;
            if (delta.blockNum != expected)
               throw Fault("the stream gave block " + std::to_string(delta.blockNum) +
                           " where block " + std::to_string(expected) + " comes");
            if (delta.nextHeader.blockNum != expected + 1 ||
                delta.nextHeader.previousDelta != std::optional{delta.reference})
               throw Fault("block " + std::to_string(expected) +
                           ": the message's header does not name the message's delta");
            const bool found = link(delta);
            _result.deltaBytes += delta.delta.size();
            _waitingBytes += delta.delta.size();
            _waiting.push_back({Bytes(delta.delta.begin(), delta.delta.end()), delta.nextHeader});
            ++_expected;
            _foundTrusted = found;
            if (found || _waiting.size() >= _options.batch.deltas ||
                _waitingBytes >= _options.batch.bytes)
               apply(progress);
            return found;
         }
         case frameEnd:
            apply(progress);
            return true;
         case frameError:
            _failed = std::string{reinterpret_cast<const char*>(frame.data() + 1), frame.size() - 1};
            apply(progress);
            return true;
         default:
            throw Fault("not a message of the state delta stream");
      }
   }

   Synced Join::finish(std::vector<std::string>& notes)
   {
      auto synced = finishChecked(notes);
      // (for tests: the join has ended at its block and its mark is
      // still there)
      pauseFor("unmark");
      // The join ended as it should: the database is one a node starts
      // on, and whatever opens databases opens it.
      unmark();
      return synced;
   }

   Synced Join::finishChecked(std::vector<std::string>& notes)
   {
      if (_taking)
         throw Fault(_failed ? *_failed : "the stream ended before the delta set was whole");
      if (_whole)
         throw Fault(_failed ? *_failed
                             : "the stream ended before the delta of the delta set's last "
                               "block: nothing of the set is applied");
      _result.head = head();
      if (_failed)
         throw Fault(*_failed);
      // A join that was at the block before the trusted one when it began
      // (one that is run again after it ended) has nothing to take: the
      // stream gives the header of the trusted block only with the delta
      // of the block before it.
      const auto number   = trustedNum();
      const bool wasThere = number && _result.from && *_result.from + 1 >= *number;
      if (wasThere && _result.deltas == 0)
      {
         notes.push_back("the database was at block " + std::to_string(*_result.from) +
                         " already, at or past the block before the trusted block: nothing was "
                         "taken");
         return _result;
      }
      if (_options.trustedHead)
      {
         if (!_foundTrusted && (!_result.head || _result.head->second != *_options.trustedHead))
            throw Fault("the stream did not reach the trusted block " +
                        upperHex(*_options.trustedHead) + ": the state applied (to block " +
                        std::to_string(_result.head ? _result.head->first : 0) +
                        ") is the peer's word");
         return _result;
      }
      notes.push_back("no trusted head was given: the headers are linked to each other and taken "
                      "on the peer's word");
      return _result;
   }
   void pauseFor(std::string_view stage)
   {
      const char* text = std::getenv("PSINODE_TEST_DELTA_JOIN_PAUSE");
      if (!text)
         return;
      const std::string_view all{text};
      const auto             colon = all.find(':');
      if (colon == std::string_view::npos || all.substr(0, colon) != stage)
         return;
      PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Delta join: at " << stage;
      const auto ms = std::strtoull(std::string(all.substr(colon + 1)).c_str(), nullptr, 10);
      std::this_thread::sleep_for(std::chrono::milliseconds(ms));
   }
}  // namespace psibase::state_delta
