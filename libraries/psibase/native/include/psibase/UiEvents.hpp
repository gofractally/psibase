#pragma once

// UI events on the node (gofractally/psibase#2311). The types a service and
// a client see are in psibase/UiEvent.hpp.
//
// Who owns what:
//
//   chain thread     writes every event that can be streamed (of every
//                    kind) into stream memory, a ring, as it is emitted:
//                    one copy from wasm memory. (A history event is also
//                    written into the indexer's memory; that is another
//                    destination, and the two do not read each other's.)
//                    A transaction that fails takes the write position
//                    back to where it began. After each transaction that
//                    succeeded the socket thread is told where its events
//                    lie. The block's own event comes last, when the
//                    block is finished and is the head.
//   dispatch thread  (the socket thread: whatever UiEventHub::start was
//                    given to post to; one thing at a time) the
//                    subscriptions. It checks the events where they lie
//                    and gives each connection small entries that point at
//                    the ones that are its own. It copies no event.
//   a connection     its own bounded queue of entries. To send, it copies
//                    its events out of stream memory into its own buffer
//                    and writes to the network from there.
//
// Data goes one way: chain thread -> dispatch thread -> connections.
// Nothing comes back to the chain thread, and it waits for nobody. Stream
// memory is written by the chain thread only, is never unmapped or
// reference counted, and nobody changes a record once it is told of: what
// is in it is good until a time (its expiration), after which a connection
// that has not yet copied it out is too slow and is closed. A block that
// is given up after part of it was sent (it failed, or another block took
// its place) is taken back: exactly the connections that were sent part of
// it are told EventsReset(the block before it).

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
   /// Limits of the socket side, set when the node starts (psinode's
   /// --max-websockets and --socket-lag-budget) and read as it runs.
   struct EventLimits
   {
      /// The most WebSocket connections the node holds at once; one more
      /// is refused (503). 4096 by default: each can have up to half a
      /// megabyte of entries waiting (maxUiPendingEntries), and each is a
      /// file descriptor.
      std::atomic<std::uint32_t> maxSockets{4096};
      /// How far the socket thread may be behind the chain thread (the
      /// time from when a transaction's events were told to it to when it
      /// delivers them) before the node sheds load. 50 ms by default: a
      /// twentieth of a block interval, far inside the 5 seconds for which
      /// stream memory is good.
      std::atomic<std::uint32_t> lagBudgetMs{50};
      /// The WebSocket connections there are now
      std::atomic<std::uint32_t> sockets{0};
   };
   EventLimits& eventLimits();

   /// A clock that is read without a system call: std::chrono::steady_clock,
   /// which on macOS is mach_absolute_time (the commpage) and on Linux
   /// clock_gettime through the vDSO. Milliseconds since the process
   /// started using it.
   std::uint64_t eventClockMs();

   /// Stream memory: where the chain thread writes the events that can be
   /// streamed, for the dispatch thread to read and connections to copy
   /// out of.
   ///
   /// One ring of address space, written from front to back and then again
   /// from the front; a record is never split across the end. It is never
   /// unmapped and nothing counts references to it: a position in the
   /// stream is a 64-bit count of bytes ever passed, so a reader can tell,
   /// after it has copied, whether what it copied was written over
   /// meanwhile (`intact`). The writer says how far it has claimed BEFORE
   /// it writes there.
   ///
   /// The writer never waits. If it comes round to data that has not
   /// expired, that data is gone early: whoever had not copied it finds it
   /// not intact, exactly as if its time had passed. The default size is
   /// what the chain's limits allow to be emitted within a lifetime (see
   /// UiEventDispatcher), so that this happens only to a reader that is
   /// behind by more than that. Memory is used only where something was
   /// written within about a lifetime: what lies behind is given back to
   /// the system (`release`).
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
      /// Where the next record goes
      std::uint64_t tail() const { return tail_; }
      /// Takes the write position back: what was written from `pos` on was
      /// never told to anyone (a transaction that failed). What those
      /// writes went over stays gone.
      void rewind(std::uint64_t pos) { tail_ = pos; }
      /// Everything written so far was written by `now` and may be given
      /// back to the system `lifetimeMs` later; gives back what is due.
      void release(std::uint64_t now, std::uint64_t lifetimeMs);

      // ---- readers ----

      /// Whether [pos, pos + size) has not been written over. A reader
      /// copies and then asks; true means the copy is of what was put there.
      bool intact(std::uint64_t pos) const
      {
         return claimed_.load(std::memory_order_seq_cst) <= pos + capacity_;
      }
      const char* at(std::uint64_t pos) const { return base_ + (pos % capacity_); }

     private:
      char*       base_     = nullptr;
      std::size_t capacity_ = 0;
      // The furthest the writer ever claimed: it only grows, also when the
      // write position is taken back
      std::atomic<std::uint64_t> claimed_{0};
      std::uint64_t              tail_ = 0;
      // Writer only: up to where memory was given back, and where the
      // write position stood at which time since
      std::uint64_t freed_ = 0;
      struct Passed
      {
         std::uint64_t pos  = 0;
         std::uint64_t time = 0;
      };
      std::deque<Passed> passed_;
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

   /// Where something is in a buffer
   struct BodyRange
   {
      std::size_t offset = 0;
      std::size_t size   = 0;
   };
   /// The one copy a connection makes: appends a run, as it lies in stream
   /// memory, to `buffer` (the connection's own), writes the service that
   /// emitted each event and its kind into the copy, and appends where the
   /// packed UiEventBody of each is in `buffer` to `bodies`. The bodies
   /// are sent from where they are. False if the run was no longer there
   /// (written over, or past `expires`): then nothing that was appended
   /// may be used.
   bool copyRunInto(const EventStream&      stream,
                    const UiStreamRun&      run,
                    std::uint64_t           expires,
                    std::vector<char>&      buffer,
                    std::vector<BodyRange>& bodies);

   /// The same, with the bodies gathered one after another as the packed
   /// EventSocketMessage holding an EventsOfBlock has them after its
   /// header (a second copy: for a caller that wants them so). Copies a
   /// run out of stream memory and lays its bodies out as the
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
      /// How much the sink was given and has not sent yet (entries)
      virtual std::size_t uiBacklog() const { return 0; }
   };

   /// Records of one block lying one after another in stream memory: what
   /// one transaction added (in two parts if the ring's end fell between).
   /// The dispatch thread keeps it for a subscription that starts at a
   /// block already gone by.
   struct StreamedBlock
   {
      // The first of its block: with it, the block is there from its start
      bool          first    = true;
      BlockNum      blockNum = 0;
      Checksum256   blockId  = {};
      Checksum256   previous = {};
      std::uint64_t pos      = 0;  // of its first record
      std::uint64_t expires  = 0;
      // When the chain thread told the dispatch thread of it (eventClockMs)
      std::uint64_t told = 0;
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

   /// The events of the block being executed, as the chain thread writes
   /// them: straight into stream memory, each behind who emitted it and
   /// its kind. What it has written and not yet handed to the hub (`take`)
   /// nobody else knows of, and can be taken back.
   class EventWriter
   {
     public:
      EventWriter(EventStream& stream, std::uint64_t lifetimeMs);
      ~EventWriter();
      EventWriter(const EventWriter&)            = delete;
      EventWriter& operator=(const EventWriter&) = delete;

      // blockNum and previous are set before the first take; blockId when
      // the block is finished
      BlockNum    blockNum = 0;
      Checksum256 blockId  = {};
      Checksum256 previous = {};

      /// One copy, from the caller's memory into stream memory. The caller
      /// has checked the chain's limit and that the event is no larger
      /// than maxUiEventSize.
      void append(AccountNumber caller, EventKind kind, std::span<const char> event);
      /// For undoing the events of a transaction that failed: where the
      /// write position and the writer's own bookkeeping stood
      struct Mark
      {
         std::uint64_t tail    = 0;
         std::uint32_t parts   = 0;
         std::uint32_t records = 0;
      };
      Mark mark() const;
      /// Back to `m`: what was written since is taken back
      void rollback(const Mark& m);
      /// Events written for the block and not taken back
      std::uint32_t count() const { return count_; }
      /// Of those, the ones not yet handed to the hub
      std::uint32_t pending() const { return count_ - taken_; }

      // ---- the hub's ----

      /// What was written since the last call, to be told to the dispatch
      /// thread. From here on it is not taken back.
      std::vector<StreamedBlock> take();
      /// Which block of the stream this is (0: nothing of it was told)
      std::uint64_t streamToken = 0;
      /// Called if the writer is destroyed after part of the block was
      /// told and before the block was published: the block was given up
      std::function<void()> onAbandon;

     private:
      EventStream&               stream_;
      std::uint64_t              lifetimeMs_;
      std::vector<StreamedBlock> parts_;
      std::uint32_t              count_ = 0;
      std::uint32_t              taken_ = 0;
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
      /// dispatched before it existed, out of stream memory. False if its
      /// sink is gone or cannot take it, or the block is no longer there.
      bool replay(std::uint32_t index, const StreamedBlock& block);

      /// Checks each record of a part where it lies (one that is not a
      /// UiEvent with one type bit is sent to nobody) and gives each
      /// subscriber its runs. False, and nobody was given anything, if the
      /// part was written over or expired meanwhile.
      bool deliver(StreamedBlock& part);

      /// Stream memory and how long what is put in it may be copied out.
      ///
      /// The lifetime, 5 seconds: a few block intervals, so that a
      /// connection has time to send what one block brought before the
      /// next ones arrive, and a subscription that starts just after its
      /// query finds the blocks in between still there.
      ///
      /// The size, 1 GiB of address space: what the chain's limits allow
      /// to be emitted in a lifetime. A block may hold 65536 events
      /// (ConfigRow: 8192 UI + 57344 history) of at most maxUiEventSize
      /// (about 2.6 KB) each, 170 MB, and there is a block a second: 850
      /// MB in 5 seconds. Memory is used only for what was written within
      /// about a lifetime (EventStream::release), so an ordinary chain
      /// uses a few megabytes of it.
      explicit UiEventDispatcher(std::size_t streamBytes = std::size_t{1} << 30);
      EventStream&       stream() { return stream_; }
      const EventStream& stream() const { return stream_; }
      std::uint64_t lifetimeMs = 5000;
      /// Tells every subscriber that events were lost
      void reset(BlockNum after);
      /// Overload: ends the hundredth of the sinks (at least one) that
      /// have the most waiting, as too slow. Returns how many.
      std::size_t shed(BlockNum block);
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
      // Who is served first changes from part to part
      std::uint32_t rotation = 0;
      EventStream   stream_;
      // Gives subscriber `index` its runs for the records `events` (in
      // ascending order) of `block`
      bool give(std::uint32_t index, const StreamedBlock& block,
                std::span<const std::uint32_t> events);
   };

   /// The node's streamed events: gives the chain thread a writer per
   /// block, is told after each transaction and when the block is the
   /// head, and runs the dispatcher.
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
      explicit UiEventHub(std::size_t   streamBytes = std::size_t{1} << 30,
                          std::uint64_t lifetimeMs  = 5000);
      ~UiEventHub();
      /// Events are kept and delivered from now on
      void start(Post post);
      /// No more are kept. Nothing is posted after this returns.
      void stop();
      bool enabled() const { return enabled_.load(std::memory_order_relaxed); }
      /// The socket thread is further behind the chain thread than the
      /// budget (EventLimits::lagBudgetMs). While it is, each part it
      /// delivers late ends the hundredth of the connections with the most
      /// waiting, and no new connection is admitted. It ends with the
      /// first part delivered within the budget.
      bool          overloaded() const { return overloaded_.load(std::memory_order_relaxed); }
      std::uint64_t shedCount() const { return shed_.load(std::memory_order_relaxed); }

      // ---- chain thread ----

      /// A writer for a block, or null if the hub is not started
      std::unique_ptr<EventWriter> open();
      /// A transaction of the block succeeded: the events written since
      /// the last call go to their subscribers now. The block's blockNum
      /// and previous are set. A writer that is destroyed after this and
      /// before publish takes the block back (see onAbandon).
      void stream(EventWriter& block);
      /// The block is finished and is the head. Its blockNum, blockId and
      /// previous are set. What was not told yet (the block's own event,
      /// which is written last) goes out now.
      void publish(std::unique_ptr<EventWriter> block);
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
      bool post(std::function<void()> f);
      // Chain thread: the block's records not yet told
      std::vector<StreamedBlock> takeRest(EventWriter& block);
      std::uint64_t              lifetimeMs_ = 5000;
      std::atomic<std::uint64_t> tokens{0};

     public:
      /// Called on the dispatch thread with each part that was checked and
      /// delivered (a tester reads a chain's events here). Set before start.
      std::function<void(const StreamedBlock&, const EventStream&)> tap;

     private:

      std::atomic<bool>          enabled_{false};
      std::atomic<bool>          overloaded_{false};
      std::atomic<std::uint64_t> shed_{0};
      std::mutex        mutex;  // post_; held while posting
      Post              post_;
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
