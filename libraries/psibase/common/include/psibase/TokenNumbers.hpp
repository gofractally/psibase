#pragma once
#include <psio/adapter.hpp>
#include <psio/ext_int.hpp>
#include <psio/reflect.hpp>

#include <algorithm>
#include <compare>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>

// The numbers of the token ledger that a query answers and an action takes
// under a name of their own: an `Amount`, a `Volume`, a `Tag`. The Rust
// twins, which are the authority for the names and the text:
// `psibase::services::tokens::{Amount, Volume, Tag}`
// (rust/psibase/src/services/tokens.rs).
//
// In every binary format, and in a key, each is its number (`transparent()`).
// In JSON each is its DECIMAL DIGITS IN A STRING, always ("12345", "0"): a
// JSON number does not hold 64 bits, still less 128, and a reader is never
// given sometimes a number and sometimes a string. It is read from such a
// string and from nothing else: digits only, no sign, no space, no leading
// zero but "0" itself, and no more than the type holds. In a schema each is
// the custom type of its name over its integer.
//
// They are here, and not with the token ledger's other types
// (`<services/user/tokenTypes.hpp>`), because `psibase_types()` must know
// their text.

namespace psibase
{
   namespace token_numbers
   {
      /// The number `text` is the decimal digits of, written once: nothing
      /// for an empty text, a character that is no digit `0`-`9`, a leading
      /// zero (but "0" itself), or a number that `T` does not hold.
      template <typename T>
      constexpr std::optional<T> fromDigits(std::string_view text) noexcept
      {
         if (text.empty() || (text.size() > 1 && text[0] == '0'))
            return std::nullopt;
         const T max = ~T{0};
         T       out = 0;
         for (char c : text)
         {
            if (c < '0' || c > '9')
               return std::nullopt;
            const T digit = static_cast<T>(c - '0');
            if (out > (max - digit) / 10)
               return std::nullopt;
            out = static_cast<T>(out * 10 + digit);
         }
         return out;
      }

      /// The decimal digits of `value`, appended.
      template <typename T>
      void appendDigits(T value, std::string& out)
      {
         const auto from = out.size();
         do
         {
            out += static_cast<char>('0' + static_cast<int>(value % 10));
            value = static_cast<T>(value / 10);
         } while (value != 0);
         std::reverse(out.begin() + static_cast<std::ptrdiff_t>(from), out.end());
      }

      /// How many decimal digits `value` has.
      template <typename T>
      constexpr std::size_t countDigits(T value) noexcept
      {
         std::size_t count = 1;
         while (value >= 10)
         {
            value = static_cast<T>(value / 10);
            ++count;
         }
         return count;
      }

      /// The text form of `Number` (a type of one member `value`): its
      /// decimal digits, read strictly (`fromDigits`). `Id` supplies the
      /// schema id and the refusal.
      template <typename Number, typename Id>
      struct DigitsText
      {
         using Value = decltype(Number{}.value);

         static std::size_t packsize(const Number& number) { return countDigits(number.value); }
         static void        encode(const Number& number, std::string& out)
         {
            appendDigits(number.value, out);
         }
         static Number decode(std::span<const char> text)
         {
            Number out;
            if (auto value = fromDigits<Value>(std::string_view{text.data(), text.size()}))
               out.value = *value;
            return out;
         }
         static psio::codec_status validate(std::span<const char> text) noexcept
         {
            if (fromDigits<Value>(std::string_view{text.data(), text.size()}))
               return psio::codec_ok();
            return psio::codec_fail(Id::refusal, 0, Id::schema_id);
         }
         static psio::codec_status validate_strict(std::span<const char> text) noexcept
         {
            return validate(text);
         }
      };
   }  // namespace token_numbers

   /// An amount of a token, as the ledger stores it: a whole number of the
   /// token's smallest unit.
   struct Amount
   {
      std::uint64_t value = 0;

      constexpr Amount() = default;
      constexpr explicit Amount(std::uint64_t value) : value(value) {}

      /// The amount a text is the digits of, or nothing.
      static constexpr std::optional<Amount> fromText(std::string_view text) noexcept
      {
         if (auto value = token_numbers::fromDigits<std::uint64_t>(text))
            return Amount{*value};
         return std::nullopt;
      }

      friend auto operator<=>(const Amount&, const Amount&) = default;
      PSIO_REFLECT(Amount, transparent(), value)
   };

   /// A sum of amounts, which can pass 64 bits: a token's volume since it
   /// was created.
   struct Volume
   {
      psio::uint128 value = 0;

      constexpr Volume() = default;
      constexpr explicit Volume(psio::uint128 value) : value(value) {}

      /// The volume a text is the digits of, or nothing.
      static constexpr std::optional<Volume> fromText(std::string_view text) noexcept
      {
         if (auto value = token_numbers::fromDigits<psio::uint128>(text))
            return Volume{*value};
         return std::nullopt;
      }

      friend auto operator<=>(const Volume&, const Volume&) = default;
      PSIO_REFLECT(Volume, transparent(), value)
   };

   /// The tag of an address of the ledger; 0 for none.
   struct Tag
   {
      std::uint64_t value = 0;

      constexpr Tag() = default;
      constexpr explicit Tag(std::uint64_t value) : value(value) {}

      /// The tag a text is the digits of ("0" for none), or nothing.
      static constexpr std::optional<Tag> fromText(std::string_view text) noexcept
      {
         if (auto value = token_numbers::fromDigits<std::uint64_t>(text))
            return Tag{*value};
         return std::nullopt;
      }

      friend auto operator<=>(const Tag&, const Tag&) = default;
      PSIO_REFLECT(Tag, transparent(), value)
   };

   /// The number of a transfer (and of every other entry of the ledger's
   /// history log): one value of the chain's sequence. Its high 32 bits
   /// are the time of its block in whole seconds; 0 is no number.
   struct Seq
   {
      std::uint64_t value = 0;

      constexpr Seq() = default;
      constexpr explicit Seq(std::uint64_t value) : value(value) {}

      /// The number a text is the digits of, or nothing.
      static constexpr std::optional<Seq> fromText(std::string_view text) noexcept
      {
         if (auto value = token_numbers::fromDigits<std::uint64_t>(text))
            return Seq{*value};
         return std::nullopt;
      }

      /// The time of the block the entry was made in, in whole seconds.
      constexpr std::uint32_t seconds() const noexcept
      {
         return static_cast<std::uint32_t>(value >> 32);
      }

      friend auto operator<=>(const Seq&, const Seq&) = default;
      PSIO_REFLECT(Seq, transparent(), value)
   };

   struct AmountText : token_numbers::DigitsText<Amount, AmountText>
   {
      static constexpr std::string_view schema_id = "Amount";
      static constexpr std::string_view refusal   = "Amount: not the decimal digits of an amount";
   };
   struct VolumeText : token_numbers::DigitsText<Volume, VolumeText>
   {
      static constexpr std::string_view schema_id = "Volume";
      static constexpr std::string_view refusal   = "Volume: not the decimal digits of a volume";
   };
   struct TagText : token_numbers::DigitsText<Tag, TagText>
   {
      static constexpr std::string_view schema_id = "Tag";
      static constexpr std::string_view refusal   = "Tag: not the decimal digits of a tag";
   };
   struct SeqText : token_numbers::DigitsText<Seq, SeqText>
   {
      static constexpr std::string_view schema_id = "Seq";
      static constexpr std::string_view refusal   = "Seq: not the decimal digits of a number";
   };
}  // namespace psibase

PSIO_ADAPTER(psibase::Amount, psio::text_category, psibase::AmountText)
PSIO_ADAPTER(psibase::Volume, psio::text_category, psibase::VolumeText)
PSIO_ADAPTER(psibase::Tag, psio::text_category, psibase::TagText)
PSIO_ADAPTER(psibase::Seq, psio::text_category, psibase::SeqText)
