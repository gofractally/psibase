#pragma once

#include <psibase/accountModel.hpp>
#include <psio/compress_name.hpp>

#include <bit>
#include <cstdint>
#include <cstring>
#include <string_view>

namespace psibase::detail
{
   inline constexpr unsigned      maxAccountLength   = 24;
   inline constexpr unsigned      accountPayloadBits = 55;
   inline constexpr std::uint64_t accountHashFlag    = std::uint64_t{1} << 63;

   // In the model, symbol zero starts the history and terminates the name.
   inline constexpr std::string_view accountSymbols = "eaorintsldhmcuygbpkw-f12v0j3z9x47856q";

   // The same function as PSIO's method fallback. Each 8-byte word of a
   // validated account uses a different SeaHash lane (at most three).
   constexpr std::uint64_t accountHash(std::string_view s)
   {
      using U = std::uint64_t;
      if (std::is_constant_evaluated() || std::endian::native != std::endian::little ||
          s.size() < 8 || s.size() > maxAccountLength)
         return psio::detail::seahash(s);

      auto mix = [](U x)
      {
         constexpr U p = 0x6eed0e9da4d94a4full;
         x *= p;
         x ^= (x >> 32) >> (x >> 60);
         return x * p;
      };
      auto word = [](const char* p)
      {
         U x;
         std::memcpy(&x, p, sizeof(x));
         return x;
      };

      U    a = 0x16f11fe89b0d677cull, b = 0xb480a793d8e6c86cull;
      U    c = 0x6fe2e5aaf078ebc9ull, d = 0x14f994a4c5259381ull;
      auto n = s.size();
      // Discard any overlap with the preceding word. Never read beyond s.
      U tail = word(s.data() + n - 8) >> (((8 - n % 8) % 8) * 8);
      a      = mix(a ^ word(s.data()));
      if (n > 8)
         b = mix(b ^ (n > 16 ? word(s.data() + 8) : tail));
      if (n > 16)
         c = mix(c ^ tail);
      return mix(a ^ b ^ c ^ d ^ n);
   }

   // Read the packed model in place. A row holds 38 four-bit exponents
   // (even symbol in the low nibble) and a little-endian frequency sum.
   struct AccountRowModel
   {
      const std::uint8_t* data;

      constexpr explicit AccountRowModel(unsigned previous)
          : data(accountModel.data() + previous * 21)
      {
      }

      constexpr unsigned total() const { return data[19] + (data[20] << 8); }

      constexpr unsigned weight(unsigned i) const
      {
         return 1u << ((data[i / 2] >> (4 * (i % 2))) & 15);
      }

      constexpr unsigned start(unsigned i) const
      {
         unsigned result = 0;
         for (unsigned j = 0; j < i / 2; ++j)
         {
            auto pair = data[j];
            result += (1u << (pair & 15)) + (1u << (pair >> 4));
         }
         if (i % 2)
            result += 1u << (data[i / 2] & 15);
         return result;
      }
   };

   struct AccountInterval
   {
      static constexpr std::uint32_t quarter = 1u << 30;
      static constexpr std::uint32_t half    = 2 * quarter;
      std::uint32_t                  low     = 0;
      std::uint32_t                  high    = UINT32_MAX;

      constexpr std::uint64_t width() const { return std::uint64_t{high} - low + 1; }

      // The initial width is 2^32. Use 64 bits before both products.
      constexpr void narrow(unsigned start, unsigned end, unsigned total)
      {
         const auto range = width();
         high             = static_cast<std::uint32_t>(low + range * end / total - 1);
         low              = static_cast<std::uint32_t>(low + range * start / total);
      }

      constexpr bool canShift() const
      {
         return high < half || low >= half || (low >= quarter && high < 3 * quarter);
      }

      constexpr bool underflow() const { return low < half && high >= half; }

      constexpr void shift()
      {
         if (underflow())
         {
            low -= quarter;
            high -= quarter;
         }
         low <<= 1;
         high = (high << 1) | 1;
      }
   };

   // For a validated spelling, emit the 55-bit payload left aligned above
   // the subaccount byte. Zero signals overflow and is never a valid code.
   constexpr std::uint64_t compressAccount(std::string_view s)
   {
      AccountInterval range;
      std::uint64_t   bits   = 0;
      unsigned        shifts = 0, pending = 0, previous = 0;
      auto            emit = [&](bool bit)
      {
         bits = (bits << 1) | bit;
         while (pending)
         {
            bits = (bits << 1) | !bit;
            --pending;
         }
      };

      for (std::size_t i = 0; i <= s.size(); ++i)
      {
         unsigned symbol = i == s.size() ? 0 : static_cast<unsigned>(accountSymbols.find(s[i]) + 1);
         AccountRowModel row(previous);
         unsigned        start = row.start(symbol);
         range.narrow(start, start + row.weight(symbol), row.total());
         previous = symbol;
         while (range.canShift())
         {
            // Every shift emits or defers one bit. Finalization adds two.
            if (++shifts > accountPayloadBits - 2)
               return 0;
            if (range.underflow())
               ++pending;
            else
               emit(range.low >= AccountInterval::half);
            range.shift();
         }
      }
      ++pending;
      emit(range.low >= AccountInterval::quarter);
      return bits << (63 - shifts - 2);
   }

   // The caller checks grammar and canonical re-encoding before publishing
   // the result. Invalid integers cannot force a scan beyond the name limit.
   constexpr std::string_view decompressAccount(std::uint64_t base, char (&out)[maxAccountLength])
   {
      AccountInterval range;
      std::uint32_t   code     = static_cast<std::uint32_t>(base >> 31);
      std::uint64_t   tail     = base << 33;
      unsigned        previous = 0;
      for (unsigned i = 0; i <= maxAccountLength; ++i)
      {
         AccountRowModel row(previous);
         auto scaled = ((std::uint64_t{code} - range.low + 1) * row.total() - 1) / range.width();
         unsigned symbol = 0;
         unsigned start  = 0;
         unsigned end    = row.weight(0);
         while (end <= scaled)
         {
            if (++symbol > accountSymbols.size())
               return {};
            start = end;
            end += row.weight(symbol);
         }
         if (symbol == 0)
            return {out, i};
         if (i == maxAccountLength)
            return {};
         out[i]   = accountSymbols[symbol - 1];
         previous = symbol;
         range.narrow(start, end, row.total());
         while (range.canShift())
         {
            if (range.underflow())
               code -= AccountInterval::quarter;
            range.shift();
            code = (code << 1) | static_cast<std::uint32_t>(tail >> 63);
            tail <<= 1;
         }
      }
      return {};
   }
}  // namespace psibase::detail
