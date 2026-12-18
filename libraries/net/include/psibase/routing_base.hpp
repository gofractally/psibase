#pragma once

#include <boost/mp11/algorithm.hpp>
#include <cstdint>
#include <psibase/SignedMessage.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/net_base.hpp>
#include <psio/reflect.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <random>
#include <string>
#include <string_view>
#include <type_traits>
#include <variant>
#include <vector>

namespace psibase::net
{
   // message type 0 is reserved to ensure that message signatures
   // are disjoint from block signatures.
   // message types 1-31 are used for routing messages
   // message types 32-63 are used for consensus messages
   // message type 112 is never given out. What a node signs for a message
   // is the byte of its type and then the message; what it signs to prove
   // a candidate's key (psibase/candidateKey.hpp) begins with the byte 112
   // (the 'p' of its tag). While no message has that type, no proof of a
   // key is a signed message and no signed message is such a proof.
   // The first message of a connection: the protocol version and the form
   // the node takes blocks in (doc/consensus/block-sections.md, sections 4
   // and 12)
   struct InitMessage
   {
      static constexpr unsigned type = 1;
      std::uint32_t             version;
      // The node has the proofs sections: it is sent blocks with them
      bool proofs = true;
      // The node asks for blocks as BlockPartsMessage
      bool compressed = false;

      std::string to_string() const
      {
         return "init: version=" + std::to_string(version) +
                " proofs=" + (proofs ? "true" : "false") +
                " compressed=" + (compressed ? "true" : "false");
      }
   };
   PSIO_REFLECT(InitMessage, version, proofs, compressed);

   template <typename T>
   concept has_block_id = requires(T& t) { t.block_id; };
   // A producer's message about a block that it names `head` (LeaveMessage)
   template <typename T>
   concept has_head_id = requires(T& t) {
      t.head;
      t.producer;
   };

   template <typename Derived>
   struct routing_base : message_serializer<Derived>
   {
      auto& peers() { return static_cast<Derived*>(this)->peers(); }
      auto& consensus() { return static_cast<Derived*>(this)->consensus(); }
      auto& chain() { return static_cast<Derived*>(this)->chain(); }
      auto& derived() { return static_cast<Derived*>(this)->network(); }
      // Usage metering: who owns the connection a message arrived on
      auto connectionUsage(peer_id peer) { return peers().usage(peer); }
      explicit routing_base(boost::asio::io_context& ctx) {}
      static const std::uint32_t protocol_version = 2;
      // What this node says of itself, the same on all its connections.
      // It verifies proofs, so it has the sections.
      static constexpr bool has_proofs = true;
      // The signed messages this node did not take, or did not carry on
      // as a relay: the signature did not verify, or the message was not
      // its producer's by the schedule (verify_signature)
      std::uint64_t signedDropped = 0;
      // W1: it asks for every block in compressed parts
      bool ask_compressed = true;
      bool asks_compressed() const { return ask_compressed; }
      // This is used solely for type deduction
      auto get_message_impl()
      {
         return boost::mp11::mp_append<
             typename std::remove_cvref_t<
                 decltype(static_cast<Derived*>(this)->consensus())>::message_type,
             typename std::remove_cvref_t<
                 decltype(static_cast<Derived*>(this)->network())>::message_type,
             std::variant<InitMessage>>{};
      }
      std::string message_to_string(const auto& msg)
      {
         if constexpr (requires { msg.to_string(); })
         {
            return msg.to_string();
         }
         else if constexpr (requires { msg.to_string(this); })
         {
            return msg.to_string(this);
         }
         else
         {
            return "unknown message";
         }
      }
      template <typename Msg, typename F>
      void async_send(peer_id id, const Msg& msg, F&& f)
      {
         PSIBASE_LOG(peers().logger(id), debug) << "Sending message: " << message_to_string(msg);
         peers().async_send(id, this->serialize_message(msg), std::forward<F>(f));
      }
      template <typename Msg>
      void async_send(peer_id id, const Msg& msg)
      {
         return async_send(id, msg, [](const std::error_code&) {});
      }
      struct connection;
      void connect(peer_id id)
      {
         async_send(id, InitMessage{.version    = protocol_version,
                                    .proofs     = has_proofs,
                                    .compressed = ask_compressed});
      }
      void disconnect(peer_id id) {}
      template <template <typename...> class L, typename... T>
      static constexpr bool check_message_uniqueness(L<T...>*)
      {
         std::uint8_t ids[] = {T::type...};
         for (std::size_t i = 0; i < sizeof(ids) - 1; ++i)
         {
            for (std::size_t j = i + 1; j < sizeof(ids); ++j)
            {
               if (ids[i] == ids[j])
               {
                  return false;
               }
            }
         }
         return true;
      }
      // What the consensus holds while a message is handled, if it holds
      // anything (blocknet::handler_time: the time a handler takes is not
      // idle time of a peer a snapshot is being received from)
      template <typename C>
      static auto handler_time_of(C& c)
      {
         if constexpr (requires { c.handler_time(); })
            return c.handler_time();
         else
            return 0;
      }
      // The consensus gives up a peer outside a handler of one of its
      // messages (a timer): as where a handler throws.
      void drop_peer(peer_id peer, std::string_view reason)
      {
         PSIBASE_LOG(peers().logger(peer), warning) << reason;
         peers().disconnect(peer);
      }
      template <typename T>
      void try_recv_impl(peer_id peer, std::span<const char> s)
      {
         [[maybe_unused]] auto busy = handler_time_of(consensus());
         try
         {
            // (exactly the packing of the message, or it is not one)
            auto msg = unpackMessage<T>(s);
            // A message that is held to a block this node holds, because
            // the block is dated ahead of the node's clock, waits behind
            // it and is received here again when the block has been
            // taken (blocknet, blockAheadBound). Before its signature is
            // looked at: that needs the block. (A consensus that holds
            // nothing, as the stand-ins of some tests, has no such
            // question to ask.)
            if constexpr (requires { consensus().waits_for_held_block(peer, msg); })
            {
               if (consensus().waits_for_held_block(peer, msg) &&
                   consensus().hold_message(peer, msg, [this, peer, msg]() mutable
                                            { derived().recv(peer, std::move(msg)); }))
                  return;
            }
            return derived().recv(peer, std::move(msg));
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(peers().logger(peer), warning) << e.what();
            peers().disconnect(peer);
         }
      }
      template <template <typename...> class L, typename... T>
      void recv_impl(peer_id peer, int key, std::vector<char>&& msg, L<T...>*)
      {
         std::span<const char> s(msg.data() + 1, msg.size() - 1);
         ((key == T::type ? try_recv_impl<T>(peer, s) : (void)0), ...);
      }
      void recv(peer_id peer, std::vector<char>&& msg)
      {
         using message_type = decltype(get_message_impl());
         static_assert(check_message_uniqueness((message_type*)nullptr));
         if (msg.empty())
         {
            PSIBASE_LOG(peers().logger(peer), warning) << "Invalid message";
            peers().disconnect(peer);
            return;
         }
         recv_impl(peer, msg[0], std::move(msg), (message_type*)0);
      }
      std::string message_to_string(const std::vector<char>& msg)
      {
         std::string result;
         handle_message(msg, [&](const auto& m) { result = message_to_string(m); });
         return result;
      }
      template <typename T, typename F>
      void handle_message_impl(std::span<const char> s, F&& f)
      {
         f(unpackMessage<T>(s));
      }
      template <typename F, template <typename...> class L, typename... T>
      void handle_message_impl(int key, const std::vector<char>& msg, F&& f, L<T...>*)
      {
         std::span<const char> s(msg.data() + 1, msg.size() - 1);
         ((key == T::type ? handle_message_impl<T>(s, f) : (void)0), ...);
      }
      template <typename F>
      void handle_message(const std::vector<char>& msg, F&& f)
      {
         using message_type = decltype(get_message_impl());
         if (!msg.empty())
         {
            handle_message_impl(msg[0], msg, f, (message_type*)0);
         }
      }
      void recv(peer_id peer, const InitMessage& msg)
      {
         PSIBASE_LOG(peers().logger(peer), debug) << "Received message: " << msg.to_string();
         if (msg.version != protocol_version)
         {
            peers().disconnect(peer);
            return;
         }
         // No block is sent before this: a block follows a hello message,
         // which follows it
         if constexpr (requires { consensus().set_block_form(peer, msg.proofs, msg.compressed); })
            consensus().set_block_form(peer, msg.proofs, msg.compressed);
      }
      template <typename T>
      void verify_signature(const SignedMessage<T>& msg)
      {
         std::vector<char> raw;
         raw.reserve(msg.data.size() + 1);
         raw.push_back(T::type);
         raw.insert(raw.end(), msg.data.data(), msg.data.data() + msg.data.size());
         Claim claim = msg.data->signer().unpack();
         if constexpr (has_block_id<T>)
         {
            chain().verify(msg.data->block_id(), {raw.data(), raw.size()}, msg.data->producer(),
                           claim, msg.signature);
         }
         else if constexpr (has_head_id<T>)
         {
            chain().verify(msg.data->head(), {raw.data(), raw.size()}, msg.data->producer(),
                           claim, msg.signature);
         }
         else
         {
            // A message that names no block (a confirmation, a vote
            // request, a vote, a view change, a service's message for
            // the producers) is verified at the head, in the auth state
            // of the producer set in which the producer it names has the
            // claim it names: the current set or the one that is coming
            // (ForkDb::verifyAtHead), as a message with a block is at
            // its block. What the consensus holds the message to before
            // its signature is looked at comes first (check_claim).
            const AccountNumber producer = T::namedProducer(msg.data);
            if constexpr (requires {
                             consensus().check_claim(std::type_identity<T>{}, producer, claim);
                          })
            {
               consensus().check_claim(std::type_identity<T>{}, producer, claim);
            }
            chain().verifyAtHead({raw.data(), raw.size()}, producer, claim, msg.signature);
         }
      }
      template <typename T>
      void recv(peer_id peer, const SignedMessage<T>& msg)
      {
         PSIBASE_LOG(peers().logger(peer), debug) << "Received message: " << msg.to_string();
         try
         {
            verify_signature(msg);
         }
         catch (std::runtime_error& e)
         {
            // We might fail to validate the signature due to being ahead or
            // behind the origin of the message. This is not an error, so just
            // drop the message. TODO: When verifying a signature with an
            // associated block, we can strictly enforce the signature as long
            // as we have the correct block header state.
            ++signedDropped;
            PSIBASE_LOG(peers().logger(peer), debug) << "Message dropped: " << e.what();
            return;
         }
         if constexpr (has_recv<SignedMessage<T>, Derived>)
         {
            consensus().recv(peer, msg);
         }
         else
         {
            consensus().recv(peer, msg.data.unpack());
         }
      }
      void recv(peer_id peer, const auto& msg)
      {
         PSIBASE_LOG(peers().logger(peer), debug) << "Received message: " << msg.to_string();
         consensus().recv(peer, msg);
      }
   };
}  // namespace psibase::net
