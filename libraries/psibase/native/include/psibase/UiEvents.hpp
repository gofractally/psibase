#pragma once

// UI events on the node (gofractally/psibase#2311). The types a service and
// a client see are in psibase/UiEvent.hpp.
//
// One ring (EventStream), one writer, readers that never touch the writer:
//
//   chain thread     the only writer. An emit that somebody wants is one
//                    copy from wasm memory into the ring at the writer's
//                    private tail; one that nobody wants (no socket is
//                    subscribed) is not written at all. A transaction that
//                    succeeded stores the tail in `published` and wakes the
//                    dispatch thread if, and only if, it sleeps: no
//                    allocation, no mutex, nothing posted. One that failed
//                    takes the tail back. Beside events the ring holds what
//                    happened to blocks: started, a transaction ended,
//                    finished (the head), given up, the head changed.
//   dispatch thread  a thread of the hub's own. Reads from its cursor to
//                    `published`, checks each event where it lies (the
//                    chain thread never does), and gives each connection
//                    small entries that point at the events that are its
//                    own. It copies no event. With nothing to do it sleeps.
//   a connection     its own bounded queue of entries. To send, it copies
//                    its events out of the ring into its own buffer and
//                    writes to the network from there.
//
// The ring is never unmapped, reference counted or edited: what is in it
// is good until it is written over or its time (its expiration) has
// passed, after which a connection that has not copied it out is too slow
// and is closed. The chain thread does not lose its progress to sockets:
// after each transaction it checks, with one load, that the dispatch
// thread has read the transaction before; if not it waits, once, for at
// most the lag budget, and then goes on. A dispatch thread that the writer
// came round to tells its subscribers to read again.
//
// A block that is given up after part of it was sent (it failed, or
// another block took its place) is taken back: exactly the connections
// that were sent part of it are told EventsReset(the block before it).
// Events that were not written because nobody was subscribed leave their
// block incomplete: whoever subscribed meanwhile is told EventsReset(that
// block) when it ends, and is exact from the next block on.

#include <psibase/AccountNumber.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/block.hpp>

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <bit>
#include <cstdint>
#include <cstring>
#include <functional>
#include <memory>
#include <mutex>
#include <span>
#include <thread>
#include <unordered_map>
#include <vector>

namespace psibase
{
   /// A clock that is read without a system call: std::chrono::steady_clock,
   /// which on macOS is mach_absolute_time (the commpage) and on Linux
   /// clock_gettime through the vDSO. Milliseconds since the process
   /// started using it.
   std::uint64_t eventClockMs();

   // What is in the ring: records, one after another, each a multiple of
   // 16 bytes and never split across the ring's end:
   //
   //    [u32 size of this record][u64 service][u8 kind][u8 what it is]
   //    [u8 unused bytes at its end][u8 flags] and then what it holds
   //
   // An event holds the packed UiEvent as the service wrote it; `service`
   // is who emitted it. Nobody changes a record once it is written:
   // whoever copies an event out writes who emitted it and its kind into
   // the body of its own copy (copyRun). The other records say what
   // happened to a block; their `service` is the block's token (which
   // block of the stream it is) and they hold an EventControl.
   inline constexpr std::size_t streamRecordHeader = 16;
   enum class EventRecord : std::uint8_t
   {
      event            = 0,
      pad              = 1,  // nothing: the rest of the ring before its end
      blockStart       = 2,
      transactionEnd   = 3,
      blockEnd         = 4,  // the block is finished and is the head
      blockAbandoned   = 5,
      headChanged      = 6,
   };
   // Flags of a record that is not an event
   inline constexpr std::uint8_t eventsSkipped = 1;  // events of the block were not written
   inline constexpr std::uint8_t eventsStarted = 2;  // (blockEnd) a blockStart went before
   /// What a record that is not an event holds
   struct EventControl
   {
      std::uint64_t timeMs   = 0;  // eventClockMs when it was written
      BlockNum      blockNum = 0;
      // The block's time (its header's, seconds since 1970) in the records
      // of a block; 0 in headChanged, which is of no block's making
      std::uint32_t blockTime = 0;
      Checksum256   blockId  = {};
      Checksum256   previous = {};
   };
   static_assert(sizeof(EventControl) == 80);

   /// The ring: where the chain thread writes what readers on other
   /// threads read in place.
   ///
   /// One mapping of address space, made once and never moved, written
   /// from front to back and then again from the front. A position is a
   /// 64-bit count of bytes ever passed, so a reader can tell, after it
   /// has read, whether what it read was written over meanwhile
   /// (`intact`): the writer says how far it has claimed BEFORE it writes
   /// there. What the writer has written is the readers' only from
   /// `published` on, which the writer stores when a transaction has
   /// succeeded; before that it may take its tail back.
   ///
   /// Memory is used only where something was written within about a
   /// lifetime: what lies behind is given back to the system (`release`).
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

      /// A record of `size` bytes (a multiple of 16, at most capacity) at
      /// the tail: its header is written, what it holds is the caller's to
      /// fill in (the returned pointer). What was there is gone from the
      /// moment this returns. `pad`: how many of its last bytes are unused.
      char* record(EventRecord   type,
                   std::uint64_t service,
                   std::uint8_t  kind,
                   std::uint8_t  flags,
                   std::size_t   size,
                   std::uint8_t  pad = 0);
      /// An event record: one copy of `event`. Returns its position.
      std::uint64_t event(AccountNumber caller, EventKind kind, std::span<const char> event);
      /// How long the record of an event of this size is
      static std::size_t eventRecordSize(std::size_t eventSize)
      {
         return (streamRecordHeader + eventSize + 15) & ~std::size_t{15};
      }
      /// Where the next record goes
      std::uint64_t tail() const { return tail_; }
      /// Takes the tail back: what was written from `pos` on was never
      /// published (a transaction that failed). Not behind `published`.
      void rewind(std::uint64_t pos) { tail_ = pos; }
      /// What was written is the readers' from now on
      void publish() { published_.store(tail_, std::memory_order_seq_cst); }
      /// Everything written so far was written by `now` and may be given
      /// back to the system `lifetimeMs` later; gives back what is due.
      /// Nothing at or beyond `keep` is given back, however old (a reader
      /// that is never to lose anything has not read it yet).
      void release(std::uint64_t now,
                   std::uint64_t lifetimeMs,
                   std::uint64_t keep = ~std::uint64_t{0});

      // ---- readers ----

      std::uint64_t published() const { return published_.load(std::memory_order_seq_cst); }
      /// Whether what was at `pos` has not been written over. A reader
      /// reads and then asks; true means it read what was put there.
      bool intact(std::uint64_t pos) const
      {
         return claimed_.load(std::memory_order_seq_cst) <= pos + capacity_;
      }
      const char* at(std::uint64_t pos) const { return base_ + (pos % capacity_); }

     private:
      char*       base_     = nullptr;
      std::size_t capacity_ = 0;
      // The furthest the writer ever claimed: it only grows, also when the
      // tail is taken back
      std::atomic<std::uint64_t> claimed_{0};
      std::atomic<std::uint64_t> published_{0};
      std::uint64_t              tail_ = 0;
      // Writer only: up to where memory was given back, and where the
      // tail stood at which time since
      std::uint64_t freed_ = 0;
      struct Passed
      {
         std::uint64_t pos  = 0;
         std::uint64_t time = 0;
      };
      std::deque<Passed> passed_;
   };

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
      // The block's time: its header's, seconds since 1970
      std::uint32_t                time  = 0;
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
   /// is, the block, the subscription, the block's time, and where each
   /// body begins. Returns the size of the whole message.
   std::size_t eventsOfBlockHeader(std::vector<char>&             header,
                                   BlockNum                       block,
                                   std::uint32_t                  sub,
                                   std::uint32_t                  time,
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
      /// How much the sink was given and has not sent yet (entries of its
      /// queue). When the dispatch thread is over its lag budget, the
      /// sinks with the most are the ones that go.
      virtual std::size_t uiBacklog() const { return 0; }
      /// The sink is ended for being behind, and no more follows. `why`
      /// is for the node's log (the client is told "too slow" whatever
      /// it was): "shed" when the dispatch thread was over its budget and
      /// this sink had the most waiting, "queue full" when it could not
      /// take what it was given.
      virtual void uiEnded(BlockNum after, const char* why) { uiReset(after, true); }
      /// The node has as many subscribers as it takes: the sink was not
      /// subscribed. A connection then only answers queries for a while
      /// (see EventLimits) and closes saying so.
      virtual void uiRefused() { uiReset(0, true); }
      /// Whether the sink was refused and only answers queries: it is not
      /// subscribed again, even when there is room.
      virtual bool uiAnswerOnly() const { return false; }
   };

   /// Limits of the socket side that the node's options set
   /// (psinode --max-websockets) and that are read as it runs
   struct EventLimits
   {
      /// The most sockets that are subscribed to events at once; one more
      /// is refused and closed ("too many subscribers"). 4096 by default:
      /// each is matched against every event, and can have up to
      /// maxUiPendingEntries entries waiting. (Connections that do not
      /// subscribe, such as peers, are not counted.)
      std::atomic<std::uint32_t> maxSubscribers{4096};
      /// The lag budget of the node's hub (UiEventHub::lagBudgetMs), in
      /// milliseconds (psinode --socket-lag-budget)
      std::atomic<std::uint32_t> lagBudgetMs{50};

      // A socket whose subscription is one too many is not closed at
      // once: a page's first view comes over this socket, as the answers
      // to its queries. It becomes ANSWER-ONLY: it is not subscribed (no
      // EventsSubscribed, no events, not counted as a subscriber, nothing
      // is written for it), every query on it is answered as usual, and
      // the node closes it with 1013 "too many subscribers" when it has
      // asked nothing for answerOnlyIdleMs, and in any case
      // answerOnlyMaxMs after it became answer-only.
      static constexpr std::uint64_t answerOnlyIdleMs = 2000;
      static constexpr std::uint64_t answerOnlyMaxMs  = 10000;
      /// The most answer-only sockets at once (0: as many as
      /// maxSubscribers). One more is closed at once.
      std::atomic<std::uint32_t> maxAnswerOnly{0};
      /// The answer-only sockets there are now
      std::atomic<std::uint32_t> answerOnly{0};
   };
   EventLimits& eventLimits();

   /// Event records of one block lying one after another in the ring: what
   /// one transaction added (in two parts if the ring's end fell between).
   /// The dispatch thread makes it as it reads, and keeps it for a
   /// subscription that starts at a block already gone by.
   struct StreamedBlock
   {
      // The first of its block: with it, the block is there from its start
      bool          first    = true;
      BlockNum      blockNum = 0;
      std::uint32_t time     = 0;  // the block's, seconds since 1970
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
      bool        subscribed(const UiEventSink* sink) const { return bySink.contains(sink); }
      /// Forgets the sinks that are gone (the dispatcher holds them
      /// weakly, and one may go without having said so). What
      /// `subscribers` says afterwards is the sinks that are alive.
      /// Returns how many were forgotten.
      std::size_t prune();
      /// Overload: ends, as too slow, the hundredth (at least one) of the
      /// sinks that have something waiting, the ones with the most first.
      /// Returns how many. A sink with nothing waiting is never ended:
      /// that would not help.
      std::size_t shed(BlockNum block);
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

      /// The ring and how long what is put in it may be copied out.
      ///
      /// The lifetime, 5 seconds: a few block intervals, so that a
      /// connection has time to send what one block brought before the
      /// next ones arrive, and a subscription that starts just after its
      /// query finds the blocks in between still there.
      ///
      /// The size, 1 GiB of address space: what the chain's limits allow
      /// to be emitted in a lifetime. A block may hold 65536 events
      /// (ConfigRow: 8192 UI + 57344 history) of at most maxUiEventSize
      /// (about 2.6 KB) each, 170 MB, and there is a block a second.
      /// Memory is used only for what was written within about a lifetime
      /// (EventStream::release), so an ordinary chain uses little of it.
      explicit UiEventDispatcher(std::size_t streamBytes = std::size_t{1} << 30);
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

   class UiEventHub;

   /// The block the chain thread is executing, as the hub knows it: what
   /// the block's events are written through. Destroyed without having
   /// been published, the block was given up.
   class UiEventBlock
   {
     public:
      ~UiEventBlock();
      UiEventBlock(const UiEventBlock&)            = delete;
      UiEventBlock& operator=(const UiEventBlock&) = delete;

      // blockNum, time and previous are set before the block's first
      // event; blockId when the block is finished
      BlockNum    blockNum = 0;
      // The header's time, seconds since 1970
      std::uint32_t time = 0;
      Checksum256 blockId  = {};
      Checksum256 previous = {};

      /// An event was emitted. If anyone wants it, it is copied into the
      /// ring: its one copy. The caller has checked the chain's limit and
      /// that the event is no larger than maxUiEventSize.
      void append(AccountNumber caller, EventKind kind, std::span<const char> event);
      /// For undoing the events of a transaction that failed
      struct Mark
      {
         std::uint64_t tail    = ~std::uint64_t{0};
         std::uint32_t count   = 0;
         bool          skipped = false;
      };
      Mark mark() const;
      void rollback(const Mark& m);
      /// Events of the block that are in the ring
      std::uint32_t count() const;

     private:
      friend class UiEventHub;
      UiEventBlock() = default;
      std::shared_ptr<UiEventHub> hub;
      std::uint64_t               token = 0;
   };

   /// The node's UI events: the ring, the chain thread's end of it, and
   /// the dispatch thread.
   ///
   /// A hub that was not started keeps nothing: open() returns null.
   class UiEventHub : public std::enable_shared_from_this<UiEventHub>
   {
     public:
      /// How much address space the ring has and for how long what is put
      /// in it may be copied out (see UiEventDispatcher)
      explicit UiEventHub(std::size_t   streamBytes = std::size_t{1} << 30,
                          std::uint64_t lifetimeMs  = 5000);
      ~UiEventHub();

      enum class Mode
      {
         threaded,  // the hub's own dispatch thread: a node
         manual,    // whoever calls pump() is the dispatch thread: a test
      };
      /// Events are kept and delivered from now on
      void start(Mode mode = Mode::threaded);
      /// No more are kept. The dispatch thread has ended when this returns.
      void stop();
      bool enabled() const { return enabled_.load(std::memory_order_relaxed); }

      /// Every event is written, subscribed to or not (a tester reads them
      /// all through `tap`). Set before start.
      bool keepAll = false;
      /// Whether sockets may subscribe (the HTTP server says). The ring
      /// and its readers do not depend on it.
      std::atomic<bool> serveSockets{false};
      /// For how long the chain thread waits, once, for a dispatch thread
      /// that has not read the transaction before the one just published.
      /// 0: it never waits. (The owner's rule: the other threads are one
      /// transaction of events behind; 50 ms is the lag allowed.)
      ///
      /// The same budget is the dispatch thread's own: when it comes to a
      /// transaction's events this long or longer after they were
      /// published, it first ends the connections with the most waiting
      /// (see UiEventDispatcher::shed), and does so until it is on time
      /// again. (So with 0 the chain thread never waits, and whoever has
      /// anything waiting when a transaction arrives is behind.)
      std::uint64_t lagBudgetMs = 50;
      /// The most sinks subscribed at once (0: eventLimits().maxSubscribers)
      std::uint32_t maxSubscribers = 0;
      /// For how long UI events are still written after the last
      /// subscriber has gone: a client that comes back within a moment (a
      /// page that reconnects) is then not a first subscriber in the
      /// middle of a block, to be told to read again.
      std::uint64_t idleGraceMs = 2000;
      /// How many sinks are subscribed now: what is counted against the
      /// limit (any thread)
      std::uint32_t subscribers() const { return subscribersNow_.load(std::memory_order_relaxed); }
      /// Whether the dispatch thread is over its budget right now
      bool overloaded() const { return overloaded_.load(std::memory_order_relaxed); }
      /// The same for the history indexer within a block. (At the end of
      /// a block the indexer is waited for without limit.)
      std::uint64_t indexLagBudgetMs = 50;
      /// Whether that is checked after every transaction, or only when a
      /// block ends
      static constexpr bool lagCheckedPerTransaction = true;

      // ---- chain thread ----

      /// The hub's name for a block that is about to execute, or null if
      /// the hub is not started
      std::unique_ptr<UiEventBlock> open();
      /// A transaction of the block succeeded: what it wrote is published,
      /// and the dispatch thread is woken if it sleeps. Nothing if it
      /// wrote nothing.
      void stream(UiEventBlock& block);
      /// The block is finished and is the head. Its blockNum, blockId and
      /// previous are set, and its own event was appended.
      void publish(std::unique_ptr<UiEventBlock> block);
      /// The head is this block, and its events (if it was not the last
      /// block published) were not seen: subscribers are told to read their
      /// state again.
      void headChanged(BlockNum blockNum, const Checksum256& blockId);
      /// Returns when the dispatch thread has read everything published
      /// and done everything asked of it (a tester, before it looks at
      /// what `tap` was given). In manual mode: pump().
      void drain();

      // ---- the history indexer: the ring's second reader ----
      //
      // It differs from the dispatch thread in what it is owed: it is
      // never skipped, reset or written over. While a block is being
      // indexed every history event is written, the writer waits rather
      // than come round to what the indexer has not read, and memory the
      // indexer has not read is not given back.

      /// Chain thread: `block` is indexed from here on. The indexer's
      /// cursor is put at the tail, where the block's records begin.
      void indexBegin(UiEventBlock& block);
      /// Chain thread: everything of `block` is published. Returns where
      /// its records end: the indexer has the block when its cursor is
      /// there.
      std::uint64_t indexEnd(UiEventBlock& block);
      /// Any thread: the block is no longer indexed (it is finished, was
      /// given up, or the indexer could not go on). Whoever waits for the
      /// indexer stops waiting.
      void indexStop();
      /// Any thread: wakes the indexer if it sleeps in indexWait
      void indexWake();
      /// Indexer thread: copies the history events published and not yet
      /// read, up to position `end`, into `dest` as
      /// [u32 size][u64 service][the packed UiEvent] one after another,
      /// and moves its cursor past them. Returns the bytes written. `full`:
      /// the next one did not fit in `room`.
      std::uint32_t indexRead(char* dest, std::uint32_t room, std::uint64_t end, bool& full);
      /// Indexer thread: sleeps until something is published beyond its
      /// cursor or indexWake is called. `recheck` is called after it has
      /// said that it sleeps: true, and it does not sleep.
      void indexWait(const std::function<bool()>& recheck);
      std::uint64_t indexCursor() const { return indexCursor_.load(std::memory_order_seq_cst); }
      /// The longest the chain thread waits for the indexer to make room
      /// in the ring before the process is stopped with a message (0: no
      /// limit). A tester sets it.
      std::uint64_t indexWaitLimitMs = 0;
      /// Chain thread: whether the ring is smaller than is safe for a
      /// chain whose blocks may emit `eventsPerBlock` events: returns the
      /// size it ought to have, once for each limit (to be warned of), or
      /// 0 if it is large enough.
      std::uint64_t ringShortOf(std::uint64_t eventsPerBlock);
      /// What is done when the node cannot go on: a transaction's history
      /// events do not fit the ring while they are being indexed. That is
      /// this node's failure and not the transaction's (whether one
      /// succeeds may not depend on a node's ring), so by default the
      /// process says why and stops. A test sets it.
      std::function<void(const char*)> onFatal;

      // ---- any thread ----

      void subscribe(std::shared_ptr<UiEventSink> sink, UiSubscription subscription);
      /// The sink is going away. It may be destroyed once this returns:
      /// the dispatcher only holds a weak reference.
      void unsubscribe(const UiEventSink* sink);

      // ---- the dispatch thread (manual mode: the caller) ----

      /// Does everything there is to do
      void pump();
      /// Called on the dispatch thread with each part that was checked and
      /// delivered (a tester reads a chain's events here). Set before start.
      std::function<void(const StreamedBlock&, const EventStream&)> tap;

      /// What happened, for whoever measures (any thread)
      struct Counters
      {
         std::atomic<std::uint64_t> written{0};       // events put in the ring
         std::atomic<std::uint64_t> skipped{0};       // events nobody wanted
         std::atomic<std::uint64_t> published{0};     // transactions that published
         std::atomic<std::uint64_t> wakes{0};         // of the dispatch thread
         std::atomic<std::uint64_t> lagWaits{0};      // the chain thread waited
         std::atomic<std::uint64_t> lagWaitMicros{0};
         std::atomic<std::uint64_t> lagExceeded{0};   // and went on without it
         std::atomic<std::uint64_t> lapped{0};        // the dispatch thread was written over
         std::atomic<std::uint64_t> shed{0};          // connections ended for being behind
         std::atomic<std::uint64_t> refused{0};       // subscriptions over the limit
         // The same for the indexer, which is always waited for in the end
         std::atomic<std::uint64_t> indexLagWaits{0};
         std::atomic<std::uint64_t> indexLagWaitMicros{0};
         std::atomic<std::uint64_t> indexLagExceeded{0};
         // The writer waited rather than write over what the indexer had
         // not read
         std::atomic<std::uint64_t> indexRoomWaits{0};
         std::atomic<std::uint64_t> indexRoomWaitMicros{0};
         // The chain thread waited at the end of a block for its index
         std::atomic<std::uint64_t> indexEndWaits{0};
         std::atomic<std::uint64_t> indexEndWaitMicros{0};
         std::atomic<std::uint64_t> indexedBlocks{0};
      };
      Counters                   counters;
      const EventStream& ring() const { return dispatcher.stream(); }
      /// Where the dispatch thread has read to
      std::uint64_t cursor() const { return cursor_.load(std::memory_order_seq_cst); }

     private:
      friend class UiEventBlock;
      std::atomic<bool> enabled_{false};
      Mode              mode_ = Mode::manual;

      // ---- the chain thread's ----

      struct Writer
      {
         std::uint64_t token    = 0;  // the block being written; 0: none
         std::uint64_t newest   = 0;  // the newest block ever written
         BlockNum      blockNum = 0;
         Checksum256   previous = {};
         bool          started  = false;  // its blockStart is in the ring,
         std::uint64_t startPos = 0;      // here
         bool          skipped  = false;  // events of it were not written
         bool          told     = false;  // part of it was published
         std::uint32_t count    = 0;      // its events in the ring
         // Where the transaction before the one last published ended
         std::uint64_t lagTarget = 0;
         std::uint64_t lastEnd   = 0;
         // The dispatch thread did not make it within the budget: it is
         // not waited for again until it has caught up
         bool late      = false;
         bool indexLate = false;
      } w;
      std::atomic<std::uint64_t> tokens{0};
      // Whether `block` is the one being written (it is made that if it is
      // newer); false: a newer one took its place
      bool current(UiEventBlock& block);
      void control(EventRecord type, std::uint64_t token, std::uint8_t flags,
                   BlockNum blockNum, std::uint32_t blockTime, const Checksum256& blockId,
                   const Checksum256& previous);
      void emit(UiEventBlock& block, AccountNumber caller, EventKind kind,
                std::span<const char> event);
      void rollback(UiEventBlock& block, const UiEventBlock::Mark& m);
      void abandon(UiEventBlock& block);
      void abandonWriting();
      // Readers may read up to the tail; the dispatch thread is woken if
      // it sleeps
      void published();
      void checkLag();
      // Waits on chainWake until `pred`, at most `ms` (0: without limit)
      template <typename P>
      bool chainWait(std::uint64_t ms, P&& pred);
      // Room for a record of `size` that the indexer has read past.
      // Throws if the transaction's own records fill the ring.
      void indexRoom(std::size_t size);
      void fatal(const char* message);
      std::uint64_t warnedFor = 0;

      // ---- between threads ----

      // How many sinks are subscribed or have asked to be,
      std::atomic<std::int64_t> wanted_{0};
      // and what the chain thread looks at, with one load: until when
      // (eventClockMs) events are wanted. For ever while that count is
      // not zero; a grace after it has become zero; 0: never yet.
      static constexpr std::uint64_t forEver = ~std::uint64_t{0};
      std::atomic<std::uint64_t>     wantedUntil_{0};
      std::atomic<std::uint32_t>     subscribersNow_{0};
      std::atomic<std::uint64_t> cursor_{0};
      // The indexer: whether a block is being indexed, how far it has
      // read, and whether it sleeps
      std::atomic<bool>          overloaded_{false};
      std::atomic<bool>          indexing_{false};
      std::atomic<std::uint64_t> indexCursor_{0};
      std::atomic<std::uint32_t> indexSleeping_{0};
      void                       chainNotify();
      // Where the last record is that says what the head is (a block's
      // end, or that the head changed): where a dispatch thread that was
      // written over starts again
      std::atomic<std::uint64_t> headRecord_{~std::uint64_t{0}};
      // 1: the dispatch thread sleeps (or is about to) and is to be woken
      std::atomic<std::uint32_t> sleeping_{0};
      std::atomic<bool>          stopping_{false};
      std::atomic<bool>          running_{false};  // there is a dispatch thread
      void                       wake();
      // The chain thread waits for the cursor
      std::atomic<bool>       chainWaiting_{false};
      std::mutex              chainMutex;
      std::condition_variable chainWake;
      // What was asked of the dispatch thread
      struct Request
      {
         std::shared_ptr<UiEventSink> sink;
         const UiEventSink*           key = nullptr;  // unsubscribe
         UiSubscription               subscription;
      };
      std::mutex           requestMutex;
      std::vector<Request> requests;
      std::uint64_t        requestsMade = 0;  // under requestMutex
      std::atomic<std::uint64_t> requestsDone{0};
      std::atomic<bool>    requested_{false};
      void                 request(Request&& r);
      std::thread          thread;
      void                 run();

      // ---- dispatch thread only ----

      UiEventDispatcher dispatcher;
      void              process();
      void              takeRequests();
      std::int64_t      counted = 0;  // the sinks in `wanted_`
      void              countSubscribers(std::int64_t asked);
      void              subscribeNow(const std::shared_ptr<UiEventSink>& sink,
                                     const UiSubscription&               subscription);
      // The writer came round to what was not read yet: nothing is known
      // until a block ends
      void lapped();
      bool resync = false;
      // The event records read since the last record that was not one
      StreamedBlock pending;
      // And the parts before it of the same transaction (the ring's end
      // fell between)
      std::vector<StreamedBlock> pendingParts;
      void          flush(std::uint64_t writtenMs);
      void          blockEnded(std::uint64_t token, const EventControl& c, std::uint8_t flags);
      void          headIs(BlockNum blockNum, const Checksum256& blockId);
      // The blocks still in the ring, oldest first, for a subscription
      // that starts at a block already gone by. Emptied when the chain
      // does not continue from the last of them.
      std::deque<StreamedBlock> recent;
      void                      forgetExpired();
      // The block that is being streamed: parts of it were delivered and
      // it is not finished
      struct Current
      {
         bool          active   = false;
         std::uint64_t token    = 0;
         BlockNum      blockNum = 0;
         std::uint32_t time     = 0;
         Checksum256   previous = {};
         // It does not continue from the last finished block (a fork is
         // being switched to): nothing of it is delivered until it is
         // finished, after its subscribers were told to read again
         bool deferred = false;
         // Part of it reached nobody (it was written over, or its start
         // went by unseen): nothing more of it is delivered, and
         // everyone reads again when it is finished
         bool lost = false;
         // Events of it were not written (nobody was subscribed when
         // they were emitted, or the ring had no room). What is written
         // from then on is delivered as it comes: whoever subscribes and
         // then sends a transaction is sent its events. The block is not
         // whole all the same, so everyone reads again when it is
         // finished (gofractally/psibase#2451).
         bool                       holed     = false;
         std::uint32_t              delivered = 0;
         std::vector<StreamedBlock> held;
      } cur;
      void begin(std::uint64_t      token,
                 BlockNum           blockNum,
                 std::uint32_t      time,
                 const Checksum256& previous);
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
