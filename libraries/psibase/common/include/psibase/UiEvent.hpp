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

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psio/nested.hpp>
#include <psio/reflect.hpp>
#include <vector>

namespace psibase
{
   /// The kinds of event emitEvent takes. Only UI events for now; history
   /// events are to move here (gofractally/psibase#2311).
   enum class EventKind : std::uint32_t
   {
      ui = 0,
   };

   /// The most bytes of packed arguments a UI event may carry, and the most
   /// accounts it may name. A UI event is a small notice about a change,
   /// not the data itself; with these bounds every offset in one is two
   /// bytes wide, and the whole event is a little over 2.5 KB at most.
   inline constexpr std::size_t maxUiEventData     = 2048;
   inline constexpr std::size_t maxUiEventAudience = 64;
   /// The most services one subscription may name
   inline constexpr std::size_t maxUiEventFilters = 64;

   /// The largest packed UiEvent those bounds allow: a flag, two offsets,
   /// the accounts, and the body (service, type, one offset, the data). An
   /// emit of more than this fails, on every node.
   inline constexpr std::size_t maxUiEventBodySize = 8 + 8 + 2 + maxUiEventData;
   inline constexpr std::size_t maxUiEventSize =
       1 + 2 + 2 + maxUiEventAudience * 8 + maxUiEventBodySize;

   /// What a subscriber receives.
   struct UiEventBody
   {
      /// The service that emitted the event. Whatever the service wrote
      /// here, the node overwrites it with the account of the caller of
      /// emitEvent before anybody reads it.
      AccountNumber service;
      /// Which of the service's (at most 64) UI events this is: exactly one
      /// bit set. A subscription names the events it wants with a mask.
      std::uint64_t type = 0;
      /// The packed arguments of the event. The node does not look at them.
      std::vector<char> data;
      PSIO_REFLECT(UiEventBody,
                   definitionWillNotChange(),
                   service,
                   type,
                   attr(data, max<maxUiEventData>))
   };

   /// What a service gives to emitEvent.
   struct UiEvent
   {
      /// Anybody who can reach the node's API may see the event.
      bool isPublic = false;
      /// The accounts that may see the event, when it is not public. The
      /// default is nobody: an event that is not public and names no
      /// account is delivered to no one. The service is responsible for
      /// naming the right accounts; the list is not sent to anybody.
      std::vector<AccountNumber> audience;
      psio::nested<UiEventBody>  body;
      PSIO_REFLECT(UiEvent,
                   definitionWillNotChange(),
                   isPublic,
                   attr(audience, max<maxUiEventAudience>),
                   attr(body, max<maxUiEventBodySize>))
   };

   /// One service of a subscription: the events of `service` whose type bit
   /// is in `mask`.
   struct UiEventFilter
   {
      AccountNumber service;
      std::uint64_t mask = ~std::uint64_t{0};
      PSIO_REFLECT(UiEventFilter, definitionWillNotChange(), service, mask)
   };

   /// The argument of the socketSubscribe host function.
   struct UiSubscription
   {
      /// The account the connection is signed in as; the empty account for
      /// a connection that is not signed in, which is sent public events
      /// only. The node-local service that calls socketSubscribe has
      /// verified this; the node trusts it.
      AccountNumber user;
      /// Empty: the connection is sent no more events.
      std::vector<UiEventFilter> filters;
      PSIO_REFLECT(UiSubscription,
                   definitionWillNotChange(),
                   user,
                   attr(filters, max<maxUiEventFilters>))
   };

   // What the node writes to a subscribed WebSocket: binary messages, each
   // starting with one of these bytes. Integers are little-endian.
   //
   //   subscribed  [u8 0][u32 block]
   //      The subscription is in effect: the events of every block after
   //      `block` follow. State read at `block` or later is a base to apply
   //      them to; the events of blocks at or before the block the state
   //      was read at are to be skipped.
   //   events      [u8 1][u32 block][u32 n][u32 size] * n [body] * n
   //      The events of one block for this connection, in the order they
   //      were emitted. Each body is a packed UiEventBody.
   //   reset       [u8 2][u32 block]
   //      Events were lost: the chain switched forks. What the client holds
   //      is to be read again; the subscription continues with the blocks
   //      after `block`.
   //
   // A connection that falls too far behind is closed. Whatever the reason
   // a connection ends, the client connects again, reads its state again
   // and subscribes again.
   enum class UiEventMessage : std::uint8_t
   {
      subscribed = 0,
      events     = 1,
      reset      = 2,
   };
}  // namespace psibase
