#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include <psibase/Memo.hpp>
#include <psibase/psibase.hpp>

#include <services/user/tokenTypes.hpp>

// The token service of gofractally/psibase#2325, `tokens2`, as C++ code calls
// it. The service is written in Rust (packages/user/Tokens2/service); this is
// its declaration only, and Tokens2-test fails if the two stop agreeing.
//
// One concept, the escrow: funds are at an address
// `trustee.beneficiary[.kind[.tag]]`, and one action, `transfer`, moves them
// between addresses. An account's own balance is the address with the account
// as both parties, kind 0 and no tag (Tokens2Address::own).
//
// Amounts are Quantity, a token's decimal places a Precision (at most 8) and a
// memo a psibase::Memo (at most 80 bytes), as in the service it replaces.
// There is no token of the network's here: a service that takes payment names
// the token it takes in its own settings.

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
      std::uint64_t issued     = 0;
      std::uint64_t burned     = 0;
      std::uint64_t max_issued = 0;
      /// The symbol the symbol service has put on the token; the account
      /// number 0 for none.
      psibase::AccountNumber symbol;
   };
   PSIO_REFLECT(Tokens2Token, id, precision, flags, nft, issued, burned, max_issued, symbol)

   class Tokens2 : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("tokens2");

      /// An escrow's type (Tokens2Address::kind).
      struct Kind
      {
         static constexpr std::uint8_t none = 0;
         /// A transfer that waits for its receiver to accept it.
         static constexpr std::uint8_t pending = 1;
         /// Fuel: spendable only on resources.
         static constexpr std::uint8_t fuel = 2;
         /// The first type a trustee may give a meaning of its own.
         static constexpr std::uint8_t firstFree = 16;
      };

      /// An escrow's settings (setOffer), as bits.
      struct Settings
      {
         /// The beneficiary may not withdraw; only the trustee moves funds out.
         static constexpr std::uint8_t oneWay = 1;
         /// A deposit lands without waiting for anybody.
         static constexpr std::uint8_t autoDeposit = 2;
         /// Anyone may deposit for the beneficiary.
         static constexpr std::uint8_t thirdParty = 4;
         /// The escrow stays when it is empty.
         static constexpr std::uint8_t keepZero = 8;
         /// It may be drawn on in part.
         static constexpr std::uint8_t partial = 16;
      };

      /// What an account does with deposits of a token to its balance
      /// (setState).
      struct State
      {
         static constexpr std::uint8_t ask    = 0;
         static constexpr std::uint8_t accept = 1;
         static constexpr std::uint8_t reject = 2;
      };

      void init();

      /// Creates a token owned by the sender and gives its number.
      std::uint32_t create(Precision precision, Quantity max_issued);
      /// The owner makes `amount` new tokens, into its own balance.
      void mint(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// Destroys `amount` of the sender's own balance.
      void burn(std::uint32_t token_id, Quantity amount, psibase::Memo memo);
      /// The token's owner destroys `amount` at an address.
      void recall(std::uint32_t  token_id,
                  Tokens2Address from,
                  Quantity       amount,
                  psibase::Memo  memo);
      /// Moves `amount` from one address to another. `memo` is text for
      /// people; `data` at most 256 bytes for the services involved. With `requireAck` a transfer to a balance waits for its
      /// receiver even if the receiver accepts the token automatically.
      void transfer(std::uint32_t             token_id,
                    Tokens2Address            from,
                    Tokens2Address            to,
                    Quantity                  amount,
                    psibase::Memo             memo,
                    std::vector<std::uint8_t> data,
                    bool                      requireAck);
      /// What the sender does with deposits of this token to its balance from
      /// now on: one of State.
      void setState(std::uint32_t token_id, std::uint8_t state);
      /// The settings the sender, as trustee, offers for escrows of `kind`;
      /// nothing withdraws the offer.
      void setOffer(std::uint32_t token_id, std::uint8_t kind, std::optional<std::uint8_t> settings);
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
            void activity(std::uint32_t token_id, std::uint8_t kind,
                          Account a, Account b, Account c, Account d,
                          std::uint8_t from_kind, std::uint8_t to_kind,
                          std::string from_tag, std::string to_tag,
                          std::uint64_t amount, std::string memo) {}
            void tokenLog(std::uint32_t token_id, std::uint8_t kind,
                          std::uint64_t value, Account account) {}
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
      method(recall, token_id, from, amount, memo),
      method(transfer, token_id, from, to, amount, memo, data, requireAck),
      method(setState, token_id, state),
      method(setOffer, token_id, kind, settings),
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
      method(activity, token_id, kind, a, b, c, d, from_kind, to_kind, attr(from_tag, utf8), attr(to_tag, utf8), amount, attr(memo, utf8)),
      method(tokenLog, token_id, kind, value, account),
   );
   // clang-format on

}  // namespace UserService
