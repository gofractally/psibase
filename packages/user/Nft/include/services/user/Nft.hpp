#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Memo.hpp>
#include <psibase/psibase.hpp>

#include <services/system/CommonTables.hpp>
#include <services/user/nftErrors.hpp>
#include <services/user/nftTables.hpp>

namespace UserService
{
   class Nft : public psibase::Service
   {
     public:
      using Tables = psibase::ServiceTables<NftConfigTable,
                                            NftTable,
                                            AutoDebitTable,
                                            CreditTable,
                                            UserPendingTable,
                                            BurnedTable>;

      static constexpr auto service = psibase::AccountNumber("nft");

      Nft(psio::shared_pssz<psibase::Action> action);

      void init();
      NID  mint(std::optional<NID> nftId);
      void burn(NID nftId);
      void credit(NID                              nft_id,
                  psibase::AccountNumber           debitor,
                  psio::pssz_view<psibase::Memo> memo);
      void transfer(NID                              nft_id,
                    psibase::AccountNumber           debitor,
                    psio::pssz_view<psibase::Memo> memo);
      void uncredit(NID nftId, psio::pssz_view<psibase::Memo> memo);
      void debit(NID nftId, psio::pssz_view<psibase::Memo> memo);
      /// The sender says whether it accepts `issuer`'s NFTs at once when
      /// one is sent to it with `transfer`. Off for every issuer until the
      /// account says otherwise.
      void setAutoDebit(psibase::AccountNumber issuer, bool autodebit);

      // Read-only:
      std::optional<NftRecord>    getNft(NID nftId);
      /// Whether `account` accepts `issuer`'s NFTs at once. Answered to
      /// the account itself and to nobody else.
      bool getAutoDebit(psibase::AccountNumber account, psibase::AccountNumber issuer);
      /// Answered to the NFT's owner, the account it is offered to and the
      /// NFT's issuer; anybody else is refused, whether or not an offer
      /// stands. (An NFT that does not exist: nothing, to anybody.)
      std::optional<CreditRecord> getCredRecord(NID nftId);
      bool                        exists(NID nftId);

      /// The sender, as an issuer, says which movements of its NFTs it is
      /// told of (offered 1, an offer taken back 2, taken 4, burned 8; 0
      /// for none): for each, `nftMoved(nft, what, from, to)` is called on
      /// the issuer inside the action that made the movement.
      void         setNotify(std::uint8_t mask);
      std::uint8_t getNotify(psibase::AccountNumber issuer);

     public:
      struct Events
      {
         using Account  = psibase::AccountNumber;
         using MemoView = psio::pssz_view<psibase::Memo>;
         // clang-format off
         struct History
         {
            void ownerChange(NID nftId, std::uint8_t action, Account account, Account counter_party, MemoView memo) {}
         };
         // clang-format on
      };
   };

   // clang-format off
   PSIO_REFLECT(Nft,
      method(init),
      method(mint, nftId),
      method(burn, nftId),
      method(credit, nft_id, debitor, memo),
      method(transfer, nft_id, debitor, memo),
      method(uncredit, nftId, memo),
      method(debit, nftId, memo),
      method(setAutoDebit, issuer, autodebit),

      method(getNft, nftId),
      method(getAutoDebit, account, issuer),
      method(getCredRecord, nftId),
      method(exists, nftId),
      method(setNotify, mask),
      method(getNotify, issuer)
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(Nft,
      method(ownerChange, nftId, action, account, counter_party, memo),
   );

   PSIBASE_REFLECT_TABLES(Nft, Nft::Tables)
   // clang-format on
}  // namespace UserService
