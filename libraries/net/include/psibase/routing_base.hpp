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
#include <type_traits>
#include <variant>
#include <vector>

namespace psibase::net
{
   // message type 0 is reserved to ensure that message signatures
   // are disjoint from block signatures.
   // message types 1-31 are used for routing messages
   // message types 32-63 are used for consensus messages
   struct InitMessage
   {
      static constexpr unsigned type = 1;
      std::uint32_t             version;

      std::string to_string() const { return "init: version=" + std::to_string(version); }
   };
   PSIO_REFLECT(InitMessage, version);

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
      static const std::uint32_t protocol_version = 0;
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
      void connect(peer_id id) { async_send(id, InitMessage{.version = protocol_version}); }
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
      template <typename T>
      void try_recv_impl(peer_id peer, std::span<const char> s)
      {
         try
         {
            using message_type = std::conditional_t<NeedsSignature<T>, SignedMessage<T>, T>;
            return derived().recv(peer, psio::from_pssz<message_type>(s));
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
         using message_type = std::conditional_t<NeedsSignature<T>, SignedMessage<T>, T>;
         f(psio::from_pssz<message_type>(s));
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
            chain().verify({raw.data(), raw.size()}, claim, msg.signature);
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
