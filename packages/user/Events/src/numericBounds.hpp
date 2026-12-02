#pragma once

// The bounds an SQL comparison puts on a column of another numeric type.
//
// SQLite compares an integer and a real by their exact values. An index scan
// has keys of the column's own type, so a bound of another type is turned
// into the first value of the column's type that is not below it, with a
// note of whether that value is the bound itself or above it. These are the
// conversions; they depend on nothing, so that they can be checked against
// exact arithmetic on the host (test/numericBoundsTest.cpp).

#include <cmath>
#include <cstdint>
#include <limits>

namespace UserService::numeric_bounds
{
   // The first double that is not below `value`, and whether it is above it.
   struct DoubleBound
   {
      double value;
      bool   above;
   };
   inline DoubleBound doubleAtOrAbove(std::int64_t value)
   {
      // Round to nearest: within one unit in the last place of `value`
      const double nearest = static_cast<double>(value);
      // 2^63 is above every int64, and is not converted back (that is not defined)
      if (nearest >= 0x1p63)
         return {nearest, true};
      const auto back = static_cast<std::int64_t>(nearest);
      if (back < value)
         return {std::nextafter(nearest, std::numeric_limits<double>::infinity()), true};
      return {nearest, back > value};
   }

   // The first float that is not below `value`, and whether it is above it.
   // `value` is not a NaN. Above every finite float that is +infinity, which
   // is a value a column can hold.
   struct FloatBound
   {
      float value;
      bool  above;
   };
   inline FloatBound floatAtOrAbove(double value)
   {
      constexpr float most = std::numeric_limits<float>::max();
      constexpr float inf  = std::numeric_limits<float>::infinity();
      if (value > most)
         return {inf, value != std::numeric_limits<double>::infinity()};
      if (value < -most)
      {
         if (value == -std::numeric_limits<double>::infinity())
            return {-inf, false};
         return {-most, true};
      }
      // In the range of a float: the conversion is defined, and rounds
      auto nearest = static_cast<float>(value);
      if (static_cast<double>(nearest) < value)
         nearest = std::nextafterf(nearest, inf);
      return {nearest, static_cast<double>(nearest) != value};
   }

   // A bound on a row's number, as SQL compares a row number with a value.
   // A row number is a whole number from 0 up (64 bits, unsigned). A value
   // that is not a whole number admits the rows on its side of it
   // (n < 2.5 is n <= 2; n > 2.5 is n >= 3; n = 2.5 is no row); NULL admits
   // none (no comparison with it holds); a text that is no number, and a
   // blob, come after every number. (A text that is a number has been made
   // that number by whoever calls: a row number has integer affinity.)
   enum class ValueKind
   {
      null,
      integer,  // `integer` is the value
      real,     // `real` is, and is not a NaN
      other,    // text that is no number, or a blob
   };
   // `op`: '=' for equal, ')' for <, ']' for <=, '(' for >, '[' for >=.
   // Narrows [low, high] to the rows the comparison admits; false: none.
   // (True does not say that low <= high.)
   inline bool boundRow(char           op,
                        ValueKind      kind,
                        std::int64_t   integer,
                        double         real,
                        std::uint64_t& low,
                        std::uint64_t& high)
   {
      constexpr std::uint64_t most  = ~std::uint64_t{0};
      const bool              upper = op == ')' || op == ']';  // n < or <= the value
      // The comparison with a whole number `u`, or with the point just
      // above it (`u` and a fraction)
      auto whole = [&](std::uint64_t u, bool andAFraction)
      {
         switch (op)
         {
            case '=':
               if (andAFraction)
                  return false;
               low  = low > u ? low : u;
               high = high < u ? high : u;
               return true;
            case ')':
               if (!andAFraction)
               {
                  if (u == 0)
                     return false;
                  --u;
               }
               high = high < u ? high : u;
               return true;
            case ']':
               high = high < u ? high : u;
               return true;
            case '[':
               if (!andAFraction)
               {
                  low = low > u ? low : u;
                  return true;
               }
               [[fallthrough]];
            case '(':
               if (u == most)
                  return false;
               ++u;
               low = low > u ? low : u;
               return true;
         }
         return true;
      };
      switch (kind)
      {
         case ValueKind::null:
            return false;
         case ValueKind::integer:
            // below every row number: every row is after it
            if (integer < 0)
               return !upper && op != '=';
            return whole(static_cast<std::uint64_t>(integer), false);
         case ValueKind::real:
         {
            if (real < 0)
               return !upper && op != '=';
            // 2^64 and beyond: after every row number
            if (real >= 0x1p64)
               return upper;
            // (in the range of the conversion: 0 <= real < 2^64)
            const double below = std::floor(real);
            return whole(static_cast<std::uint64_t>(below), below != real);
         }
         case ValueKind::other:
            return upper;
      }
      return true;
   }
}  // namespace UserService::numeric_bounds
