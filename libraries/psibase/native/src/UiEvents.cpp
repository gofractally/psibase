#include <psibase/UiEvents.hpp>

#include <psibase/check.hpp>
#include <psio/mutable_view.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <sys/mman.h>
#include <algorithm>
#include <bit>
#include <cassert>
#include <tuple>
#include <utility>

namespace psibase
{
   namespace
   {
      constexpr std::size_t page = 16384;
      // How far the write position goes before it is noted again for
      // giving memory back
      constexpr std::size_t releaseStep = std::size_t{1} << 20;

      std::size_t pageRound(std::size_t n)
      {
         return (n + page - 1) & ~(page - 1);
      }
   }  // namespace

   EventLimits& eventLimits()
   {
      static EventLimits limits;
      return limits;
   }

   std::uint64_t eventClockMs()
   {
      static const auto start = std::chrono::steady_clock::now();
      return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
                                            std::chrono::steady_clock::now() - start)
                                            .count());
   }

   // ---------------------------------------------------------------------
   // EventStream

   EventStream::EventStream(std::size_t capacity) : capacity_(pageRound(capacity))
   {
      int flags = MAP_PRIVATE | MAP_ANON;
#ifdef MAP_NORESERVE
      flags |= MAP_NORESERVE;
#endif
      // Address space only: a page is backed when it is first written.
      void* p = ::mmap(nullptr, capacity_, PROT_READ | PROT_WRITE, flags, -1, 0);
      check(p != MAP_FAILED, "cannot reserve the event stream");
      base_ = static_cast<char*>(p);
   }

   EventStream::~EventStream()
   {
      if (base_)
         ::munmap(base_, capacity_);
   }

   std::uint64_t EventStream::allocate(std::size_t size, char*& dest)
   {
      check(size <= capacity_, "more events than the event stream holds");
      auto pos = tail_;
      // A record is never split: what does not fit before the end starts
      // at the front
      if (pos % capacity_ + size > capacity_)
         pos += capacity_ - pos % capacity_;
      tail_ = pos + size;
      // Claimed before it is written: a reader that copies while this is
      // being written finds, when it asks afterwards, that it was. (After
      // the write position was taken back, this was claimed already.)
      if (tail_ > claimed_.load(std::memory_order_relaxed))
         claimed_.store(tail_, std::memory_order_seq_cst);
      dest = base_ + pos % capacity_;
      return pos;
   }

   void EventStream::release(std::uint64_t now, std::uint64_t lifetimeMs)
   {
      if (passed_.empty() ? tail_ >= freed_ + releaseStep
                          : tail_ >= passed_.back().pos + releaseStep)
         passed_.push_back({tail_, now});
      while (!passed_.empty() && passed_.front().time + lifetimeMs < now)
      {
         // Everything below this position was written by that time, so
         // every reader's time for it has passed: a reader that is still
         // copying it finds that out from the clock when it has copied.
         auto end = passed_.front().pos;
         passed_.pop_front();
         // Not what the writer has come round to since
         const auto claimed = claimed_.load(std::memory_order_relaxed);
         auto       begin   = freed_;
         if (claimed > capacity_ && begin < claimed - capacity_)
            begin = claimed - capacity_;
         begin = (begin + page - 1) & ~std::uint64_t{page - 1};
         end &= ~std::uint64_t{page - 1};
         if (end <= begin)
            continue;
         auto give = [&](std::size_t offset, std::size_t size)
         {
#ifdef __APPLE__
            ::madvise(base_ + offset, size, MADV_FREE);
#else
            ::madvise(base_ + offset, size, MADV_DONTNEED);
#endif
         };
         const std::size_t first = begin % capacity_;
         const std::size_t size  = end - begin;
         if (first + size <= capacity_)
            give(first, size);
         else
         {
            give(first, capacity_ - first);
            give(0, size - (capacity_ - first));
         }
         freed_ = end;
      }
   }

   // ---------------------------------------------------------------------
   // EventWriter

   EventWriter::EventWriter(EventStream& stream, std::uint64_t lifetimeMs)
       : stream_(stream), lifetimeMs_(lifetimeMs)
   {
   }

   EventWriter::~EventWriter()
   {
      if (auto abandon = std::exchange(onAbandon, nullptr))
         abandon();
   }

   void EventWriter::append(AccountNumber caller, EventKind kind, std::span<const char> event)
   {
      const auto record = static_cast<std::uint32_t>(streamRecordHeader + event.size());
      if (record > stream_.capacity())
         return;  // cannot be streamed at all (a stream smaller than one event)
      char*      dest = nullptr;
      const auto pos  = stream_.allocate(record, dest);
      std::memcpy(dest, &record, 4);
      std::memcpy(dest + 4, &caller.value, 8);
      std::memset(dest + 12, 0, 4);
      dest[12] = static_cast<char>(kind);
      std::memcpy(dest + streamRecordHeader, event.data(), event.size());
      // It goes on from the last record, unless the end of the ring (or
      // another block's writer) came between: then a new part begins
      if (parts_.empty() || parts_.back().pos + parts_.back().offsets.back() != pos)
      {
         auto& part = parts_.emplace_back();
         part.pos   = pos;
         // What a part holds is good from when its first record was
         // written: one look at the clock per part
         part.expires = eventClockMs() + lifetimeMs_;
         part.offsets.push_back(0);
      }
      parts_.back().offsets.push_back(parts_.back().offsets.back() + record);
      ++count_;
   }

   EventWriter::Mark EventWriter::mark() const
   {
      return {stream_.tail(), static_cast<std::uint32_t>(parts_.size()),
              parts_.empty() ? 0 : static_cast<std::uint32_t>(parts_.back().offsets.size() - 1)};
   }

   void EventWriter::rollback(const Mark& m)
   {
      // What was told to the hub belongs to a transaction that succeeded,
      // and a mark is of the transaction that is being undone: nothing
      // was handed over since it was made
      if (m.parts > parts_.size() ||
          (m.parts && m.records + 1 > parts_[m.parts - 1].offsets.size()))
         return;
      std::uint32_t dropped = 0;
      for (std::size_t i = m.parts; i < parts_.size(); ++i)
         dropped += static_cast<std::uint32_t>(parts_[i].offsets.size() - 1);
      parts_.resize(m.parts);
      if (!parts_.empty())
      {
         dropped += static_cast<std::uint32_t>(parts_.back().offsets.size() - 1 - m.records);
         parts_.back().offsets.resize(std::size_t{m.records} + 1);
      }
      if (dropped == 0)
         return;
      count_ -= dropped;
      // The next event is written where the failed transaction's first was
      stream_.rewind(m.tail);
   }

   std::vector<StreamedBlock> EventWriter::take()
   {
      auto parts = std::move(parts_);
      parts_.clear();
      for (auto& part : parts)
      {
         part.blockNum = blockNum;
         part.blockId  = blockId;
         part.previous = previous;
      }
      taken_ = count_;
      return parts;
   }

   bool copyRunInto(const EventStream&      stream,
                    const UiStreamRun&      run,
                    std::uint64_t           expires,
                    std::vector<char>&      buffer,
                    std::vector<BodyRange>& bodies)
   {
      // The first look at the clock: not worth copying what has expired
      if (eventClockMs() >= expires || !stream.intact(run.pos))
         return false;
      const auto begin = buffer.size();
      buffer.resize(begin + run.size);
      std::memcpy(buffer.data() + begin, stream.at(run.pos), run.size);
      // The second: what was copied was still good when the copy ended,
      // so it is what was put there
      if (eventClockMs() >= expires || !stream.intact(run.pos))
         return false;
      for (std::size_t at = begin; at + streamRecordHeader <= buffer.size();)
      {
         std::uint32_t size;
         std::uint64_t caller;
         std::memcpy(&size, buffer.data() + at, 4);
         std::memcpy(&caller, buffer.data() + at + 4, 8);
         const auto kind = static_cast<EventKind>(static_cast<unsigned char>(buffer[at + 12]));
         // The node wrote these, the dispatch thread found the event well
         // formed, and the copy is intact; this guards against a bug, not
         // against a client
         if (size < streamRecordHeader || at + size > buffer.size() ||
             static_cast<std::uint32_t>(kind) >= numEventKinds)
            return false;
         std::span<char> bytes{buffer.data() + at + streamRecordHeader,
                               size - streamRecordHeader};
         // Who emitted it and its kind, into this copy
         auto type = psio::pssz_view<UiEvent>{std::span<const char>{bytes}}.body()->type() &
                     eventTypeBits;
         psio::mutable_view<UiEvent, psio::pssz> writable{bytes};
         auto                                    mine = writable.template get<1>().get();
         if (!mine.template get<0>().set(AccountNumber{caller}) ||
             !mine.template get<1>().set(type | eventKindBit(kind)))
            return false;
         auto body = psio::pssz_view<UiEvent>{std::span<const char>{bytes}}.body().bytes();
         bodies.push_back({static_cast<std::size_t>(body.data() - buffer.data()), body.size()});
         at += size;
      }
      return true;
   }

   bool copyRun(const EventStream&          stream,
                const UiStreamRun&          run,
                std::uint64_t               expires,
                std::vector<char>&          scratch,
                std::vector<std::uint32_t>& sizes,
                std::vector<char>&          bodies)
   {
      scratch.clear();
      std::vector<BodyRange> ranges;
      if (!copyRunInto(stream, run, expires, scratch, ranges))
         return false;
      for (const auto& r : ranges)
      {
         sizes.push_back(static_cast<std::uint32_t>(r.size));
         bodies.insert(bodies.end(), scratch.begin() + r.offset,
                       scratch.begin() + r.offset + r.size);
      }
      return true;
   }

   // ---------------------------------------------------------------------
   // UiEventDispatcher

   UiEventDispatcher::UiEventDispatcher(std::size_t streamBytes) : stream_(streamBytes) {}

   void UiEventDispatcher::link(std::uint32_t index, bool add)
   {
      auto& sub = subs[index];
      auto  one = [&](const Topic& topic, std::uint64_t mask)
      {
         if (add)
         {
            topics[topic].push_back({index, mask});
         }
         else if (auto pos = topics.find(topic); pos != topics.end())
         {
            std::erase_if(pos->second, [&](const Entry& e) { return e.subscriber == index; });
            if (pos->second.empty())
               topics.erase(pos);
         }
      };
      for (const auto& filter : sub.filters)
      {
         if (filter.mask == 0)
            continue;
         // Public events, and the ones that name the account this filter
         // reads as
         one(Topic{filter.service.value, 0}, filter.mask);
         if (filter.user.value != 0)
            one(Topic{filter.service.value, filter.user.value}, filter.mask);
      }
   }

   void UiEventDispatcher::remove(std::uint32_t index)
   {
      link(index, false);
      if (auto pos = bySink.find(subs[index].key); pos != bySink.end())
      {
         std::erase(pos->second, index);
         if (pos->second.empty())
            bySink.erase(pos);
      }
      subs[index] = Subscriber{};
      freeSubs.push_back(index);
   }

   std::vector<std::uint32_t> UiEventDispatcher::subscribe(
       const std::shared_ptr<UiEventSink>& sink,
       const UiSubscription&               subscription)
   {
      // A subscription the sink already has, named again, goes on: it is
      // not new, and is not given again the blocks it has had. (The set is
      // replaced as a whole each time one subscription of a socket changes.)
      std::vector<std::uint32_t> had;
      if (auto pos = bySink.find(sink.get()); pos != bySink.end())
         for (auto index : pos->second)
            had.push_back(subs[index].sub);
      unsubscribe(sink.get());
      std::vector<std::uint32_t> added;
      if (subscription.filters.empty())
         return added;
      // One subscriber per subscription number; within one, one entry per
      // service and account: masks of one named twice are joined
      auto filters = subscription.filters;
      std::sort(filters.begin(), filters.end(),
                [](const auto& a, const auto& b)
                { return std::tie(a.sub, a.service.value, a.user.value) <
                         std::tie(b.sub, b.service.value, b.user.value); });
      for (std::size_t i = 0; i < filters.size();)
      {
         std::uint32_t index;
         if (!freeSubs.empty())
         {
            index = freeSubs.back();
            freeSubs.pop_back();
         }
         else
         {
            index = static_cast<std::uint32_t>(subs.size());
            subs.emplace_back();
         }
         auto& sub = subs[index];
         sub.sink  = sink;
         sub.key   = sink.get();
         sub.sub   = filters[i].sub;
         sub.from  = 0;
         sub.filters.clear();
         for (; i < filters.size() && filters[i].sub == sub.sub; ++i)
         {
            // The latest start asked for is the one that holds
            sub.from = std::max(sub.from, filters[i].from);
            if (!sub.filters.empty() && sub.filters.back().service == filters[i].service &&
                sub.filters.back().user == filters[i].user)
               sub.filters.back().mask |= filters[i].mask;
            else
               sub.filters.push_back(filters[i]);
         }
         bySink[sub.key].push_back(index);
         link(index, true);
         // 0 is the number of subscriptions that have none: one more
         // service under it is something new
         if (sub.sub == 0 || std::find(had.begin(), had.end(), sub.sub) == had.end())
            added.push_back(index);
      }
      return added;
   }

   void UiEventDispatcher::unsubscribe(const UiEventSink* sink)
   {
      if (auto pos = bySink.find(sink); pos != bySink.end())
      {
         auto indexes = pos->second;
         for (auto index : indexes)
            remove(index);
      }
   }

   namespace
   {
      // Whether a filter is to be sent this event (already prepared)
      bool wants(const UiEventFilter&             filter,
                 std::uint64_t                    service,
                 std::uint64_t                    type,
                 psio::pssz_view<UiEvent> const&  event)
      {
         if (filter.service.value != service || !eventMatches(type, filter.mask))
            return false;
         auto audience = event.audience();
         if (auto readers = audience.template get_if<EventReaders>())
         {
            if (filter.user.value == 0)
               return false;
            for (auto account : readers->accounts())
               if (account.unpack().value == filter.user.value)
                  return true;
            return false;
         }
         if (auto key = audience.template get_if<EventKey>())
            return key->unpack().isPublic();
         return false;
      }
   }  // namespace

   namespace
   {
      // A record of stream memory, read where it lies
      struct StreamRecord
      {
         std::uint64_t         service = 0;
         EventKind             kind    = EventKind::ui;
         std::span<const char> event;
      };
      StreamRecord recordAt(const EventStream& stream, const StreamedBlock& block, std::uint32_t i)
      {
         auto         p    = stream.at(block.pos + block.offsets[i]);
         auto         size = block.offsets[i + 1] - block.offsets[i];
         StreamRecord r;
         std::memcpy(&r.service, p + 4, 8);
         r.kind  = static_cast<EventKind>(static_cast<unsigned char>(p[12]));
         r.event = {p + streamRecordHeader, size - streamRecordHeader};
         return r;
      }
      // Whether the bytes are an event the node delivers: a well-formed
      // UiEvent with exactly one type bit, of a kind there is. `type` is
      // then its type as a subscriber is told it.
      bool wellFormed(const StreamRecord& r, std::uint64_t& type)
      {
         auto event = psio::validated_pssz_view<UiEvent>(r.event);
         if (!event)
            return false;
         auto bit = event->body()->type() & eventTypeBits;
         if (!std::has_single_bit(bit) || static_cast<std::uint32_t>(r.kind) >= numEventKinds)
            return false;
         type = bit | eventKindBit(r.kind);
         return true;
      }
   }  // namespace

   bool UiEventDispatcher::give(std::uint32_t                  index,
                                const StreamedBlock&           block,
                                std::span<const std::uint32_t> events)
   {
      auto& sub  = subs[index];
      auto  sink = sub.sink.lock();
      if (!sink)
         return false;
      // Records that lie one after another are one run
      runs.clear();
      for (auto e : events)
      {
         const auto begin = block.offsets[e];
         const auto end   = block.offsets[e + 1];
         if (!runs.empty() && runs.back().pos + runs.back().size == block.pos + begin)
            runs.back().size += end - begin;
         else
            runs.push_back({block.pos + begin, end - begin});
      }
      if (!sink->uiEvents(UiStreamEvents{.block   = block.blockNum,
                                         .sub     = sub.sub,
                                         .runs    = runs,
                                         .expires = block.expires,
                                         .stream  = &stream_}))
         return false;
      if (trackBlock && block.blockNum == trackBlock)
         given.try_emplace(sink.get(), sink);
      return true;
   }

   bool UiEventDispatcher::replay(std::uint32_t index, const StreamedBlock& block)
   {
      auto& sub = subs[index];
      if (sub.sink.expired())
         return false;
      if (!stream_.intact(block.pos) || eventClockMs() >= block.expires)
         return false;
      const auto                 n = static_cast<std::uint32_t>(block.offsets.size() - 1);
      std::vector<std::uint32_t> picked;
      for (std::uint32_t i = 0; i < n; ++i)
      {
         if (!block.valid[i])
            continue;
         auto          record = recordAt(stream_, block, i);
         std::uint64_t type   = 0;
         if (!wellFormed(record, type))
            continue;
         auto event = psio::pssz_view<UiEvent>{record.event};
         for (const auto& filter : sub.filters)
         {
            if (wants(filter, record.service, type, event))
            {
               picked.push_back(i);
               break;
            }
         }
      }
      // The chain thread may have written over it while it was read here:
      // then what was read is not to be trusted
      if (!stream_.intact(block.pos))
         return false;
      if (picked.empty())
         return true;
      return give(index, block, picked);
   }

   void UiEventDispatcher::match(const Topic& topic, std::uint64_t type, std::uint32_t event)
   {
      auto pos = topics.find(topic);
      if (pos == topics.end())
         return;
      for (const auto& entry : pos->second)
      {
         if (!eventMatches(type, entry.mask))
            continue;
         auto& sub = subs[entry.subscriber];
         // A subscription that starts after this block (its query already
         // read the block's effects)
         if (sub.from > dispatching)
            continue;
         // Events are visited in order, so one that was just recorded for
         // this subscriber (it is in the audience twice) is the last one.
         if (sub.last == event)
            continue;
         sub.last = event;
         if (sub.matches++ == 0)
            touched.push_back(entry.subscriber);
         matches.push_back({entry.subscriber, event});
      }
   }

   bool UiEventDispatcher::deliver(StreamedBlock& streamed)
   {
      dispatching   = streamed.blockNum;
      const auto  n = static_cast<std::uint32_t>(streamed.offsets.size() - 1);

      // Who is sent which. Each event is checked here, where it lies, and
      // is not changed.
      matches.clear();
      touched.clear();
      streamed.valid.assign(n, false);
      for (std::uint32_t i = 0; i < n; ++i)
      {
         auto          record = recordAt(stream_, streamed, i);
         std::uint64_t type   = 0;
         if (!wellFormed(record, type))
            continue;
         streamed.valid[i] = true;
         if (topics.empty())
            continue;
         auto event    = psio::pssz_view<UiEvent>{record.event};
         auto service  = record.service;
         auto audience = event.audience();
         if (auto readers = audience.template get_if<EventReaders>())
         {
            for (auto account : readers->accounts())
            {
               // The empty account stands for public in a Topic: an
               // event that names it is not thereby public.
               if (auto value = account.unpack().value)
                  match(Topic{service, value}, type, i);
            }
         }
         else if (auto key = audience.template get_if<EventKey>())
         {
            // The key of all zeros is public. Any other names a group,
            // which is delivered to nobody until the node can encrypt
            // to it (gofractally/psibase#2311, section 14).
            if (key->unpack().isPublic())
               match(Topic{service, 0}, type, i);
         }
      }

      // The chain thread writes stream memory while this thread reads it.
      // If it came all the way round to this part meanwhile, what was
      // read above is not what was put there: nobody is given any of it.
      if (!stream_.intact(streamed.pos) || eventClockMs() >= streamed.expires)
      {
         for (auto index : touched)
         {
            subs[index].matches = 0;
            subs[index].last    = ~std::uint32_t{0};
         }
         return false;
      }

      // Each subscriber's events, in order, side by side
      std::uint32_t slots = 0;
      for (auto index : touched)
      {
         auto& sub  = subs[index];
         sub.cursor = slots;
         sub.filled = 0;
         slots += sub.matches;
      }
      std::vector<std::uint32_t> events(slots);
      for (const auto& m : matches)
      {
         auto& sub = subs[m.subscriber];
         events[sub.cursor + sub.filled++] = m.event;
      }
      // `touched` is copied: a sink that cannot take its events is
      // unsubscribed, which changes the subscriptions
      // Not always the same connections first: where the round starts
      // moves on with every part
      auto served = touched;
      if (!served.empty())
         std::rotate(served.begin(), served.begin() + rotation++ % served.size(), served.end());
      for (auto index : served)
      {
         auto& sub = subs[index];
         if (!sub.key)
            continue;  // removed with its sink, a moment ago
         std::span<const std::uint32_t> mine{events.data() + sub.cursor, sub.matches};
         sub.matches = 0;
         sub.last    = ~std::uint32_t{0};
         auto sink   = sub.sink.lock();
         if (!sink)
         {
            remove(index);
         }
         else if (!give(index, streamed, mine))
         {
            // The sink is too far behind: every subscription of it ends
            unsubscribe(sink.get());
            given.erase(sink.get());
            sink->uiReset(streamed.blockNum, true);
         }
      }
      return true;
   }

   bool checkedRecord(const EventStream&   stream,
                      const StreamedBlock& part,
                      std::uint32_t        i,
                      AccountNumber&       caller,
                      EventKind&           kind,
                      std::vector<char>&   out)
   {
      if (i + 1 >= part.offsets.size() || i >= part.valid.size() || !part.valid[i])
         return false;
      auto record = recordAt(stream, part, i);
      out.assign(record.event.begin(), record.event.end());
      if (!stream.intact(part.pos))
         return false;
      auto event = psio::validated_pssz_view<UiEvent>(std::span<const char>{out});
      if (!event)
         return false;
      auto type = event->body()->type() & eventTypeBits;
      if (!std::has_single_bit(type) || static_cast<std::uint32_t>(record.kind) >= numEventKinds)
         return false;
      caller = AccountNumber{record.service};
      kind   = record.kind;
      psio::mutable_view<UiEvent, psio::pssz> writable{std::span<char>{out}};
      auto                                    body = writable.template get<1>().get();
      return body.template get<0>().set(caller) &&
             body.template get<1>().set(type | eventKindBit(kind));
   }

   std::size_t UiEventDispatcher::shed(BlockNum block)
   {
      std::vector<std::pair<std::size_t, std::shared_ptr<UiEventSink>>> all;
      for (const auto& [key, indexes] : bySink)
         if (auto sink = subs[indexes.front()].sink.lock())
            all.push_back({sink->uiBacklog(), std::move(sink)});
      if (all.empty())
         return 0;
      const auto n = std::max<std::size_t>(1, all.size() / 100);
      std::partial_sort(all.begin(), all.begin() + n, all.end(),
                        [](const auto& a, const auto& b) { return a.first > b.first; });
      for (std::size_t i = 0; i < n; ++i)
      {
         auto& sink = all[i].second;
         unsubscribe(sink.get());
         given.erase(sink.get());
         sink->uiReset(block, true);
      }
      return n;
   }

   void UiEventDispatcher::reset(BlockNum after)
   {
      // Once per sink, whatever it is subscribed to
      std::vector<std::shared_ptr<UiEventSink>> live;
      std::vector<const UiEventSink*>           dead;
      for (const auto& [key, indexes] : bySink)
      {
         if (auto sink = subs[indexes.front()].sink.lock())
            live.push_back(std::move(sink));
         else
            dead.push_back(key);
      }
      for (auto key : dead)
         unsubscribe(key);
      for (auto& sink : live)
         sink->uiReset(after, false);
   }

   std::size_t eventsOfBlockHeader(std::vector<char>&             header,
                                   BlockNum                       block,
                                   std::uint32_t                  sub,
                                   std::span<const std::uint32_t> bodySizes)
   {
      // [u8 which message][u32 size of the record's fixed part][u32 block]
      // [u32 sub][u32 where the list begins] and the list: [u32 where body
      // i begins] * n, the bodies after.
      static constexpr std::size_t fixed = 1 + 4 + 4 + 4 + 4;
      const auto                   n     = static_cast<std::uint32_t>(bodySizes.size());
      header.resize(fixed + std::size_t{n} * 4);
      static_assert(
          std::is_same_v<std::variant_alternative_t<1, EventSocketMessage>, EventsOfBlock>);
      header[0] = 1;  // which alternative of EventSocketMessage
      std::uint32_t listAt = 4 + 4 + 4;  // the fixed part, and where the list is in it
      std::memcpy(header.data() + 1, &listAt, 4);
      std::memcpy(header.data() + 5, &block, 4);
      std::memcpy(header.data() + 9, &sub, 4);
      std::memcpy(header.data() + 13, &listAt, 4);
      std::uint32_t at  = n * 4;  // from the start of the list
      std::size_t   pos = fixed;
      for (auto size : bodySizes)
      {
         std::memcpy(header.data() + pos, &at, 4);
         pos += 4;
         at += size;
      }
      return fixed + at;
   }

   // ---------------------------------------------------------------------
   // UiEventHub

   UiEventHub::UiEventHub(std::size_t streamBytes, std::uint64_t lifetimeMs)
       : lifetimeMs_(lifetimeMs), dispatcher(streamBytes)
   {
      dispatcher.lifetimeMs = lifetimeMs;
   }

   UiEventHub::~UiEventHub() = default;

   void UiEventHub::start(Post post)
   {
      std::lock_guard l{mutex};
      post_ = std::move(post);
      enabled_.store(true, std::memory_order_relaxed);
   }

   void UiEventHub::stop()
   {
      std::lock_guard l{mutex};
      enabled_.store(false, std::memory_order_relaxed);
      post_ = nullptr;
   }

   bool UiEventHub::post(std::function<void()> f)
   {
      // Held while posting: stop() returns only when nothing more will be
      // posted. The function posted runs later, without it.
      std::lock_guard l{mutex};
      if (!post_)
         return false;
      post_(std::move(f));
      return true;
   }

   std::unique_ptr<EventWriter> UiEventHub::open()
   {
      if (!enabled())
         return nullptr;
      // Only the stream memory of the dispatcher is the chain thread's
      return std::make_unique<EventWriter>(dispatcher.stream(), lifetimeMs_);
   }

   void UiEventHub::forgetExpired()
   {
      // Oldest first: what has expired or been written over is not kept
      const auto now = eventClockMs();
      while (!recent.empty() &&
             (now >= recent.front().expires || !dispatcher.stream().intact(recent.front().pos)))
         recent.pop_front();
   }

   std::vector<StreamedBlock> UiEventHub::takeRest(EventWriter& block)
   {
      auto parts = block.take();
      if (!block.streamToken)
         block.streamToken = tokens.fetch_add(1, std::memory_order_relaxed) + 1;
      // Memory behind what has expired goes back to the system
      const auto now = eventClockMs();
      dispatcher.stream().release(now, lifetimeMs_);
      for (auto& part : parts)
         part.told = now;
      return parts;
   }

   void UiEventHub::stream(EventWriter& block)
   {
      if (block.pending() == 0 || !enabled())
         return;
      auto parts = takeRest(block);
      if (!block.onAbandon)
         block.onAbandon = [weak = weak_from_this(), token = block.streamToken]
         {
            if (auto self = weak.lock())
               self->post([self, token] { self->abandoned(token); });
         };
      post([self = shared_from_this(), token = block.streamToken, blockNum = block.blockNum,
            previous = block.previous, parts = std::move(parts)]() mutable
           {
              self->begin(token, blockNum, previous);
              for (auto& p : parts)
                 self->part(std::move(p));
              self->forgetExpired();
           });
   }

   void UiEventHub::publish(std::unique_ptr<EventWriter> block)
   {
      auto parts = takeRest(*block);
      // It is finished: the writer going away takes nothing back
      block->onAbandon = nullptr;
      post([self = shared_from_this(), token = block->streamToken, blockNum = block->blockNum,
            blockId = block->blockId, previous = block->previous,
            parts = std::move(parts)]() mutable
           {
              self->begin(token, blockNum, previous);
              for (auto& p : parts)
                 self->part(std::move(p));
              // Not the block after the last finished one
              const bool fork = self->haveLast && previous != self->lastId;
              if (self->cur.deferred)
              {
                 // What is kept is of another fork. Its subscribers read
                 // again, and are then given this block whole.
                 self->recent.clear();
                 self->dispatcher.reset(blockNum - 1);
                 auto held = std::move(self->cur.held);
                 for (auto& p : held)
                    if (!self->cur.lost)
                       self->deliverNow(std::move(p));
              }
              else if (fork)
              {
                 // The head moved under a block that was being streamed
                 self->cur.lost = true;
              }
              if (self->cur.lost)
              {
                 // Part of it reached nobody: everyone reads again, now
                 // that the block is in what they read
                 self->recent.clear();
                 self->dispatcher.reset(blockNum);
              }
              self->cur                   = {};
              self->dispatcher.trackBlock = 0;
              self->dispatcher.given.clear();
              self->haveLast = true;
              self->lastNum  = blockNum;
              self->lastId   = blockId;
              self->forgetExpired();
           });
   }

   void UiEventHub::begin(std::uint64_t token, BlockNum blockNum, const Checksum256& previous)
   {
      if (cur.active && cur.token == token)
         return;
      // Another block was being streamed and was not finished: it was
      // given up (word of that may still be on its way)
      if (cur.active)
         abandonCurrent();
      cur          = {};
      cur.active   = true;
      cur.token    = token;
      cur.blockNum = blockNum;
      cur.previous = previous;
      cur.deferred = haveLast && previous != lastId;
      dispatcher.given.clear();
      dispatcher.trackBlock = cur.deferred ? 0 : blockNum;
   }

   void UiEventHub::part(StreamedBlock&& p)
   {
      if (cur.lost)
         return;
      if (cur.deferred)
         cur.held.push_back(std::move(p));
      else
         deliverNow(std::move(p));
   }

   void UiEventHub::deliverNow(StreamedBlock&& p)
   {
      p.first = cur.delivered == 0;
      // How far behind the chain thread this thread is. (A block that was
      // held back for a fork switch is late by design.)
      if (p.told && !cur.deferred)
      {
         const auto now = eventClockMs();
         if (now > p.told + eventLimits().lagBudgetMs.load(std::memory_order_relaxed))
         {
            // Over the budget: the connections with the most waiting go,
            // and nobody new comes in, until a part is on time again
            overloaded_.store(true, std::memory_order_relaxed);
            shed_.fetch_add(dispatcher.shed(p.blockNum), std::memory_order_relaxed);
         }
         else
            overloaded_.store(false, std::memory_order_relaxed);
      }
      if (!dispatcher.deliver(p))
      {
         // It expired or was written over before this thread came to it:
         // nobody is served the rest of the block, and everyone reads
         // again when it is finished
         cur.lost = true;
         return;
      }
      ++cur.delivered;
      if (tap)
         tap(p, dispatcher.stream());
      recent.push_back(std::move(p));
   }

   void UiEventHub::abandonCurrent()
   {
      // Exactly the connections that were sent part of it
      auto given = std::move(dispatcher.given);
      dispatcher.given.clear();
      dispatcher.trackBlock = 0;
      for (auto& [key, weak] : given)
         if (auto sink = weak.lock())
            sink->uiReset(cur.blockNum - 1, false);
      // A block that was held back has nothing among the recent ones
      if (!cur.deferred)
         while (!recent.empty() && recent.back().blockNum == cur.blockNum)
            recent.pop_back();
      cur = {};
   }

   void UiEventHub::abandoned(std::uint64_t token)
   {
      if (cur.active && cur.token == token)
         abandonCurrent();
   }

   BlockNum UiEventHub::newest() const
   {
      return cur.active && !cur.deferred && cur.delivered ? cur.blockNum : lastNum;
   }

   void UiEventHub::headChanged(BlockNum blockNum, const Checksum256& blockId)
   {
      if (!enabled())
         return;
      post([self = shared_from_this(), blockNum, blockId]
           {
              if (self->haveLast && self->lastId == blockId)
                 return;
              self->haveLast = true;
              self->lastNum  = blockNum;
              self->lastId   = blockId;
              self->recent.clear();
              self->dispatcher.reset(blockNum);
              // A block being streamed on the old head: everyone has just
              // been told to read again, and nothing of it is kept
              if (self->cur.active && !self->cur.deferred)
              {
                 self->cur.lost = true;
                 self->dispatcher.given.clear();
                 self->dispatcher.trackBlock = 0;
              }
           });
   }

   void UiEventHub::subscribe(std::shared_ptr<UiEventSink> sink, UiSubscription subscription)
   {
      post([self = shared_from_this(), sink = std::move(sink),
            subscription = std::move(subscription)]
           {
              auto added    = self->dispatcher.subscribe(sink, subscription);
              bool fromNext = false;
              self->forgetExpired();
              // A block that is being streamed is given from its start
              const auto newest = self->newest();
              for (auto index : added)
              {
                 auto from = self->dispatcher.from(index);
                 if (from == 0)
                 {
                    fromNext = true;
                    continue;
                 }
                 // Starts at a block already dispatched: it is given those
                 // blocks from the ones kept, or told they are gone
                 if (from > newest)
                    continue;
                 // The oldest block that is still there from its start
                 const auto oldest = self->recent.empty()        ? newest + 1
                                     : self->recent.front().first ? self->recent.front().blockNum
                                                                  : self->recent.front().blockNum + 1;
                 if (from < oldest)
                 {
                    sink->uiGap(self->dispatcher.sub(index), oldest);
                    continue;
                 }
                 for (const auto& block : self->recent)
                 {
                    if (block.blockNum >= from && !self->dispatcher.replay(index, block))
                       break;
                 }
              }
              // A subscription with no starting block is told where it
              // starts, and is given what the block after that has brought
              // so far
              if (fromNext)
              {
                 sink->uiSubscribed(self->lastNum);
                 if (newest != self->lastNum)
                 {
                    bool whole = false;
                    for (const auto& block : self->recent)
                       whole = whole || (block.blockNum == newest && block.first);
                    for (auto index : added)
                    {
                       if (self->dispatcher.from(index) != 0)
                          continue;
                       if (!whole)
                       {
                          sink->uiGap(self->dispatcher.sub(index), newest + 1);
                          continue;
                       }
                       for (const auto& block : self->recent)
                          if (block.blockNum == newest && !self->dispatcher.replay(index, block))
                             break;
                    }
                 }
              }
           });
   }

   void UiEventHub::unsubscribe(const UiEventSink* sink)
   {
      post([self = shared_from_this(), sink] { self->dispatcher.unsubscribe(sink); });
   }
}  // namespace psibase
