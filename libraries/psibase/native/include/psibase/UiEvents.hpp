#pragma once

// UI events on the node (gofractally/psibase#2311). The types a service and
// a client see are in psibase/UiEvent.hpp.
//
// Who owns what:
//
//   chain thread     the UiEventBlock of the block being executed. An emit
//                    is one copy from wasm memory to the end of its buffer.
//                    When the block becomes the head it is given to the hub.
//   dispatch thread  (whatever UiEventHub::start was given to post to; one
//                    thing at a time) the subscriptions. It validates the
//                    events of a block, finds who is to be sent which, and
//                    hands each connection the block and its selection.
//   a connection     its own queue of (block, selection) to write.
//
// Data goes one way: chain thread -> dispatch thread -> connections.
// Nothing comes back to the chain thread, and no structure is written by
// two threads: a block is written by the chain thread, then by the dispatch
// thread, and is read-only from the moment a connection can see it.

#include <psibase/AccountNumber.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/block.hpp>

#include <atomic>
#include <bit>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <optional>
#include <cstdint>
#include <cstring>
#include <functional>
#include <memory>
#include <mutex>
#include <span>
#include <unordered_map>
#include <vector>

namespace psibase
{
   /// The events of one block, of every kind, in the order they were
   /// emitted: one flat buffer.
   ///
   ///   [u32 offset] * (maxEvents + 1)   where each record starts, and the end
   ///   records, back to back, each:     [u64 caller][u8 kind][packed UiEvent]
   ///
   /// The buffer is address space reserved for the most a block may hold
   /// (the chain's maxUiEvents, each at most maxUiEventSize); memory is
   /// used only as far as it is written, and it is never moved or grown. `caller` is the service that
   /// called emitEvent, written by the node.
   class UiEventBlock
   {
     public:
      explicit UiEventBlock(std::uint32_t maxEvents);
      ~UiEventBlock();
      UiEventBlock(const UiEventBlock&)            = delete;
      UiEventBlock& operator=(const UiEventBlock&) = delete;

      // Set when the block is published
      BlockNum    blockNum = 0;
      Checksum256 blockId  = {};
      Checksum256 previous = {};

      std::uint32_t maxEvents() const { return maxEvents_; }

      // ---- chain thread ----

      /// One copy. The caller has checked the chain's limit and that the
      /// event is no larger than maxUiEventSize.
      void append(AccountNumber caller, EventKind kind, std::span<const char> event);
      /// For undoing the events of a transaction that failed
      struct Mark
      {
         std::uint32_t count = 0;
         std::uint32_t end   = 0;
      };
      Mark mark() const { return {count_, end_}; }
      void rollback(Mark m);
      /// Keeps the first `count` events
      void rollbackTo(std::uint32_t count);
      /// Empty again, for the next block. Memory beyond a few megabytes is
      /// given back.
      void clear();

      // ---- dispatch thread, then anyone ----

      std::uint32_t count() const { return count_; }
      AccountNumber caller(std::uint32_t i) const;
      EventKind     kind(std::uint32_t i) const;
      /// Which records are history events, in order: what a consumer that
      /// indexes history reads, without looking at the others. Written by
      /// the chain thread as it appends.
      const std::vector<std::uint16_t>& history() const { return history_; }
      /// The packed UiEvent as the service wrote it (see UiEventDispatcher
      /// for what has been checked and changed by the time a connection
      /// sees a block).
      std::span<const char> event(std::uint32_t i) const;
      std::span<char>       event(std::uint32_t i);

      /// Where the packed UiEventBody of event i is. Size 0: the event was
      /// malformed and is sent to nobody.
      struct Range
      {
         std::uint32_t offset = 0;
         std::uint32_t size   = 0;
      };
      std::span<const char> body(std::uint32_t i) const
      {
         return {records() + bodies[i].offset, bodies[i].size};
      }

      // Filled by the dispatcher
      std::vector<Range>         bodies;
      std::vector<std::uint64_t> selections;

      const char* records() const { return base_ + tableBytes_; }
      char*       records() { return base_ + tableBytes_; }

     private:
      std::uint32_t offset(std::uint32_t i) const
      {
         std::uint32_t result;
         std::memcpy(&result, base_ + std::size_t{i} * 4, 4);
         return result;
      }
      char*         base_       = nullptr;
      std::size_t   mapped_     = 0;
      std::size_t   tableBytes_ = 0;
      std::uint32_t maxEvents_  = 0;
      std::uint32_t count_      = 0;
      std::uint32_t end_        = 0;
      std::vector<std::uint16_t> history_;
   };

   /// Which events of a block one connection is sent. Two forms, chosen by
   /// how many there are: a list of 16-bit indexes in ascending order, or,
   /// once the list would be as large, one bit per event of the block.
   /// Either way it is at most (events in the block) / 8 bytes, in the
   /// block's `selections`.
   struct UiSelection
   {
      const std::uint64_t* data        = nullptr;
      std::uint32_t        count       = 0;  // events selected
      std::uint32_t        blockEvents = 0;  // events in the block
      bool                 bitmap      = false;

      static std::uint32_t bitmapWords(std::uint32_t blockEvents)
      {
         return (blockEvents + 63) / 64;
      }
      static std::uint32_t listWords(std::uint32_t count) { return (count + 3) / 4; }
      /// The crossover: a list of 16-bit indexes until it would take as
      /// much room as the bitmap (count >= events / 16).
      static bool useBitmap(std::uint32_t count, std::uint32_t blockEvents)
      {
         return listWords(count) >= bitmapWords(blockEvents);
      }

      /// f(index) for each selected event, in the order they were emitted
      template <typename F>
      void forEach(F&& f) const
      {
         if (bitmap)
         {
            for (std::uint32_t w = 0, n = bitmapWords(blockEvents); w < n; ++w)
               for (auto bits = data[w]; bits; bits &= bits - 1)
                  f(w * 64 + static_cast<std::uint32_t>(std::countr_zero(bits)));
         }
         else
         {
            auto p = reinterpret_cast<const char*>(data);
            for (std::uint32_t i = 0; i < count; ++i)
            {
               std::uint16_t index;
               std::memcpy(&index, p + std::size_t{i} * 2, 2);
               f(std::uint32_t{index});
            }
         }
      }
   };

   /// The bytes that stand in front of the selected bodies of a block to
   /// make, with them, the packed EventSocketMessage holding an
   /// EventsOfBlock: which message it is, the block, the subscription, and
   /// where each body begins. The bodies follow as they lie in the block.
   /// Returns the size of the whole message.
   std::size_t eventsOfBlockHeader(std::vector<char>&  header,
                                   const UiEventBlock& block,
                                   std::uint32_t       sub,
                                   const UiSelection&  selection);

   /// What is sent events: a WebSocket. Called on the dispatch thread; an
   /// implementation passes what it is given to its own thread.
   struct UiEventSink
   {
      virtual ~UiEventSink() = default;
      /// The subscription is in effect: the events of every block after
      /// `after` follow.
      virtual void uiSubscribed(BlockNum after) = 0;
      /// The selected events of `block` for the sink's subscription `sub`.
      /// The selection points into the block, or into `keep` if that is
      /// given (a block replayed to one subscription). Returns false if the
      /// sink cannot take them (it is too far behind); it is then
      /// unsubscribed and uiReset is called with `unsubscribed`.
      virtual bool uiEvents(const std::shared_ptr<const UiEventBlock>& block,
                            UiSelection                                selection,
                            std::uint32_t                              sub,
                            std::shared_ptr<const void>                keep = nullptr) = 0;
      /// Subscription `sub` asked for blocks the node no longer has;
      /// `oldest` is the first it could have been given.
      virtual void uiGap(std::uint32_t sub, BlockNum oldest) = 0;
      /// Events were lost. `unsubscribed`: and no more follow; the sink
      /// (a connection) closes.
      virtual void uiReset(BlockNum after, bool unsubscribed) = 0;
   };

   /// The subscriptions, and the pass over a block that finds who is sent
   /// what. Not thread safe: UiEventHub runs it on the dispatch thread.
   class UiEventDispatcher
   {
     public:
      /// Replaces the sink's subscriptions (its filters, grouped by their
      /// `sub`). No filters: unsubscribes. Returns the subscriptions that
      /// are new, for replay: one whose number the sink already had goes
      /// on from where it was. A client therefore uses a number once.
      std::vector<std::uint32_t> subscribe(const std::shared_ptr<UiEventSink>& sink,
                                           const UiSubscription&               subscription);
      void                       unsubscribe(const UiEventSink* sink);
      /// How many sinks are subscribed
      std::size_t subscribers() const { return bySink.size(); }
      /// The first block a subscription returned by subscribe wants (0:
      /// whatever comes next), and its number
      BlockNum      from(std::uint32_t index) const { return subs[index].from; }
      std::uint32_t sub(std::uint32_t index) const { return subs[index].sub; }
      /// Gives one subscription what it is to be sent of a block that was
      /// dispatched before it existed. False if its sink is gone or cannot
      /// take it.
      bool replay(std::uint32_t index, const std::shared_ptr<const UiEventBlock>& block);

      /// For each event of the block, in place: checks that it is a
      /// well-formed UiEvent with one type bit (one that is not is sent to
      /// nobody), writes the caller as the body's service, and records
      /// where the body is. Then gives each subscriber its selection. From
      /// here on the block is read-only.
      void dispatch(const std::shared_ptr<UiEventBlock>& block);
      /// The first half of dispatch alone
      static void prepare(UiEventBlock& block);
      /// Tells every subscriber that events were lost
      void reset(BlockNum after);

     private:
      struct Subscriber
      {
         std::weak_ptr<UiEventSink> sink;
         const UiEventSink*         key = nullptr;
         std::uint32_t              sub  = 0;
         BlockNum                   from = 0;
         std::vector<UiEventFilter> filters;
         // Scratch of dispatch
         std::uint32_t matches = 0;
         std::uint32_t last    = ~std::uint32_t{0};
         std::uint32_t cursor  = 0;
         std::uint32_t filled  = 0;
         bool          bitmap  = false;
      };
      // Events of `service` that `account` may see. The empty account
      // stands for public events.
      struct Topic
      {
         std::uint64_t service = 0;
         std::uint64_t account = 0;
         friend bool   operator==(const Topic&, const Topic&) = default;
      };
      struct TopicHash
      {
         std::size_t operator()(const Topic& t) const
         {
            auto x = t.service * 0x9e3779b97f4a7c15ull ^ (t.account + 0x7f4a7c15u);
            x ^= x >> 32;
            return static_cast<std::size_t>(x * 0xd6e8feb86659fd93ull);
         }
      };
      struct Entry
      {
         std::uint32_t subscriber = 0;
         std::uint64_t mask       = 0;  // kind bits and event bits
      };
      struct Match
      {
         std::uint32_t subscriber = 0;
         std::uint16_t event      = 0;
      };
      void link(std::uint32_t index, bool add);
      void remove(std::uint32_t index);
      void match(const Topic& topic, std::uint64_t type, std::uint32_t event);

      std::unordered_map<Topic, std::vector<Entry>, TopicHash> topics;
      std::vector<Subscriber>                                  subs;
      std::vector<std::uint32_t>                               freeSubs;
      std::unordered_map<const UiEventSink*, std::vector<std::uint32_t>> bySink;
      // The block being dispatched
      BlockNum dispatching = 0;
      // Scratch of dispatch; capacity is kept from block to block
      std::vector<Match>         matches;
      std::vector<std::uint32_t> touched;
   };

   /// The node's UI events: gives the chain thread a buffer per block,
   /// takes the block when it becomes the head, and runs the dispatcher.
   ///
   /// A hub that was not started keeps nothing: open() returns null and an
   /// emit is then a size check and two additions.
   /// The feed of one node-local event consumer (gofractally/psibase#2311,
   /// section 4): the blocks that became the head, handed off the chain's
   /// thread to a thread that runs the consumer.
   ///
   /// Three threads use it. The chain thread asks for room before it
   /// publishes a block (`waitForRoom`): that is the back-pressure, and it
   /// is bounded, so a slow consumer cannot stop the chain; when the bound
   /// passes the consumer is marked behind and is given nothing until it
   /// has caught up with what it holds, then told what it missed. The
   /// dispatch strand, which has checked the block's events by then and
   /// after which nobody writes them, adds blocks and changes of head. The
   /// consumer's thread takes them.
   class EventConsumerQueue
   {
     public:
      struct Item
      {
         enum Kind
         {
            block,
            head,
            missed
         };
         Kind                                kind = block;
         std::shared_ptr<const UiEventBlock> events;
         BlockNum                            blockNum = 0;
         Checksum256                         blockId  = {};
      };
      explicit EventConsumerQueue(std::size_t limit = 64) : limit(limit) {}

      // The dispatch strand
      void push(std::shared_ptr<const UiEventBlock> block);
      void head(BlockNum blockNum, const Checksum256& blockId);
      // The chain thread. False: the bound passed; the consumer is behind.
      bool waitForRoom(std::chrono::milliseconds bound);
      // The consumer's thread. Nothing: stopped.
      std::optional<Item> pop();
      void                stop();

     private:
      std::mutex              mutex;
      std::condition_variable room;
      std::condition_variable ready;
      std::deque<Item>        items;
      std::size_t             limit;
      bool                    behind    = false;
      bool                    stopped   = false;
      BlockNum                lastGiven = 0;
   };

   class UiEventHub : public std::enable_shared_from_this<UiEventHub>
   {
     public:
      /// Runs a function on the dispatch thread: one at a time, in order.
      using Post = std::function<void(std::function<void()>)>;

      ~UiEventHub();
      /// Events are kept and delivered from now on
      void start(Post post);
      /// No more are kept. Nothing is posted after this returns.
      void stop();
      bool enabled() const { return enabled_.load(std::memory_order_relaxed); }

      // ---- chain thread ----

      /// An empty buffer for a block, or null if the hub is not started
      std::unique_ptr<UiEventBlock> open(std::uint32_t maxEvents);
      /// The block is the head. Its blockNum, blockId and previous are set.
      void publish(std::unique_ptr<UiEventBlock> block);
      /// The head is this block, and its events (if it was not the last
      /// block published) were not seen: subscribers are told to read their
      /// state again.
      void headChanged(BlockNum blockNum, const Checksum256& blockId);

      // ---- any thread ----

      void subscribe(std::shared_ptr<UiEventSink> sink, UiSubscription subscription);
      /// The sink is going away. It may be destroyed once this returns:
      /// the dispatcher only holds a weak reference.
      void unsubscribe(const UiEventSink* sink);

      /// A node-local consumer of the blocks that become the head. Added
      /// before the chain runs. The chain waits at most `consumerBound` per
      /// block for a consumer to have room.
      void                      addConsumer(std::shared_ptr<EventConsumerQueue> consumer);
      std::chrono::milliseconds consumerBound{2000};

     private:
      void recycle(UiEventBlock* block);
      bool post(std::function<void()> f);

      std::atomic<bool> enabled_{false};
      std::mutex        mutex;  // post_; held while posting
      Post              post_;
      // Taken by whichever thread drops the last reference to a block, which
      // can be inside a post: not the same mutex.
      std::mutex                                 poolMutex;
      std::vector<std::unique_ptr<UiEventBlock>> pool;

      // Set before the chain runs; read by the chain thread and the strand
      std::vector<std::shared_ptr<EventConsumerQueue>> consumers;
      // Dispatch thread only
      UiEventDispatcher dispatcher;
      // The last few blocks dispatched, oldest first, for a subscription
      // that starts at a block already gone by. Emptied when the chain
      // does not continue from the last of them.
      static constexpr std::size_t                      keepBlocks = 16;
      std::vector<std::shared_ptr<const UiEventBlock>> recent;
      bool              haveLast = false;
      BlockNum          lastNum  = 0;
      Checksum256       lastId   = {};
   };
}  // namespace psibase
