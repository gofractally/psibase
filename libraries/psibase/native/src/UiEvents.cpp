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
         history_.push_back(static_cast<std::uint16_t>(count_));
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
      bodies.clear();
      selections.clear();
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

   std::span<char> UiEventBlock::event(std::uint32_t i)
   {
      auto begin = offset(i) + prefixSize;
      return {records() + begin, offset(i + 1) - begin};
   }

   // ---------------------------------------------------------------------
   // UiEventDispatcher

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
                 psio::pssz_view<UiEvent> const&  event)
      {
         if (filter.service.value != service || !eventMatches(event.body()->type(), filter.mask))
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

   bool UiEventDispatcher::replay(std::uint32_t                              index,
                                  const std::shared_ptr<const UiEventBlock>& block)
   {
      auto& sub  = subs[index];
      auto  sink = sub.sink.lock();
      if (!sink)
         return false;
      const auto                 n = block->count();
      std::vector<std::uint16_t> picked;
      for (std::uint32_t i = 0; i < n; ++i)
      {
         if (block->bodies[i].size == 0)
            continue;
         auto event   = psio::pssz_view<UiEvent>{block->event(i)};
         auto service = block->caller(i).value;
         for (const auto& filter : sub.filters)
         {
            if (wants(filter, service, event))
            {
               picked.push_back(static_cast<std::uint16_t>(i));
               break;
            }
         }
      }
      if (picked.empty())
         return true;
      // The selection is this subscription's alone: it cannot go in the
      // block, which others are reading
      const auto count  = static_cast<std::uint32_t>(picked.size());
      const bool bitmap = UiSelection::useBitmap(count, n);
      auto       data   = std::make_shared<std::vector<std::uint64_t>>(
          bitmap ? UiSelection::bitmapWords(n) : UiSelection::listWords(count), 0);
      if (bitmap)
         for (auto i : picked)
            (*data)[i / 64] |= std::uint64_t{1} << (i % 64);
      else
         std::memcpy(data->data(), picked.data(), picked.size() * 2);
      return sink->uiEvents(block, UiSelection{data->data(), count, n, bitmap}, sub.sub, data);
   }

   void UiEventDispatcher::prepare(UiEventBlock& block)
   {
      const auto n = block.count();
      block.bodies.assign(n, UiEventBlock::Range{});
      for (std::uint32_t i = 0; i < n; ++i)
      {
         auto bytes = block.event(i);
         // The service wrote these bytes; nothing has looked at them yet.
         auto event = psio::validated_pssz_view<UiEvent>(std::span<const char>{bytes});
         if (!event)
            continue;
         // One of the service's (at most 56) events. Whatever stands in
         // the kind bits is replaced below.
         auto type = event->body()->type() & eventTypeBits;
         if (!std::has_single_bit(type))
            continue;
         auto kind = block.kind(i);
         if (static_cast<std::uint32_t>(kind) >= numEventKinds)
            continue;
         // The service an event is from is the one that emitted it, and
         // its kind is the one it was emitted as, whatever it claimed.
         psio::mutable_view<UiEvent, psio::pssz> writable{bytes};
         auto                                    body = writable.template get<1>().get();
         if (!body.template get<0>().set(block.caller(i)) ||
             !body.template get<1>().set(type | eventKindBit(kind)))
            continue;
         auto packed     = event->body().bytes();
         block.bodies[i] = {static_cast<std::uint32_t>(packed.data() - block.records()),
                            static_cast<std::uint32_t>(packed.size())};
      }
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
         matches.push_back({entry.subscriber, static_cast<std::uint16_t>(event)});
      }
   }

   void UiEventDispatcher::dispatch(const std::shared_ptr<UiEventBlock>& block)
   {
      prepare(*block);
      dispatching  = block->blockNum;
      const auto n = block->count();
      // Selections index events with 16 bits
      check(n <= 65536, "too many UI events in a block");
      matches.clear();
      touched.clear();
      if (!topics.empty())
      {
         for (std::uint32_t i = 0; i < n; ++i)
         {
            if (block->bodies[i].size == 0)
               continue;
            auto event   = psio::pssz_view<UiEvent>{block->event(i)};
            auto service = block->caller(i).value;
            auto type    = event.body()->type();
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
      }

      // Every selection at its exact size, one after another
      std::uint32_t words = 0;
      for (auto index : touched)
      {
         auto& sub  = subs[index];
         sub.bitmap = UiSelection::useBitmap(sub.matches, n);
         sub.cursor = words;
         sub.filled = 0;
         words += sub.bitmap ? UiSelection::bitmapWords(n) : UiSelection::listWords(sub.matches);
      }
      block->selections.assign(words, 0);
      for (const auto& m : matches)
      {
         auto& sub  = subs[m.subscriber];
         auto* data = block->selections.data() + sub.cursor;
         if (sub.bitmap)
            data[m.event / 64] |= std::uint64_t{1} << (m.event % 64);
         else
            std::memcpy(reinterpret_cast<char*>(data) + std::size_t{sub.filled++} * 2, &m.event, 2);
      }

      // Read-only from here
      std::shared_ptr<const UiEventBlock> shared = block;
      for (auto index : touched)
      {
         auto&       sub = subs[index];
         UiSelection selection{block->selections.data() + sub.cursor, sub.matches, n, sub.bitmap};
         sub.matches = 0;
         sub.last    = ~std::uint32_t{0};
         auto sink   = sub.sink.lock();
         if (!sink)
         {
            remove(index);
         }
         else if (!sink->uiEvents(shared, selection, sub.sub))
         {
            // The sink is too far behind: every subscription of it ends
            unsubscribe(sink.get());
            sink->uiReset(block->blockNum, true);
         }
      }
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

   std::size_t eventsOfBlockHeader(std::vector<char>&  header,
                                   const UiEventBlock& block,
                                   std::uint32_t       sub,
                                   const UiSelection&  selection)
   {
      // [u8 which message][u32 size of the record's fixed part][u32 block]
      // [u32 sub][u32 where the list begins] and the list: [u32 where body
      // i begins] * n, the bodies after.
      static constexpr std::size_t fixed = 1 + 4 + 4 + 4 + 4;
      const std::uint32_t          n     = selection.count;
      header.resize(fixed + std::size_t{n} * 4);
      static_assert(
          std::is_same_v<std::variant_alternative_t<1, EventSocketMessage>, EventsOfBlock>);
      header[0] = 1;  // which alternative of EventSocketMessage
      std::uint32_t listAt = 4 + 4 + 4;  // the fixed part, and where the list is in it
      std::memcpy(header.data() + 1, &listAt, 4);
      std::memcpy(header.data() + 5, &block.blockNum, 4);
      std::memcpy(header.data() + 9, &sub, 4);
      std::memcpy(header.data() + 13, &listAt, 4);
      std::uint32_t at  = n * 4;  // from the start of the list
      std::size_t   pos = fixed;
      selection.forEach(
          [&](std::uint32_t i)
          {
             std::memcpy(header.data() + pos, &at, 4);
             pos += 4;
             at += block.bodies[i].size;
          });
      return fixed + at;
   }

   // ---------------------------------------------------------------------
   // UiEventHub

   UiEventHub::~UiEventHub() = default;

   void UiEventHub::start(Post post)
   {
      std::lock_guard l{mutex};
      post_ = std::move(post);
      enabled_.store(true, std::memory_order_relaxed);
   }

   void UiEventHub::stop()
   {
      // (`recent` holds blocks; they go back to nothing once the hub is
      // disabled. It is the dispatch thread's, which has stopped being
      // posted to by the time this returns, and is cleared with the hub.)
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

   void UiEventHub::publish(std::unique_ptr<UiEventBlock> block)
   {
      // Back to the pool when the last connection has written it
      std::shared_ptr<UiEventBlock> shared{
          block.release(), [weak = weak_from_this()](UiEventBlock* b)
          {
             if (auto self = weak.lock())
                self->recycle(b);
             else
                delete b;
          }};
      // The consumers that hold up the chain, for a bounded time
      for (const auto& consumer : consumers)
         consumer->waitForRoom(consumerBound);
      post([self = shared_from_this(), shared = std::move(shared)]
           {
              if (self->haveLast && shared->previous != self->lastId)
              {
                 // Not the block after the last: what is kept is of
                 // another fork
                 self->recent.clear();
                 self->dispatcher.reset(shared->blockNum - 1);
                 for (const auto& consumer : self->consumers)
                    consumer->head(shared->blockNum - 1, shared->previous);
              }
              self->haveLast = true;
              self->lastNum  = shared->blockNum;
              self->lastId   = shared->blockId;
              self->dispatcher.dispatch(shared);
              if (self->recent.size() == keepBlocks)
                 self->recent.erase(self->recent.begin());
              self->recent.push_back(shared);
              // Checked, and written by nobody from here on
              for (const auto& consumer : self->consumers)
                 consumer->push(shared);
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
              for (const auto& consumer : self->consumers)
                 consumer->head(blockNum, blockId);
           });
   }

   void UiEventHub::addConsumer(std::shared_ptr<EventConsumerQueue> consumer)
   {
      consumers.push_back(std::move(consumer));
   }

   void EventConsumerQueue::push(std::shared_ptr<const UiEventBlock> block)
   {
      std::lock_guard l{mutex};
      if (stopped || behind)
         return;
      Item item{.kind = Item::block, .blockNum = block->blockNum, .blockId = block->blockId};
      item.events = std::move(block);
      items.push_back(std::move(item));
      ready.notify_one();
   }

   void EventConsumerQueue::head(BlockNum blockNum, const Checksum256& blockId)
   {
      std::lock_guard l{mutex};
      if (stopped)
         return;
      // Blocks after the new head that the consumer has not taken yet are
      // not given to it at all
      while (!items.empty() && items.back().kind == Item::block &&
             items.back().blockNum > blockNum)
         items.pop_back();
      items.push_back(Item{.kind = Item::head, .blockNum = blockNum, .blockId = blockId});
      room.notify_all();
      ready.notify_one();
   }

   bool EventConsumerQueue::waitForRoom(std::chrono::milliseconds bound)
   {
      std::unique_lock l{mutex};
      if (stopped || behind)
         return !behind;
      if (room.wait_for(l, bound, [&] { return stopped || items.size() < limit; }))
         return true;
      // The chain goes on without it. What it holds it still gets.
      behind = true;
      return false;
   }

   std::optional<EventConsumerQueue::Item> EventConsumerQueue::pop()
   {
      std::unique_lock l{mutex};
      ready.wait(l, [&] { return stopped || !items.empty() || behind; });
      if (stopped)
         return std::nullopt;
      if (items.empty())
      {
         // Caught up with what it was given: it is told what it missed
         // and is given blocks again
         behind = false;
         return Item{.kind = Item::missed, .blockNum = lastGiven};
      }
      auto item = std::move(items.front());
      items.pop_front();
      lastGiven = item.blockNum;
      room.notify_all();
      return item;
   }

   void EventConsumerQueue::stop()
   {
      std::lock_guard l{mutex};
      stopped = true;
      items.clear();
      room.notify_all();
      ready.notify_all();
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
                 const auto oldest =
                     self->recent.empty() ? self->lastNum + 1 : self->recent.front()->blockNum;
                 if (from < oldest)
                 {
                    sink->uiGap(self->dispatcher.sub(index), oldest);
                    continue;
                 }
                 for (const auto& block : self->recent)
                 {
                    if (block->blockNum >= from && !self->dispatcher.replay(index, block))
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
