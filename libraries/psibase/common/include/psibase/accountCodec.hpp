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

   // XXH64 (xxHash, 64 bits) with seed 0, of the canonical spelling: the hash
   // of a name whose arithmetic code does not fit. PSIO's method codec uses
   // the same function. Bytes are read one at a time, so the result does not
   // depend on the machine's byte order and the function is constexpr.
   constexpr std::uint64_t accountHash(std::string_view s)
   {
      using U = std::uint64_t;
      constexpr U p1 = 0x9e3779b185ebca87ull, p2 = 0xc2b2ae3d27d4eb4full;
      constexpr U p3 = 0x165667b19e3779f9ull, p4 = 0x85ebca77c2b2ae63ull;
      constexpr U p5 = 0x27d4eb2f165667c5ull;
      auto read = [&](std::size_t at, unsigned n)
      {
         U word = 0;
         for (unsigned j = 0; j < n; ++j)
            word |= U{static_cast<unsigned char>(s[at + j])} << (j * 8);
         return word;
      };
      auto round = [](U acc, U input) { return std::rotl(acc + input * p2, 31) * p1; };
      auto merge = [&](U acc, U lane) { return (acc ^ round(0, lane)) * p1 + p4; };

      const std::size_t n = s.size();
      std::size_t       i = 0;
      U                 h = p5;
      if (n >= 32)
      {
         U v1 = p1 + p2, v2 = p2, v3 = 0, v4 = U{0} - p1;
         for (; i + 32 <= n; i += 32)
         {
            v1 = round(v1, read(i, 8));
            v2 = round(v2, read(i + 8, 8));
            v3 = round(v3, read(i + 16, 8));
            v4 = round(v4, read(i + 24, 8));
         }
         h = std::rotl(v1, 1) + std::rotl(v2, 7) + std::rotl(v3, 12) + std::rotl(v4, 18);
         h = merge(merge(merge(merge(h, v1), v2), v3), v4);
      }
      h += n;
      for (; i + 8 <= n; i += 8)
      {
         h ^= round(0, read(i, 8));
         h = std::rotl(h, 27) * p1 + p4;
      }
      if (i + 4 <= n)
      {
         h ^= read(i, 4) * p1;
         h = std::rotl(h, 23) * p2 + p3;
         i += 4;
      }
      for (; i < n; ++i)
      {
         h ^= U{static_cast<unsigned char>(s[i])} * p5;
         h = std::rotl(h, 11) * p1;
      }
      h ^= h >> 33;
      h *= p2;
      h ^= h >> 29;
      h *= p3;
      return h ^ (h >> 32);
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
