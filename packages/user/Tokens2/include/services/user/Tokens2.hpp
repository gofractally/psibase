#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include <psibase/Memo.hpp>
#include <psibase/psibase.hpp>

#include <services/user/tokenTypes.hpp>

// The token service of gofractally/psibase#2404, `tokens2`, as C++ code calls
// it. The service is written in Rust (packages/user/Tokens2/service); this is
// its declaration only, and Tokens2-test fails if the two stop agreeing.
//
// Every amount of a token is at one address `{trustee, beneficiary, kind,
// tag}`, and one action, `transfer`, moves funds between addresses. An
// account's own balance is the address with the account as both parties, kind
// 0 and no tag (Tokens2Address::own). Mint and burn are that transfer from the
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
   struct Tokens2Address
   {
      psibase::AccountNumber trustee;
      psibase::AccountNumber beneficiary;
      /// The escrow's type: one of Tokens2::Kind, or from Kind::firstFree up
      /// whatever the trustee means by it.
      std::uint8_t kind = 0;
      /// Empty, or the 32 hex digits of a 16-byte tag.
      std::string tag;

      /// An account's own balance.
      static Tokens2Address own(psibase::AccountNumber account)
      {
         return {account, account, 0, {}};
      }
      /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
      static Tokens2Address held(psibase::AccountNumber trustee,
                                 psibase::AccountNumber beneficiary,
                                 std::uint8_t           kind)
      {
         return {trustee, beneficiary, kind, {}};
      }
   };
   PSIO_REFLECT(Tokens2Address, trustee, beneficiary, kind, attr(tag, utf8))

   /// A token, as `getToken` returns it.
   struct Tokens2Token
   {
      std::uint32_t id         = 0;
      std::uint8_t  precision  = 0;
      std::uint8_t  flags      = 0;
      std::uint32_t nft        = 0;
      /// The token's issuer: the account that holds `nft`; no account for nobody.
      psibase::AccountNumber issuer;
      /// Issued, retired (destroyed) and authorized.
      std::uint64_t issued     = 0;
      std::uint64_t retired    = 0;
      std::uint64_t max_issued = 0;
      /// The symbol the symbol service has put on the token; the account
      /// number 0 for none.
      psibase::AccountNumber symbol;
   };
   PSIO_REFLECT(Tokens2Token, id, precision, flags, nft, issuer, issued, retired, max_issued, symbol)

   class Tokens2 : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("tokens2");

      /// An address's kind (Tokens2Address::kind). Below firstFree are only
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

      /// What an account does with deposits of a token to its balance.
      struct State
      {
         static constexpr std::uint8_t ask    = 0;
         static constexpr std::uint8_t accept = 1;
         static constexpr std::uint8_t reject = 2;
      };

      void init();

      /// Creates a token owned by the sender and gives its number.
      std::uint32_t create(Precision precision, Quantity max_issued);
      /// The same as `transfer` from `{sender, sender, unissued}` to the
      /// sender's own balance: only the token's issuer can.
      void mint(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// The same as `transfer` from the sender's own balance to `{issuer,
      /// issuer, retired}`, which nothing leaves.
      void burn(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// Moves `amount` of a token from one address to another: the one rule
      /// by which funds move. `flags` are Flag bits.
      void transfer(std::uint32_t             token_id,
                    Tokens2Address            from,
                    Tokens2Address            to,
                    Quantity                  amount,
                    psibase::Memo             memo,
                    std::vector<std::uint8_t> data,
                    std::uint8_t              flags);
      /// `transfer`, stating the terms the depositor expects of the escrow it
      /// pays into: refused where `to` is an escrow in somebody else's
      /// namespace whose terms are not exactly `terms`.
      void deposit(std::uint32_t             token_id,
                   Tokens2Address            from,
                   Tokens2Address            to,
                   Quantity                  amount,
                   psibase::Memo             memo,
                   std::vector<std::uint8_t> data,
                   std::uint8_t              flags,
                   std::uint8_t              terms);
      /// Sets or clears the sender's own standing order for merkle events on
      /// an address it is a party of; where the address has no row, its
      /// trustee's call opens it, empty, with `terms`.
      void setOrder(std::uint32_t               token_id,
                    Tokens2Address              address,
                    bool                        on,
                    std::optional<std::uint8_t> terms);
      /// The token's issuer freezes or unfreezes an address.
      void freeze(std::uint32_t token_id, Tokens2Address address, bool frozen);
      /// What the sender does with deposits of this token to its balance from
      /// now on: one of State.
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

      std::optional<Tokens2Token> getToken(std::uint32_t token_id);
      /// What `account` can spend itself; answered to the account and to the
      /// token's owner, and to nobody else.
      Quantity                    getBalance(std::uint32_t token_id, psibase::AccountNumber account);
      /// What is at an address; answered to its trustee, its beneficiary and
      /// the token's owner.
      Quantity getEscrow(std::uint32_t token_id, Tokens2Address address);
      std::optional<std::uint8_t> getOffer(std::uint32_t          token_id,
                                           psibase::AccountNumber account,
                                           std::uint8_t           kind);

      /// From the `nft` service only: an NFT this service issued (it
      /// carries the control of a token) moved. Keeps each account's list
      /// of the tokens it controls and is offered.
      void nftMoved(std::uint32_t          nft_id,
                    std::uint8_t           what,
                    psibase::AccountNumber from,
                    psibase::AccountNumber to);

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
   PSIO_REFLECT(Tokens2,
      method(init),
      method(create, precision, max_issued),
      method(mint, token_id, amount, memo),
      method(burn, token_id, amount, memo),
      method(transfer, token_id, from, to, amount, memo, data, flags),
      method(deposit, token_id, from, to, amount, memo, data, flags, terms),
      method(setOrder, token_id, address, on, terms),
      method(freeze, token_id, address, frozen),
      method(setState, token_id, state),
      method(setOffer, token_id, kind, terms),
      method(setTokenConf, token_id, index, enabled),
      method(setIcon, token_id, hash, kind),
      method(removeIcon, token_id),
      method(setSymbol, token_id, symbol),
      method(getToken, token_id),
      method(getBalance, token_id, account),
      method(getEscrow, token_id, address),
      method(getOffer, token_id, account, kind),
      method(nftMoved, nft_id, what, from, to),
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(Tokens2,
      method(transferred, token_id, a, b, c, d, from_kind, to_kind, attr(from_tag, utf8), attr(to_tag, utf8), amount, flags, attr(memo, utf8), data, by),
      method(tokenLog, token_id, kind, value, account),
   );
   PSIBASE_REFLECT_MERKLE_EVENTS(Tokens2,
      method(proven, token_id, a, b, c, d, from_kind, to_kind, attr(from_tag, utf8), attr(to_tag, utf8), amount, attr(memo, utf8), data),
   );
   // clang-format on

}  // namespace UserService
