#pragma once

// UI events on the node (gofractally/psibase#2311). The types a service and
// a client see are in psibase/UiEvent.hpp.
//
// Who owns what:
//
//   chain thread     the UiEventBlock of the block being executed. An emit
//                    is one copy from wasm memory to the end of its buffer.
//                    After each transaction that succeeded, the events it
//                    added are copied into stream memory (EventStream) and
//                    the dispatch thread is told where they are: a block
//                    reaches its subscribers a transaction at a time. The
//                    block's own event comes last, when the block is
//                    finished and is the head.
//   dispatch thread  (whatever UiEventHub::start was given to post to; one
//                    thing at a time) the subscriptions. It checks the
//                    events where they lie in stream memory and gives each
//                    connection small entries that point at the ones that
//                    are its own. No connection ever holds a block's buffer.
//   a connection     its own bounded queue of entries. To send, it copies
//                    its events out of stream memory into its own buffer
//                    and writes to the network from there.
//
// Data goes one way: chain thread -> dispatch thread -> connections.
// Nothing comes back to the chain thread, and it waits for nobody. Stream
// memory is written by the chain thread only and is never unmapped or
// reference counted: what is in it is good until a time (its expiration),
// after which a connection that has not yet copied it out is too slow and
// is closed. A block that is given up after part of it was sent (it failed,
// or another block took its place) is taken back: exactly the connections
// that were sent part of it are told EventsReset(the block before it).

#include <psibase/AccountNumber.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/block.hpp>

#include <atomic>
#include <chrono>
#include <deque>
#include <bit>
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
      const std::vector<std::uint32_t>& history() const { return history_; }
      /// The packed UiEvent as the service wrote it. Nobody changes it:
      /// whoever reads a block checks an event for itself and takes who
      /// emitted it and its kind from `caller` and `kind`, not from what
      /// the event says (see checkedRecord).
      std::span<const char> event(std::uint32_t i) const;

      const char* records() const { return base_ + tableBytes_; }
      char*       records() { return base_ + tableBytes_; }

      // ---- the hub's, on the chain thread ----

      /// How many of the records are in stream memory already
      std::uint32_t streamed = 0;
      /// Which block of the stream this is (0: nothing of it was streamed)
      std::uint64_t streamToken = 0;
      /// Called if the buffer is cleared or destroyed after part of it was
      /// streamed and before the block was published: the block was given up
      std::function<void()> onAbandon;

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
      std::vector<std::uint32_t> history_;
   };

   /// A clock that is read without a system call: std::chrono::steady_clock,
   /// which on macOS is mach_absolute_time (the commpage) and on Linux
   /// clock_gettime through the vDSO. Milliseconds since the process
   /// started using it.
   std::uint64_t eventClockMs();

   /// Stream memory: where the dispatch thread puts its one copy of the
   /// events it delivers, for connections to copy out of.
   ///
   /// One ring of address space, written from front to back and then again
   /// from the front. It is never unmapped and nothing counts references to
   /// it: a position in the stream is a 64-bit count of bytes ever written,
   /// so a reader can tell, after it has copied, whether what it copied was
   /// written over meanwhile (`intact`). The writer says how far it has
   /// claimed BEFORE it writes there.
   ///
   /// One writer (the chain thread); any number of readers on any thread.
   class EventStream
   {
     public:
      explicit EventStream(std::size_t capacity);
      ~EventStream();
      EventStream(const EventStream&)            = delete;
      EventStream& operator=(const EventStream&) = delete;

      std::size_t capacity() const { return capacity_; }

      // ---- the writer ----

      /// `size` contiguous bytes (at most capacity). What was there is
      /// gone from the moment this returns. Returns their position.
      std::uint64_t allocate(std::size_t size, char*& dest);

      // ---- readers ----

      /// Whether [pos, pos + size) has not been written over. A reader
      /// copies and then asks; true means the copy is of what was put there.
      bool intact(std::uint64_t pos) const
      {
         return head_.load(std::memory_order_seq_cst) <= pos + capacity_;
      }
      const char* at(std::uint64_t pos) const { return base_ + (pos % capacity_); }

     private:
      char*                      base_     = nullptr;
      std::size_t                capacity_ = 0;
      std::atomic<std::uint64_t> head_{0};
   };

   // What is in stream memory: records, one after another, each
   //
   //    [u32 size of this record][u64 the service that emitted it]
   //    [u8 its kind][3 unused][packed UiEvent, as the service wrote it]
   //
   // Nobody changes a record once it is written. Who emitted an event and
   // its kind are in front of it; whoever copies one out writes them into
   // the body of its own copy (copyRun).
   inline constexpr std::size_t streamRecordHeader = 16;

   /// A run: records lying one after another in stream memory, every one
   /// of them for the connection that was given the run.
   struct UiStreamRun
   {
      std::uint64_t pos  = 0;
      std::uint32_t size = 0;
   };

   /// The events of one block for one subscription of a connection: its
   /// runs, in order, and until when they can be copied out.
   struct UiStreamEvents
   {
      BlockNum                     block = 0;
      std::uint32_t                sub   = 0;
      std::span<const UiStreamRun> runs;
      std::uint64_t                expires = 0;  // eventClockMs
      const EventStream*           stream  = nullptr;
   };

   /// Copies a run out of stream memory and lays its bodies out as the
   /// packed EventSocketMessage holding an EventsOfBlock is laid out after
   /// its header: appends the size of each body to `sizes` and the bodies
   /// to `bodies`, with the service that emitted each and its kind written
   /// into the copy. False if the run was no longer there (written over,
   /// or past `expires`): then nothing was appended that may be used.
   /// `scratch` is the caller's, kept between calls.
   bool copyRun(const EventStream&          stream,
                const UiStreamRun&          run,
                std::uint64_t               expires,
                std::vector<char>&          scratch,
                std::vector<std::uint32_t>& sizes,
                std::vector<char>&          bodies);

   /// The bytes that stand in front of the bodies to make, with them, the
   /// packed EventSocketMessage holding an EventsOfBlock: which message it
   /// is, the block, the subscription, and where each body begins. Returns
   /// the size of the whole message.
   std::size_t eventsOfBlockHeader(std::vector<char>&             header,
                                   BlockNum                       block,
                                   std::uint32_t                  sub,
                                   std::span<const std::uint32_t> bodySizes);

   /// What is sent events: a WebSocket. Called on the dispatch thread; an
   /// implementation passes what it is given to its own thread.
   struct UiEventSink
   {
      virtual ~UiEventSink() = default;
      /// The subscription is in effect: the events of every block after
      /// `after` follow.
      virtual void uiSubscribed(BlockNum after) = 0;
      /// Events of a block for the sink's subscription `events.sub`: runs
      /// in stream memory, which the sink copies out itself, later, before
      /// they expire. Nothing here outlives the call but the positions.
      /// Returns false if the sink cannot take them (its queue is full: it
      /// is too far behind); it is then unsubscribed and uiReset is called
      /// with `unsubscribed`.
      virtual bool uiEvents(const UiStreamEvents& events) = 0;
      /// Subscription `sub` asked for blocks the node no longer has;
      /// `oldest` is the first it could have been given.
      virtual void uiGap(std::uint32_t sub, BlockNum oldest) = 0;
      /// Events were lost. `unsubscribed`: and no more follow; the sink
      /// (a connection) closes.
      virtual void uiReset(BlockNum after, bool unsubscribed) = 0;
   };

   /// Records of one block lying one after another in stream memory: what
   /// one transaction added, or all of a block. The dispatch thread keeps
   /// it for a subscription that starts at a block already gone by.
   struct StreamedBlock
   {
      // The first of its block: with it, the block is there from its start
      bool          first    = true;
      BlockNum      blockNum = 0;
      Checksum256   blockId  = {};
      Checksum256   previous = {};
      std::uint64_t pos      = 0;  // of its first record
      std::uint64_t expires  = 0;
      // Where record i begins, from pos; one more entry: where they end
      std::vector<std::uint32_t> offsets;
      // Whether record i is a well-formed event (one that is not is sent
      // to nobody and is in no run)
      std::vector<bool> valid;
   };

   /// Record `i` of a part as the node vouches for it: the packed UiEvent
   /// copied into `out` with the service that emitted it and its kind
   /// written into its body (whatever the service claimed). False if the
   /// bytes are not a well-formed UiEvent with exactly one type bit, or are
   /// no longer there.
   bool checkedRecord(const EventStream&   stream,
                      const StreamedBlock& part,
                      std::uint32_t        i,
                      AccountNumber&       caller,
                      EventKind&           kind,
                      std::vector<char>&   out);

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
      /// dispatched before it existed, out of stream memory. False if its
      /// sink is gone or cannot take it, or the block is no longer there.
      bool replay(std::uint32_t index, const StreamedBlock& block);

      /// The writer's half (the chain thread): copies records [first, last)
      /// of the block once into stream memory, as they are, each behind who
      /// emitted it and its kind. Touches nothing of the dispatcher but
      /// stream memory. One part, unless they are more than stream memory
      /// holds at once.
      std::vector<StreamedBlock> write(const UiEventBlock& block,
                                       std::uint32_t       first,
                                       std::uint32_t       last);
      /// The dispatch thread's half: checks each record where it lies (one
      /// that is not a UiEvent with one type bit is sent to nobody) and
      /// gives each subscriber its runs. False, and nobody was given
      /// anything, if the part was written over or expired meanwhile.
      bool deliver(StreamedBlock& part);
      /// Both, for a whole block
      StreamedBlock dispatch(const UiEventBlock& block);
      StreamedBlock dispatch(const std::shared_ptr<UiEventBlock>& block) { return dispatch(*block); }

      /// Stream memory and how long what is put in it may be copied out.
      /// The defaults: 64 MiB, which holds the events of several full
      /// seconds of an ordinary chain (when more is streamed than fits in
      /// a lifetime, the oldest is written over early and whoever had not
      /// copied it yet is too slow); and 5 seconds, a few block intervals,
      /// so that a connection is given time to send what one block brought
      /// before the next ones arrive, and a subscription that starts just
      /// after its query finds the blocks in between still there.
      explicit UiEventDispatcher(std::size_t streamBytes = std::size_t{64} << 20);
      EventStream&       stream() { return stream_; }
      const EventStream& stream() const { return stream_; }
      std::uint64_t lifetimeMs = 5000;
      /// Tells every subscriber that events were lost
      void reset(BlockNum after);
      /// The sinks that were given part of block `trackBlock` (0: none is
      /// tracked): the ones to tell if the block is given up
      BlockNum                                                           trackBlock = 0;
      std::unordered_map<const UiEventSink*, std::weak_ptr<UiEventSink>> given;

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
         std::uint32_t event      = 0;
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
      std::vector<UiStreamRun>   runs;
      EventStream                stream_;
      // Gives subscriber `index` its runs for the records `events` (in
      // ascending order) of `block`
      bool give(std::uint32_t index, const StreamedBlock& block,
                std::span<const std::uint32_t> events);
   };

   /// The node's UI events: gives the chain thread a buffer per block,
   /// takes the block when it becomes the head, and runs the dispatcher.
   ///
   /// A hub that was not started keeps nothing: open() returns null and an
   /// emit is then a size check and two additions.
   class UiEventHub : public std::enable_shared_from_this<UiEventHub>
   {
     public:
      /// Runs a function on the dispatch thread: one at a time, in order.
      using Post = std::function<void(std::function<void()>)>;

      /// How much stream memory there is and for how long what is put in
      /// it may be copied out (see UiEventDispatcher)
      explicit UiEventHub(std::size_t   streamBytes = std::size_t{64} << 20,
                          std::uint64_t lifetimeMs  = 5000);
      ~UiEventHub();
      /// Events are kept and delivered from now on
      void start(Post post);
      /// No more are kept. Nothing is posted after this returns.
      void stop();
      bool enabled() const { return enabled_.load(std::memory_order_relaxed); }

      // ---- chain thread ----

      /// An empty buffer for a block, or null if the hub is not started
      std::unique_ptr<UiEventBlock> open(std::uint32_t maxEvents);
      /// A transaction of the block succeeded: the events added since the
      /// last call go to their subscribers now. The block's blockNum and
      /// previous are set. A buffer that is cleared or destroyed after
      /// this and before publish takes the block back (see onAbandon).
      void stream(UiEventBlock& block);
      /// The block is finished and is the head. Its blockNum, blockId and
      /// previous are set. What was not streamed yet (the block's own
      /// event, which is appended last) goes out now.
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

     private:
      void recycle(UiEventBlock* block);
      bool post(std::function<void()> f);
      // Chain thread: the block's records not yet in stream memory
      std::vector<StreamedBlock> writeRest(UiEventBlock& block);
      std::atomic<std::uint64_t> tokens{0};

     public:
      /// Called on the dispatch thread with each part that was checked and
      /// delivered (a tester reads a chain's events here). Set before start.
      std::function<void(const StreamedBlock&, const EventStream&)> tap;

     private:

      std::atomic<bool> enabled_{false};
      std::mutex        mutex;  // post_; held while posting
      Post              post_;
      // Taken by whichever thread drops the last reference to a block, which
      // can be inside a post: not the same mutex.
      std::mutex                                 poolMutex;
      std::vector<std::unique_ptr<UiEventBlock>> pool;

      // Dispatch thread only
      UiEventDispatcher dispatcher;
      // The blocks still in stream memory, oldest first, for a
      // subscription that starts at a block already gone by. Emptied when
      // the chain does not continue from the last of them.
      std::deque<StreamedBlock> recent;
      void                      forgetExpired();
      // The block that is being streamed: parts of it were delivered and
      // it is not finished
      struct Current
      {
         bool          active   = false;
         std::uint64_t token    = 0;
         BlockNum      blockNum = 0;
         Checksum256   previous = {};
         // It does not continue from the last finished block (a fork is
         // being switched to): nothing of it is delivered until it is
         // finished, after its subscribers were told to read again
         bool deferred = false;
         // Part of it was written over before it was delivered: nothing
         // more of it is, and everyone reads again when it is finished
         bool                       lost      = false;
         std::uint32_t              delivered = 0;
         std::vector<StreamedBlock> held;
      } cur;
      void begin(std::uint64_t token, BlockNum blockNum, const Checksum256& previous);
      void part(StreamedBlock&& p);
      void deliverNow(StreamedBlock&& p);
      void abandonCurrent();
      void abandoned(std::uint64_t token);
      // The newest block a subscription can be given from its start
      BlockNum newest() const;
      bool              haveLast = false;
      BlockNum          lastNum  = 0;
      Checksum256       lastId   = {};
   };
}  // namespace psibase
