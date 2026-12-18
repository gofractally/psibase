#pragma once
#include <psibase/name.hpp>
#include <psio/adapter.hpp>
#include <psio/reflect.hpp>

#include <compare>
#include <cstdint>
#include <cstdlib>
#include <span>
#include <string>
#include <string_view>

namespace psibase
{
   /// An account number or name
   ///
   /// A base name has 1 to 24 lowercase ASCII letters, digits and single
   /// internal hyphens. The empty name `""` is reserved for value 0.
   /// Bits 8..62 hold its arithmetic code or the low 55 bits of SeaHash
   /// when the code does not fit. Bit 63 marks hashes. The low byte is
   /// zero for the primary account and 1..255 for numbered subaccounts.
   ///
   /// In every binary format an account is its 64-bit value: 8 bytes,
   /// little-endian, in PSSZ; 8 bytes, big-endian, as a key (so keys sort
   /// by `value`). In JSON it is its spelling or hash literal, and in a schema it is the custom
   /// type `AccountNumber` over that record.
   struct AccountNumber
   {
      using Subaccount                              = std::uint8_t;
      static constexpr std::uint64_t subaccountMask = 0xffu;

      /// Number form
      uint64_t value = 0;

      /// Construct the empty name
      constexpr AccountNumber() : value(0) {}

      /// Construct from 64-bit value
      ///
      /// This doesn't validate the number. [str] writes a malformed
      /// arithmetic code as # and 13 base32 characters, as it does a hash.
      constexpr explicit AccountNumber(uint64_t value) : value(value) {}

      /// Construct from string (name)
      ///
      /// Invalid text returns zero. Check the stored full spelling before
      /// resolving a hash-backed account from user input.
      constexpr explicit AccountNumber(std::string_view s) : value(name_to_number(s)) {}

      /// Construct a subaccount
      constexpr explicit AccountNumber(AccountNumber base, Subaccount sub)
          : value((base.value & ~subaccountMask) | sub)
      {
      }

      static constexpr AccountNumber withSeparator(std::string_view s, std::string_view sep)
      {
         return AccountNumber{name_to_number(s, sep)};
      }

      constexpr Subaccount subaccount() const { return value & subaccountMask; }

      constexpr AccountNumber base() const { return AccountNumber{value & ~subaccountMask}; }

      constexpr bool isHashed() const { return (value & detail::accountHashFlag) != 0; }

      /// Get a readable name or # followed by 13 lower-case base32 characters of
      /// the base ID (a hash, or a code that spells no name). A subaccount
      /// appends + and its decimal number. Only the null account is empty.
      std::string str() const { return number_to_name(value); }

      /// Comparisons
      ///
      /// Compares by 64-bit `value`. This does not sort by the
      /// string (name) form.
      friend auto operator<=>(const AccountNumber&, const AccountNumber&) = default;
      PSIO_REFLECT(AccountNumber, definitionWillNotChange(), value)
   };

   /// A hash-backed account accepts both its canonical spelling and the
   /// hash literal emitted by [AccountNumber::str].
   struct AccountNumberText
   {
      static constexpr std::string_view schema_id = "AccountNumber";

      static std::size_t packsize(const AccountNumber& value) { return value.str().size(); }
      static void encode(const AccountNumber& value, std::string& out) { out += value.str(); }
      static AccountNumber decode(std::span<const char> text)
      {
         return AccountNumber{std::string_view{text.data(), text.size()}};
      }
      static psio::codec_status validate(std::span<const char> text) noexcept
      {
         const std::string_view name{text.data(), text.size()};
         if (isAccountNumberText(name))
            return psio::codec_ok();
         return psio::codec_fail("AccountNumber: not an account name", 0, "AccountNumber");
      }
      static psio::codec_status validate_strict(std::span<const char> text) noexcept
      {
         return validate(text);
      }
   };

   inline namespace literals
   {
      inline constexpr AccountNumber operator""_a(const char* s, std::size_t size)
      {
         auto num = AccountNumber(std::string_view{s, size});
         if (not num.value)
         {
            std::abort();  // invalid account literal
         }
         return num;
      }
   }  // namespace literals
}  // namespace psibase

PSIO_ADAPTER(psibase::AccountNumber, psio::text_category, psibase::AccountNumberText)
