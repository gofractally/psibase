#pragma once

// WHAT X-SIGNUP ASKS OF THE NETWORK'S INVITE SERVICE, IF THE NETWORK HAS ONE.
//
// The base system has no invite service. A network built on it may install
// one, and x-signup then lets new people in through it. This header is
// x-signup's own statement of the part of that service it uses, so that
// the base builds without the service's source (as Transact asks a billing
// service that the network configures).
//
// A HOST THAT SIGNS INVITATIONS (the operator names the service's account,
// SignupConfig::invite_service; no account of it is written here). X-signup
// makes one call, `hostStatement`, for the invitation statement of a
// visitor's temporary key and the digest of it that the host signs
// (StatementAsked, HostStatement). The statement is the service's own
// bytes: x-signup reads no member of it, holds no description of its
// layout, and signs the digest as it came.
//
// An invite service that a network installs must answer the call with the
// record, member for member in this order: the answer is read as the bytes
// the service packed.
//
// Nothing here is checked against an invite service in this tree: there is
// none. It is held to the service where the service lives
// (tools/basesdk/untested-in-the-base.txt).

#include <array>
#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psio/reflect.hpp>
#include <vector>

namespace LocalService
{
   namespace AsksInvite
   {
      /// What `hostStatement` answers: three members, in this order.
      ///
      /// `refused` is 0 where the service made a statement. Any other
      /// value is the invite service's own code for why it made none:
      /// `statement` is then empty and `digest` is not read. X-signup
      /// gives the codes no meaning and no words; it hands the code to
      /// the page that asked (SignupInvitation::refused, the same type).
      ///
      /// `statement` is the invite service's own bytes. X-signup reads no
      /// member of them and hands them on as they came. `digest` is what
      /// the host signs: these 32 bytes as they came, not a hash x-signup
      /// takes of anything.
      ///
      /// The answer, packed, is at most 1024 bytes: the host signs nothing
      /// for a longer one. The host holds `statement` to no other size.
      struct HostStatement
      {
         std::uint16_t                refused = 0;
         std::vector<char>            statement;
         std::array<std::uint8_t, 32> digest{};
      };
      PSIO_REFLECT(HostStatement, refused, statement, digest);

      /// The one call a host that signs invitations makes. The account it
      /// is made to is the operator's setting
      /// (SignupConfig::invite_service): this names none.
      struct StatementAsked
      {
         /// The invitation statement for `temporaryKey` in the campaign
         /// `child`, to be signed by `issuerKey`. `child` is the host's
         /// setting (SignupConfig::campaign). `issuerKey` is the point of
         /// the key in the host's vault: one P-256 point, not compressed,
         /// the 65 bytes 04 X Y. `temporaryKey` is what the visitor's
         /// browser sent: 65 bytes that begin 0x04. The host checks no
         /// more of them: whether they are a point of the curve is this
         /// call's to check. The service fills every term of the
         /// statement, and an invitation's id comes from the temporary
         /// key: one such key is spent once in a campaign. It changes
         /// nothing: it is asked while a request is answered.
         ///
         /// A statement the service will not make is answered with
         /// `refused` (HostStatement), which the host hands to the page
         /// that asked. Where the call aborts, the host signs nothing and
         /// its own request fails with it: the page is then told nothing
         /// it can read.
         HostStatement hostStatement(psibase::AccountNumber    child,
                                     std::vector<std::uint8_t> issuerKey,
                                     std::vector<std::uint8_t> temporaryKey);
      };
      PSIO_REFLECT(StatementAsked, method(hostStatement, child, issuerKey, temporaryKey))
   }  // namespace AsksInvite
}  // namespace LocalService
