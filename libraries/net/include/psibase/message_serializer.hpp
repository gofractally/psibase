#pragma once

#include <psibase/SignedMessage.hpp>
#include <psibase/block.hpp>

#include <psibase/exactPssz.hpp>
#include <psio/pssz.hpp>

#include <span>
#include <type_traits>
#include <vector>

namespace psibase::net
{
   template <typename T, typename Derived>
   concept has_recv = requires(Derived& d, const T& msg) { d.consensus().recv(0, msg); };

   /// A message as it lies in a frame: one that is signed, with its
   /// signature
   template <typename T>
   using WireMessage = std::conditional_t<NeedsSignature<T>, SignedMessage<T>, T>;

   /// The message of a frame of type T::type, from what follows the type
   /// byte. Bytes that are not exactly the packing of the message are
   /// refused (psibase::exactPssz, L3 of doc/consensus/header-v2.md):
   /// what a node signs, hashes and hands on has one byte string. Every
   /// native message is read here. The twin of `body` in
   /// rust/node/psinode-net/src/serializer.rs.
   template <typename T>
   WireMessage<T> unpackMessage(std::span<const char> body)
   {
      return exactPssz<WireMessage<T>>(body);
   }

   template <typename Derived>
   struct message_serializer
   {
      template <typename Msg>
      static std::vector<char> serialize_unsigned_message(const Msg& msg)
      {
         static_assert(Msg::type < 128);
         // The type of the message, then its PSSZ
         std::vector<char> result;
         result.reserve(psio::pssz_size(msg) + 1);
         result.push_back(static_cast<char>(Msg::type));
         psio::to_pssz(msg, result);
         return result;
      }
      template <NeedsSignature Msg>
      SignedMessage<Msg> sign_message(const Msg& msg)
      {
         auto  raw   = serialize_unsigned_message(msg);
         Claim claim = msg.signer;
         auto  sig   = static_cast<Derived*>(this)->chain().sign({raw.data(), raw.size()}, claim);
         return {msg, sig};
      }
      template <typename Msg>
      std::vector<char> serialize_signed_message(const Msg& msg)
      {
         // TODO: avoid serializing the message twice
         return serialize_unsigned_message(sign_message(msg));
      }
      template <typename Msg>
      auto serialize_message(const Msg& msg)
      {
         return serialize_unsigned_message(msg);
      }
      template <NeedsSignature Msg>
      auto serialize_message(const Msg& msg)
      {
         return serialize_signed_message(msg);
      }
      auto serialize_message(const std::vector<char>& msg) { return msg; }
   };
}  // namespace psibase::net
