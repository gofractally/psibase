#pragma once

#include <cstdint>
#include <string>

#include <psibase/psibase.hpp>
#include <services/user/tokenTypes.hpp>

namespace UserService
{
   /// What the market says of one name (`quote`).
   struct NameMarketQuote
   {
      /// Anybody may register it without buying it.
      bool free = false;
      /// An account has this name already.
      bool taken = false;
      /// It can be bought: it is not free, not reserved, not taken, and names
      /// of its length are on sale.
      bool forSale = false;
      /// The price of the moment in the smallest unit of `token`; 0 unless
      /// `forSale`.
      std::uint64_t price = 0;
      /// The token names are sold for; 0 if the market has named none.
      std::uint32_t token = 0;
   };
   PSIO_REFLECT(NameMarketQuote, free, taken, forSale, price, token)

   /// The name market (packages/user/NameMarket/service, written in Rust):
   /// account names that are not free are sold here. This is what a C++
   /// service calls of it; the schema test holds it to the service.
   class NameMarket : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("namemarket");

      /// The type of the escrow a buyer pays in to at this service, in the
      /// `tokens` service: `namemarket.<buyer>`, type `payment`, no tag.
      static constexpr std::uint8_t payment = 16;

      void init();

      /// Names the token of the `tokens` service that names are sold for,
      /// and lets buyers pay in. Only this service's own account.
      void setSaleToken(std::uint32_t token_id);
      /// The token names are sold for; 0 if none has been named.
      std::uint32_t getSaleToken();
      /// Puts names of `length` characters on sale. Only this service's own
      /// account.
      void sellLength(std::uint8_t  length,
                      Quantity      initial_price,
                      std::uint32_t target,
                      Quantity      floor_price);
      /// Takes names of `length` characters off sale. Only this service's
      /// own account.
      void delLength(std::uint8_t length);
      /// The price of the moment of a name of `length` characters.
      Quantity getPrice(std::uint8_t length);
      /// What the market says of `name`: free, taken, for sale, and at what
      /// price in which token. Reads only.
      NameMarketQuote quote(std::string name);
      /// Buys the right to register `name` in this transaction: takes the
      /// price of the moment, at most `max_price`, from what the sender paid
      /// in (its escrow of type `payment` here, in the sale token), and has
      /// the accounts service let the name be registered until the
      /// transaction ends. Gives the price taken.
      Quantity buy(std::string name, Quantity max_price);
      /// `buy`, and the account is made too, owned by the sender. Gives the
      /// price taken.
      Quantity buyAccount(std::string name, Quantity max_price);

      // clang-format off
      struct Events
      {
         using Account = psibase::AccountNumber;
         struct History
         {
            void bought(Account buyer, Account account, std::string name, Quantity price) {}
         };
      };
      // clang-format on
   };

   // clang-format off
   PSIO_REFLECT(NameMarket,
      method(init),
      method(setSaleToken, token_id),
      method(getSaleToken),
      method(sellLength, length, initial_price, target, floor_price),
      method(delLength, length),
      method(getPrice, length),
      method(quote, attr(name, utf8)),
      method(buy, attr(name, utf8), max_price),
      method(buyAccount, attr(name, utf8), max_price),
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(NameMarket,
      method(bought, buyer, account, attr(name, utf8), price),
   );
   // clang-format on

}  // namespace UserService
