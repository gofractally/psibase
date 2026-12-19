#pragma once

#include <psibase/name.hpp>
#include <span>
#include <utility>
#include <vector>

namespace SystemService::AccountIndex
{
   // A set in service table 3, index 0. Three base-38 digits per big-endian
   // word, padded with trailing zero digits only in the final word. An
   // optional last word 1..255 sorts numbered children just after the
   // parent, before any longer base (whose next word is at least 38^2).
   inline constexpr std::uint16_t table = 3;

   inline std::vector<char> key(std::string_view base, std::uint8_t sub = 0)
   {
      std::vector<char> out;
      out.reserve(2 * ((base.size() + 2) / 3 + (sub != 0)));
      for (std::size_t i = 0; i < base.size(); i += 3)
      {
         unsigned word = 0;
         for (unsigned j = 0; j < 3; ++j)
         {
            word *= 38;
            if (i + j < base.size())
               word += psibase::detail::accountAlphabet.find(base[i + j]) + 1;
         }
         out.push_back(char(word >> 8));
         out.push_back(char(word));
      }
      if (sub)
      {
         out.push_back(0);
         out.push_back(char(sub));
      }
      return out;
   }

   // Exclusive upper bound of a non-empty prefix. Step over every
   // possible completion of the last partial word.
   inline std::vector<char> upper(std::string_view prefix)
   {
      auto out = key(prefix);
      if (out.empty())
         return out;
      constexpr unsigned step[] = {1, 38 * 38, 38};
      unsigned word = 256 * std::uint8_t(out[out.size() - 2]) + std::uint8_t(out.back());
      word += step[prefix.size() % 3];
      out[out.size() - 2] = char(word >> 8);
      out.back()          = char(word);
      return out;
   }

   inline std::pair<std::string, std::uint8_t> decode(std::span<const char> bytes)
   {
      if (bytes.size() % 2 || bytes.size() > 18)
         return {};
      std::string  base;
      std::uint8_t sub = 0;
      bool padding = false;
      while (!bytes.empty())
      {
         unsigned word = 256 * std::uint8_t(bytes[0]) + std::uint8_t(bytes[1]);
         bytes = bytes.subspan(2);
         if (bytes.empty() && word > 0 && word < 256)
         {
            sub = word;
            break;
         }
         if (word < 38 * 38 || word >= 38 * 38 * 38)
            return {};
         for (auto place : {38 * 38, 38, 1})
         {
            auto digit = word / place % 38;
            if (!digit)
               padding = true;
            else if (padding)
               return {};
            else
               base.push_back(psibase::detail::accountAlphabet[digit - 1]);
         }
      }
      if (!psibase::isAccountName(base))
         return {};
      return {std::move(base), sub};
   }
}  // namespace SystemService::AccountIndex
