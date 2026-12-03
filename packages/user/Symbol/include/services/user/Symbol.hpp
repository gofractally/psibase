#pragma once

#include <cstdint>
#include <optional>
#include <psibase/psibase.hpp>

#include <services/system/CommonTables.hpp>
#include <services/user/symbolErrors.hpp>
#include <services/user/symbolTables.hpp>
#include <services/user/tokenTypes.hpp>
#include "psibase/AccountNumber.hpp"

namespace UserService
{
   class Symbol : public psibase::Service
   {
     public:
      using Tables = psibase::ServiceTables<InitTable, SymbolLengthTable, SymbolTable>;

      static constexpr auto service        = psibase::AccountNumber("symbol");
      static constexpr auto sysTokenSymbol = SID{"psi"};

      Symbol(psio::shared_pssz<psibase::Action> action);

      void init();

      void create(SID symbol);
      void admin_create(SID symbol, psibase::AccountNumber recipient);

      SymbolRecord           getSymbol(SID symbol);
      bool                   exists(SID symbol);
      Quantity               getPrice(uint8_t length);
      SymbolLengthRecord     getSymbolType(uint8_t length);
      void                   mapSymbol(TID token_id, SID symbol);
      void                   sellLength(uint8_t  length,
                                        Quantity initial_price,
                                        uint32_t target,
                                        Quantity floor_price);
      SID                    getTokenSym(TID token_id);
      std::optional<Mapping> getByToken(TID token_id);
      std::optional<Mapping> getMapBySym(psibase::AccountNumber symbol);
      void                   delLength(uint8_t length);

      // A symbol on a token of the `tokens2` service. The symbol service
      // holds the symbol's NFT while it is on a token, and tells the token
      // service, which keeps the symbol with the token.

      /// Puts a symbol the sender owns on a token the sender owns. The
      /// sender has offered the symbol's NFT to this service first.
      void assign(uint32_t token_id, SID symbol);
      /// Takes the symbol off a token the sender owns and offers its NFT
      /// back.
      void unassign(uint32_t token_id);
      /// Creates a token for the sender with a symbol the sender owns, in
      /// one action (through transact.runAs).
      uint32_t newToken(SID symbol, Precision precision, Quantity max_issued);
      std::optional<SID>      getAssigned(uint32_t token_id);
      std::optional<uint32_t> getTokenOf(SID symbol);
      /// From the `nft` service only: an NFT this service issued (it
      /// carries a symbol) moved. Keeps the record of who holds which
      /// symbol.
      void nftMoved(std::uint32_t          nft_id,
                    std::uint8_t           what,
                    psibase::AccountNumber from,
                    psibase::AccountNumber to);

      /// Names the token of the `tokens2` service that symbols are sold
      /// for, and opens this service to payment in it. Only this service's
      /// own account.
      void setSaleToken(uint32_t token_id);
      /// The token symbols are sold for; 0 if none has been named.
      uint32_t getSaleToken();
      /// Buys a symbol and puts it on a token the sender owns, for at most
      /// `max_price`, out of what the sender has paid in to this service.
      void buyFor(uint32_t token_id, SID symbol, Quantity max_price);

      // clang-format off
      struct Events
      {
         using Account    = psibase::AccountNumber;
         struct History
         {
            void symEvent(SID symbol, Account actor, uint8_t action) {}
         };
      };
      // clang-format on
   };

   // clang-format off
   PSIO_REFLECT(Symbol,
      method(init),
      method(create, symbol),
      method(admin_create, symbol, recipient),
      method(mapSymbol, token_id, symbol),
      method(sellLength, length, initial_price, target, floor_price),
      method(getSymbol, symbol),
      method(exists, symbol),
      method(getPrice, length),
      method(getTokenSym, token_id),
      method(getSymbolType, length),
      method(getByToken, token_id),
      method(getMapBySym, symbol),
      method(delLength, length),
      method(assign, token_id, symbol),
      method(unassign, token_id),
      method(newToken, symbol, precision, max_issued),
      method(getAssigned, token_id),
      method(getTokenOf, symbol),
      method(nftMoved, nft_id, what, from, to),
      method(setSaleToken, token_id),
      method(getSaleToken),
      method(buyFor, token_id, symbol, max_price),
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(Symbol,
      method(symEvent, symbol, actor, action),
   );

   PSIBASE_REFLECT_TABLES(Symbol, Symbol::Tables)
   // clang-format on

}  // namespace UserService
