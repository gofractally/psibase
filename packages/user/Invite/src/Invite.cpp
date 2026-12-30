#include <algorithm>
#include <array>
#include <limits>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VirtualServer.hpp>
#include <services/system/commonErrors.hpp>
#include <services/user/Events.hpp>
#include <services/user/Invite.hpp>
#include <services/user/Nft.hpp>
#include <services/user/REvents.hpp>
#include <services/user/Tokens.hpp>

#include <psibase/Actor.hpp>
#include "psibase/crypto.hpp"
#include "psibase/db.hpp"
#include "psibase/nativeTables.hpp"
#include "psibase/serviceState.hpp"
#include "services/user/InviteErrors.hpp"

using namespace psibase;
using namespace UserService;
using namespace UserService::InviteNs;
using namespace UserService::Errors;
using namespace SystemService;
using std::optional;
using std::string;
using std::chrono::duration_cast;
using std::chrono::seconds;
using std::chrono::weeks;

namespace
{
   constexpr seconds ONE_WEEK = duration_cast<Seconds>(weeks(1));

   // Use the same authorization boundary for the sender check and both
   // kinds of invite credentials.
   constexpr std::array redemptionMethods{"createAccount"_m, "newAccount"_m, "newNamed"_m};

   // What this service calls of `favor`, ON A NETWORK THAT HAS ONE. The base
   // system has no favor service: a network installs its own at that
   // account. Where the account holds no code nothing of this is asked
   // (`keepsFavors`): a gift invite is made with no favor and its use calls
   // nothing.
   // The action is declared and never defined: Actor<> reads its signature
   // and nothing calls it, which the compiler cannot know of a function in
   // an unnamed namespace.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wundefined-internal"
   struct Favor
   {
      static constexpr auto service = AccountNumber{"favor"};
      void invite_favor(AccountNumber newcomer, AccountNumber inviter, uint64_t amount);
   };
#pragma clang diagnostic pop
   PSIO_REFLECT(Favor, method(invite_favor, newcomer, inviter, amount))

   // Whether this network keeps favors: the account `favor` holds code.
   bool keepsFavors()
   {
      return Native::tables(KvMode::read).open<CodeTable>().get(Favor::service).has_value();
   }

   // WHAT AN INVITE SERVICE ASKS OF THE SERVICE THAT BILLS: the one list.
   //
   // No billing account is named in this service, in its query services,
   // in the credential service or in a node's sign-up service. WHICH
   // ACCOUNT BILLS IS `transact`'S TO SAY (`Transact::getBillingService`;
   // the null account: nobody), and whatever account it names is called by
   // the actions below. They are the resource service's own
   // (VirtualServer.hpp declares them, and its account is used nowhere
   // here). `transact` calls the same account by BillingInterface.hpp;
   // these TEN ACTIONS ARE BEYOND THAT INTERFACE, and no interface file
   // states them: a service that bills on a network with invites answers
   // every one, with these names, arguments and answers.
   //
   //   asked by `invite` (this file, RInvite.cpp, the query service):
   //     is_billing_enabled() -> bool
   //     get_billing_token() -> optional<u32>     the token of `tokens` an
   //                                              invite is paid for in
   //     std_buffer_cost() -> Quantity            a new account's fuel, for
   //                                              an invite that names none
   //     get_net_cost(bytes: u64) -> Quantity     what the transaction that
   //     get_cpu_cost(ns: u64) -> Quantity        uses an invite is expected
   //     get_disk_cost(bytes: u64) -> Quantity    to cost
   //     set_inviter(account, inviter)            taken from `invite` alone,
   //                                              once for a new account
   //   asked by `credential`, as `cred-sys` (packages/system/Credentials):
   //     bill_to_sub(sub_account: string)         the running transaction is
   //                                              billed to that reserve
   //     del_res_sub(sub_account: string)         the reserve of a consumed
   //                                              credential is emptied
   //   asked by a node's sign-up service, as its inviting account
   //   (packages/local/XSignup):
   //     get_resources(user) -> {fuel: u64, escrow: u64}
   //
   // AND WHERE IT HOLDS FUEL, by these numbers of the `tokens` service
   // (`VirtualServer::fuelAddress`, with the billing account as trustee):
   //
   //     an account's fuel      {billing, account, kind 31, no tag}
   //     a named reserve of it  {billing, account, kind 32, tag}: the tag is
   //                            the first 8 bytes of the sha-256 of the
   //                            name as a little-endian number, 1 where
   //                            that is 0. A credential's reserve is
   //                            `cred-sys`'s, named by the credential's
   //                            number in decimal.
   //
   //   It has accepted its billing token and offers both kinds in it, so
   //   that anybody's transfer into either lands (what `init_billing`
   //   leaves).
   //
   // WHERE NOBODY BILLS none of this is asked of anybody: an invite is made
   // and used with no fuel and no reserve, nothing is charged, and nobody
   // is told who invited whom. There is no token then either (the token an
   // invite gives in is the one resources are billed in), so an invite
   // gives nothing: `makeGift`.
   struct Billing
   {
      // The account that bills; the null account where nobody does.
      AccountNumber account;

      // Asked of `transact`, now. (A call that fails aborts the action: a
      // read that fails is never taken for "nobody bills".)
      static Billing now() { return Billing{to<Transact>().getBillingService()}; }

      // Whether anybody bills
      bool named() const { return account != AccountNumber{}; }
      // The account that bills, by the actions of the list above
      Actor<VirtualServer> service() const { return to<VirtualServer>(account); }
      // Whether resources are charged for: somebody bills, and has
      // switched billing on.
      bool enabled() const { return named() && service().is_billing_enabled(); }
      // The token resources are billed in: what an invite is paid for in.
      // Nothing where nobody bills, and before whoever bills has named one.
      std::optional<std::uint32_t> token() const
      {
         if (!named())
            return std::nullopt;
         return service().get_billing_token();
      }
      // Where the account that bills holds the fuel of `owner`, or the
      // reserve of it that is named. Only where somebody bills.
      TokensAddress fuelOf(AccountNumber owner, std::string_view reserve = {}) const
      {
         return VirtualServer::fuelAddress(account, owner, reserve);
      }
   };

   TimePointSec currentTime()
   {
      return std::chrono::time_point_cast<Seconds>(getStatus().current.time);
   }

   void hookOnInvAccept(const InviteRecord& invite, AccountNumber accepter)
   {
      if (invite.useHooks)
      {
         Actor<InviteHooks>{Invite::service, invite.inviter}.onInvAccept(invite.id, accepter);
      }
   }
}  // namespace

Invite::Invite(psio::shared_pssz<Action> action)
{
   MethodNumber m{action->method()};
   if (m != MethodNumber{"init"})
   {
      auto initRecord = Tables(getReceiver(), KvMode::read).open<InitTable>().get({});
      check(initRecord.has_value(), UserService::Errors::uninitialized);
   }

   if (getSender() != Credentials::CREDENTIAL_SENDER &&
       std::ranges::contains(redemptionMethods, m))
   {
      auto method = m == "createAccount"_m ? "createAccount"
                    : m == "newAccount"_m ? "newAccount"
                                          : "newNamed";
      abortMessage("Only " + Credentials::CREDENTIAL_SENDER.str() + " can call " + method);
   }
}

void Invite::init()
{
   auto initTable = Tables().open<InitTable>();
   auto init      = (initTable.get({}));
   initTable.put(InitializedRecord{});

   // Configure auto debit for self on NFT
   to<Nft>().setAutoDebit(false);

   // Register event indices
   to<EventConfig>().addIndex(EventDb::historyEvent, Invite::service, "updated"_m, 0);
   to<EventConfig>().addIndex(EventDb::historyEvent, Invite::service, "updated"_m, 1);
   // `consumed` is read by inviter
   to<EventConfig>().addIndex(EventDb::historyEvent, Invite::service, "consumed"_m, 1);
}

namespace
{
   Quantity get_create_action_reserve(const Billing& billing)
   {
      // The basic action previously measured 293 network bytes and 318
      // billed storage bytes. Allow for a string argument up to 24 bytes,
      // the new 16-byte account field, and a second key with no value.
      // The primary key is 11 prefix bytes plus 8 ID bytes. The name
      // index has the same prefix and up to eight 16-bit words.
      constexpr auto extraDisk = storageCost(19, 44) - storageCost(19, 28) + storageCost(27, 0);
      const uint64_t CREATE_ACTION_NET_BYTES  = 320;
      const uint64_t CREATE_ACTION_CPU_NS     = 7000000;
      const uint64_t CREATE_ACTION_DISK_BYTES = 320 + extraDisk;

      auto bills     = billing.service();
      auto net_cost  = bills.get_net_cost(CREATE_ACTION_NET_BYTES);
      auto cpu_cost  = bills.get_cpu_cost(CREATE_ACTION_CPU_NS);
      auto disk_cost = bills.get_disk_cost(CREATE_ACTION_DISK_BYTES);

      auto create_act_cost = (net_cost + cpu_cost + disk_cost);
      create_act_cost += create_act_cost / 10;  // 10% buffer for additional resource leeway
      return create_act_cost;
   }

   Quantity get_std_buffer_reserve(const Billing& billing)
   {
      return billing.service().std_buffer_cost();
   }

}  // namespace

Quantity Invite::getInvCost(uint16_t numAccounts)
{
   auto billing = Billing::now();
   if (!billing.enabled())
   {
      return 0;
   }

   auto create_action_reserve = get_create_action_reserve(billing);
   auto buffer_reserve        = get_std_buffer_reserve(billing);

   Quantity reserve_per_account = create_action_reserve + buffer_reserve;
   return reserve_per_account * numAccounts;
}

namespace
{
   // The token resources are billed in: what an invite is paid for in.
   // Refused where there is none: nobody bills, or whoever bills has
   // named no token yet.
   std::uint32_t billingToken(const Billing& billing)
   {
      auto token = billing.token();
      check(token.has_value(), billingTokenDNE.data());
      return *token;
   }

   // The inviter's deposit with this service.
   TokensAddress depositOf(AccountNumber inviter)
   {
      return TokensAddress::held(Invite::service, inviter, Invite::kindDeposit);
   }

   // What is held for the new accounts of one invite.
   TokensAddress heldFor(AccountNumber inviter, uint32_t inviteId)
   {
      // A tag is a 64-bit number and 0 is "no tag": the invite's id, plus one.
      return TokensAddress::tagged(Invite::service, inviter, Invite::kindHeld,
                                   Tokens::Tag{static_cast<std::uint64_t>(inviteId) + 1});
   }

   void moveFunds(std::uint32_t token, TokensAddress from, TokensAddress to_, Quantity amount,
                  std::string_view memo)
   {
      if (amount.value > 0)
         to<Tokens>().transfer(token, std::move(from), std::move(to_), amount,
                                psibase::Memo{std::string{memo}}, std::vector<std::uint8_t>{},
                                Tokens::TransferFlags{}, Tokens::Terms{});
   }
}  // namespace

void Invite::openDeposits()
{
   auto token = billingToken(Billing::now());
   using Terms = Tokens::Terms;
   // This service accepts the billing token: a trustee holds only a token
   // it has accepted, and offers nothing in one it has not.
   to<Tokens>().accept(token);
   // A deposit: its owner pays in (a beneficiary always may) and may take
   // it back out, in part; this service takes from it.
   to<Tokens>().setOffer(
       token, kindDeposit,
       std::optional<Terms>{Terms::trusteeWithdraws | Terms::beneficiaryWithdraws});
   // What an invite holds: this service's alone to move, in part; gone when empty.
   to<Tokens>().setOffer(token, kindHeld, std::optional<Terms>{Terms::trusteeWithdraws});
}

uint32_t Invite::createInvite(uint32_t             inviteId,
                              std::vector<uint8_t> payload,
                              uint16_t             numAccounts,
                              bool                 useHooks,
                              Quantity             resources)
{
   std::vector<char> payloadChars(payload.begin(), payload.end());
   auto              invPayload  = psio::from_pssz<InvPayload>(payloadChars);
   auto              fingerprint = invPayload.fingerprint;

   auto sender    = getSender();
   auto billing   = Billing::now();
   auto isBilling = billing.enabled();

   check(fingerprint.size() == 32, fprintInvalid.data());
   Checksum256 fingerprint_checksum;
   std::memcpy(fingerprint_checksum.data(), fingerprint.data(), 32);

   auto cid = to<Credentials>().issue(fingerprint_checksum,  //
                                      ONE_WEEK.count(),      //
                                      std::vector<MethodNumber>(redemptionMethods.begin(),
                                                                redemptionMethods.end()));

   if (isBilling)
   {
      auto token                 = billingToken(billing);
      auto create_action_reserve = get_create_action_reserve(billing);
      auto gas_tank_reserve      = get_std_buffer_reserve(billing);
      auto sum                   = create_action_reserve + gas_tank_reserve;
      if (numAccounts > 0)
      {
         check(
             sum.value <= std::numeric_limits<uint64_t>::max() / static_cast<uint64_t>(numAccounts),
             tooManyAccounts.data());
      }
      auto needed = sum.value * static_cast<uint64_t>(numAccounts);
      check(resources >= needed, notEnoughResources.data());

      if (needed > 0)
      {
         // The escrows opened below take their settings from these offers
         openDeposits();
         auto deposit = depositOf(sender);
         check(to<Tokens>().getEscrow(token, deposit).amount >= resources, notEnoughDeposited.data());

         // Reserve the exact amount needed for basic resource buffering for new accounts)
         auto resource_buffers_reserve =
             Quantity{gas_tank_reserve * static_cast<uint64_t>(numAccounts)};
         moveFunds(token, deposit, heldFor(sender, inviteId), resource_buffers_reserve, "");

         // The rest of the resources go to the credential, to subsidize the `create` action,
         // which could (via hooks) require more resources than the simple default `createAccount` action.
         // A credential's fuel is the reserve of `cred-sys` under the credential's number,
         // with the account that bills.
         auto credential_resources = resources - resource_buffers_reserve;
         moveFunds(token, deposit,
              billing.fuelOf(Credentials::CREDENTIAL_SENDER, std::to_string(cid)),
              credential_resources, "");
      }
   }

   auto inviteTable = open<InviteTable>(KvMode::readWrite);
   check(!inviteTable.get(inviteId).has_value(), inviteIdTaken.data());
   InviteRecord invite{
       .id          = inviteId,
       .cid         = cid,
       .inviter     = sender,
       .numAccounts = numAccounts,
       .useHooks    = useHooks,
       .secret      = invPayload.secret,
   };
   inviteTable.put(invite);
   // The id may have been a gift invite's once: this one is not
   open<GiftTable>(KvMode::readWrite).erase(inviteId);

   if (useHooks)
   {
      auto service = Native::tables(KvMode::read).open<CodeTable>().get(invite.inviter);
      check(service.has_value(), inviteHooksRequired.data());
   }

   emit().history().updated(invite.id, invite.inviter, InviteEventType::created);

   return invite.id;
}

namespace
{
   // `amount` of `token` in the smallest steps of favor's unit `PSI`
   // (`Invite::favorDecimals` places: the network token's own 4), EXACTLY.
   // `favor` records the number it is given and scales nothing, so the
   // scaling is all here: a token of 4 places is passed as it is, one of
   // fewer places is scaled up by a power of ten.
   uint64_t toFavorUnits(std::uint32_t token, uint64_t amount)
   {
      auto row = to<Tokens>().getToken(token);
      check(row.has_value(), billingTokenDNE.data());
      // A token of more places than the unit has (5 to 8) has amounts the
      // unit cannot say: refused, with words of its own; nothing is rounded.
      check(row->precision <= Invite::favorDecimals, giftFinerThanFavor.data());
      uint64_t factor = 1;
      for (auto i = row->precision; i < Invite::favorDecimals; ++i)
         factor *= 10;
      // (`favorMax` is a count of the unit's steps: what is compared is the scaled amount.)
      check(amount <= Invite::favorMax / factor, giftTooLarge.data());
      return amount * factor;
   }
}  // namespace

Quantity Invite::getGiftCost()
{
   auto billing = Billing::now();
   if (!billing.enabled())
      return 0;
   // The gift transaction before adding the full account name and its
   // index (64 extra billed bytes at most) measured in the tester
   // (Favor/service/src/invite_tests.rs, which prints every row): 1873
   // billed bytes of disk (the account, its two keys, the fuel, the gift that
   // waits, and favor's line with its indexes and two receipts: small rows of
   // 35 to 446 billed bytes each), about 650 bytes of network, a few
   // ms of CPU. A row is billed by the node's curve (gofractally/psibase#2509:
   // a small row is its own size and a little more); the figure was 4296 when
   // every small row was billed 256.
   //                                        -> 2048 bytes, 1024 bytes, 20 ms
   const uint64_t GIFT_NET_BYTES  = 1024;
   const uint64_t GIFT_CPU_NS     = 20000000;
   const uint64_t GIFT_DISK_BYTES = 2048;

   auto bills = billing.service();
   auto cost  = bills.get_net_cost(GIFT_NET_BYTES) + bills.get_cpu_cost(GIFT_CPU_NS) +
                bills.get_disk_cost(GIFT_DISK_BYTES);
   // Half as much again: the invite may be used a week from now, at other
   // prices. What the transaction does not use is not given back (it is the
   // credential's fuel, which the billing service keeps when the credential
   // is consumed); if prices rose beyond this, anybody may add to the
   // credential's fuel (the reserve of `cred-sys` under the credential's
   // id, with the account that bills).
   cost += cost / 2;
   return cost;
}

namespace
{
   // `giftInvite` and `hostInvite`: one invite, with or without the favor.
   uint32_t makeGift(Invite&              self,
                     uint32_t             inviteId,
                     std::vector<uint8_t> payload,
                     Quantity             fuel,
                     Quantity             gift,
                     bool                 fromHost);
}  // namespace

uint32_t Invite::giftInvite(uint32_t             inviteId,
                            std::vector<uint8_t> payload,
                            Quantity             fuel,
                            Quantity             gift)
{
   return makeGift(*this, inviteId, std::move(payload), fuel, gift, false);
}

uint32_t Invite::hostInvite(uint32_t             inviteId,
                            std::vector<uint8_t> payload,
                            Quantity             fuel,
                            Quantity             gift)
{
   return makeGift(*this, inviteId, std::move(payload), fuel, gift, true);
}

namespace
{
   uint32_t makeGift(Invite&              self,
                     uint32_t             inviteId,
                     std::vector<uint8_t> payload,
                     Quantity             fuel,
                     Quantity             gift,
                     bool                 fromHost)
   {
      std::vector<char> payloadChars(payload.begin(), payload.end());
      auto              invPayload  = psio::from_pssz<InvPayload>(payloadChars);
      auto              fingerprint = invPayload.fingerprint;
      auto              sender      = getSender();
      auto              billing     = Billing::now();
      // The token the invite gives in: the one resources are billed in.
      // Where somebody bills there must be one (asked first, as it always
      // was); where nobody bills there is none, and the record holds 0.
      std::uint32_t token = billing.named() ? billingToken(billing) : 0;

      check(fingerprint.size() == 32, fprintInvalid.data());
      Checksum256 fingerprint_checksum;
      std::memcpy(fingerprint_checksum.data(), fingerprint.data(), 32);

      // WHERE NOBODY BILLS THE INVITE GIVES NOTHING, AND IS MADE: there is
      // no fuel on such a network, and no token to give in. So both
      // amounts are 0 there, and an amount above 0 is refused in words of
      // its own; the record holds token 0 and no amount, nothing is taken
      // from a deposit, no reserve is paid, and nothing is asked of any
      // billing account. Where somebody bills, an invite gives something,
      // as it always did.
      if (billing.named())
         check(fuel.value > 0 || gift.value > 0, giftEmpty.data());
      else
         check(fuel.value == 0 && gift.value == 0, nothingToGiveIn.data());
      check(fuel.value <= Invite::favorMax && gift.value <= Invite::favorMax, giftTooLarge.data());
      uint64_t total = fuel.value + gift.value;
      // The favor as `favor` will record it: reckoned now, and an amount it
      // cannot record is refused now, not when the invite is used.
      // A host's invite carries none. NOR DOES ANY INVITE OF A NETWORK WITH NO
      // FAVOR SERVICE: the invite is made all the same and gives its fuel
      // and its gift, its record holds 0, and nothing is called when it is
      // used (`redeem` goes by the record). Nothing is reckoned then, so
      // the token's places are not asked either.
      // (An invite that gives nothing records none either: where nobody
      // bills there is no amount to record, and no token to ask the places of.)
      uint64_t favor = 0;
      if (!fromHost && total > 0 && keepsFavors())
         favor = toFavorUnits(token, total);

      auto inviteTable = self.open<InviteTable>(KvMode::readWrite);
      check(!inviteTable.get(inviteId).has_value(), inviteIdTaken.data());

      auto cid = to<Credentials>().issue(fingerprint_checksum,  //
                                         ONE_WEEK.count(),      //
                                         std::vector<MethodNumber>(redemptionMethods.begin(),
                                                                redemptionMethods.end()));
      auto expires = to<Credentials>().get_expiry_date(cid);
      check(expires.has_value(), inviteCorrupted.data());

      if (billing.named())
      {
         // The escrows opened below take their settings from these offers
         self.openDeposits();
         auto reserve = self.getGiftCost();
         auto deposit = depositOf(sender);
         check(to<Tokens>().getEscrow(token, deposit).amount >= total + reserve.value,
               notEnoughDeposited.data());
         // The fuel and the gift are held for the new account; nothing else is.
         moveFunds(token, deposit, heldFor(sender, inviteId), Quantity{total}, "");
         // The credential's fuel pays for the transaction that creates the
         // account: its reserve with the account that bills.
         moveFunds(token, deposit,
                   billing.fuelOf(Credentials::CREDENTIAL_SENDER, std::to_string(cid)), reserve,
                   "");
      }

      inviteTable.put(InviteRecord{
          .id          = inviteId,
          .cid         = cid,
          .inviter     = sender,
          .numAccounts = 1,
          .useHooks    = false,
          .secret      = invPayload.secret,
      });
      self.open<GiftTable>(KvMode::readWrite)
          .put(GiftRecord{
              .id      = inviteId,
              .inviter = sender,
              .token   = token,
              .fuel    = fuel,
              .gift    = gift,
              .favor   = favor,
              .expires = *expires,
              .state   = GiftState::open,
              .account  = AccountNumber{},
              .fromHost = fromHost,
          });

      self.emit().history().updated(inviteId, sender, InviteEventType::created);
      return inviteId;
   }
}  // namespace

void Invite::createAccount(AccountNumber newAccount, Spki newAccountKey)
{
   // The invited user has one key: it is both the owner and the active key.
   this->newAccount(newAccount, AuthSig::KeySpec::of(newAccountKey),
                    AuthSig::KeySpec::of(newAccountKey));
}

void Invite::newAccount(AccountNumber newAccount, AuthSig::KeySpec owner, AuthSig::KeySpec active)
{
   redeem(newAccount, std::nullopt, std::move(owner), std::move(active));
}

void Invite::newNamed(std::string name, AuthSig::KeySpec owner, AuthSig::KeySpec active)
{
   auto id = AccountNumber{name};
   check(isAccountName(name) && id.isHashed(), "expected a hashed account name");
   redeem(id, std::move(name), std::move(owner), std::move(active));
}

void Invite::redeem(AccountNumber newAccount, optional<string> spelling,
                    AuthSig::KeySpec owner, AuthSig::KeySpec active)
{
   auto cid_opt = to<Credentials>().get_active();
   check(cid_opt.has_value(), noActiveCredential.data());
   uint32_t cid = cid_opt.value();

   auto inviteTable = Tables().open<InviteTable>();
   auto invite      = inviteTable.getIndex<2>().get(cid);
   check(invite.has_value(), inviteDNE.data());
   check(invite->numAccounts > 0, outOfNewAccounts.data());
   invite->numAccounts -= 1;
   inviteTable.put(*invite);

   auto credential_key = to<Credentials>().getFingerprint(cid);
   check(credential_key != keyFingerprint(owner.key) && credential_key != keyFingerprint(active.key),
         needUniquePubkey.data());
   // `auth-sig` refuses a name that exists: the account below is new, made here.
   // Its recovery partner is the account that made the invite: this service's
   // own record of it, and nothing whoever holds the invite's key sends could
   // name another (gofractally/psibase#2532).
   if (spelling)
      to<AuthSig::AuthSig>().newNamed(*spelling, owner, active, invite->inviter);
   else
      to<AuthSig::AuthSig>().newAccount(newAccount, owner, active, invite->inviter);
   // The new account's inviter, for the inviter's commission on the fees the
   // account pays: told to the account that bills, once, here, for a gift
   // invite and a plain one alike, and whether or not it has switched
   // billing on. The inviter is the account that made the invite, so it
   // exists (the billing service refuses itself as one). WHERE NOBODY BILLS
   // NOBODY IS TOLD: there are no fees, and so no commission on them; the
   // new account's inviter is on its own record all the same (`auth-sig`:
   // its recovery partner) and on the invite's.
   auto billing = Billing::now();
   if (billing.named())
      billing.service().set_inviter(newAccount, invite->inviter);

   auto giftTable = Tables().open<GiftTable>();
   auto gift      = giftTable.get(invite->id);
   if (gift.has_value() && gift->state == GiftState::open)
   {
      auto held = heldFor(invite->inviter, invite->id);
      // All of the fuel is the new account's fuel: nothing is measured against
      // a standard buffer and nothing goes back to the inviter. It is paid to
      // whoever bills NOW. Where nobody does and the invite holds fuel (it
      // was made while a service billed) the fuel is paid to nobody: it
      // stays with the invite, and returns to the inviter's deposit when the
      // invite is closed (`closeInvite`).
      if (billing.named())
         moveFunds(gift->token, held, billing.fuelOf(newAccount), gift->fuel, "");
      // The gift WAITS for the account (`{invite, account, pending}`): it has
      // not accepted the token, and nothing lands in a balance without its
      // owner's act. It accepts the token and takes it.
      if (gift->gift.value > 0)
         to<Tokens>().transfer(gift->token, held, TokensAddress::own(newAccount), gift->gift,
                               psibase::Memo{"Welcome gift from " + invite->inviter.str()},
                               std::vector<std::uint8_t>{}, Tokens::TransferFlags::wait, Tokens::Terms{});
      // The favor shown is recorded: both, in the inviter's favor. ONLY HERE,
      // and only for the account `auth-sig` has just made above: the inviter
      // is the invite's own record of who paid, the newcomer never an account
      // that existed.
      // BY THE RECORD: called where the invite's record holds a favor, and
      // not otherwise. It holds none (0) for a host's invite (`hostInvite`)
      // and for every invite made while the network kept no favors
      // (`makeGift`): nothing is sent to `favor` then, an account that may
      // hold no code. (A favor a person's invite records is never 0: the
      // invite gives something, and the number is that amount or more.)
      if (gift->favor > 0)
         Actor<Favor>{Invite::service, Favor::service}.invite_favor(newAccount, invite->inviter,
                                                                   gift->favor);
      gift->state   = GiftState::used;
      gift->account = newAccount;
      giftTable.put(*gift);
   }
   else if (billing.enabled())
   {
      auto token   = billingToken(billing);
      auto held    = heldFor(invite->inviter, invite->id);
      auto balance = to<Tokens>().getEscrow(token, held).amount;

      // If the amount needed to fill a standard buffer is less than the amount available
      // for the new account, only use what's needed - This leaves more resources available per
      // account for the rest.
      uint64_t per_account     = balance.value / (invite->numAccounts + 1);
      uint64_t std_buffer_cost = billing.service().std_buffer_cost().value;
      uint64_t amount          = std::min(per_account, std_buffer_cost);

      // The new account's fuel
      moveFunds(token, held, billing.fuelOf(newAccount), Quantity{amount}, "");

      if (invite->numAccounts == 0)
      {
         // What is left when the invite can create no more accounts goes back to
         // the inviter's deposit, which they withdraw from when they like.
         moveFunds(token, held, depositOf(invite->inviter), Quantity{balance.value - amount},
              "Excess invite resources returned");
      }
   }

   emit().history().updated(invite->id, newAccount, InviteEventType::accountRedeemed);
   // For the inviter, and nobody else (the query `consumed` of this service's
   // query service answers it to the inviter's own session): its invite was
   // used, and this is the account it made.
   emit().history().consumed(invite->id, invite->inviter, newAccount);
}

void Invite::accept(uint32_t inviteId)
{
   auto cid_opt = to<Credentials>().get_active();
   check(cid_opt.has_value(), noActiveCredential.data());
   uint32_t cid = cid_opt.value();

   auto inviteTable = Tables().open<InviteTable>();
   auto invite      = inviteTable.getIndex<2>().get(cid);
   check(invite.has_value(), inviteDNE.data());
   check(invite->id == inviteId, credentialMismatch.data());

   auto accepter = getSender();
   emit().history().updated(invite->id, accepter, InviteEventType::accepted);
   hookOnInvAccept(*invite, accepter);
}

namespace
{
   // Returns what the invite still holds to the inviter's deposit and deletes
   // it. A gift invite nobody used is marked `unusedState`.
   Quantity closeInvite(Invite& self, const InviteRecord& invite, uint8_t unusedState,
                        std::string_view event)
   {
      auto giftTable = self.open<GiftTable>(KvMode::readWrite);
      auto gift      = giftTable.get(invite.id);

      // THE TOKEN WHAT THE INVITE HOLDS IS IN. A gift invite's record says
      // it: the token the invite was made in, whoever bills now (0: it was
      // made where nobody billed, and holds nothing). A plain invite has no
      // record of it: what it holds is in the token resources are billed in
      // now, and where nobody bills now nothing is looked for.
      std::optional<std::uint32_t> token;
      if (gift.has_value())
      {
         if (gift->token != 0)
            token = gift->token;
      }
      else
         token = Billing::now().token();

      Quantity refund = 0;
      if (token)
      {
         // What the invite still holds goes back to the inviter's deposit
         auto held = heldFor(invite.inviter, invite.id);
         refund    = to<Tokens>().getEscrow(*token, held).amount;
         moveFunds(*token, held, depositOf(invite.inviter), refund,
                   "Unused invite resources returned");
      }

      if (gift.has_value() && gift->state == GiftState::open)
      {
         gift->state = unusedState;
         giftTable.put(*gift);
      }

      self.open<InviteTable>(KvMode::readWrite).remove(invite);
      to<Credentials>().consume(invite.cid);
      self.emit().history().updated(invite.id, getSender(), event);
      return refund;
   }
}  // namespace

Quantity Invite::delInvite(uint32_t inviteId)
{
   auto invite = Tables().open<InviteTable>().get(inviteId);
   check(invite.has_value(), inviteDNE.data());
   check(invite->inviter == getSender(), unauthDelete.data());
   return closeInvite(*this, *invite, GiftState::cancelled, InviteEventType::deleted);
}

Quantity Invite::reclaim(uint32_t inviteId)
{
   auto invite = Tables().open<InviteTable>().get(inviteId);
   check(invite.has_value(), inviteDNE.data());
   auto expires = to<Credentials>().get_expiry_date(invite->cid);
   check(expires.has_value() && *expires <= currentTime(), notExpired.data());
   return closeInvite(*this, *invite, GiftState::expired, InviteEventType::expired);
}

namespace
{
   // WHICH ACCOUNT AN INVITE MADE is told to the invite's maker and to this
   // service's own accounts (its query services, which answer it to the
   // inviter's session): to any other caller the record says what the
   // invite carried and what became of it, and names no account.
   GiftRecord toldTo(AccountNumber asker, GiftRecord gift)
   {
      if (asker != gift.inviter && asker.base() != Invite::service)
         gift.account = AccountNumber{};
      return gift;
   }
}  // namespace

optional<GiftRecord> Invite::getGift(uint32_t inviteId)
{
   auto gift = Tables(getReceiver(), KvMode::read).open<GiftTable>().get(inviteId);
   if (!gift)
      return std::nullopt;
   return toldTo(getSender(), std::move(*gift));
}

std::vector<GiftRecord> Invite::getGifts(AccountNumber inviter, optional<uint32_t> after, uint16_t limit)
{
   std::vector<GiftRecord> result;
   auto index = Tables(getReceiver(), KvMode::read).open<GiftTable>().getIndex<1>().subindex<uint32_t>(inviter);
   auto most  = std::min<std::size_t>(limit, 100);
   for (auto it = after ? index.upper_bound(*after) : index.begin();
        it != index.end() && result.size() < most; ++it)
      result.push_back(toldTo(getSender(), *it));
   return result;
}

Quantity Invite::getDeposit(AccountNumber inviter)
{
   // An inviter's deposit is theirs and this service's to read: only this
   // service's own accounts (its query services) are told.
   check(getSender().base() == Invite::service, "permission denied: a deposit is read by the invite service's own query service");
   auto token = Billing::now().token();
   if (!token)
      return 0;
   return to<Tokens>().getEscrow(*token, depositOf(inviter)).amount;
}

optional<InviteRecord> Invite::getInvite(uint32_t inviteId)
{
   return Tables(getReceiver(), KvMode::read).open<InviteTable>().get(inviteId);
}

psibase::TimePointSec Invite::getExpDate(uint32_t inviteId)
{
   auto cid    = getInvite(inviteId)->cid;
   auto expiry = to<Credentials>().get_expiry_date(cid);
   check(expiry.has_value(), inviteCorrupted.data());
   return *expiry;
}

PSIBASE_DISPATCH(UserService::InviteNs::Invite)
