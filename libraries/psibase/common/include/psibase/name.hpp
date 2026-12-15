#pragma once

#include <cstdint>
#include <psibase/accountCodec.hpp>
#include <string>
#include <string_view>

namespace psibase
{
   namespace detail
   {
      inline constexpr std::string_view subaccountSeparator = "+";
      inline constexpr std::string_view accountAlphabet = "-0123456789abcdefghijklmnopqrstuvwxyz";
      inline constexpr std::string_view accountHex      = "0123456789abcdef";
   }  // namespace detail

   /// A canonical primary spelling. The empty sentinel, a debug ID and a
   /// numbered suffix are never primary spellings.
   constexpr bool isAccountName(std::string_view name)
   {
      if (name.empty() || name.size() > detail::maxAccountLength || name.front() == '-' ||
          name.back() == '-' || name.find("--") != name.npos)
         return false;
      for (char c : name)
         if (!(c >= 'a' && c <= 'z') && !(c >= '0' && c <= '9') && c != '-')
            return false;
      return true;
   }

   /// The full base name in an account row. Digits 1..37 are in ASCII order,
   /// followed by zero padding out to 24 positions. 38^24 fits in 126 bits.
   /// Zero is reserved for an absent or invalid name.
   constexpr unsigned __int128 packAccountName(std::string_view name)
   {
      if (!isAccountName(name))
         return 0;
      unsigned __int128 packed = 0;
      for (unsigned i = 0; i < detail::maxAccountLength; ++i)
      {
         packed *= 38;
         if (i < name.size())
            packed += detail::accountAlphabet.find(name[i]) + 1;
      }
      return packed;
   }

   inline std::string unpackAccountName(unsigned __int128 packed)
   {
      char     out[detail::maxAccountLength];
      unsigned size = detail::maxAccountLength;
      for (unsigned i = detail::maxAccountLength; i > 0; --i)
      {
         unsigned digit = packed % 38;
         packed /= 38;
         if (digit)
            out[i - 1] = detail::accountAlphabet[digit - 1];
         else if (size == i)
            --size;
         else
            return {};  // a zero digit inside the spelling
      }
      if (packed || !isAccountName({out, size}))
         return {};
      return {out, size};
   }

   namespace detail
   {
      struct ParsedAccount
      {
         std::string_view name;
         std::uint64_t    hash = 0;
         std::uint8_t     sub  = 0;
      };

      constexpr ParsedAccount parseAccount(std::string_view s, std::string_view sep)
      {
         if (s.empty() || s.size() > maxAccountLength + sep.size() + 3)
            return {};

         std::uint8_t sub = 0;
         if (auto pos = s.find(sep); !sep.empty() && pos != s.npos)
         {
            auto suffix = s.substr(pos + sep.size());
            if (suffix.empty() || suffix.size() > 3 || suffix.front() == '0')
               return {};
            unsigned value = 0;
            for (char c : suffix)
            {
               if (c < '0' || c > '9')
                  return {};
               value = value * 10 + (c - '0');
            }
            if (value > 255)
               return {};
            sub = static_cast<std::uint8_t>(value);
            s   = s.substr(0, pos);
         }

         if (s.starts_with('#'))
         {
            // A literal represents the tagged primary number only. The low
            // byte stays clear even when the caller supplies a suffix.
            if (s.size() != 17)
               return {};
            std::uint64_t value = 0;
            for (char c : s.substr(1))
            {
               auto digit = accountHex.find(c);
               if (digit == accountHex.npos)
                  return {};
               value = (value << 4) | digit;
            }
            if (!(value & accountHashFlag) || (value & 255))
               return {};
            return {s, value, sub};
         }

         if (!isAccountName(s))
            return {};
         return {s, 0, sub};
      }
   }  // namespace detail

   /// Validate an AccountNumber's text without running the arithmetic coder.
   constexpr bool isAccountNumberText(std::string_view text)
   {
      return text.empty() || !detail::parseAccount(text, detail::subaccountSeparator).name.empty();
   }

   constexpr std::uint64_t name_to_number(std::string_view name,
                                          std::string_view sep = detail::subaccountSeparator)
   {
      const auto parsed = detail::parseAccount(name, sep);
      if (parsed.name.empty())
         return 0;
      if (parsed.hash)
         return parsed.hash | parsed.sub;
      if (auto base = detail::compressAccount(parsed.name))
         return base | parsed.sub;
      constexpr auto mask = (std::uint64_t{1} << detail::accountPayloadBits) - 1;
      return detail::accountHashFlag | ((detail::accountHash(parsed.name) & mask) << 8) |
             parsed.sub;
   }

   /// Render an account number without a database. Only a registered
   /// account's full row can supply the spelling behind a hash.
   inline std::string number_to_name(std::uint64_t    input,
                                     std::string_view sep = detail::subaccountSeparator)
   {
      const auto base = input & ~std::uint64_t{255};
      if (!base)
         return {};
      std::string result;
      if (base & detail::accountHashFlag)
      {
         result = '#';
         for (int i = 60; i >= 0; i -= 4)
            result += detail::accountHex[(base >> i) & 15];
      }
      else
      {
         char buf[detail::maxAccountLength];
         auto name = detail::decompressAccount(base, buf);
         // Reject malformed streams and aliases with nonzero padding.
         if (!isAccountName(name) || detail::compressAccount(name) != base)
            return {};
         result = name;
      }
      if (auto sub = input & 255)
      {
         result += sep;
         result += std::to_string(sub);
      }
      return result;
   }
}  // namespace psibase
