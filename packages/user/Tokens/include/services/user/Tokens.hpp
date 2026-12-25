#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include <psibase/Memo.hpp>
#include <psibase/TokenNumbers.hpp>
#include <psibase/psibase.hpp>
#include <psibase/siteFiles.hpp>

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
// its own, from TokensKind::firstFree up, on terms it offers (setOffer).
//
// Amounts are Quantity, a token's decimal places a Precision (at most 8) and a
// memo a psibase::Memo (at most 80 bytes). There is no token of the network's
// here: a service that takes payment names the token it takes in its own
// settings.

namespace UserService
{
   /// The tag of an address: one 64-bit number, 0 for none
   /// (`psibase::Tag`, <psibase/TokenNumbers.hpp>; in JSON its decimal
   /// digits in a string).
   using TokensTag = psibase::Tag;

   /// A transfer's number (and every other log entry's): one value of the
   /// chain's sequence, given to the transfer by the token service
   /// (`psibase::Seq`, <psibase/TokenNumbers.hpp>; in JSON its decimal
   /// digits in a string). Its high 32 bits are the time of its block in
   /// whole seconds; 0 is no number. A transfer that waits is kept at the
   /// address whose tag is its number.
   using TokensSeq = psibase::Seq;

   // THE NAMED ONE-BYTE TYPES of the token service, as
   // `psibase::services::tokens::{Kind, TransferFlags, Terms, Orders,
   // TokenSettings, Proxies}` are in Rust. Each is its one byte wherever it
   // is serialized (`transparent()`), and its number in JSON. `Tokens::Kind`,
   // `Tokens::Terms`, ... are the same types under the Rust names.

   /// An address's type (TokensAddress::kind). Below `firstFree` are only
   /// the kinds the token rule itself needs; from there up a trustee gives
   /// the kinds its own meaning.
   struct TokensKind
   {
      std::uint8_t value = 0;

      constexpr TokensKind() = default;
      constexpr explicit TokensKind(std::uint8_t value) : value(value) {}

      /// No type: an own balance, or an escrow with no type.
      static const TokensKind none;
      /// The temporary escrow of a transfer that waits for its receiver.
      static const TokensKind waiting;
      /// `{issuer, issuer, unissued}`: what may still be issued.
      static const TokensKind unissued;
      /// `{issuer, issuer, retired}`: what was destroyed.
      static const TokensKind retired;
      /// The first kind a trustee may give a meaning of its own (16).
      static const TokensKind firstFree;

      /// The `n`th kind of a trustee's own: `firstFree + n` (`n` at most 239).
      static constexpr TokensKind own(std::uint8_t n)
      {
         return TokensKind{static_cast<std::uint8_t>(16 + n)};
      }

      friend constexpr auto operator<=>(const TokensKind&, const TokensKind&) = default;
      PSIO_REFLECT(TokensKind, transparent(), value)
   };
   inline constexpr TokensKind TokensKind::none{0};
   inline constexpr TokensKind TokensKind::waiting{1};
   inline constexpr TokensKind TokensKind::unissued{2};
   inline constexpr TokensKind TokensKind::retired{3};
   inline constexpr TokensKind TokensKind::firstFree{16};

// What every named byte of bits has: the bits together (`|`), the bits in
// common (`&`), and whether all of `bits` are on (`has`).
#define TOKENS_NAMED_BITS(TYPE)                                                    \
   std::uint8_t value = 0;                                                         \
   constexpr TYPE() = default;                                                     \
   constexpr explicit TYPE(std::uint8_t value) : value(value) {}                   \
   constexpr bool has(TYPE bits) const { return (value & bits.value) == bits.value; } \
   constexpr bool empty() const { return value == 0; }                             \
   friend constexpr TYPE operator|(TYPE a, TYPE b)                                 \
   {                                                                               \
      return TYPE{static_cast<std::uint8_t>(a.value | b.value)};                   \
   }                                                                               \
   friend constexpr TYPE operator&(TYPE a, TYPE b)                                 \
   {                                                                               \
      return TYPE{static_cast<std::uint8_t>(a.value & b.value)};                   \
   }                                                                               \
   friend constexpr bool operator==(const TYPE&, const TYPE&) = default;           \
   PSIO_REFLECT(TYPE, transparent(), value)

   /// A transfer's flags (`transfer`, `baseTransfer`).
   struct TokensTransferFlags
   {
      TOKENS_NAMED_BITS(TokensTransferFlags)
      /// A merkle event for this transfer.
      static const TokensTransferFlags prove;
      /// Wait for the receiver's acknowledgement.
      static const TokensTransferFlags wait;
      /// On a transfer EVENT only: the issuer's own account of a movement
      /// (`issuerEvent`). Never taken from a caller.
      static const TokensTransferFlags byIssuer;
   };
   inline constexpr TokensTransferFlags TokensTransferFlags::prove{0x01};
   inline constexpr TokensTransferFlags TokensTransferFlags::wait{0x02};
   inline constexpr TokensTransferFlags TokensTransferFlags::byIssuer{0x80};

   /// The terms of a row (`TokensEscrow::terms`; `setOffer`, `setOrder`, the
   /// `terms` of `transfer`): what an address is, fixed when it opens.
   struct TokensTerms
   {
      TOKENS_NAMED_BITS(TokensTerms)
      static const TokensTerms trusteeWithdraws;
      static const TokensTerms beneficiaryWithdraws;
      /// Somebody other than the trustee and the beneficiary may deposit.
      static const TokensTerms anyoneDeposits;
      /// The trustee links this row's transfers by counterparty: each is
      /// put on the chain of (the row's trustee, each other account of
      /// the transfer), read newest first by `transfersIn`.
      static const TokensTerms links;
      /// An account's own balance only: deposits by others are refused.
      static const TokensTerms refuses;
      /// The escrow stays when it is empty.
      static const TokensTerms keepZero;
      /// Funds leave it only as the whole amount.
      static const TokensTerms allOrNothing;
   };
   inline constexpr TokensTerms TokensTerms::trusteeWithdraws{0x01};
   inline constexpr TokensTerms TokensTerms::beneficiaryWithdraws{0x02};
   inline constexpr TokensTerms TokensTerms::anyoneDeposits{0x04};
   inline constexpr TokensTerms TokensTerms::links{0x08};
   inline constexpr TokensTerms TokensTerms::refuses{0x10};
   inline constexpr TokensTerms TokensTerms::keepZero{0x20};
   inline constexpr TokensTerms TokensTerms::allOrNothing{0x40};

   /// The orders of a row (`TokensEscrow::orders`): the bits that change
   /// during its life.
   struct TokensOrders
   {
      TOKENS_NAMED_BITS(TokensOrders)
      /// The trustee's standing order: every transfer out is proven.
      static const TokensOrders trusteeProves;
      /// The beneficiary's, likewise.
      static const TokensOrders beneficiaryProves;
      /// Frozen by the token's issuer.
      static const TokensOrders frozen;
   };
   inline constexpr TokensOrders TokensOrders::trusteeProves{0x01};
   inline constexpr TokensOrders TokensOrders::beneficiaryProves{0x02};
   inline constexpr TokensOrders TokensOrders::frozen{0x04};

   /// A token's settings (`TokensToken::flags`; `createWith`,
   /// `setTokenConf`), as bits.
   struct TokensTokenSettings
   {
      TOKENS_NAMED_BITS(TokensTokenSettings)
      /// The issuer gave up taking funds by its right.
      static const TokensTokenSettings unrecallable;
      /// The issuer gave up freezing.
      static const TokensTokenSettings unfreezable;
      /// The issuer gave up cancelling the issuance.
      static const TokensTokenSettings uncancellable;
      /// The issuer keeps a list of every transfer of the token, from the
      /// moment this is on: turned on and off with `setHistory`, only on
      /// a token whose issuer sees all. `setTokenConf` refuses it.
      static const TokensTokenSettings keepsHistory;
      /// The issuer may read every balance and transfer of the token:
      /// given when the token is created (`createWith`) or never.
      static const TokensTokenSettings issuerSeesAll;
   };
   inline constexpr TokensTokenSettings TokensTokenSettings::unrecallable{1 << 0};
   inline constexpr TokensTokenSettings TokensTokenSettings::unfreezable{1 << 1};
   inline constexpr TokensTokenSettings TokensTokenSettings::uncancellable{1 << 2};
   inline constexpr TokensTokenSettings TokensTokenSettings::keepsHistory{1 << 3};
   inline constexpr TokensTokenSettings TokensTokenSettings::issuerSeesAll{1 << 4};

   /// Issuer overrides: the groups of actions a token routes to its
   /// issuer's service (`TokensToken::proxies`, `may_proxy`).
   struct TokensProxies
   {
      TOKENS_NAMED_BITS(TokensProxies)
      /// `transfer` and `burn`.
      static const TokensProxies transfer;
      /// `accept`: the issuer approves its holders. A token without this
      /// bit in `may_proxy` is open to all.
      static const TokensProxies accept;
      /// `setOrder` and `setOffer`.
      static const TokensProxies setUp;
      /// `getBalance` and `getEscrow`.
      static const TokensProxies read;
   };
   inline constexpr TokensProxies TokensProxies::transfer{0x01};
   inline constexpr TokensProxies TokensProxies::accept{0x02};
   inline constexpr TokensProxies TokensProxies::setUp{0x04};
   inline constexpr TokensProxies TokensProxies::read{0x08};

#undef TOKENS_NAMED_BITS

   /// Where funds are. The trustee holds them for the beneficiary.
   ///
   /// FIXED AND FINAL: two accounts, one byte and one 64-bit number, 25
   /// bytes packed (trustee 8, beneficiary 8, kind 1, tag 8), and no member
   /// is ever added (`definitionWillNotChange()`).
   struct TokensAddress
   {
      psibase::AccountNumber trustee;
      psibase::AccountNumber beneficiary;
      /// The address's type: one of the four the token service owns, or
      /// from TokensKind::firstFree up whatever the trustee means by it.
      TokensKind kind;
      /// Tells apart several addresses of one trustee, beneficiary and
      /// kind: 0 for none, else the trustee's own number.
      TokensTag tag;

      /// An account's own balance.
      static TokensAddress own(psibase::AccountNumber account)
      {
         return {account, account, TokensKind::none, TokensTag{}};
      }
      /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
      static TokensAddress held(psibase::AccountNumber trustee,
                                psibase::AccountNumber beneficiary,
                                TokensKind             kind)
      {
         return {trustee, beneficiary, kind, TokensTag{}};
      }
      /// What `trustee` holds for `beneficiary` under `kind` and `tag`.
      static TokensAddress tagged(psibase::AccountNumber trustee,
                                  psibase::AccountNumber beneficiary,
                                  TokensKind             kind,
                                  TokensTag              tag)
      {
         return {trustee, beneficiary, kind, tag};
      }

      friend bool operator==(const TokensAddress&, const TokensAddress&) = default;
   };
   PSIO_REFLECT(TokensAddress, definitionWillNotChange(), trustee, beneficiary, kind, tag)

   /// A token, as `getToken` returns it.
   struct TokensToken
   {
      std::uint32_t id         = 0;
      std::uint8_t  precision  = 0;
      /// The token's settings.
      TokensTokenSettings flags;
      /// The groups of actions the token routes to its issuer's service
      /// now, and those it may still come to route.
      TokensProxies proxies;
      TokensProxies may_proxy;
      /// The token's issuer: the account that created it, for good.
      psibase::AccountNumber issuer;
      /// Issued, retired (destroyed) and authorized.
      std::uint64_t issued     = 0;
      std::uint64_t retired    = 0;
      std::uint64_t max_issued = 0;
      /// 0, or the issuance is cancelled and this is the time (seconds) from
      /// which anyone may sweep what is left of it.
      std::uint32_t cancelled  = 0;
   };
   PSIO_REFLECT(TokensToken, id, precision, flags, proxies, may_proxy, issuer, issued, retired, max_issued, cancelled)

   /// What is at an address, as `getEscrow` answers it: the row.
   struct TokensEscrow
   {
      Quantity     amount;
      /// The row's terms and its orders.
      TokensTerms  terms;
      TokensOrders orders;
      /// Whether a row is stored at the address at all.
      bool         exists = false;
   };
   PSIO_REFLECT(TokensEscrow, amount, terms, orders, exists)

   /// A token's name, as `getName` answers it: its issuer, and the name the
   /// issuer gave it. How it is shown: `tokenLabel` (tokenTypes.hpp). Fixed
   /// and final: 16 bytes packed.
   struct TokensName
   {
      psibase::AccountNumber issuer;
      TokenName              name;
   };
   PSIO_REFLECT(TokensName, definitionWillNotChange(), issuer, name)

   /// The key of an offer, as `sweep` takes it. Fixed and final: 9 bytes
   /// packed.
   struct TokensOfferKey
   {
      psibase::AccountNumber trustee;
      TokensKind             kind;
   };
   PSIO_REFLECT(TokensOfferKey, definitionWillNotChange(), trustee, kind)

   class Tokens : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("tokens");

      /// The named bytes, under the names the service gives them.
      using Kind          = TokensKind;
      using Tag           = TokensTag;
      using Seq           = TokensSeq;
      using TransferFlags = TokensTransferFlags;
      using Terms         = TokensTerms;
      using Orders        = TokensOrders;
      using TokenSettings = TokensTokenSettings;
      using Proxies       = TokensProxies;

      /// What a token's issuer has recorded for an account, as the stored
      /// row and the query `holder` say it: nothing (`forgetHolder`, or
      /// never recorded), approved (`allowHolder`), rejected (`denyHolder`).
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
      /// `create`, with the settings the token starts with
      /// (`issuerSeesAll` is given here or never) and the groups of actions
      /// its issuer may come to proxy (given here or never). A
      /// token that may be proxied keeps the issuer's rights to take, to
      /// freeze and to cancel, and lets its issuer see all.
      std::uint32_t createWith(Precision     precision,
                               Quantity      max_issued,
                               TokenSettings settings,
                               Proxies       may_proxy);
      /// `createWith` and `setName` as one action: a token that has its
      /// issuer's name of it from the start.
      std::uint32_t createNamed(Precision     precision,
                                Quantity      max_issued,
                                TokenSettings settings,
                                Proxies       may_proxy,
                                TokenName     name);
      /// The same as `transfer` from `{sender, sender, unissued}` to the
      /// sender's own balance: only the token's issuer can. Answers the
      /// transfer's number, as `transfer` does.
      Seq mint(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// The same as `transfer` from the sender's own balance to `{issuer,
      /// issuer, retired}`, which nothing leaves. Answers the transfer's
      /// number, as `transfer` does.
      Seq burn(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// Moves `amount` of a token from one address to another: the one rule
      /// by which funds move. `flags`: `prove`, `wait`. `terms`: the terms the
      /// sender expects of the escrow it pays into, none for nothing stated;
      /// stated, the transfer is refused where `to` is an escrow in somebody
      /// else's namespace whose terms are not exactly these. Proxied where
      /// the token routes transfers to its issuer's service.
      ///
      /// Answers THE TRANSFER'S NUMBER (`Seq`): the key of its entry in the
      /// history log, which the transaction pays for; no number (0) where
      /// the issuer's service did the transfer itself.
      Seq transfer(std::uint32_t             token_id,
                   TokensAddress             from,
                   TokensAddress             to,
                   Quantity                  amount,
                   psibase::Memo             memo,
                   std::vector<std::uint8_t> data,
                   TransferFlags             flags,
                   Terms                     terms);
      /// The base actions: the built-in rule, never proxied, for the token's
      /// issuer only (sender == issuer is the whole authentication) and only
      /// while the token proxies the action's group.
      Seq  baseTransfer(std::uint32_t             token_id,
                        TokensAddress             from,
                        TokensAddress             to,
                        Quantity                  amount,
                        psibase::Memo             memo,
                        std::vector<std::uint8_t> data,
                        TransferFlags             flags,
                        Terms                     terms);
      void baseSetOrder(std::uint32_t        token_id,
                        TokensAddress        address,
                        bool                 on,
                        std::optional<Terms> terms);
      void baseSetOffer(std::uint32_t token_id, Kind kind, std::optional<Terms> terms);
      TokensEscrow baseGetEscrow(std::uint32_t token_id, TokensAddress address);
      /// The issuer's own account of a movement of a token whose transfers
      /// its service runs: emitted as this service's transfer event with
      /// flag 128, and kept as an entry of the history log under the
      /// number it answers. Changes no balance; never a merkle event.
      Seq issuerEvent(std::uint32_t             token_id,
                      TokensAddress             from,
                      TokensAddress             to,
                      Quantity                  amount,
                      psibase::Memo             memo,
                      std::vector<std::uint8_t> data);
      /// What the token proxies, within what it may proxy.
      void setProxies(std::uint32_t token_id, Proxies proxies);
      /// The issuer gives up, for good, the right to proxy these groups.
      void giveUpProxy(std::uint32_t token_id, Proxies bits);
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
      void setOrder(std::uint32_t        token_id,
                    TokensAddress        address,
                    bool                 on,
                    std::optional<Terms> terms);
      /// The token's issuer freezes or unfreezes an address.
      void freeze(std::uint32_t token_id, TokensAddress address, bool frozen);
      /// Accepting a token: the sender agrees to the terms of the token's
      /// issuer and may hold the token from now on (its own balance, which
      /// this opens, and what it holds for others). Fails where the issuer
      /// rejected the sender in advance, or proxies `accept` and its service
      /// (`onAccept(token_id, account)` on the issuer's account) refuses.
      void accept(std::uint32_t token_id);
      /// The token's issuer approves `account` in advance of its accepting
      /// the token: its `accept` then succeeds without the issuer's service
      /// being asked. Refused once the token is open to all.
      void allowHolder(std::uint32_t token_id, psibase::AccountNumber account);
      /// The token's issuer rejects `account` in advance of its accepting
      /// the token: its `accept` then fails. Refused once the token is open
      /// to all.
      void denyHolder(std::uint32_t token_id, psibase::AccountNumber account);
      /// The token's issuer takes away what it recorded for `account`.
      void forgetHolder(std::uint32_t token_id, psibase::AccountNumber account);
      /// What happens to strangers' deposits of this token into the sender's
      /// balance from now on: one of State. For an account that has accepted
      /// the token.
      void setState(std::uint32_t token_id, std::uint8_t state);
      /// The terms the sender, as trustee, offers for escrows of `kind`;
      /// nothing withdraws the offer.
      void setOffer(std::uint32_t token_id, Kind kind, std::optional<Terms> terms);
      /// Turns settings of a token on, for good: `setting` is the bits to
      /// turn on, any of `unrecallable`, `unfreezable`, `uncancellable`.
      /// `issuerSeesAll` is fixed when the token is created and refused
      /// here. Issuer only.
      void setTokenConf(std::uint32_t token_id, TokenSettings setting);
      /// Turns the issuer's list of every transfer of its token on or off
      /// (`keepsHistory`). Issuer only, and only for a token created with
      /// `issuerSeesAll`. Entries are listed from the moment it is on.
      void setHistory(std::uint32_t token_id, bool on);
      /// Removes up to `n` (at most 64) entries of the history log that
      /// are older than 18 months, oldest first; answers how many went.
      /// Anyone may call it; the caller's transaction is credited the
      /// bytes freed.
      std::uint32_t cleanLog(std::uint32_t n);
      /// Sets the token's icon: `handle` is the 36 bytes of the content id
      /// of an image file in the content store (the Files app, `ipfs`). The
      /// file must be in the store and at most 32,768 bytes: the service
      /// asks the store for its size. A page asks for the image through
      /// its own host, at `/proxy/ipfs/ipfs/<the handle as text>`. Issuer
      /// only.
      void setIcon(std::uint32_t token_id, psibase::site_files::Handle handle);
      /// Takes the token's icon away. Issuer only.
      void removeIcon(std::uint32_t token_id);
      /// What the token is, in its issuer's words: three short texts a
      /// wallet shows beside the token's unique name. `display_name` is at
      /// most 32 bytes, `description` at most 60 characters (240 bytes),
      /// `rim` (the words on its coin's rim) at most 16 bytes; each is one
      /// line (no control character, no line separator). The three are
      /// given together; an empty one is none. None is unique and none
      /// is the token's identity. Issuer only.
      void describe(std::uint32_t token_id,
                    std::string   display_name,
                    std::string   description,
                    std::string   rim);
      /// Sets the sender's mark: `handle` is the 36 bytes of the content id
      /// of an image file in the content store, under `setIcon`'s rule (in
      /// the store, at most 32,768 bytes). A wallet shows it as the back of
      /// the coins of the tokens the sender issues. Any account, for
      /// itself.
      void setMark(psibase::site_files::Handle handle);
      /// Takes the sender's mark away. Refused where it has none.
      void removeMark();
      /// The sender's name for a kind of account it keeps ("Trading
      /// balance" for kind 16): `kind` is 16 to 255, `name` at most 24
      /// bytes, one line; empty takes the name away. Any account, for the
      /// kinds of account it keeps.
      void nameKind(std::uint8_t kind, std::string name);
      /// The two tokens a token stands for (a pool's share): `a` and `b`
      /// are tokens that exist, neither is `token_id`, and they differ.
      /// `setHalves(token_id, 0, 0)` takes the halves away. The issuer's
      /// word: the service does not hold it true. Issuer only.
      void setHalves(std::uint32_t token_id, std::uint32_t a, std::uint32_t b);
      /// The issuer names its token, once and for good: a TokenName, made
      /// from its text with `TokenName::fromExact`. Unique for the issuer.
      /// The service refuses only the number 0.
      void setName(std::uint32_t token_id, TokenName name);
      std::optional<TokensName>    getName(std::uint32_t token_id);
      std::optional<std::uint32_t> getNamed(psibase::AccountNumber issuer, TokenName name);

      std::optional<TokensToken> getToken(std::uint32_t token_id);
      /// What `account` can spend itself; answered to the account, and to the
      /// issuer of a token created with `issuerSeesAll`, and to nobody else.
      Quantity                    getBalance(std::uint32_t token_id, psibase::AccountNumber account);
      /// What is at an address; answered to its trustee and its beneficiary,
      /// and to the issuer of a token created with `issuerSeesAll`.
      TokensEscrow getEscrow(std::uint32_t token_id, TokensAddress address);
      /// `getEscrow` asked for `asker`: only this service's query service.
      TokensEscrow readAs(std::uint32_t token_id, psibase::AccountNumber asker, TokensAddress address);
      /// What `account` offers as a trustee for a type of escrow in a token:
      /// the terms such an escrow opens with, or nothing. Public.
      std::optional<Terms> getOffer(std::uint32_t          token_id,
                                    psibase::AccountNumber account,
                                    Kind                   kind);
      /// What a transfer of the token from `from` to `to` would do on
      /// arriving, as sent by the trustee of `from`: 0 fail, 1 land, 2 wait
      /// (`Receive`). It says nothing of whether the funds may leave `from`.
      /// It changes nothing and never fails; anyone may ask.
      std::uint8_t canReceive(std::uint32_t token_id, TokensAddress from, TokensAddress to);
      struct Receive
      {
         static constexpr std::uint8_t fails = 0;
         static constexpr std::uint8_t lands = 1;
         static constexpr std::uint8_t waits = 2;
      };

      // clang-format off
      struct Events
      {
         using Account = psibase::AccountNumber;
         struct Merkle
         {
            void proven(std::uint32_t token_id,
                        Account a, Account b, Account c, Account d,
                        std::uint8_t from_kind, std::uint8_t to_kind,
                        TokensTag from_tag, TokensTag to_tag,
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
      method(createNamed, precision, max_issued, settings, may_proxy, name),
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
      method(allowHolder, token_id, account),
      method(denyHolder, token_id, account),
      method(forgetHolder, token_id, account),
      method(setState, token_id, state),
      method(setOffer, token_id, kind, terms),
      method(setTokenConf, token_id, setting),
      method(setHistory, token_id, on),
      method(cleanLog, n),
      method(setIcon, token_id, handle),
      method(removeIcon, token_id),
      method(describe, token_id, attr(display_name, utf8), attr(description, utf8), attr(rim, utf8)),
      method(setMark, handle),
      method(removeMark),
      method(nameKind, kind, attr(name, utf8)),
      method(setHalves, token_id, a, b),
      method(setName, token_id, name),
      method(getName, token_id),
      method(getNamed, issuer, name),
      method(getToken, token_id),
      method(getBalance, token_id, account),
      method(getEscrow, token_id, address),
      method(readAs, token_id, asker, address),
      method(getOffer, token_id, account, kind),
      method(canReceive, token_id, from, to),
   );
   PSIBASE_REFLECT_MERKLE_EVENTS(Tokens,
      method(proven, token_id, a, b, c, d, from_kind, to_kind, from_tag, to_tag, amount, attr(memo, utf8), data),
   );
   // clang-format on

   /// WHAT A TOKEN'S ISSUER SERVICE IMPLEMENTS for the groups of actions its
   /// token proxies (`setProxies`), as `psibase::services::tokens::issuer`
   /// is in Rust. The token service calls these on the issuer's ACCOUNT,
   /// with the token's number. EVERY HANDLER MUST CHECK THAT ITS CALLER IS
   /// THE TOKEN SERVICE: anybody can call an action.
   ///
   /// Each call has three outcomes, the handler's choice: abort (the action
   /// is refused, with the handler's message); return `false` / nothing
   /// ("continue": the built-in then runs for the original sender); return
   /// `true` / a row ("handled": the built-in does not run).
   struct TokensIssuer
   {
      /// `sender` calls `transfer` (or `burn`: `to` is then the retired
      /// address) of `token_id`.
      bool onTransfer(std::uint32_t             token_id,
                      psibase::AccountNumber    sender,
                      TokensAddress             from,
                      TokensAddress             to,
                      Quantity                  amount,
                      std::string               memo,
                      std::vector<std::uint8_t> data,
                      TokensTransferFlags       flags,
                      TokensTerms               terms);
      /// `account`, for which the issuer has recorded nothing, asks to hold
      /// `token_id`.
      bool onAccept(std::uint32_t token_id, psibase::AccountNumber account);
      bool onSetOrder(std::uint32_t              token_id,
                      psibase::AccountNumber     sender,
                      TokensAddress              address,
                      bool                       on,
                      std::optional<TokensTerms> terms);
      bool onSetOffer(std::uint32_t              token_id,
                      psibase::AccountNumber     sender,
                      TokensKind                 kind,
                      std::optional<TokensTerms> terms);
      /// `asker` asks what is at `address` (`getBalance`, `getEscrow`).
      std::optional<TokensEscrow> onRead(std::uint32_t          token_id,
                                         psibase::AccountNumber asker,
                                         TokensAddress          address);
   };
   // clang-format off
   PSIO_REFLECT(TokensIssuer,
      method(onTransfer, token_id, sender, from, to, amount, attr(memo, utf8), data, flags, terms),
      method(onAccept, token_id, account),
      method(onSetOrder, token_id, sender, address, on, terms),
      method(onSetOffer, token_id, sender, kind, terms),
      method(onRead, token_id, asker, address),
   );
   // clang-format on

}  // namespace UserService
