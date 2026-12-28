#pragma once

// UI events (gofractally/psibase#2311).
//
// A UI event tells the people looking at a screen that something they are
// looking at has changed. It is not stored and has no number: a node keeps
// the events of a block in memory until the connections that asked for them
// have been sent them, and a node that serves no UI keeps nothing. Nothing
// that has to be answerable later may depend on one.
//
// A service emits one packed UiEvent with the emitEvent host function. The
// node sends the `body` of it, and nothing else, to each connection that
// subscribed to the service and whose signed-in account is in the audience.

#include <array>
#include <cstdint>
#include <optional>
#include <psibase/AccountNumber.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psio/nested.hpp>
#include <psio/reflect.hpp>
#include <variant>
#include <vector>

namespace psibase
{
   /// The kinds of event emitEvent takes (gofractally/psibase#2311).
   ///
   /// A UI event is never stored: it reaches the connections that are
   /// listening and is gone. A history event is the deliberate record of
   /// something an account will want to look up later; a node that indexes
   /// stores it, and it is streamed like a UI event, in the same order, so
   /// that a page that has a query's result can apply every event after it.
   /// (Merkle events, which are consensus, are not emitted this way yet.)
   enum class EventKind : std::uint32_t
   {
      ui      = 0,
      history = 1,
   };
   inline constexpr std::uint32_t numEventKinds = 2;

   // The type of an event is one 64-bit value: the top 8 bits say its kind,
   // one bit per kind, and the low 56 bits say which of the service's events
   // it is, one bit per event. A service has at most 56 events across all
   // kinds. A subscription names the events it wants with one mask over
   // both: an event matches when its kind bit and its event bit are in it.
   inline constexpr unsigned      eventKindShift = 56;
   inline constexpr std::uint64_t eventTypeBits  = (std::uint64_t{1} << eventKindShift) - 1;
   inline constexpr std::uint64_t eventKindBits  = ~eventTypeBits;
   constexpr std::uint64_t        eventKindBit(EventKind kind)
   {
      return std::uint64_t{1} << (eventKindShift + static_cast<unsigned>(kind));
   }
   /// The bits of the kinds there are. What is above them in the top byte
   /// is not a kind (the notify mark, below).
   inline constexpr std::uint64_t eventRealKindBits =
       ((std::uint64_t{1} << numEventKinds) - 1) << eventKindShift;

   // The notify mark (gofractally/psibase#2853).
   //
   // A service may say of a UI event that it is worth telling its readers
   // of when no page of theirs is open, and how soon. It says so in the
   // top byte of the type it writes, above the kinds; the node keeps it
   // there for the event's subscribers and for the node's notifier.
   //
   //   bit 58       notify
   //   bit 59       spare: never kept
   //   bits 60-63   how soon, one of 16 steps (eventSoonSeconds); kept
   //                only with bit 58
   //
   // THE PRIVACY RULE: the node keeps the mark ONLY on a UI event whose
   // audience is named accounts (EventReaders). On a public event, an
   // event for a key or a history event it is dropped, whatever the
   // service wrote. So whatever is done with a marked event later (a
   // wake-up of a person's device) can only ever reach accounts the
   // service named in that event.
   //
   // The mark by itself tells nobody anything new: whether a reader is
   // told, on which device and how often is the notifier's to decide,
   // under the reader's own switch and the node's limits. The kind given
   // to emitEvent, its check and a block's count of events are untouched
   // by it.
   inline constexpr std::uint64_t eventNotifyBit = std::uint64_t{1} << 58;
   // The spare bit is never kept on an event. In a FILTER's mask, with no
   // kind beside it, it marks the END FILTER (gofractally/psibase#3381):
   // not a filter but when the socket's sign-in ends, said by the
   // service that subscribes the socket (x-events; the members are read
   // as XEvents.cpp, `given`, says). Such a mask matches no event
   // (eventMatches), so a node that does not know the end filter sends
   // nothing for it.
   inline constexpr std::uint64_t eventSpareBit  = std::uint64_t{1} << 59;
   inline constexpr unsigned      eventSoonShift = 60;
   inline constexpr std::uint64_t eventSoonBits  = std::uint64_t{0xf} << eventSoonShift;
   inline constexpr std::uint64_t eventMarkBits  = eventNotifyBit | eventSoonBits;
   // A KIND'S BIT IS NEVER A BIT OF THE MARK. A kind's bit is
   // 1 << (56 + kind): a third kind would be bit 58, the notify bit, and
   // every event of it would read as marked. Whoever adds a kind moves
   // the mark first (and its twin: rust/node/psinode-native/src/ui_events.rs).
   static_assert((eventRealKindBits & (eventMarkBits | eventSpareBit)) == 0,
                 "an event kind's bit is a bit of the notify mark");
   /// The longest each how-soon step lets a notice wait, in seconds: now,
   /// 5 s, 15 s, 30 s, 1 min, 2 min, 5 min, 10 min, 15 min, 30 min, 1 h,
   /// 2 h, 6 h, 12 h, 1 day. Step 15 has no time of its own: the notice
   /// goes along with the next thing told to the same reader.
   inline constexpr std::array<std::uint32_t, 16> eventSoonSeconds = {
       0,    5,    15,   30,    60,    120,   300,   600,
       900,  1800, 3600, 7200,  21600, 43200, 86400, 0xffffffffu};
   inline constexpr unsigned eventSoonNow        = 0;
   inline constexpr unsigned eventSoonNeverAlone = 15;
   /// The mark for a how-soon step (0 to 15): what a service adds to the
   /// event bit of a UI event it wants its readers told of.
   ///
   /// A STEP THERE IS NOT IS REFUSED, NOT WRAPPED (16 would read as 0,
   /// "now", the step that interrupts most): as a constant it does not
   /// compile, and at run time it aborts.
   constexpr std::uint64_t eventMark(unsigned soon)
   {
      if (soon > 15)
         abortMessage("a UI event's how-soon step is 0 to 15");
      return eventNotifyBit | (std::uint64_t{soon} << eventSoonShift);
   }
   /// What the node keeps of the top byte a service wrote in an event's
   /// type (the privacy rule above): the notify bit and the how-soon step,
   /// on a UI event with named readers that has the notify bit; nothing
   /// otherwise.
   constexpr std::uint64_t eventKeptMark(std::uint64_t written, EventKind kind, bool namedReaders)
   {
      return kind == EventKind::ui && namedReaders && (written & eventNotifyBit) != 0
                 ? written & eventMarkBits
                 : 0;
   }
   /// Whether an event's type, as a subscriber is sent it, is marked.
   constexpr bool eventIsMarked(std::uint64_t type)
   {
      return (type & eventNotifyBit) != 0;
   }
   /// The how-soon step of an event's type as a subscriber is sent it, if
   /// the event is marked; nothing if it is not (the how-soon bits without
   /// the notify bit are not a step). The Rust SDK's `ui_event_soon`.
   constexpr std::optional<unsigned> eventSoon(std::uint64_t type)
   {
      if (!eventIsMarked(type))
         return std::nullopt;
      return static_cast<unsigned>((type & eventSoonBits) >> eventSoonShift);
   }

   /// Whether a subscription with this mask is sent an event of this type.
   /// The kind is tested on the kinds there are: no mask selects by a bit
   /// of the mark.
   constexpr bool eventMatches(std::uint64_t type, std::uint64_t mask)
   {
      return (type & mask & eventRealKindBits) != 0 && (type & mask & eventTypeBits) != 0;
   }

   /// The most bytes of packed arguments an event may carry, and the most
   /// accounts it may name. An event is a small notice about a change, not
   /// the data itself; with these bounds every offset in one is two bytes
   /// wide, and the whole event is a little over 2.5 KB at most.
   inline constexpr std::size_t maxUiEventData     = 2048;
   inline constexpr std::size_t maxUiEventAudience = 64;
   /// The most services one subscription may name
   inline constexpr std::size_t maxUiEventFilters = 64;

   /// The largest packed body (its header, service, type, one offset, the
   /// data) and the largest packed UiEvent those bounds allow (its header,
   /// two offsets, which audience, the reader list's header and offset, the
   /// accounts, the body). An emit of more than the latter fails, on every
   /// node. (UiEventsTests checks both against what the encoder writes.)
   ///
   /// The records of an event and of the socket's messages are extensible:
   /// an optional member can be added at the end of any of them; an older
   /// reader skips it and a newer one reads an older record as not having
   /// it. That is what the header in front of each costs. (A new kind of
   /// message is a new alternative, which an older reader does not know:
   /// it has to be asked for before it is sent.)
   inline constexpr std::size_t maxUiEventBodySize = 2 + 8 + 8 + 2 + maxUiEventData;
   inline constexpr std::size_t maxUiEventSize =
       2 + 2 + 2 + 1 + 2 + 2 + maxUiEventAudience * 8 + maxUiEventBodySize;

   /// What a subscriber receives.
   struct UiEventBody
   {
      /// The service that emitted the event. Whatever the service wrote
      /// here, the node overwrites it with the account of the caller of
      /// emitEvent before anybody reads it.
      AccountNumber service;
      /// The kind and which of the service's events this is (see above).
      /// The service sets the event bit, exactly one of the low 56; the
      /// node writes the kind bits from the kind given to emitEvent. Of
      /// whatever else the service wrote in the top byte the node keeps
      /// the notify mark alone, and only on a UI event with named readers
      /// (eventKeptMark).
      std::uint64_t type = 0;
      /// The packed arguments of the event. The node does not look at them.
      std::vector<char> data;
      PSIO_REFLECT(UiEventBody, service,
                   type,
                   attr(data, max<maxUiEventData>))
   };

   /// Who may read an event: these accounts. None: nobody, which is the
   /// default, and is what a history event that is only to be stored says.
   /// The service is responsible for naming the right accounts; the list
   /// is not sent to anybody.
   struct EventReaders
   {
      std::vector<AccountNumber> accounts;
      PSIO_REFLECT(EventReaders, attr(accounts, max<maxUiEventAudience>))
   };

   /// Who may read an event: whoever holds this key. The key of all zeros
   /// is public: anybody who can reach the node's API. It has to be written
   /// on purpose; an event with no readers is never public.
   ///
   /// Any other key names a group (a proposal, not built: section 14 of
   /// gofractally/psibase#2311). The node is to encrypt the data to the key
   /// and send it to every subscriber, of whom the group's members can read
   /// it. Until that exists such an event is delivered to nobody.
   struct EventKey
   {
      std::array<std::uint8_t, 32> key = {};
      bool isPublic() const
      {
         for (auto b : key)
            if (b)
               return false;
         return true;
      }
      PSIO_REFLECT(EventKey, definitionWillNotChange(), key)
   };

   using EventAudience = std::variant<EventReaders, EventKey>;

   /// Who a service's history event is streamed to, said by the event
   /// itself: a history event whose FIRST argument is an `Audience` is sent
   /// to the connections of those accounts (or of anybody the node serves,
   /// with `everyone`) as it happens. Any other history event is streamed
   /// to nobody: it is stored and indexed, and is seen only through its
   /// service's own queries, which decide who may. The audience is an
   /// argument like the rest, so it is stored with the event.
   struct Audience
   {
      std::vector<AccountNumber> readers;
      bool                       everyone = false;
      PSIO_REFLECT(Audience, readers, everyone)
   };

   /// A history event's data begins with the name its service's schema
   /// knows it by (its method number, 8 bytes), followed by its packed
   /// argument list. That is how the node's history index, which is keyed
   /// by name and decodes by schema, knows what it is given.
   inline constexpr std::size_t eventNameSize = 8;

   /// What a service gives to emitEvent.
   struct UiEvent
   {
      EventAudience             audience;
      psio::nested<UiEventBody> body;
      PSIO_REFLECT(UiEvent, audience,
                   attr(body, max<maxUiEventBodySize>))
   };

   /// A UI event that carries the notify mark, as the node hands it to the
   /// node-local service x-notify once its block is irreversible
   /// (gofractally/psibase#2856; Rust `psibase::MarkedEvent`): what was
   /// sent, and who the readers are.
   struct MarkedEvent
   {
      /// The service that emitted it (the node writes it)
      AccountNumber service;
      /// Its type as a subscriber is sent it: the one event bit, the UI
      /// kind's bit, and the notify mark with its how-soon step
      /// (eventSoon)
      std::uint64_t type = 0;
      /// The accounts the service named. A marked event always names its
      /// readers: nothing done with it may reach anybody else.
      std::vector<AccountNumber> readers;
      /// Its data
      std::vector<char> data;
      PSIO_REFLECT(MarkedEvent, service, type, readers, data)
   };

   /// The marked events of one irreversible block, in the order they were
   /// emitted: the argument of x-notify's action `marked` (Rust
   /// `psibase::MarkedBlock`). A block with none is not handed over. Only
   /// the Rust node hands them over (the C++ node has no outlet,
   /// gofractally/psibase#2857); the type is here so that a service in
   /// either language reads what it is given.
   struct MarkedBlock
   {
      std::uint32_t block = 0;
      Checksum256   id    = {};
      /// The block's time, microseconds since the epoch
      std::int64_t             time = 0;
      std::vector<MarkedEvent> events;
      PSIO_REFLECT(MarkedBlock, block, id, time, events)
   };

   /// The node's own event: a block became the head. It is an ordinary
   /// public UI event, in the name of the transaction service with the
   /// event bit `blockEventBit`, the last of its block: subscribing to it
   /// is how a connection is told of every block, including one that held
   /// nothing else for it, so it is also how a page knows the node is
   /// alive and that what it holds is current as of that block. The node
   /// adds it when it delivers a block; no service emits it and it is not
   /// counted against a block's limit.
   struct BlockEvent
   {
      std::uint32_t blockNum = 0;
      /// Microseconds since the epoch
      std::int64_t  time = 0;
      AccountNumber producer;
      /// The last block that cannot be undone, as of this one
      std::uint32_t commitNum = 0;
      Checksum256   blockId   = {};
      Checksum256   previous  = {};
      PSIO_REFLECT(BlockEvent, blockNum,
                   time,
                   producer,
                   commitNum,
                   blockId,
                   previous)
   };
   inline constexpr AccountNumber blockEventService{"transact"};
   inline constexpr std::uint64_t blockEventBit = std::uint64_t{1} << 55;

   /// The transaction service's history event for every transaction that
   /// was applied is `transact`'s `applied(Audience who, Checksum256 id)`
   /// (services/system/Transact.hpp): the second of its history events, so
   /// its event bit is this.
   inline constexpr std::uint64_t transactionAppliedBit = 2;

   /// An event as a test reads it back from the tester (TestChain::takeEvents):
   /// what a node would hold of it once the block it was emitted in is the
   /// head. `event` is the packed UiEvent after the node has checked it
   /// and written the service and the kind bits into its body, so the
   /// audience is there too. An event a node would send to nobody because
   /// it is malformed is not reported.
   struct EmittedEvent
   {
      std::uint32_t     blockNum = 0;
      AccountNumber     service;
      std::uint32_t     kind = 0;  // EventKind
      std::vector<char> event;
      PSIO_REFLECT(EmittedEvent, blockNum, service, kind, event)
   };

   /// One service of a subscription: the events of `service` whose kind
   /// and event bits are in `mask`, as `user` may read them.
   struct UiEventFilter
   {
      AccountNumber service;
      std::uint64_t mask = ~std::uint64_t{0};
      /// The account this filter reads as: public events, and the ones
      /// that name it. The empty account: public events only. It is per
      /// service because being signed in is: whoever subscribes for a page
      /// may read one service's private events as the user and not
      /// another's. The node-local service that calls socketSubscribe has
      /// verified it; the node trusts it.
      AccountNumber user;
      /// The subscription this filter belongs to: a number the client
      /// chose. A block's events are sent grouped by it, so the client
      /// knows which of its queries each is for and can drop what belongs
      /// to one it has replaced. Filters with the same number are one
      /// subscription.
      std::uint32_t sub = 0;
      /// The first block whose events the subscription is sent: the block
      /// after the one its query was answered at. Blocks from there up to
      /// the present are replayed from the few the node keeps; if it no
      /// longer has them the client is told (`gap`) and asks again. 0: from
      /// the next block on.
      std::uint32_t from = 0;
      PSIO_REFLECT(UiEventFilter, service, mask, user, sub, from)
   };

   /// The argument of the socketSubscribe host function.
   struct UiSubscription
   {
      /// Empty: the connection is sent no more events.
      std::vector<UiEventFilter> filters;
      PSIO_REFLECT(UiSubscription, attr(filters, max<maxUiEventFilters>))
   };

   // What is written to a subscribed WebSocket: binary messages, each the
   // packed (pssz) EventSocketMessage below. Nothing on this socket is text
   // in either direction: both ends have the types.

   /// A subscription made without a query is in effect: the events of
   /// every block after `block` follow.
   struct EventsSubscribed
   {
      std::uint32_t block = 0;
      PSIO_REFLECT(EventsSubscribed, block)
   };
   /// The events of one block for one subscription of the connection, in
   /// the order they were emitted. An event that two subscriptions of a
   /// connection match is sent under each. (The node writes this message
   /// without building it: the bodies go out of the block's buffer as
   /// they lie, behind a header that makes the whole the packed form.)
   struct EventsOfBlock
   {
      std::uint32_t                          block = 0;
      std::uint32_t                          sub   = 0;
      std::vector<psio::nested<UiEventBody>> events;
      /// The block's time, its header's: seconds since 1970. It is known
      /// when the block starts, so the events of a transaction carry it
      /// before the block is finished (gofractally/psibase#2659).
      std::uint32_t time = 0;
      PSIO_REFLECT(EventsOfBlock, block, sub, events, time)
   };
   /// Events were lost: the chain switched forks. What the client holds
   /// is to be read again; its subscriptions continue with the blocks
   /// after `block`.
   struct EventsReset
   {
      std::uint32_t block = 0;
      PSIO_REFLECT(EventsReset, block)
   };
   /// The answer to a query sent on the connection (written by the
   /// x-events service, not by the node): the reply's HTTP status and
   /// body, and the block it was read at. The subscription the query
   /// started is sent the events of the blocks after that one.
   ///
   /// One answer is x-events' own and not the service's: status 401 with
   /// the body `invalid_token`, to a query that came in a message whose
   /// token the node does not take (services/local/XEvents.hpp,
   /// `tokenNotTakenStatus`). The service was not asked, `block` is the
   /// head as for any answer, and that query started no subscription.
   ///
   /// TODO (gofractally/psibase#2311): the body is what the service's
   /// server returned, which for GraphQL is JSON text. It is to become
   /// pjson (psio's packed form of a JSON value), so that this path
   /// carries no text either.
   struct QueryResult
   {
      std::uint32_t     sub    = 0;
      std::uint32_t     block  = 0;
      std::uint16_t     status = 0;
      std::vector<char> body;
      PSIO_REFLECT(QueryResult, sub, block, status, body)
   };
   /// The subscription asked for events from a block the node no longer
   /// keeps (it keeps a few): nothing is sent for it. The client asks
   /// again. `oldest` is the first block it could have started at.
   struct EventsGap
   {
      std::uint32_t sub    = 0;
      std::uint32_t oldest = 0;
      PSIO_REFLECT(EventsGap, sub, oldest)
   };
   /// A connection that falls too far behind is closed. Whatever the
   /// reason a connection ends, the client connects again, reads its state
   /// again and subscribes again.
   using EventSocketMessage =
       std::variant<EventsSubscribed, EventsOfBlock, EventsReset, QueryResult, EventsGap>;
}  // namespace psibase
