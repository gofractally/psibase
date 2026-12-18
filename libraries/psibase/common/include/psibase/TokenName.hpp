#pragma once
#include <psio/adapter.hpp>
#include <psio/name.hpp>
#include <psio/reflect.hpp>

#include <compare>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>

namespace psibase
{
   /// A token's name: the 64-bit code of a text of at most 18 characters
   /// `a`-`z`, `0`-`9` and `-`, a letter first, no two hyphens together
   /// (`psio::name_to_number`). A token is `issuer.name`; the issuer groups
   /// its tokens by hyphens inside the name (`usd-savings`).
   ///
   /// NOT an account number: an account's name has at most 10 characters and
   /// another coder, so the same text is two different numbers. Compare the
   /// texts.
   ///
   /// In every binary format a name is its 64-bit value. In JSON it is its
   /// text, and in a schema it is the custom type `TokenName` over that
   /// record. The Rust twin: `psibase::services::token_types::TokenName`.
   ///
   /// It is here, and not with the token ledger's other types
   /// (`<services/user/tokenTypes.hpp>`, where `UserService::TokenName` is
   /// this type), because `psibase_types()` must know its text.
   struct TokenName
   {
      std::uint64_t value = 0;

      constexpr TokenName() = default;
      constexpr explicit TokenName(std::uint64_t value) : value(value) {}

      /// The name a text is, or nothing where the text is not a name (empty,
      /// longer than 18 characters, a character outside the alphabet, a digit
      /// or a hyphen first, two hyphens together, or a long text whose code
      /// does not fit 64 bits).
      static constexpr std::optional<TokenName> fromExact(std::string_view text)
      {
         const auto value = psio::name_to_number(text);
         if (value == 0)
            return std::nullopt;
         return TokenName{value};
      }

      /// The name's text, or nothing where the number is no name's code.
      std::optional<std::string> text() const
      {
         if (value == 0)
            return std::nullopt;
         auto text = psio::number_to_name(value);
         if (psio::name_to_number(text) != value)
            return std::nullopt;
         return text;
      }

      friend auto operator<=>(const TokenName&, const TokenName&) = default;
      PSIO_REFLECT(TokenName, definitionWillNotChange(), value)
   };

   /// The text form of a TokenName: the name. Read strictly: any other text
   /// is not a value. A NUMBER THAT IS NO NAME'S CODE (0 too) is written as
   /// its number, `#<decimal digits>`: never as the text it decodes to,
   /// which is another name's. `#<digits>` is not read back: a name is only
   /// ever made from a name's text. The same in Rust (`TokenName`'s
   /// `Display` and text form) and in the two pages' tables.
   struct TokenNameText
   {
      static constexpr std::string_view schema_id = "TokenName";

      static std::string written(const TokenName& name)
      {
         if (auto text = name.text())
            return std::move(*text);
         return "#" + std::to_string(name.value);
      }
      static std::size_t packsize(const TokenName& name) { return written(name).size(); }
      static void        encode(const TokenName& name, std::string& out) { out += written(name); }
      static TokenName decode(std::span<const char> text)
      {
         return TokenName{psio::name_to_number(std::string_view{text.data(), text.size()})};
      }
      static psio::codec_status validate(std::span<const char> text) noexcept
      {
         if (psio::name_to_number(std::string_view{text.data(), text.size()}) != 0)
            return psio::codec_ok();
         return psio::codec_fail("TokenName: not a token name", 0, "TokenName");
      }
      static psio::codec_status validate_strict(std::span<const char> text) noexcept
      {
         return validate(text);
      }
   };
}  // namespace psibase

PSIO_ADAPTER(psibase::TokenName, psio::text_category, psibase::TokenNameText)
