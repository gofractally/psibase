#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>

namespace LocalService
{
   /// The most bytes a blob may have. A larger one is refused (`tooLarge`).
   inline constexpr std::size_t maxIntroBlob = 4096;
   /// The most app labels one socket may be present for.
   inline constexpr std::size_t maxIntroApps = 16;
   /// The most sockets one account may hold on this node.
   inline constexpr std::size_t maxIntroSockets = 8;
   /// What a sender may ask of this node: each message from a client takes
   /// one unit from the account's allowance, which holds `introBurst` units
   /// and gains `introPerSecond` each second. A message that finds it empty
   /// is refused (`rate`) and changes nothing.
   inline constexpr std::uint32_t introBurst     = 20;
   inline constexpr std::uint32_t introPerSecond = 2;
   /// How long a ticket (`POST /ticket`) may wait to be used.
   inline constexpr std::int64_t introTicketSeconds = 30;

   /// A blob for the live sockets of (`to`, `app`). The sender is the
   /// account the socket is; the app is ONE label for both ends: what
   /// (A, app) sends is for (B, app) and for nobody else.
   struct IntroSend
   {
      /// The sender's own number for this message: the result carries it.
      std::uint32_t          id = 0;
      psibase::AccountNumber to;
      psibase::AccountNumber app;
      /// The client's own word about what the blob is (the dock's: an
      /// app's blob, a question, an answer). This service reads nothing
      /// into it and passes it on.
      std::uint8_t      kind = 0;
      std::vector<char> data;
      /// None: every live socket of (`to`, `app`). Otherwise the ONE socket
      /// of (`to`, `app`) with this instance id (`IntroDelivery::instance`
      /// of something it sent): none such is `noInstance`.
      std::optional<std::uint64_t> instance;
      PSIO_REFLECT(IntroSend, id, to, app, kind, data, instance)
   };

   /// A message from the client: binary, this record packed (pssz), with
   /// one or both members, applied in the order listed. A text message, or
   /// bytes that are not this record, close the socket.
   struct IntroRequest
   {
      /// The app labels this socket is present for from now on (the whole
      /// set: it replaces the last one; empty: none).
      std::optional<std::vector<psibase::AccountNumber>> present;
      std::optional<IntroSend>                           send;
      PSIO_REFLECT(IntroRequest, present, send)
   };

   /// The first message on a socket: who the node took it to be, and the
   /// INSTANCE id it gave this connection. An instance is one connection:
   /// the id is random, made here when the socket opens, and gone when it
   /// closes. It is a routing label and nothing more: no key, nothing on
   /// the chain; what stands behind it is that this connection proved the
   /// account. The full address of an end is (account, app, instance).
   struct IntroHello
   {
      psibase::AccountNumber account;
      std::uint64_t          instance = 0;
      PSIO_REFLECT(IntroHello, account, instance)
   };

   enum class IntroStatus : std::uint8_t
   {
      /// Taken. NOTHING is said of whether anybody received it: whether
      /// (to, app) is connected here is not this answer's to tell.
      accepted = 0,
      /// The socket is not present for `app`: it may not send as it.
      notPresent = 1,
      tooLarge   = 2,
      rate       = 3,
      /// `present` named too many labels, or a name that is no account's.
      invalid = 4,
      /// `send` named an instance that is no live socket of (to, app).
      noInstance = 5,
      /// The owner of the socket's account froze it (`accounts::ownerFreeze`):
      /// it sends nothing. Asked at each `send`, so a socket opened before
      /// the freeze is answered so too. Nothing else of the socket changes.
      frozen = 6,
   };

   /// The answer to each message from the client that asked for something.
   struct IntroResult
   {
      /// `IntroSend::id`; 0 for a message that only set `present`.
      std::uint32_t id     = 0;
      std::uint8_t  status = 0;
      PSIO_REFLECT(IntroResult, id, status)
   };

   /// A blob from `from`, as this node knows that account (never as the
   /// blob says), for this socket's label `app`.
   struct IntroDelivery
   {
      psibase::AccountNumber from;
      psibase::AccountNumber app;
      std::uint8_t           kind = 0;
      std::vector<char>      data;
      /// The instance id of the socket that sent it, as this node gave it
      /// (never as the sender says): what an answer to that one connection
      /// is addressed to.
      std::uint64_t instance = 0;
      PSIO_REFLECT(IntroDelivery, from, app, kind, data, instance)
   };

   /// A message to the client: binary, this record packed, with one member.
   struct IntroMessage
   {
      std::optional<IntroHello>    hello;
      std::optional<IntroResult>   result;
      std::optional<IntroDelivery> delivery;
      PSIO_REFLECT(IntroMessage, hello, result, delivery)
   };

   /// The answer to `POST /ticket` (JSON).
   struct IntroTicket
   {
      std::string ticket;
      PSIO_REFLECT(IntroTicket, ticket)
   };

   struct IntroSocketRow
   {
      std::int32_t                        socket;
      psibase::AccountNumber              account;
      std::vector<psibase::AccountNumber> apps;
      std::uint64_t                       instance = 0;
      using ByAccount = psibase::CompositeKey<&IntroSocketRow::account, &IntroSocketRow::socket>;
      PSIO_REFLECT(IntroSocketRow, socket, account, apps, instance)
   };
   using IntroSocketTable =
       psibase::Table<IntroSocketRow, &IntroSocketRow::socket, IntroSocketRow::ByAccount{}>;
   PSIO_REFLECT_TYPENAME(IntroSocketTable)

   /// One row per (account, app, socket) that is present: what a blob is
   /// delivered by.
   struct IntroPresentRow
   {
      psibase::AccountNumber account;
      psibase::AccountNumber app;
      std::int32_t           socket;
      using Key = psibase::
          CompositeKey<&IntroPresentRow::account, &IntroPresentRow::app, &IntroPresentRow::socket>;
      PSIO_REFLECT(IntroPresentRow, account, app, socket)
   };
   using IntroPresentTable = psibase::Table<IntroPresentRow, IntroPresentRow::Key{}>;
   PSIO_REFLECT_TYPENAME(IntroPresentTable)

   struct IntroTicketRow
   {
      std::string            ticket;
      psibase::AccountNumber account;
      std::int64_t           exp = 0;
      PSIO_REFLECT(IntroTicketRow, ticket, account, exp)
   };
   using IntroTicketTable = psibase::Table<IntroTicketRow, &IntroTicketRow::ticket>;
   PSIO_REFLECT_TYPENAME(IntroTicketTable)

   /// An account's allowance: `units` thousandths as of `at` (milliseconds).
   struct IntroRateRow
   {
      psibase::AccountNumber account;
      std::uint32_t          units = 0;
      std::int64_t           at    = 0;
      PSIO_REFLECT(IntroRateRow, account, units, at)
   };
   using IntroRateTable = psibase::Table<IntroRateRow, &IntroRateRow::account>;
   PSIO_REFLECT_TYPENAME(IntroRateTable)

   // Reserved IntroSend kinds 240/241/242 open, write and close a local
   // service stream. The dock assigns instance within this socket. Kind
   // 243 is delivered only by the owning local service via publish().
   struct IntroStream
   {
      std::uint64_t          handle;
      std::int32_t           socket;
      std::uint64_t          connection;
      std::uint64_t          channel;
      psibase::AccountNumber app;
      psibase::AccountNumber service;
      using Route = psibase::CompositeKey<&IntroStream::socket, &IntroStream::channel>;
      PSIO_REFLECT(IntroStream, handle, socket, connection, channel, app, service)
   };
   using IntroStreamTable = psibase::Table<IntroStream, &IntroStream::handle, IntroStream::Route{}>;
   PSIO_REFLECT_TYPENAME(IntroStreamTable)
   struct IntroPolicy
   {
      std::vector<psibase::AccountNumber> services;
      PSIO_REFLECT(IntroPolicy, services)
   };
   using IntroPolicyTable = psibase::Table<IntroPolicy, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(IntroPolicyTable)

   /// The peer introducer: passes a small sealed blob between two accounts
   /// that are both connected to this node, for ONE app, and keeps nothing.
   ///
   /// It is how two parties who are online find each other (an offer and an
   /// answer of a direct connection, say) without a transaction: no action,
   /// no block, no table that outlives the node's session. An address is
   /// (account, app, instance): an instance is one connection (a browser
   /// profile's dock, an installed app, a terminal), named by an id this
   /// node makes when the socket opens. What (A, app) sends reaches the live
   /// sockets of (B, app), all of them or the one instance it names, and no
   /// other label of B: this service has no way to say "from app X, to app
   /// Y". Each delivery says which instance of A sent it.
   ///
   /// WHO A SOCKET IS. A socket is one account's, and it is decided when the
   /// socket is opened and nowhere else: by a ticket (`?ticket=`), which
   /// this node gave moments ago to a request that carried the account's
   /// login token as `Authorization: Bearer`, or by that header on the
   /// request itself (a client that is not a browser). The login token is
   /// this node's own (transact `/login`: a login transaction the account
   /// signed, checked against the chain's state and put in no block), so
   /// any account of the chain can be known here, whichever node it usually
   /// uses. A cookie is never taken, and no socket is nobody's.
   ///
   /// AN ACCOUNT ITS OWNER FROZE RECEIVES AND DOES NOT SEND. It still gets a
   /// ticket, opens a socket, sets what it is present for and is delivered
   /// to: that is reading. Each `send` of it is refused (`frozen`), on a
   /// socket opened before the freeze as on one opened after.
   ///
   /// WHICH APP. The labels are what the connection says (`present`). The
   /// node does not derive them from an Origin or a host name: the one who
   /// holds the account's connection (the network's dock, which knows which
   /// app's frame asked) vouches for the app, as it does for sign-in. What
   /// this service holds a connection to: it sends only as a label it is
   /// present for, so that the answer can come back the same way.
   ///
   ///     POST /ticket      Authorization: Bearer <token>   -> {"ticket": "..."}
   ///     GET  /socket?ticket=...                           -> WebSocket
   ///
   /// On the socket every message is packed (pssz) and binary: IntroRequest
   /// from the client, IntroMessage to it.
   struct XIntro : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-intro"};
      using Subjective              = psibase::SubjectiveTables<IntroPolicyTable>;
      using Session                 = psibase::SessionTables<IntroSocketTable,
                                                             IntroPresentTable,
                                                             IntroTicketTable,
                                                             IntroRateTable,
                                                             IntroStreamTable>;

      auto serveSys(const psibase::HttpRequest& request, std::optional<std::int32_t> socket)
          -> std::optional<psibase::HttpReply>;
      void recv(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags);
      void close(std::int32_t socket);
      void publish(std::vector<std::uint64_t> handles, std::vector<char> data);
   };
   PSIO_REFLECT(XIntro,
                method(serveSys, request, socket),
                method(recv, socket, data, flags),
                method(close, socket),
                method(publish, handles, data))
   PSIBASE_REFLECT_TABLES(XIntro, XIntro::Session, XIntro::Subjective)
}  // namespace LocalService
