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
#include <psibase/AccountNumber.hpp>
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
   /// Whether a subscription with this mask is sent an event of this type
   constexpr bool eventMatches(std::uint64_t type, std::uint64_t mask)
   {
      return (type & mask & eventKindBits) != 0 && (type & mask & eventTypeBits) != 0;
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
      /// node writes the kind bits from the kind given to emitEvent.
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

   /// What a service gives to emitEvent.
   struct UiEvent
   {
      EventAudience             audience;
      psio::nested<UiEventBody> body;
      PSIO_REFLECT(UiEvent, audience,
                   attr(body, max<maxUiEventBodySize>))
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
   /// was applied: event bit `transactionAppliedBit`, readable by the
   /// accounts the transaction's actions were sent as (at most the first
   /// 64 distinct ones) and by nobody else. The block is the one the event
   /// arrives in. Whoever signs for an account matches the id against
   /// what it signed: one it does not know was signed somewhere else. A
   /// transaction that fails emits nothing; it is not in a block.
   struct TransactionApplied
   {
      Checksum256 id = {};
      PSIO_REFLECT(TransactionApplied, id)
   };
   inline constexpr std::uint64_t transactionAppliedBit = 1;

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
      PSIO_REFLECT(EventsOfBlock, block, sub, events)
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
   // What the node gives a node-local event consumer (gofractally/psibase#2311,
   // section 4): a service the node's operator named, which the node calls
   // on a thread of its own, off the chain's, once for each of these in
   // order (`onEvents`). The history index is one. A consumer sees every
   // event of the kinds it was named for, with its audience, so it is
   // trusted with all of it.

   /// A block became the head: its events of the consumer's kinds, in the
   /// order emitted, each the packed UiEvent as a subscriber's is (checked,
   /// the service and kind written by the node) with the audience, which
   /// the consumer stores so that a later query applies the rule the live
   /// stream applied. A block with none is delivered too: it is how the
   /// consumer knows how far it is.
   struct ConsumerBlock
   {
      std::uint32_t                  blockNum = 0;
      Checksum256                    blockId  = {};
      Checksum256                    previous = {};
      std::vector<std::vector<char>> events;
      PSIO_REFLECT(ConsumerBlock, blockNum, blockId, previous, events)
   };
   /// The chain switched forks: the head is this block. What the consumer
   /// stored for later blocks is not part of the chain and is removed.
   struct ConsumerHead
   {
      std::uint32_t blockNum = 0;
      Checksum256   blockId  = {};
      PSIO_REFLECT(ConsumerHead, blockNum, blockId)
   };
   /// The consumer fell too far behind and the node went on without it:
   /// the blocks after this one, up to the next it is given, were not
   /// delivered. (Reading them again from the block log is not built.)
   struct ConsumerMissed
   {
      std::uint32_t after = 0;
      PSIO_REFLECT(ConsumerMissed, after)
   };
   using EventConsumerMessage = std::variant<ConsumerBlock, ConsumerHead, ConsumerMissed>;

   /// A connection that falls too far behind is closed. Whatever the
   /// reason a connection ends, the client connects again, reads its state
   /// again and subscribes again.
   using EventSocketMessage =
       std::variant<EventsSubscribed, EventsOfBlock, EventsReset, QueryResult, EventsGap>;
}  // namespace psibase
