#pragma once

#include <psibase/exactPssz.hpp>
#include <psio/pssz.hpp>
#include <psio/buffer.hpp>
#include <psio/pssz_view.hpp>
#include <vector>

namespace psibase::net
{
   template <typename Msg>
   struct SignedMessage
   {
      static constexpr auto type = Msg::type;

      SignedMessage() = default;
      SignedMessage(psio::shared_pssz<Msg> data, std::vector<char> signature = {})
          : data(std::move(data)), signature(std::move(signature))
      {
      }
      // Packs the message
      SignedMessage(const Msg& msg, std::vector<char> signature = {})
          : data(msg), signature(std::move(signature))
      {
      }

      // The message as it was signed and as it is sent
      psio::shared_pssz<Msg> data;

      std::vector<char> signature;
      PSIO_REFLECT(SignedMessage, definitionWillNotChange(), data, signature)
      std::string to_string() const { return data->unpack().to_string(); }
   };

   template <typename T>
   concept NeedsSignature = requires(const T& t) { t.signer; };
}  // namespace psibase::net

namespace psibase
{
   // The bytes of a signed message are exactly its packing when the
   // frame is and the message it carries is (L3 of
   // doc/consensus/header-v2.md): the signature is over `data` as
   // carried, and a prepare or a commit is verified again inside a
   // BlockConfirm over the message packed from its members, so the two
   // must be the same bytes. psio's exact validation walks into `data`
   // and holds it to that, which is what is wanted of a message that
   // itself carries no packed value.
   template <typename Msg>
      requires(!detail::HoldsPacked<Msg>::value)
   struct ExactShape<net::SignedMessage<Msg>>
   {
      using type = net::SignedMessage<Msg>;
   };
}  // namespace psibase
