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

namespace psibase
{
   namespace
   {
      constexpr std::size_t callerSize = sizeof(std::uint64_t);
      // What stands in front of each packed event: the caller and the kind
      constexpr std::size_t prefixSize = callerSize + 1;
      // What a pooled block keeps of the memory it used
      constexpr std::size_t keepBytes = std::size_t{4} << 20;

      std::size_t pageRound(std::size_t n)
      {
         constexpr std::size_t page = 16384;
         return (n + page - 1) & ~(page - 1);
      }
   }  // namespace

   // ---------------------------------------------------------------------
   // UiEventBlock

   UiEventBlock::UiEventBlock(std::uint32_t maxEvents) : maxEvents_(maxEvents)
   {
      tableBytes_ = (std::size_t{maxEvents} + 1) * 4;
      // Every event at its largest
      const auto recordBytes = std::uint64_t{maxEvents} * (prefixSize + maxUiEventSize);
      // Offsets are 32 bits
      check(recordBytes < (std::uint64_t{1} << 32), "UI event limit too large");
      mapped_ = pageRound(tableBytes_ + recordBytes);
      int flags = MAP_PRIVATE | MAP_ANON;
#ifdef MAP_NORESERVE
      flags |= MAP_NORESERVE;
#endif
      // Address space only: a page is backed when it is first written.
      void* p = ::mmap(nullptr, mapped_, PROT_READ | PROT_WRITE, flags, -1, 0);
      check(p != MAP_FAILED, "cannot reserve the UI event buffer");
      base_ = static_cast<char*>(p);
      // offset 0 is 0: fresh pages read as zero
   }

   UiEventBlock::~UiEventBlock()
   {
      if (base_)
         ::munmap(base_, mapped_);
   }

   void UiEventBlock::append(AccountNumber caller, EventKind kind, std::span<const char> event)
   {
      assert(count_ < maxEvents_ && event.size() <= maxUiEventSize);
      char* dest = records() + end_;
      std::memcpy(dest, &caller.value, callerSize);
      dest[callerSize] = static_cast<char>(kind);
      std::memcpy(dest + prefixSize, event.data(), event.size());
      end_ += static_cast<std::uint32_t>(prefixSize + event.size());
      if (kind == EventKind::history)
         history_.push_back(count_);
      ++count_;
      std::memcpy(base_ + std::size_t{count_} * 4, &end_, 4);
   }

   void UiEventBlock::rollback(Mark m)
   {
      assert(m.count <= count_ && m.end <= end_);
      rollbackTo(m.count);
   }

   void UiEventBlock::rollbackTo(std::uint32_t count)
   {
      assert(count <= count_);
      count_ = count;
      end_   = offset(count);
      while (!history_.empty() && history_.back() >= count)
         history_.pop_back();
   }

   void UiEventBlock::clear()
   {
      const auto used = pageRound(tableBytes_ + end_);
      count_          = 0;
      end_            = 0;
      blockNum        = 0;
      blockId         = {};
      previous        = {};
      history_.clear();
      const auto keep = pageRound(tableBytes_ + keepBytes);
      if (used > keep)
      {
#ifdef __APPLE__
         ::madvise(base_ + keep, used - keep, MADV_FREE);
#else
         ::madvise(base_ + keep, used - keep, MADV_DONTNEED);
#endif
      }
   }

   AccountNumber UiEventBlock::caller(std::uint32_t i) const
   {
      AccountNumber result;
      std::memcpy(&result.value, records() + offset(i), callerSize);
      return result;
   }

   EventKind UiEventBlock::kind(std::uint32_t i) const
   {
      return static_cast<EventKind>(static_cast<unsigned char>(records()[offset(i) + callerSize]));
   }

   std::span<const char> UiEventBlock::event(std::uint32_t i) const
   {
      auto begin = offset(i) + prefixSize;
      return {records() + begin, offset(i + 1) - begin};
   }

   BodyRange checkedEvent(const UiEventBlock& block, std::uint32_t i, std::span<char> out)
   {
      auto bytes = block.event(i);
      if (out.size() < bytes.size())
         return {};
      // The service wrote these bytes; nothing has looked at them yet.
      auto event = psio::validated_pssz_view<UiEvent>(bytes);
      if (!event)
         return {};
      // One of the service's (at most 56) events. Whatever stands in the
      // kind bits is replaced below.
      auto type = event->body()->type() & eventTypeBits;
      if (!std::has_single_bit(type))
         return {};
      auto kind = block.kind(i);
      if (static_cast<std::uint32_t>(kind) >= numEventKinds)
         return {};
      std::memcpy(out.data(), bytes.data(), bytes.size());
      // The service an event is from is the one that emitted it, and its
      // kind is the one it was emitted as, whatever it claimed: written
      // into the copy.
      psio::mutable_view<UiEvent, psio::pssz> writable{out.first(bytes.size())};
      auto                                    body = writable.template get<1>().get();
      if (!body.template get<0>().set(block.caller(i)) ||
          !body.template get<1>().set(type | eventKindBit(kind)))
         return {};
      auto packed = event->body().bytes();
      return {static_cast<std::uint32_t>(packed.data() - bytes.data()),
              static_cast<std::uint32_t>(packed.size())};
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
      auto pos = head_.load(std::memory_order_relaxed);
      // Contiguous: what does not fit before the end starts at the front
      if (pos % capacity_ + size > capacity_)
         pos += capacity_ - pos % capacity_;
      // Claimed before it is written: a reader that copies while this is
      // being written finds, when it asks afterwards, that it was.
      head_.store(pos + size, std::memory_order_seq_cst);
      dest = base_ + pos % capacity_;
      return pos;
   }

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
         // The node wrote these, the dispatch thread found the event well
         // formed, and the copy is intact; this guards against a bug, not
         // against a client
         if (size < streamRecordHeader || at + size > scratch.size() ||
             static_cast<std::uint32_t>(kind) >= numEventKinds)
            return false;
         std::span<char> bytes{scratch.data() + at + streamRecordHeader,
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
      return sink->uiEvents(UiStreamEvents{.block   = block.blockNum,
                                           .sub     = sub.sub,
                                           .runs    = runs,
                                           .expires = block.expires,
                                           .stream  = &stream_});
   }

   bool UiEventDispatcher::replay(std::uint32_t index, const StreamedBlock& block)
   {
      auto& sub = subs[index];
      if (sub.sink.expired())
         return false;
      // This thread wrote the block and is the only writer: if it is
      // intact now it stays so while it is read here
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

   StreamedBlock UiEventDispatcher::dispatch(const UiEventBlock& block)
   {
      dispatching = block.blockNum;
      StreamedBlock streamed{.blockNum = block.blockNum,
                             .blockId  = block.blockId,
                             .previous = block.previous,
                             .expires  = eventClockMs() + lifetimeMs};
      // The one copy: the block's events into stream memory, as they are,
      // each behind who emitted it and its kind.
      const auto  n     = block.count();
      std::size_t total = 0;
      for (std::uint32_t i = 0; i < n; ++i)
         total += streamRecordHeader + block.event(i).size();
      streamed.offsets.reserve(std::size_t{n} + 1);
      streamed.offsets.push_back(0);
      if (total)
      {
         char* dest   = nullptr;
         streamed.pos = stream_.allocate(total, dest);
         std::uint32_t at = 0;
         for (std::uint32_t i = 0; i < n; ++i)
         {
            auto                bytes  = block.event(i);
            const std::uint32_t record = static_cast<std::uint32_t>(streamRecordHeader + bytes.size());
            const std::uint64_t caller = block.caller(i).value;
            std::memcpy(dest + at, &record, 4);
            std::memcpy(dest + at + 4, &caller, 8);
            std::memset(dest + at + 12, 0, 4);
            dest[at + 12] = static_cast<char>(block.kind(i));
            std::memcpy(dest + at + streamRecordHeader, bytes.data(), bytes.size());
            at += record;
            streamed.offsets.push_back(at);
         }
      }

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
            sink->uiReset(block.blockNum, true);
         }
      }
      return streamed;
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
       : dispatcher(streamBytes)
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
      {
         std::lock_guard l{mutex};
         enabled_.store(false, std::memory_order_relaxed);
         post_ = nullptr;
      }
      std::lock_guard l{poolMutex};
      pool.clear();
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

   std::unique_ptr<UiEventBlock> UiEventHub::open(std::uint32_t maxEvents)
   {
      if (!enabled())
         return nullptr;
      {
         std::lock_guard l{poolMutex};
         while (!pool.empty())
         {
            auto block = std::move(pool.back());
            pool.pop_back();
            // The chain changed its limit: the buffer is the wrong size
            if (block->maxEvents() == maxEvents)
               return block;
         }
      }
      return std::make_unique<UiEventBlock>(maxEvents);
   }

   void UiEventHub::recycle(UiEventBlock* block)
   {
      std::unique_ptr<UiEventBlock> owned{block};
      owned->clear();
      std::lock_guard l{poolMutex};
      // A few are in use at a time: the one being executed, the ones being
      // written to connections.
      if (enabled() && pool.size() < 8)
         pool.push_back(std::move(owned));
   }

   void UiEventHub::forgetExpired()
   {
      // Oldest first: what has expired or been written over is not kept
      const auto now = eventClockMs();
      while (!recent.empty() &&
             (now >= recent.front().expires || !dispatcher.stream().intact(recent.front().pos)))
         recent.pop_front();
   }

   void UiEventHub::publish(std::unique_ptr<UiEventBlock> block)
   {
      // The block's buffer goes back to the pool as soon as the dispatch
      // thread has copied what it delivers: no connection holds it
      std::shared_ptr<UiEventBlock> shared{
          block.release(), [weak = weak_from_this()](UiEventBlock* b)
          {
             if (auto self = weak.lock())
                self->recycle(b);
             else
                delete b;
          }};
      post([self = shared_from_this(), shared = std::move(shared)]() mutable
           {
              if (self->haveLast && shared->previous != self->lastId)
              {
                 // Not the block after the last: what is kept is of
                 // another fork
                 self->recent.clear();
                 self->dispatcher.reset(shared->blockNum - 1);
              }
              self->haveLast = true;
              self->lastNum  = shared->blockNum;
              self->lastId   = shared->blockId;
              auto streamed  = self->dispatcher.dispatch(*shared);
              shared.reset();
              self->recent.push_back(std::move(streamed));
              self->forgetExpired();
           });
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
           });
   }

   void UiEventHub::subscribe(std::shared_ptr<UiEventSink> sink, UiSubscription subscription)
   {
      post([self = shared_from_this(), sink = std::move(sink),
            subscription = std::move(subscription)]
           {
              auto added     = self->dispatcher.subscribe(sink, subscription);
              bool fromNext  = false;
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
                 if (from > self->lastNum)
                    continue;
                 self->forgetExpired();
                 const auto oldest =
                     self->recent.empty() ? self->lastNum + 1 : self->recent.front().blockNum;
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
              // A subscription with no starting block is told where it starts
              if (fromNext)
                 sink->uiSubscribed(self->lastNum);
           });
   }

   void UiEventHub::unsubscribe(const UiEventSink* sink)
   {
      post([self = shared_from_this(), sink] { self->dispatcher.unsubscribe(sink); });
   }
}  // namespace psibase
