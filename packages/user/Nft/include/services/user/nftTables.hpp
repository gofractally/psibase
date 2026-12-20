#pragma once
#include <compare>
#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Table.hpp>

namespace UserService
{
   using NID = uint32_t;

   struct NftConfigRow
   {
      NID next_id;
   };
   PSIO_REFLECT(NftConfigRow, next_id)
   using NftConfigTable = psibase::Table<NftConfigRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(NftConfigTable)

   /// An account accepts an issuer's NFTs at once (`transfer`) while its
   /// row is here. A choice that is off is no row: an account that has
   /// said nothing accepts nothing by itself.
   struct AutoDebitRecord
   {
      psibase::AccountNumber account;
      psibase::AccountNumber issuer;

      auto operator<=>(const AutoDebitRecord&) const = default;
   };
   PSIO_REFLECT(AutoDebitRecord, account, issuer);
   using AutoDebitTable =
       psibase::Table<AutoDebitRecord,
                      psibase::CompositeKey<&AutoDebitRecord::account, &AutoDebitRecord::issuer>{}>;
   PSIO_REFLECT_TYPENAME(AutoDebitTable)

   struct NftRecord
   {
      NID                    id;
      psibase::AccountNumber issuer;
      psibase::AccountNumber owner;

      static bool isValidKey(const NID& id) { return id != 0; }

      using ByOwner  = psibase::CompositeKey<&NftRecord::owner, &NftRecord::issuer, &NftRecord::id>;
      using ByIssuer = psibase::CompositeKey<&NftRecord::issuer, &NftRecord::owner, &NftRecord::id>;

      auto operator<=>(const NftRecord&) const = default;
   };
   PSIO_REFLECT(NftRecord, id, issuer, owner);
   using NftTable =
       psibase::Table<NftRecord, &NftRecord::id, NftRecord::ByOwner{}, NftRecord::ByIssuer{}>;
   PSIO_REFLECT_TYPENAME(NftTable)

   struct CreditRecord
   {
      NID                    nftId;
      psibase::AccountNumber creditor;
      psibase::AccountNumber debitor;

      using ByCreditor = psibase::CompositeKey<&CreditRecord::creditor, &CreditRecord::nftId>;
      using ByDebitor  = psibase::CompositeKey<&CreditRecord::debitor, &CreditRecord::nftId>;

      auto operator<=>(const CreditRecord&) const = default;
   };
   PSIO_REFLECT(CreditRecord, nftId, creditor, debitor);
   using CreditTable = psibase::Table<CreditRecord,
                                      &CreditRecord::nftId,
                                      CreditRecord::ByCreditor{},
                                      CreditRecord::ByDebitor{}>;
   PSIO_REFLECT_TYPENAME(CreditTable)

   struct UserPendingRecord
   {
      psibase::AccountNumber user;
      NID                    nft_id;

      auto operator<=>(const UserPendingRecord&) const = default;
   };
   PSIO_REFLECT(UserPendingRecord, user, nft_id);
   using UserPendingTable =
       psibase::Table<UserPendingRecord,
                      psibase::CompositeKey<&UserPendingRecord::user, &UserPendingRecord::nft_id>{}>;
   PSIO_REFLECT_TYPENAME(UserPendingTable)

   struct BurnedRecord
   {
      NID id;

      auto operator<=>(const BurnedRecord&) const = default;
   };
   PSIO_REFLECT(BurnedRecord, id);
   using BurnedTable = psibase::Table<BurnedRecord, &BurnedRecord::id>;
   PSIO_REFLECT_TYPENAME(BurnedTable)

}  // namespace UserService
