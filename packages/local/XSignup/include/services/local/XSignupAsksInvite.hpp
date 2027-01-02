#pragma once

// WHAT X-SIGNUP ASKS OF THE NETWORK'S INVITE SERVICE, IF THE NETWORK HAS ONE.
//
// The base system has no invite service. A network built on it may install
// one, and x-signup then lets new people in through it, in one of two
// ways. This header is x-signup's own statement of the part of that
// service it uses, so that the base builds without the service's source
// (as Transact asks a billing service that the network configures).
//
// A HOST THAT SIGNS INVITATIONS (the operator names the service's account,
// SignupConfig::invite_service; no account of it is written here). X-signup
// makes one call, `hostStatement`, for the invitation statement of a
// visitor's temporary key and the digest of it that the host signs
// (StatementAsked, HostStatement). The statement is the service's own
// bytes: x-signup reads no member of it, holds no description of its
// layout, and signs the digest as it came.
//
// AN INVITE MADE ON CHAIN (the operator names no service; it is looked for
// on the account `invite`, SystemService::Accounts::inviteService): the
// node's inviting account makes an invite, and the account is made at the
// invite service's own page. Of this road x-signup uses:
//
//   - three calls it makes and reads the answers of: getGiftCost, getGift,
//     getInvite;
//   - two constants: the kind of an inviter's deposit, and the most an
//     invite may give;
//   - the records those answers are, and the payload of the invite it has
//     the inviting account make.
//
// An invite service that a network installs must answer these calls with
// these records, member for member in this order: an answer is read as the
// bytes the service packed. The actions x-signup has the inviting account
// send it are named where they are sent (XSignup.cpp: openDeposits,
// hostInvite, delInvite, reclaim).
//
// Where the account `invite` holds no code, x-signup asks none of this and
// answers that sign-up is not available (XSignup.cpp: giftOf, termsNow).
//
// A `favor` service is NOT asked for: x-signup calls none and gives terms
// on a network that has none. What an invite gives is its fuel and its
// gift; where a network has no favor service, no favor is recorded of an
// invite and that part of a gift is none.
//
// Nothing here is checked against an invite service in this tree: there is
// none. It is held to the service where the service lives
// (tools/basesdk/untested-in-the-base.txt).

#include <array>
#include <cstdint>
#include <optional>
#include <psibase/AccountNumber.hpp>
#include <psibase/time.hpp>
#include <psio/reflect.hpp>
#include <services/system/Accounts.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>
#include <string>
#include <vector>

namespace LocalService
{
   namespace AsksInvite
   {
      /// What an invite carries for whoever follows its link: the
      /// fingerprint of the invite key's public half, and the key's private
      /// half sealed under the link's secret.
      struct InvPayload
      {
         std::vector<std::uint8_t> fingerprint;
         std::string               secret;
      };
      PSIO_REFLECT(InvPayload, fingerprint, attr(secret, utf8));

      /// An invite, as `getInvite` answers it. X-signup reads only whether
      /// there is one.
      struct InviteRecord
      {
         std::uint32_t          id;
         std::uint32_t          cid;
         psibase::AccountNumber inviter;
         std::uint16_t          numAccounts;
         bool                   useHooks;
         std::string            secret;
      };
      PSIO_REFLECT(InviteRecord, id, cid, inviter, numAccounts, useHooks, attr(secret, utf8));

      /// What became of a gift invite (GiftRecord::state)
      struct GiftState
      {
         /// Nobody has used it
         static constexpr std::uint8_t open = 0;
         /// It created `account`
         static constexpr std::uint8_t used = 1;
         /// The inviter took it back before anybody used it
         static constexpr std::uint8_t cancelled = 2;
         /// It ran out unused and what it held went back to the inviter
         static constexpr std::uint8_t expired = 3;
      };

      /// The terms of a gift invite and what became of it, as `getGift`
      /// answers it
      struct GiftRecord
      {
         /// The id of the invite
         std::uint32_t id;
         /// Who made the invite and paid for it
         psibase::AccountNumber inviter;
         /// The token `fuel` and `gift` are in: the one resources were
         /// billed in when the invite was made. 0 where nobody billed then:
         /// there was no token, and both amounts are 0.
         std::uint32_t token;
         /// What the new account is given as fuel, in the token's smallest unit
         UserService::Quantity fuel;
         /// What the new account is given to spend, in the token's smallest unit
         UserService::Quantity gift;
         /// The favor shown by it; 0 for an invite a host's sign-up made,
         /// and on a network with no favor service. X-signup does not read
         /// it.
         std::uint64_t favor;
         /// From when on the invite cannot be used
         psibase::TimePointSec expires;
         /// A `GiftState`
         std::uint8_t state;
         /// The account it created; the null account while there is none,
         /// and for anybody but the invite's maker
         psibase::AccountNumber account;
         /// Made by a host's sign-up (`hostInvite`) and not by a person
         bool fromHost = false;
      };
      PSIO_REFLECT(GiftRecord,
                   id,
                   inviter,
                   token,
                   fuel,
                   gift,
                   favor,
                   expires,
                   state,
                   account,
                   fromHost);

      /// The calls x-signup makes to an invite service, and the two
      /// constants of the service it counts with
      struct InviteInterface
      {
         /// "invite": where a network's invite service is, if it has one
         static constexpr auto service = SystemService::Accounts::inviteService;

         /// The escrow type of an inviter's deposit with the service:
         /// `invite.<inviter>.<kindDeposit>` in the token resources are
         /// billed in. An invite is paid for out of it.
         static constexpr UserService::TokensKind kindDeposit = UserService::TokensKind::own(0);

         /// The most an invite may give, as fuel or to spend, in the
         /// token's smallest unit. The number is a favor service's: the
         /// most it records as one amount, and so the most an invite of a
         /// network WITH favor may give. X-signup needs no favor service,
         /// and holds what a node is set to give under this number on
         /// every network: a node's setting then stays good where its
         /// network adds favor.
         static constexpr std::uint64_t favorMax = 9'000'000'000'000'000ull;

         /// What an invite made now takes from the inviter's deposit beyond
         /// what it gives: the fuel of the invite's credential, which pays
         /// for the transaction that creates the account. Nothing where
         /// billing is off, and where nobody bills.
         UserService::Quantity getGiftCost();

         /// The terms of a gift invite and what became of it; nothing for
         /// an id that never was one
         std::optional<GiftRecord> getGift(std::uint32_t inviteId);

         /// The invite itself, while it exists
         std::optional<InviteRecord> getInvite(std::uint32_t inviteId);
      };
      PSIO_REFLECT(InviteInterface,
                   method(getGiftCost),
                   method(getGift, inviteId),
                   method(getInvite, inviteId))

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
