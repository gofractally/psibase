#include <psibase/UiEvents.hpp>

#include <psibase/check.hpp>
#include <psio/mutable_view.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <sys/mman.h>
#include <algorithm>
#include <bit>
#include <cassert>
#include <cstdio>
#include <cstdlib>
#include <stdexcept>
#include <tuple>

namespace psibase
{
   namespace
   {
      constexpr std::size_t page = 16384;
      // How far the tail goes before the place is noted for giving memory
      // back
      constexpr std::size_t releaseStep = std::size_t{1} << 20;

      std::size_t pageRound(std::size_t n)
      {
         return (n + page - 1) & ~(page - 1);
      }

      void putHeader(char*         p,
                     std::uint32_t size,
                     std::uint64_t service,
                     std::uint8_t  kind,
                     EventRecord   type,
                     std::uint8_t  pad,
                     std::uint8_t  flags)
      {
         std::memcpy(p, &size, 4);
         std::memcpy(p + 4, &service, 8);
         p[12] = static_cast<char>(kind);
         p[13] = static_cast<char>(type);
         p[14] = static_cast<char>(pad);
         p[15] = static_cast<char>(flags);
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

   char* EventStream::record(EventRecord   type,
                             std::uint64_t service,
                             std::uint8_t  kind,
                             std::uint8_t  flags,
                             std::size_t   size,
                             std::uint8_t  pad)
   {
      assert(size >= streamRecordHeader && size % 16 == 0 && size <= capacity_);
      auto pos = tail_;
      auto at  = pos % capacity_;
      // Claimed before it is written: a reader that reads while this is
      // being written finds, when it asks afterwards, that it was. (After
      // the tail was taken back, this may be claimed already.)
      auto claim = [&](std::uint64_t end)
      {
         if (end > claimed_.load(std::memory_order_relaxed))
            claimed_.store(end, std::memory_order_seq_cst);
      };
      if (at + size > capacity_)
      {
         // A record is never split: what does not fit before the end
         // starts at the front, and the rest of the ring says so. (Every
         // record is a multiple of 16 bytes, and so is what is left.)
         const auto rest = capacity_ - at;
         claim(pos + rest + size);
         putHeader(base_ + at, static_cast<std::uint32_t>(rest), 0, 0, EventRecord::pad, 0, 0);
         pos += rest;
         at = 0;
      }
      else
         claim(pos + size);
      tail_ = pos + size;
      putHeader(base_ + at, static_cast<std::uint32_t>(size), service, kind, type, pad, flags);
      return base_ + at + streamRecordHeader;
   }

   std::uint64_t EventStream::event(AccountNumber         caller,
                                    EventKind             kind,
                                    std::span<const char> event)
   {
      const auto size = eventRecordSize(event.size());
      auto       dest = record(EventRecord::event, caller.value, static_cast<std::uint8_t>(kind), 0,
                               size,
                               static_cast<std::uint8_t>(size - streamRecordHeader - event.size()));
      std::memcpy(dest, event.data(), event.size());
      return tail_ - size;
   }

   void EventStream::release(std::uint64_t now, std::uint64_t lifetimeMs, std::uint64_t keep)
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
         // What a reader that loses nothing has not read stays, and is
         // looked at again the next time
         if (end > keep)
            break;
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

   namespace
   {
      // The type a subscriber is sent for an event that is well formed:
      // its one event bit, the bit of the kind it was emitted with, and,
      // of whatever else the service wrote in the top byte, the notify
      // mark where the privacy rule keeps it (UiEvent.hpp, eventKeptMark:
      // a UI event whose audience is named readers, and no other).
      std::uint64_t deliveredType(const psio::pssz_view<UiEvent>& event, EventKind kind)
      {
         const std::uint64_t written  = event.body()->type();
         auto                audience = event.audience();
         bool                named    = false;
         if (auto readers = audience.template get_if<EventReaders>())
            named = true;
         return (written & eventTypeBits) | eventKindBit(kind) |
                eventKeptMark(written, kind, named);
      }
   }  // namespace

   bool copyRun(const EventStream&          stream,
                const UiStreamRun&          run,
                std::uint64_t               expires,
                std::vector<char>&          scratch,
                std::vector<std::uint32_t>& sizes,
                std::vector<char>&          bodies)
   {
      // The first look at the clock: not worth copying what has expired
      if (eventClockMs() >= expires || !stream.intact(run.pos))
         return false;
      scratch.resize(run.size);
      std::memcpy(scratch.data(), stream.at(run.pos), run.size);
      // The second: what was copied was still good when the copy ended,
      // so it is what was put there
      if (eventClockMs() >= expires || !stream.intact(run.pos))
         return false;
      for (std::size_t at = 0; at + streamRecordHeader <= scratch.size();)
      {
         std::uint32_t size;
         std::uint64_t caller;
         std::memcpy(&size, scratch.data() + at, 4);
         std::memcpy(&caller, scratch.data() + at + 4, 8);
         const auto kind =
             static_cast<EventKind>(static_cast<unsigned char>(scratch[at + 12]));
         const auto pad = static_cast<unsigned char>(scratch[at + 14]);
         // The node wrote these, the dispatch thread found the event well
         // formed, and the copy is intact; this guards against a bug, not
         // against a client
         if (size < streamRecordHeader + pad || at + size > scratch.size() ||
             static_cast<EventRecord>(scratch[at + 13]) != EventRecord::event ||
             static_cast<std::uint32_t>(kind) >= numEventKinds)
            return false;
         std::span<char> bytes{scratch.data() + at + streamRecordHeader,
                               size - streamRecordHeader - pad};
         // Who emitted it, its kind and what is kept of its mark, into
         // this copy
         auto type = deliveredType(psio::pssz_view<UiEvent>{std::span<const char>{bytes}}, kind);
         psio::mutable_view<UiEvent, psio::pssz> writable{bytes};
         auto                                    mine = writable.template get<1>().get();
         if (!mine.template get<0>().set(AccountNumber{caller}) ||
             !mine.template get<1>().set(type))
            return false;
         auto body = psio::pssz_view<UiEvent>{std::span<const char>{bytes}}.body().bytes();
         sizes.push_back(static_cast<std::uint32_t>(body.size()));
         bodies.insert(bodies.end(), body.begin(), body.end());
         at += size;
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
         r.kind = static_cast<EventKind>(static_cast<unsigned char>(p[12]));
         // What is read here may have been written over (the caller asks
         // afterwards): nothing is taken on trust
         const auto pad = static_cast<unsigned char>(p[14]);
         r.event        = {p + streamRecordHeader,
                           size >= streamRecordHeader + pad ? size - streamRecordHeader - pad : 0};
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
         type = deliveredType(*event, r.kind);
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
                                         .time    = block.time,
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
      auto served = touched;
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
            sink->uiEnded(streamed.blockNum, "queue full");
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
      auto bit = event->body()->type() & eventTypeBits;
      if (!std::has_single_bit(bit) || static_cast<std::uint32_t>(record.kind) >= numEventKinds)
         return false;
      caller          = AccountNumber{record.service};
      kind            = record.kind;
      const auto type = deliveredType(*event, kind);
      psio::mutable_view<UiEvent, psio::pssz> writable{std::span<char>{out}};
      auto                                    body = writable.template get<1>().get();
      return body.template get<0>().set(caller) && body.template get<1>().set(type);
   }

   std::size_t UiEventDispatcher::prune()
   {
      std::vector<const UiEventSink*> gone;
      for (const auto& [key, indexes] : bySink)
         if (subs[indexes.front()].sink.expired())
            gone.push_back(key);
      for (auto key : gone)
         unsubscribe(key);
      return gone.size();
   }

   std::size_t UiEventDispatcher::shed(BlockNum block)
   {
      std::vector<std::pair<std::size_t, std::shared_ptr<UiEventSink>>> behind;
      for (const auto& [key, indexes] : bySink)
         if (auto sink = subs[indexes.front()].sink.lock())
            if (auto backlog = sink->uiBacklog())
               behind.push_back({backlog, std::move(sink)});
      if (behind.empty())
         return 0;
      // A hundredth of everybody, at least one, and no more than are behind
      const auto n = std::min(behind.size(), std::max<std::size_t>(1, bySink.size() / 100));
      std::partial_sort(behind.begin(), behind.begin() + n, behind.end(),
                        [](const auto& a, const auto& b) { return a.first > b.first; });
      for (std::size_t i = 0; i < n; ++i)
      {
         auto& sink = behind[i].second;
         unsubscribe(sink.get());
         given.erase(sink.get());
         sink->uiEnded(block, "shed");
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
                                   std::uint32_t                  time,
                                   std::span<const std::uint32_t> bodySizes)
   {
      // [u8 which message][u32 size of the record's fixed part][u32 block]
      // [u32 sub][u32 where the list begins][u32 time] and the list: [u32
      // where body i begins] * n, the bodies after.
      static constexpr std::size_t fixed = 1 + 4 + 4 + 4 + 4 + 4;
      const auto                   n     = static_cast<std::uint32_t>(bodySizes.size());
      header.resize(fixed + std::size_t{n} * 4);
      static_assert(
          std::is_same_v<std::variant_alternative_t<1, EventSocketMessage>, EventsOfBlock>);
      header[0] = 1;  // which alternative of EventSocketMessage
      std::uint32_t listAt = 4 + 4 + 4 + 4;  // the fixed part, and where the list is from it
      std::memcpy(header.data() + 1, &listAt, 4);
      std::memcpy(header.data() + 5, &block, 4);
      std::memcpy(header.data() + 9, &sub, 4);
      std::memcpy(header.data() + 13, &listAt, 4);
      std::memcpy(header.data() + 17, &time, 4);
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
   // UiEventBlock

   UiEventBlock::~UiEventBlock()
   {
      if (hub && token)
         hub->abandon(*this);
   }

   void UiEventBlock::append(AccountNumber caller, EventKind kind, std::span<const char> event)
   {
      hub->emit(*this, caller, kind, event);
   }

   UiEventBlock::Mark UiEventBlock::mark() const
   {
      // Before the block's first event there is nothing of it to go back
      // to but the tail
      const auto& w = hub->w;
      if (w.token != token)
         return {.tail = w.newest < token ? hub->dispatcher.stream().tail() : ~std::uint64_t{0}};
      return {hub->dispatcher.stream().tail(), w.count, w.skipped};
   }

   void UiEventBlock::rollback(const Mark& m)
   {
      hub->rollback(*this, m);
   }

   std::uint32_t UiEventBlock::count() const
   {
      return hub->w.token == token ? hub->w.count : 0;
   }

   // ---------------------------------------------------------------------
   // UiEventHub: the chain thread

   UiEventHub::UiEventHub(std::size_t streamBytes, std::uint64_t lifetimeMs)
       : dispatcher(streamBytes)
   {
      dispatcher.lifetimeMs = lifetimeMs;
   }

   UiEventHub::~UiEventHub()
   {
      stop();
   }

   void UiEventHub::start(Mode mode)
   {
      if (enabled())
         return;
      mode_ = mode;
      stopping_.store(false);
      enabled_.store(true, std::memory_order_relaxed);
      if (mode == Mode::threaded)
      {
         running_.store(true);
         thread = std::thread([this] { run(); });
      }
   }

   void UiEventHub::stop()
   {
      enabled_.store(false, std::memory_order_relaxed);
      if (thread.joinable())
      {
         stopping_.store(true, std::memory_order_seq_cst);
         if (sleeping_.load(std::memory_order_seq_cst))
         {
            sleeping_.store(0, std::memory_order_seq_cst);
            sleeping_.notify_all();
         }
         thread.join();
         running_.store(false);
         // The chain thread may be waiting for it
         {
            std::lock_guard l{chainMutex};
         }
         chainWake.notify_all();
      }
   }

   std::unique_ptr<UiEventBlock> UiEventHub::open()
   {
      if (!enabled())
         return nullptr;
      std::unique_ptr<UiEventBlock> block{new UiEventBlock};
      block->hub   = shared_from_this();
      block->token = tokens.fetch_add(1, std::memory_order_relaxed) + 1;
      return block;
   }

   bool UiEventHub::current(UiEventBlock& block)
   {
      if (block.token == w.token)
         return block.token != 0;
      // A newer block took its place (or it is over)
      if (block.token <= w.newest)
         return false;
      // The one before it was neither finished nor given up: it is given
      // up now
      if (w.token)
         abandonWriting();
      w.token    = block.token;
      w.newest   = block.token;
      w.blockNum = block.blockNum;
      w.previous = block.previous;
      w.started  = false;
      w.skipped  = false;
      w.told     = false;
      w.count    = 0;
      return true;
   }

   void UiEventHub::control(EventRecord        type,
                            std::uint64_t      token,
                            std::uint8_t       flags,
                            BlockNum           blockNum,
                            std::uint32_t      blockTime,
                            const Checksum256& blockId,
                            const Checksum256& previous)
   {
      auto dest = dispatcher.stream().record(type, token, 0, flags,
                                             streamRecordHeader + sizeof(EventControl));
      EventControl c{.timeMs    = eventClockMs(),
                     .blockNum  = blockNum,
                     .blockTime = blockTime,
                     .blockId   = blockId,
                     .previous  = previous};
      std::memcpy(dest, &c, sizeof(c));
   }

   namespace
   {
      // Counted by one thread, read by any
      void count(std::atomic<std::uint64_t>& counter, std::uint64_t n = 1)
      {
         counter.store(counter.load(std::memory_order_relaxed) + n, std::memory_order_relaxed);
      }
   }  // namespace

   void UiEventHub::emit(UiEventBlock&         block,
                         AccountNumber         caller,
                         EventKind             kind,
                         std::span<const char> event)
   {
      if (!enabled() || !current(block))
         return;
      auto&      ring = dispatcher.stream();
      const auto size = EventStream::eventRecordSize(event.size());
      // Nobody wants it: it is not written. And what a transaction has
      // written and not published may not come round on itself (the ring
      // is far larger than what a block may emit).
      const bool indexed =
          kind == EventKind::history && indexing_.load(std::memory_order_relaxed);
      // One load: for ever while anybody is subscribed, and a moment
      // longer (the clock is read only in that moment)
      const auto until  = wantedUntil_.load(std::memory_order_relaxed);
      const bool wanted = keepAll || indexed || until == forEver ||
                          (until != 0 && eventClockMs() < until);
      if (wanted && indexing_.load(std::memory_order_relaxed))
         indexRoom(size);
      if (!wanted || ring.tail() + 2 * size + 1024 > ring.published() + ring.capacity())
      {
         // History is never dropped, and whether a transaction succeeds
         // never depends on a node's ring: a transaction whose events do
         // not fit is this node's failure, not the transaction's. (Out of
         // reach of the chain's limits with the ring a node has by
         // default; ringShortOf says so beforehand.)
         if (indexed)
         {
            fatal("event ring too small for this chain's event limits: one transaction emitted "
                  "more history events than the ring holds; raise the ring's size or lower the "
                  "chain's maxHistoryEvents");
            return;
         }
         w.skipped = true;
         count(counters.skipped);
         return;
      }
      if (!w.started)
      {
         // The block may have got its number since it was opened
         w.blockNum = block.blockNum;
         w.previous = block.previous;
         w.startPos = ring.tail();
         control(EventRecord::blockStart, w.token, w.skipped ? eventsSkipped : 0, block.blockNum,
                 block.time, {}, block.previous);
         w.started = true;
      }
      ring.event(caller, kind, event);
      ++w.count;
      count(counters.written);
   }

   void UiEventHub::fatal(const char* message)
   {
      if (onFatal)
      {
         onFatal(message);
         return;
      }
      std::fprintf(stderr, "Fatal: %s\n", message);
      std::abort();
   }

   std::uint64_t UiEventHub::ringShortOf(std::uint64_t eventsPerBlock)
   {
      // Every event of a block at its largest, in one transaction, twice
      // over: the indexer is at most a transaction behind, and a record
      // may have to start again at the ring's front
      const std::uint64_t need =
          2 * (eventsPerBlock * EventStream::eventRecordSize(maxUiEventSize) + 4096);
      if (need <= dispatcher.stream().capacity() || warnedFor == eventsPerBlock)
         return 0;
      warnedFor = eventsPerBlock;
      return need;
   }

   void UiEventHub::rollback(UiEventBlock& block, const UiEventBlock::Mark& m)
   {
      if (block.token != w.token || block.token == 0 || m.tail == ~std::uint64_t{0})
         return;
      auto& ring = dispatcher.stream();
      // What is published is the readers'
      const auto to = std::max(m.tail, ring.published());
      if (to > ring.tail())
         return;
      ring.rewind(to);
      w.count   = m.count;
      w.skipped = m.skipped;
      // The block's start went with the rest, if it was written since
      if (w.started && w.startPos >= to)
         w.started = false;
   }

   void UiEventHub::wake()
   {
      if (sleeping_.load(std::memory_order_seq_cst))
      {
         sleeping_.store(0, std::memory_order_seq_cst);
         sleeping_.notify_all();
         count(counters.wakes);
      }
   }

   void UiEventHub::published()
   {
      dispatcher.stream().publish();
      if (w.token)
         w.told = true;
      count(counters.published);
      wake();
      indexWake();
   }

   void UiEventHub::chainNotify()
   {
      if (chainWaiting_.load(std::memory_order_seq_cst))
      {
         {
            std::lock_guard l{chainMutex};
         }
         chainWake.notify_all();
      }
   }

   template <typename P>
   bool UiEventHub::chainWait(std::uint64_t ms, P&& pred)
   {
      std::unique_lock l{chainMutex};
      chainWaiting_.store(true, std::memory_order_seq_cst);
      bool made = true;
      if (ms)
         made = chainWake.wait_for(l, std::chrono::milliseconds{ms}, pred);
      else
         chainWake.wait(l, pred);
      chainWaiting_.store(false, std::memory_order_seq_cst);
      return made;
   }

   namespace
   {
      std::uint64_t microsSince(std::chrono::steady_clock::time_point start)
      {
         return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::microseconds>(
                                               std::chrono::steady_clock::now() - start)
                                               .count());
      }
   }  // namespace

   void UiEventHub::indexRoom(std::size_t size)
   {
      // The writer never comes round to what the indexer has not read: it
      // waits. (Twice the size: the record may have to start again at the
      // ring's front; and room for the records that say what happened.)
      auto&      ring = dispatcher.stream();
      const auto need = 2 * size + 1024;
      auto       full = [&]
      {
         return indexing_.load(std::memory_order_seq_cst) &&
                ring.tail() + need > indexCursor_.load(std::memory_order_seq_cst) + ring.capacity();
      };
      if (!full())
         return;
      // What this transaction wrote itself the indexer cannot read yet:
      // waiting would not end (emit says so)
      if (ring.tail() + need > ring.published() + ring.capacity())
         return;
      const auto start = std::chrono::steady_clock::now();
      if (!chainWait(indexWaitLimitMs, [&] { return !full(); }))
      {
         std::fprintf(stderr,
                      "The history indexer did not make room in the event ring within %llu ms\n",
                      static_cast<unsigned long long>(indexWaitLimitMs));
         std::abort();
      }
      count(counters.indexRoomWaits);
      count(counters.indexRoomWaitMicros, microsSince(start));
   }

   void UiEventHub::checkLag()
   {
      // The readers are to have read the transaction before the one just
      // published: normally they have, and this is one load each
      const auto target = w.lastEnd;
      w.lastEnd         = dispatcher.stream().tail();
      if (indexLagBudgetMs != 0 && indexing_.load(std::memory_order_relaxed))
      {
         if (indexCursor_.load(std::memory_order_seq_cst) >= target)
            w.indexLate = false;
         else if (!w.indexLate)
         {
            // Within a block the indexer is given the budget, once; at the
            // block's end it is waited for however long it takes
            const auto start = std::chrono::steady_clock::now();
            const bool made  = chainWait(
                indexLagBudgetMs,
                [&]
                {
                   return indexCursor_.load(std::memory_order_seq_cst) >= target ||
                          !indexing_.load(std::memory_order_seq_cst);
                });
            count(counters.indexLagWaits);
            count(counters.indexLagWaitMicros, microsSince(start));
            if (!made)
            {
               w.indexLate = true;
               count(counters.indexLagExceeded);
            }
         }
      }
      if (lagBudgetMs == 0 || !running_.load(std::memory_order_relaxed))
         return;
      if (cursor_.load(std::memory_order_seq_cst) >= target)
      {
         w.late = false;
         return;
      }
      if (w.late)
         return;
      const auto start = std::chrono::steady_clock::now();
      bool       made;
      {
         std::unique_lock l{chainMutex};
         chainWaiting_.store(true, std::memory_order_seq_cst);
         made = chainWake.wait_for(l, std::chrono::milliseconds{lagBudgetMs},
                                   [&]
                                   {
                                      return cursor_.load(std::memory_order_seq_cst) >= target ||
                                             !running_.load(std::memory_order_relaxed);
                                   });
         chainWaiting_.store(false, std::memory_order_seq_cst);
      }
      count(counters.lagWaits);
      count(counters.lagWaitMicros,
            static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::microseconds>(
                                           std::chrono::steady_clock::now() - start)
                                           .count()));
      if (!made)
      {
         // The chain's progress is not lost for sockets: it goes on, and
         // whoever is too far behind is dropped or reads again
         w.late = true;
         count(counters.lagExceeded);
      }
   }

   void UiEventHub::stream(UiEventBlock& block)
   {
      if (!enabled() || !current(block))
         return;
      auto& ring = dispatcher.stream();
      if (ring.tail() == ring.published())
         return;
      control(EventRecord::transactionEnd, w.token, w.skipped ? eventsSkipped : 0, block.blockNum,
              block.time, {}, {});
      published();
      if (lagCheckedPerTransaction)
         checkLag();
   }

   void UiEventHub::publish(std::unique_ptr<UiEventBlock> block)
   {
      if (!block)
         return;
      if (!enabled())
      {
         block->token = 0;
         return;
      }
      if (!current(*block))
      {
         // Another block was written in its place: its events were not
         // seen
         block->token = 0;
         headChanged(block->blockNum, block->blockId);
         return;
      }
      headRecord_.store(dispatcher.stream().tail(), std::memory_order_seq_cst);
      control(EventRecord::blockEnd, w.token,
              (w.skipped ? eventsSkipped : 0) | (w.started ? eventsStarted : 0), block->blockNum,
              block->time, block->blockId, block->previous);
      w.token      = 0;
      block->token = 0;
      published();
      checkLag();
      dispatcher.stream().release(eventClockMs(), dispatcher.lifetimeMs,
                                  indexing_.load(std::memory_order_seq_cst)
                                      ? indexCursor_.load(std::memory_order_seq_cst)
                                      : ~std::uint64_t{0});
   }

   // ---------------------------------------------------------------------
   // UiEventHub: the history indexer

   void UiEventHub::indexBegin(UiEventBlock& block)
   {
      if (!enabled() || !current(block))
         return;
      // (`current` took back what a block before it left unpublished)
      indexCursor_.store(dispatcher.stream().tail(), std::memory_order_seq_cst);
      w.indexLate = false;
      indexing_.store(true, std::memory_order_seq_cst);
   }

   std::uint64_t UiEventHub::indexEnd(UiEventBlock& block)
   {
      stream(block);
      return dispatcher.stream().published();
   }

   void UiEventHub::indexStop()
   {
      indexing_.store(false, std::memory_order_seq_cst);
      chainNotify();
   }

   void UiEventHub::indexWake()
   {
      if (indexSleeping_.load(std::memory_order_seq_cst))
      {
         indexSleeping_.store(0, std::memory_order_seq_cst);
         indexSleeping_.notify_all();
      }
   }

   void UiEventHub::indexWait(const std::function<bool()>& recheck)
   {
      indexSleeping_.store(1, std::memory_order_seq_cst);
      if (dispatcher.stream().published() != indexCursor_.load(std::memory_order_relaxed) ||
          recheck())
      {
         indexSleeping_.store(0, std::memory_order_seq_cst);
         return;
      }
      indexSleeping_.wait(1, std::memory_order_seq_cst);
   }

   std::uint32_t UiEventHub::indexRead(char*         dest,
                                       std::uint32_t room,
                                       std::uint64_t end,
                                       bool&         full)
   {
      auto&         ring  = dispatcher.stream();
      auto          pos   = indexCursor_.load(std::memory_order_relaxed);
      const auto    limit = std::min(ring.published(), end);
      std::uint32_t used  = 0;
      full                = false;
      while (pos < limit)
      {
         // Nothing here is written over or given back while it is unread:
         // the records are read in place and trusted
         const char*   p = ring.at(pos);
         std::uint32_t size;
         std::memcpy(&size, p, 4);
         check(size >= streamRecordHeader && size % 16 == 0 && size <= limit - pos,
               "the event ring is not what the indexer was promised");
         if (static_cast<EventRecord>(p[13]) == EventRecord::event &&
             static_cast<EventKind>(static_cast<unsigned char>(p[12])) == EventKind::history)
         {
            const auto pad = static_cast<unsigned char>(p[14]);
            check(size >= streamRecordHeader + pad, "malformed record in the event ring");
            const std::uint32_t bytes = size - streamRecordHeader - pad;
            if (12 + bytes > room - used)
            {
               full = true;
               break;
            }
            std::memcpy(dest + used, &bytes, 4);
            std::memcpy(dest + used + 4, p + 4, 8);
            std::memcpy(dest + used + 12, p + streamRecordHeader, bytes);
            used += 12 + bytes;
         }
         pos += size;
      }
      indexCursor_.store(pos, std::memory_order_seq_cst);
      // The chain thread may be waiting for room, or for the transaction
      // before the last
      chainNotify();
      return used;
   }

   void UiEventHub::abandonWriting()
   {
      auto& ring = dispatcher.stream();
      // What was not published nobody saw
      ring.rewind(ring.published());
      const auto token = std::exchange(w.token, 0);
      if (w.told)
      {
         control(EventRecord::blockAbandoned, token, 0, w.blockNum, 0, {}, {});
         published();
      }
   }

   void UiEventHub::abandon(UiEventBlock& block)
   {
      if (block.token && block.token == w.token)
         abandonWriting();
      block.token = 0;
   }

   void UiEventHub::headChanged(BlockNum blockNum, const Checksum256& blockId)
   {
      if (!enabled())
         return;
      headRecord_.store(dispatcher.stream().tail(), std::memory_order_seq_cst);
      control(EventRecord::headChanged, 0, 0, blockNum, 0, blockId, {});
      published();
   }

   void UiEventHub::drain()
   {
      if (!running_.load())
      {
         pump();
         return;
      }
      const auto target = dispatcher.stream().published();
      std::uint64_t asked;
      {
         std::lock_guard l{requestMutex};
         asked = requestsMade;
      }
      wake();
      std::unique_lock l{chainMutex};
      chainWaiting_.store(true, std::memory_order_seq_cst);
      chainWake.wait(l, [&]
                     {
                        return (cursor_.load(std::memory_order_seq_cst) >= target &&
                                requestsDone.load(std::memory_order_seq_cst) >= asked) ||
                               !running_.load();
                     });
      chainWaiting_.store(false, std::memory_order_seq_cst);
   }

   // ---------------------------------------------------------------------
   // UiEventHub: any thread

   void UiEventHub::request(Request&& r)
   {
      if (!enabled())
         return;
      {
         std::lock_guard l{requestMutex};
         // Wanted from this moment, not from when the dispatch thread
         // gets to it: whoever is told that it is subscribed, or sends a
         // transaction after its query was answered, finds events written
         if (r.sink)
         {
            wanted_.fetch_add(1, std::memory_order_seq_cst);
            wantedUntil_.store(forEver, std::memory_order_seq_cst);
         }
         requests.push_back(std::move(r));
         ++requestsMade;
         requested_.store(true, std::memory_order_seq_cst);
      }
      if (sleeping_.load(std::memory_order_seq_cst))
      {
         sleeping_.store(0, std::memory_order_seq_cst);
         sleeping_.notify_all();
      }
   }

   void UiEventHub::subscribe(std::shared_ptr<UiEventSink> sink, UiSubscription subscription)
   {
      request({.sink = std::move(sink), .subscription = std::move(subscription)});
   }

   void UiEventHub::unsubscribe(const UiEventSink* sink)
   {
      request({.key = sink});
   }

   // ---------------------------------------------------------------------
   // UiEventHub: the dispatch thread

   void UiEventHub::run()
   {
      for (;;)
      {
         process();
         if (stopping_.load(std::memory_order_seq_cst))
            return;
         // Asleep until the chain thread publishes or something is asked:
         // whoever does either looks at `sleeping_` afterwards, and this
         // looks at what they did after setting it
         sleeping_.store(1, std::memory_order_seq_cst);
         if (stopping_.load(std::memory_order_seq_cst) ||
             requested_.load(std::memory_order_seq_cst) ||
             dispatcher.stream().published() != cursor_.load(std::memory_order_relaxed))
         {
            sleeping_.store(0, std::memory_order_seq_cst);
            continue;
         }
         sleeping_.wait(1, std::memory_order_seq_cst);
      }
   }

   void UiEventHub::pump()
   {
      process();
   }

   void UiEventHub::takeRequests()
   {
      if (!requested_.load(std::memory_order_seq_cst))
         return;
      std::vector<Request> taken;
      {
         std::lock_guard l{requestMutex};
         taken.swap(requests);
         requested_.store(false, std::memory_order_seq_cst);
      }
      // The limit counts the sinks that are alive
      dispatcher.prune();
      std::int64_t asked = 0;
      for (auto& r : taken)
      {
         if (r.sink)
         {
            ++asked;
            subscribeNow(r.sink, r.subscription);
         }
         else
            dispatcher.unsubscribe(r.key);
      }
      countSubscribers(asked);
      requestsDone.fetch_add(taken.size(), std::memory_order_seq_cst);
      if (chainWaiting_.load(std::memory_order_seq_cst))
      {
         {
            std::lock_guard l{chainMutex};
         }
         chainWake.notify_all();
      }
   }

   void UiEventHub::lapped()
   {
      // What was not read is gone, and with it where its records began.
      // Nothing is known until a record says what the head is: everyone
      // reads again then.
      count(counters.lapped);
      resync = true;
      pending = {};
      pendingParts.clear();
      cur = {};
      dispatcher.trackBlock = 0;
      dispatcher.given.clear();
      recent.clear();
      // The last record that says what the head is, if it is still there:
      // from it on everything can be read again. Otherwise what is
      // published now, which starts at a record.
      auto&      ring = dispatcher.stream();
      const auto pub  = ring.published();
      const auto head = headRecord_.load(std::memory_order_seq_cst);
      cursor_.store(head < pub && ring.intact(head) ? head : pub, std::memory_order_seq_cst);
   }

   void UiEventHub::flush(std::uint64_t writtenMs)
   {
      if (!pending.offsets.empty())
         pendingParts.push_back(std::move(pending));
      pending = {};
      if (pendingParts.empty())
         return;
      auto parts = std::move(pendingParts);
      pendingParts.clear();
      if (!cur.active)
         return;
      // How far behind the chain thread this thread is: from when the
      // transaction was published to now, when this thread comes to it.
      // Over the budget, the connections that have the most waiting from
      // before go, before this transaction is handed out, and so on until
      // a transaction is on time again. (A block held back for a fork
      // switch is late by design.)
      if (!cur.deferred)
      {
         if (eventClockMs() >= writtenMs + lagBudgetMs)
         {
            overloaded_.store(true, std::memory_order_relaxed);
            if (auto n = dispatcher.shed(cur.blockNum))
               counters.shed.fetch_add(n, std::memory_order_relaxed);
         }
         else
            overloaded_.store(false, std::memory_order_relaxed);
      }
      for (auto& p : parts)
      {
         p.blockNum = cur.blockNum;
         p.time     = cur.time;
         p.previous = cur.previous;
         p.expires  = writtenMs + dispatcher.lifetimeMs;
         part(std::move(p));
      }
   }

   void UiEventHub::process()
   {
      takeRequests();
      auto& ring = dispatcher.stream();
      auto  pos  = cursor_.load(std::memory_order_relaxed);
      for (;;)
      {
         const auto pub = ring.published();
         if (pos >= pub)
            break;
         // The record at the cursor, read where it lies and trusted only
         // if it was still there afterwards
         char header[streamRecordHeader];
         std::memcpy(header, ring.at(pos), sizeof(header));
         std::uint32_t size;
         std::uint64_t token;
         std::memcpy(&size, header, 4);
         std::memcpy(&token, header + 4, 8);
         const auto type  = static_cast<EventRecord>(header[13]);
         const auto flags = static_cast<std::uint8_t>(header[15]);
         if (!ring.intact(pos) || size < streamRecordHeader || size % 16 != 0 || size > pub - pos)
         {
            lapped();
            pos = cursor_.load(std::memory_order_relaxed);
            continue;
         }
         if (type == EventRecord::event)
         {
            if (!resync && cur.active)
            {
               // A part lies in one piece: one that ended exactly at the
               // ring's end does not go on at its front
               if (!pending.offsets.empty() && pos % ring.capacity() == 0)
               {
                  pendingParts.push_back(std::move(pending));
                  pending = {};
               }
               if (pending.offsets.empty())
               {
                  pending.pos = pos;
                  pending.offsets.push_back(0);
               }
               pending.offsets.push_back(static_cast<std::uint32_t>(pos + size - pending.pos));
            }
            pos += size;
            continue;
         }
         if (type == EventRecord::pad)
         {
            // What follows is at the front of the ring: another part
            if (!pending.offsets.empty())
               pendingParts.push_back(std::move(pending));
            pending = {};
            pos += size;
            continue;
         }
         EventControl c;
         if (size < streamRecordHeader + sizeof(c))
         {
            lapped();
            pos = cursor_.load(std::memory_order_relaxed);
            continue;
         }
         std::memcpy(&c, ring.at(pos) + streamRecordHeader, sizeof(c));
         // Memory behind a lifetime is given back: what is read there is
         // not what was written
         if (!ring.intact(pos) || eventClockMs() >= c.timeMs + dispatcher.lifetimeMs)
         {
            lapped();
            pos = cursor_.load(std::memory_order_relaxed);
            continue;
         }
         switch (type)
         {
            case EventRecord::blockStart:
               if (!resync)
               {
                  begin(token, c.blockNum, c.blockTime, c.previous);
                  if (flags & eventsSkipped)
                     cur.holed = true;
               }
               break;
            case EventRecord::transactionEnd:
               if (!resync)
               {
                  if ((flags & eventsSkipped) && cur.active && cur.token == token)
                     cur.holed = true;
                  flush(c.timeMs);
                  forgetExpired();
               }
               break;
            case EventRecord::blockEnd:
               if (resync)
               {
                  resync = false;
                  headIs(c.blockNum, c.blockId);
               }
               else
                  blockEnded(token, c, flags);
               break;
            case EventRecord::blockAbandoned:
               pending = {};
               pendingParts.clear();
               if (!resync)
                  abandoned(token);
               break;
            case EventRecord::headChanged:
               pending = {};
               pendingParts.clear();
               resync = false;
               headIs(c.blockNum, c.blockId);
               break;
            default:
               break;
         }
         pos += size;
         // The end of a transaction (or of more): the chain thread may be
         // waiting to hear of it
         cursor_.store(pos, std::memory_order_seq_cst);
         if (chainWaiting_.load(std::memory_order_seq_cst))
         {
            {
               std::lock_guard l{chainMutex};
            }
            chainWake.notify_all();
         }
      }
      countSubscribers(0);
   }

   void UiEventHub::countSubscribers(std::int64_t asked)
   {
      // `wanted_` is the sinks subscribed and the subscriptions asked for
      // and not yet made
      const auto now = static_cast<std::int64_t>(dispatcher.subscribers());
      if (now != counted || asked)
      {
         const auto left =
             wanted_.fetch_add(now - counted - asked, std::memory_order_seq_cst) + now - counted -
             asked;
         // Nobody is left: events are wanted a moment longer, in case
         // somebody comes straight back. (A subscription asked for at
         // this very moment says "for ever" itself, and if this store
         // comes after that one, the moment covers the time until the
         // request is taken up, which says it again.)
         if (left == 0)
         {
            if (wantedUntil_.load(std::memory_order_seq_cst) == forEver)
               wantedUntil_.store(idleGraceMs ? eventClockMs() + idleGraceMs : 0,
                                  std::memory_order_seq_cst);
         }
         else
            wantedUntil_.store(forEver, std::memory_order_seq_cst);
      }
      counted = now;
      subscribersNow_.store(static_cast<std::uint32_t>(now), std::memory_order_relaxed);
   }

   void UiEventHub::forgetExpired()
   {
      // Oldest first: what has expired or been written over is not kept
      const auto now = eventClockMs();
      while (!recent.empty() &&
             (now >= recent.front().expires || !dispatcher.stream().intact(recent.front().pos)))
         recent.pop_front();
   }

   void UiEventHub::blockEnded(std::uint64_t token, const EventControl& c, std::uint8_t flags)
   {
      // Its start was not seen (it went by while nothing was known)
      const bool missed = (flags & eventsStarted) && !(cur.active && cur.token == token);
      begin(token, c.blockNum, c.blockTime, c.previous);
      if (missed)
         cur.lost = true;
      if (flags & eventsSkipped)
         cur.holed = true;
      flush(c.timeMs);
      // Not the block after the last finished one
      const bool fork = haveLast && c.previous != lastId;
      if (cur.deferred)
      {
         // What is kept is of another fork. Its subscribers read again,
         // and are then given this block whole.
         recent.clear();
         dispatcher.reset(c.blockNum - 1);
         auto held = std::move(cur.held);
         for (auto& p : held)
            if (!cur.lost)
               deliverNow(std::move(p));
      }
      else if (fork)
      {
         // The head moved under a block that was being streamed
         cur.lost = true;
      }
      if (cur.lost || cur.holed)
      {
         // Part of it reached nobody: everyone reads again, now that the
         // block is in what they read
         recent.clear();
         dispatcher.reset(c.blockNum);
      }
      cur                   = {};
      dispatcher.trackBlock = 0;
      dispatcher.given.clear();
      haveLast = true;
      lastNum  = c.blockNum;
      lastId   = c.blockId;
      forgetExpired();
      // Once a block: the sinks that went without saying so are not
      // counted, and are not what events are written for
      dispatcher.prune();
   }

   void UiEventHub::begin(std::uint64_t      token,
                          BlockNum           blockNum,
                          std::uint32_t      time,
                          const Checksum256& previous)
   {
      if (cur.active && cur.token == token)
         return;
      // Another block was being streamed and was not finished: it was
      // given up
      if (cur.active)
         abandonCurrent();
      cur          = {};
      cur.active   = true;
      cur.token    = token;
      cur.blockNum = blockNum;
      cur.time     = time;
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
      // (the first part of a block that has a hole before it is not the
      // block's beginning: nobody is given the block from it as whole)
      p.first = cur.delivered == 0 && !cur.holed;
      if (!dispatcher.deliver(p))
      {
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

   void UiEventHub::headIs(BlockNum blockNum, const Checksum256& blockId)
   {
      if (haveLast && lastId == blockId)
         return;
      haveLast = true;
      lastNum  = blockNum;
      lastId   = blockId;
      recent.clear();
      dispatcher.reset(blockNum);
      // A block being streamed on the old head: everyone has just been
      // told to read again, and nothing of it is kept
      if (cur.active && !cur.deferred)
      {
         cur.lost = true;
         dispatcher.given.clear();
         dispatcher.trackBlock = 0;
      }
   }

   void UiEventHub::subscribeNow(const std::shared_ptr<UiEventSink>& sink,
                                 const UiSubscription&               given)
   {
      // A sink that was refused only answers queries until it closes
      if (sink->uiAnswerOnly())
         return;
      // THE END FILTER IS NOT A FILTER (gofractally/psibase#3381; UiEvent.hpp,
      // eventSpareBit): a mask with the spare bit and no kind says when the
      // socket's sign-in ends. This hub does not hold a socket to it yet
      // (doc/consensus/cpp-follows.md) and takes it out here: left in, it
      // would be a subscription of its own under the number that is the
      // token's expiry, which matches no event and yet can be told a gap.
      UiSubscription subscription = given;
      std::erase_if(
          subscription.filters, [](const UiEventFilter& filter)
          { return (filter.mask & eventSpareBit) != 0 && (filter.mask & eventRealKindBits) == 0; });
      // The node takes so many subscribers and no more
      const auto most = maxSubscribers ? maxSubscribers
                                       : eventLimits().maxSubscribers.load(std::memory_order_relaxed);
      if (!subscription.filters.empty() && !dispatcher.subscribed(sink.get()) &&
          dispatcher.subscribers() >= most)
      {
         counters.refused.fetch_add(1, std::memory_order_relaxed);
         sink->uiRefused();
         return;
      }
      auto added    = dispatcher.subscribe(sink, subscription);
      bool fromNext = false;
      forgetExpired();
      // A block that is being streamed is given from its start
      const auto newest = this->newest();
      for (auto index : added)
      {
         auto from = dispatcher.from(index);
         if (from == 0)
         {
            fromNext = true;
            continue;
         }
         // Starts at a block already dispatched: it is given those blocks
         // from the ones kept, or told they are gone
         if (from > newest)
            continue;
         // The oldest block that is still there from its start
         const auto oldest = recent.empty()          ? newest + 1
                             : recent.front().first ? recent.front().blockNum
                                                    : recent.front().blockNum + 1;
         if (from < oldest)
         {
            sink->uiGap(dispatcher.sub(index), oldest);
            continue;
         }
         for (const auto& block : recent)
         {
            if (block.blockNum >= from && !dispatcher.replay(index, block))
               break;
         }
      }
      // A subscription with no starting block is told where it starts, and
      // is given what the block after that has brought so far
      if (fromNext)
      {
         sink->uiSubscribed(lastNum);
         if (newest != lastNum)
         {
            bool whole = false;
            for (const auto& block : recent)
               whole = whole || (block.blockNum == newest && block.first);
            for (auto index : added)
            {
               if (dispatcher.from(index) != 0)
                  continue;
               if (!whole)
               {
                  sink->uiGap(dispatcher.sub(index), newest + 1);
                  continue;
               }
               for (const auto& block : recent)
                  if (block.blockNum == newest && !dispatcher.replay(index, block))
                     break;
            }
         }
      }
   }
}  // namespace psibase
