#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include <psibase/Memo.hpp>
#include <psibase/psibase.hpp>

#include <services/user/tokenTypes.hpp>

// The token service of gofractally/psibase#2404, `tokens`, as C++ code calls
// it. The service is written in Rust (packages/user/Tokens/service); this is
// its declaration only, and Tokens-test fails if the two stop agreeing.
//
// Every amount of a token is at one address `{trustee, beneficiary, kind,
// tag}`, and one action, `transfer`, moves funds between addresses. An
// account's own balance is the address with the account as both parties, kind
// 0 and no tag (TokensAddress::own). Mint and burn are that transfer from the
// issuer's unissued address and to its retired address. The service knows no
// caller: a service that holds funds for others does so in escrows of kinds of
// its own, from Kind::firstFree up, on terms it offers (setOffer).
//
// Amounts are Quantity, a token's decimal places a Precision (at most 8) and a
// memo a psibase::Memo (at most 80 bytes). There is no token of the network's
// here: a service that takes payment names the token it takes in its own
// settings.

namespace UserService
{
   /// Where funds are. The trustee holds them for the beneficiary.
   struct TokensAddress
   {
      psibase::AccountNumber trustee;
      psibase::AccountNumber beneficiary;
      /// The escrow's type: one of Tokens::Kind, or from Kind::firstFree up
      /// whatever the trustee means by it.
      std::uint8_t kind = 0;
      /// Empty, or the 32 hex digits of a 16-byte tag.
      std::string tag;

      /// An account's own balance.
      static TokensAddress own(psibase::AccountNumber account)
      {
         return {account, account, 0, {}};
      }
      /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
      static TokensAddress held(psibase::AccountNumber trustee,
                                 psibase::AccountNumber beneficiary,
                                 std::uint8_t           kind)
      {
         return {trustee, beneficiary, kind, {}};
      }
   };
   PSIO_REFLECT(TokensAddress, trustee, beneficiary, kind, attr(tag, utf8))

   /// A token, as `getToken` returns it.
   struct TokensToken
   {
      std::uint32_t id         = 0;
      std::uint8_t  precision  = 0;
      std::uint8_t  flags      = 0;
      /// The groups of actions the token routes to its issuer's service now
      /// (Proxy bits), and those it may still come to route.
      std::uint8_t  proxies    = 0;
      std::uint8_t  may_proxy  = 0;
      /// The token's issuer: the account that created it, for good.
      psibase::AccountNumber issuer;
      /// Issued, retired (destroyed) and authorized.
      std::uint64_t issued     = 0;
      std::uint64_t retired    = 0;
      std::uint64_t max_issued = 0;
      /// The symbol the symbol service has put on the token; the account
      /// number 0 for none.
      psibase::AccountNumber symbol;
      /// 0, or the issuance is cancelled and this is the time (seconds) from
      /// which anyone may sweep what is left of it.
      std::uint32_t cancelled  = 0;
   };
   PSIO_REFLECT(TokensToken, id, precision, flags, proxies, may_proxy, issuer, issued, retired, max_issued, symbol, cancelled)

   /// What is at an address, as `getEscrow` answers it: the row.
   struct TokensEscrow
   {
      Quantity     amount;
      /// The row's terms and its orders.
      std::uint8_t terms  = 0;
      std::uint8_t orders = 0;
      /// Whether a row is stored at the address at all.
      bool         exists = false;
   };
   PSIO_REFLECT(TokensEscrow, amount, terms, orders, exists)

   /// A token's name, as `getName` answers it: its issuer, and the group and
   /// the name the issuer gave it. Shown as `issuer.group.name`, or
   /// `issuer.name` where the group is empty.
   struct TokensName
   {
      psibase::AccountNumber issuer;
      std::string            group;
      std::string            name;
   };
   PSIO_REFLECT(TokensName, issuer, attr(group, utf8), attr(name, utf8))

   /// A token's public totals, as `getStats` answers them: transfers (the
   /// funds became another account's) and their volume, custody moves (the
   /// same account's, into or out of another's keeping) and theirs, the
   /// accounts holding some in their own balance, and the day (days since
   /// 1970) of the last movement counted. Volumes are in the token's
   /// smallest unit, each as the two halves of a 128-bit number.
   struct TokensStats
   {
      std::uint64_t transfers = 0;
      std::uint64_t volume_hi = 0;
      std::uint64_t volume_lo = 0;
      std::uint64_t moves     = 0;
      std::uint64_t moved_hi  = 0;
      std::uint64_t moved_lo  = 0;
      std::uint32_t holders   = 0;
      std::uint16_t day       = 0;
   };
   PSIO_REFLECT(TokensStats, transfers, volume_hi, volume_lo, moves, moved_hi, moved_lo, holders, day)

   /// The key of an offer, as `sweep` takes it.
   struct TokensOfferKey
   {
      psibase::AccountNumber trustee;
      std::uint8_t           kind = 0;
   };
   PSIO_REFLECT(TokensOfferKey, trustee, kind)

   class Tokens : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("tokens");

      /// An address's kind (TokensAddress::kind). Below firstFree are only
      /// the kinds the token rule itself needs.
      struct Kind
      {
         static constexpr std::uint8_t none = 0;
         /// The temporary escrow of a transfer that waits.
         static constexpr std::uint8_t pending = 1;
         /// `{issuer, issuer, unissued}`: what may still be issued.
         static constexpr std::uint8_t unissued = 2;
         /// `{issuer, issuer, retired}`: what was destroyed.
         static constexpr std::uint8_t retired = 3;
         /// From here up a trustee gives the kinds its own meaning.
         static constexpr std::uint8_t firstFree = 16;
      };

      /// The terms of an escrow (setOffer, setOrder).
      struct Terms
      {
         static constexpr std::uint8_t trusteeWithdraws     = 0x01;
         static constexpr std::uint8_t beneficiaryWithdraws = 0x02;
         /// Somebody other than the trustee and the beneficiary may deposit.
         static constexpr std::uint8_t anyoneDeposits = 0x04;
         static constexpr std::uint8_t keepZero       = 0x20;
         /// Funds leave it only as the whole amount.
         static constexpr std::uint8_t allOrNothing = 0x40;
      };

      /// A transfer's flags.
      struct Flag
      {
         /// A merkle event for this transfer.
         static constexpr std::uint8_t prove = 0x01;
         /// Wait for the receiver's acknowledgement.
         static constexpr std::uint8_t wait = 0x02;
      };

      /// A token's settings (`TokensToken::flags`), as bits; `setTokenConf`
      /// takes the bit's number.
      struct TokenFlag
      {
         static constexpr std::uint8_t unrecallable    = 1 << 0;
         static constexpr std::uint8_t unfreezable     = 1 << 1;
         /// The issuer gave up cancelling the issuance.
         static constexpr std::uint8_t uncancellable   = 1 << 2;
         /// The issuer may read every balance and transfer of the token:
         /// given when the token is created (`createWith`) or never.
         static constexpr std::uint8_t issuerSeesAll   = 1 << 4;
      };

      /// Issuer overrides: the groups of actions a token routes to its
      /// issuer's service (`TokensToken::proxies`, `may_proxy`).
      struct Proxy
      {
         /// `transfer` and `burn`.
         static constexpr std::uint8_t transfer = 0x01;
         /// `accept`: the issuer approves its holders. A token without this
         /// bit in `may_proxy` is open to all.
         static constexpr std::uint8_t accept   = 0x02;
         /// `setOrder` and `setOffer`.
         static constexpr std::uint8_t setUp    = 0x04;
         /// `getBalance` and `getEscrow`.
         static constexpr std::uint8_t read     = 0x08;
      };

      /// What a token's issuer has recorded for an account (`setHolder`).
      struct Holder
      {
         static constexpr std::uint8_t none     = 0;
         static constexpr std::uint8_t approved = 1;
         static constexpr std::uint8_t rejected = 2;
      };

      /// What happens to strangers' deposits of a token into an account's
      /// balance.
      struct State
      {
         static constexpr std::uint8_t ask    = 0;
         static constexpr std::uint8_t accept = 1;
         static constexpr std::uint8_t reject = 2;
      };

      void init();

      /// Creates a token and gives its number. The sender is its issuer,
      /// for good. The token starts with no setting.
      std::uint32_t create(Precision precision, Quantity max_issued);
      /// `create`, with the settings the token starts with (TokenFlag bits;
      /// `issuerSeesAll` is given here or never) and the groups of actions
      /// its issuer may come to proxy (Proxy bits; given here or never). A
      /// token that may be proxied keeps the issuer's rights to take, to
      /// freeze and to cancel, and lets its issuer see all.
      std::uint32_t createWith(Precision    precision,
                               Quantity     max_issued,
                               std::uint8_t settings,
                               std::uint8_t may_proxy);
      /// `createWith` and `setName` as one action: a token that has its
      /// issuer's name of it from the start.
      std::uint32_t createNamed(Precision    precision,
                                Quantity     max_issued,
                                std::uint8_t settings,
                                std::uint8_t may_proxy,
                                std::string  group,
                                std::string  name);
      /// The same as `transfer` from `{sender, sender, unissued}` to the
      /// sender's own balance: only the token's issuer can.
      void mint(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// The same as `transfer` from the sender's own balance to `{issuer,
      /// issuer, retired}`, which nothing leaves.
      void burn(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// Moves `amount` of a token from one address to another: the one rule
      /// by which funds move. `flags` are Flag bits. `terms`: the terms the
      /// sender expects of the escrow it pays into, 0 for nothing stated;
      /// stated, the transfer is refused where `to` is an escrow in somebody
      /// else's namespace whose terms are not exactly these. Proxied where
      /// the token routes transfers to its issuer's service.
      void transfer(std::uint32_t             token_id,
                    TokensAddress            from,
                    TokensAddress            to,
                    Quantity                  amount,
                    psibase::Memo             memo,
                    std::vector<std::uint8_t> data,
                    std::uint8_t              flags,
                    std::uint8_t              terms);
      /// The base actions: the built-in rule, never proxied, for the token's
      /// issuer only (sender == issuer is the whole authentication) and only
      /// while the token proxies the action's group.
      void baseTransfer(std::uint32_t             token_id,
                        TokensAddress            from,
                        TokensAddress            to,
                        Quantity                  amount,
                        psibase::Memo             memo,
                        std::vector<std::uint8_t> data,
                        std::uint8_t              flags,
                        std::uint8_t              terms);
      void baseSetOrder(std::uint32_t               token_id,
                        TokensAddress              address,
                        bool                        on,
                        std::optional<std::uint8_t> terms);
      void baseSetOffer(std::uint32_t token_id, std::uint8_t kind, std::optional<std::uint8_t> terms);
      TokensEscrow baseGetEscrow(std::uint32_t token_id, TokensAddress address);
      /// The issuer's own account of a movement of a token whose transfers
      /// its service runs: emitted as this service's transfer event with
      /// flag 128. Changes nothing stored; never a merkle event.
      void issuerEvent(std::uint32_t             token_id,
                       TokensAddress            from,
                       TokensAddress            to,
                       Quantity                  amount,
                       psibase::Memo             memo,
                       std::vector<std::uint8_t> data);
      /// What the token proxies (Proxy bits), within what it may proxy.
      void setProxies(std::uint32_t token_id, std::uint8_t proxies);
      /// The issuer gives up, for good, the right to proxy these groups.
      void giveUpProxy(std::uint32_t token_id, std::uint8_t bits);
      /// Cancels the issuance, for good: every action of the token is refused
      /// from now on, and what is stored of it is swept, by the issuer at
      /// once and by anyone after `days` (0 to 30).
      void cancel(std::uint32_t token_id, std::uint8_t days);
      /// Removes what is stored of a cancelled token: at most 32 things.
      void sweep(std::uint32_t                       token_id,
                 std::vector<TokensAddress>         rows,
                 std::vector<TokensOfferKey>        offers,
                 std::vector<psibase::AccountNumber> holders,
                 bool                                record);
      /// Sets or clears the sender's own standing order for merkle events on
      /// an address it is a party of; where the address has no row, its
      /// trustee's call opens it, empty, with `terms`.
      void setOrder(std::uint32_t               token_id,
                    TokensAddress              address,
                    bool                        on,
                    std::optional<std::uint8_t> terms);
      /// The token's issuer freezes or unfreezes an address.
      void freeze(std::uint32_t token_id, TokensAddress address, bool frozen);
      /// Accepting a token: the sender agrees to the terms of the token's
      /// issuer and may hold the token from now on (its own balance, which
      /// this opens, and what it holds for others). Fails where the issuer
      /// rejected the sender in advance, or proxies `accept` and its service
      /// (`onAccept(token_id, account)` on the issuer's account) refuses.
      void accept(std::uint32_t token_id);
      /// The token's issuer records, in advance of an account's accepting the
      /// token, that it is approved or rejected, or takes the record away:
      /// one of Holder.
      void setHolder(std::uint32_t token_id, psibase::AccountNumber account, std::uint8_t holder);
      /// What happens to strangers' deposits of this token into the sender's
      /// balance from now on: one of State. For an account that has accepted
      /// the token.
      void setState(std::uint32_t token_id, std::uint8_t state);
      /// The terms the sender, as trustee, offers for escrows of `kind`;
      /// nothing withdraws the offer.
      void setOffer(std::uint32_t token_id, std::uint8_t kind, std::optional<std::uint8_t> terms);
      void setTokenConf(std::uint32_t token_id, std::uint8_t index, bool enabled);
      /// The token's icon: the hash of a file kept by `sites`.
      void setIcon(std::uint32_t token_id, psibase::Checksum256 hash, std::uint8_t kind);
      void removeIcon(std::uint32_t token_id);
      /// Only the symbol service: the symbol that is on a token now.
      void setSymbol(std::uint32_t token_id, std::optional<psibase::AccountNumber> symbol);
      /// The issuer names its token, once: `name` 1 to 6 of A-Z and 0-9, a
      /// letter first; `group` empty or 1 to 12 of a-z and 0-9, a letter
      /// first. Unique for the issuer.
      void setName(std::uint32_t token_id, std::string group, std::string name);
      std::optional<TokensName>    getName(std::uint32_t token_id);
      std::optional<std::uint32_t> getNamed(psibase::AccountNumber issuer, std::string group, std::string name);

      /// A token's public totals (gofractally/psibase#2470).
      std::optional<TokensStats> getStats(std::uint32_t token_id);
      std::optional<TokensToken> getToken(std::uint32_t token_id);
      /// What `account` can spend itself; answered to the account, and to the
      /// issuer of a token created with `issuerSeesAll`, and to nobody else.
      Quantity                    getBalance(std::uint32_t token_id, psibase::AccountNumber account);
      /// What is at an address; answered to its trustee and its beneficiary,
      /// and to the issuer of a token created with `issuerSeesAll`.
      TokensEscrow getEscrow(std::uint32_t token_id, TokensAddress address);
      /// `getEscrow` asked for `asker`: only this service's query service.
      TokensEscrow readAs(std::uint32_t token_id, psibase::AccountNumber asker, TokensAddress address);
      std::optional<std::uint8_t> getOffer(std::uint32_t          token_id,
                                           psibase::AccountNumber account,
                                           std::uint8_t           kind);

      // clang-format off
      struct Events
      {
         using Account = psibase::AccountNumber;
         struct History
         {
            void transferred(std::uint32_t token_id,
                             Account a, Account b, Account c, Account d,
                             std::uint8_t from_kind, std::uint8_t to_kind,
                             std::string from_tag, std::string to_tag,
                             std::uint64_t amount, std::uint8_t flags,
                             std::string memo, std::vector<std::uint8_t> data,
                             Account by) {}
            void tokenLog(std::uint32_t token_id, std::uint8_t kind,
                          std::uint64_t value, Account account) {}
            void accepted(std::uint32_t token_id, Account account) {}
            /// A token's totals at the close of a day on which it moved
            /// (cumulative; the volumes as digits).
            void dayclosed(std::uint32_t token_id, std::uint32_t day,
                           std::uint64_t transfers, std::string volume,
                           std::uint64_t moves, std::string moved,
                           std::uint32_t holders,
                           std::uint64_t issued, std::uint64_t retired) {}
         };
         struct Merkle
         {
            void proven(std::uint32_t token_id,
                        Account a, Account b, Account c, Account d,
                        std::uint8_t from_kind, std::uint8_t to_kind,
                        std::string from_tag, std::string to_tag,
                        std::uint64_t amount,
                        std::string memo, std::vector<std::uint8_t> data) {}
         };
      };
      // clang-format on
   };

   // clang-format off
   PSIO_REFLECT(Tokens,
      method(init),
      method(create, precision, max_issued),
      method(createWith, precision, max_issued, settings, may_proxy),
      method(createNamed, precision, max_issued, settings, may_proxy, attr(group, utf8), attr(name, utf8)),
      method(mint, token_id, amount, memo),
      method(burn, token_id, amount, memo),
      method(transfer, token_id, from, to, amount, memo, data, flags, terms),
      method(baseTransfer, token_id, from, to, amount, memo, data, flags, terms),
      method(baseSetOrder, token_id, address, on, terms),
      method(baseSetOffer, token_id, kind, terms),
      method(baseGetEscrow, token_id, address),
      method(issuerEvent, token_id, from, to, amount, memo, data),
      method(setProxies, token_id, proxies),
      method(giveUpProxy, token_id, bits),
      method(cancel, token_id, days),
      method(sweep, token_id, rows, offers, holders, record),
      method(setOrder, token_id, address, on, terms),
      method(freeze, token_id, address, frozen),
      method(accept, token_id),
      method(setHolder, token_id, account, holder),
      method(setState, token_id, state),
      method(setOffer, token_id, kind, terms),
      method(setTokenConf, token_id, index, enabled),
      method(setIcon, token_id, hash, kind),
      method(removeIcon, token_id),
      method(setSymbol, token_id, symbol),
      method(setName, token_id, attr(group, utf8), attr(name, utf8)),
      method(getName, token_id),
      method(getNamed, issuer, attr(group, utf8), attr(name, utf8)),
      method(getStats, token_id),
      method(getToken, token_id),
      method(getBalance, token_id, account),
      method(getEscrow, token_id, address),
      method(readAs, token_id, asker, address),
      method(getOffer, token_id, account, kind),
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(Tokens,
      method(transferred, token_id, a, b, c, d, from_kind, to_kind, attr(from_tag, utf8), attr(to_tag, utf8), amount, flags, attr(memo, utf8), data, by),
      method(tokenLog, token_id, kind, value, account),
      method(accepted, token_id, account),
      method(dayclosed, token_id, day, transfers, attr(volume, utf8), moves, attr(moved, utf8), holders, issued, retired),
   );
   PSIBASE_REFLECT_MERKLE_EVENTS(Tokens,
      method(proven, token_id, a, b, c, d, from_kind, to_kind, attr(from_tag, utf8), attr(to_tag, utf8), amount, attr(memo, utf8), data),
   );
   // clang-format on

}  // namespace UserService
