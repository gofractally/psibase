// numericBounds.hpp against exact arithmetic. A host program with no
// dependencies: it exits 0 when every check holds and prints the first few
// that do not.
//
// It is the suite's test EventsNumericBoundsTests (built with the native
// tests: libraries/psibase/native/tests/CMakeLists.txt), and by hand:
//
//   c++ -std=c++20 -O1 -I packages/user/Events/src \
//       packages/user/Events/test/numericBoundsTest.cpp -o numericBoundsTest
//
// The model of an index scan over a column: the rows are the values of the
// column's type, in order, and a comparison with a bound of another type is
// answered from the converted bound alone, the way REvents.cpp does:
//
//   x <  v   rows below the converted bound
//   x <= v   rows below it, and the bound itself when it is exactly v
//   x >  v   rows above it, and the bound itself when it is above v
//   x >= v   rows from the converted bound on
//   x =  v   the bound itself when it is exactly v
//
// What that selects must be what the exact comparison selects.

#include "numericBounds.hpp"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <random>
#include <vector>

using namespace UserService::numeric_bounds;

namespace
{
   int failures = 0;
   void fail(const char* what, double a, double b)
   {
      if (++failures <= 20)
         std::printf("FAILED %s: %.21g %.21g\n", what, a, b);
   }

   // Exact comparison of an int64 and a double (SQLite's sqlite3IntFloatCompare)
   int compare(std::int64_t i, double r)
   {
      if (r < -0x1p63)
         return 1;
      if (r >= 0x1p63)
         return -1;
      const auto y = static_cast<std::int64_t>(r);  // toward zero, in range
      if (i < y)
         return -1;
      if (i > y)
         return 1;
      const double s = r - static_cast<double>(y);  // the fraction: exact
      return s > 0 ? -1 : s < 0 ? 1 : 0;
   }
   int compare(double a, double b) { return a < b ? -1 : a > b ? 1 : 0; }

   // Whether the scan answers the row `x` for `x op v`, given the converted
   // bound `b` (the first row value not below v) and whether it is above v
   template <typename X>
   bool scanned(char op, X x, X b, bool above)
   {
      switch (op)
      {
         case ')':
            return x < b;
         case ']':
            return x < b || (!above && x == b);
         case '(':
            return x > b || (above && x == b);
         case '[':
            return x >= b;
         default:
            return !above && x == b;
      }
   }
   bool holds(char op, int cmp)
   {
      switch (op)
      {
         case ')':
            return cmp < 0;
         case ']':
            return cmp <= 0;
         case '(':
            return cmp > 0;
         case '[':
            return cmp >= 0;
         default:
            return cmp == 0;
      }
   }
   const char ops[] = {')', ']', '(', '[', '='};

   // A REAL64 column and an integer bound
   void doubles_and_integers(std::int64_t v, const std::vector<double>& rows)
   {
      const auto b = doubleAtOrAbove(v);
      // The bound is the first double not below v
      if (compare(v, b.value) > 0 || b.above != (compare(v, b.value) < 0))
         fail("doubleAtOrAbove is not at or above", static_cast<double>(v), b.value);
      const double below = std::nextafter(b.value, -std::numeric_limits<double>::infinity());
      if (compare(v, below) <= 0)
         fail("doubleAtOrAbove is not the first", static_cast<double>(v), b.value);
      for (double x : rows)
         for (char op : ops)
            if (scanned(op, x, b.value, b.above) != holds(op, -compare(v, x)))
               fail("REAL64 row and integer bound", x, static_cast<double>(v));
   }

   // A REAL32 column and a real bound
   void floats_and_doubles(double v, const std::vector<float>& rows)
   {
      const auto b = floatAtOrAbove(v);
      if (static_cast<double>(b.value) < v || b.above != (static_cast<double>(b.value) > v))
         fail("floatAtOrAbove is not at or above", v, b.value);
      if (b.value != -std::numeric_limits<float>::infinity())
      {
         const float below = std::nextafterf(b.value, -std::numeric_limits<float>::infinity());
         if (static_cast<double>(below) >= v)
            fail("floatAtOrAbove is not the first", v, b.value);
      }
      for (float x : rows)
         for (char op : ops)
            if (scanned(op, x, b.value, b.above) != holds(op, compare(static_cast<double>(x), v)))
               fail("REAL32 row and real bound", x, v);
   }

   // Exact comparison of a row number (unsigned) with a real and with an integer
   int compareRow(std::uint64_t n, double r)
   {
      if (r < 0)
         return 1;
      if (r >= 0x1p64)
         return -1;
      const auto y = static_cast<std::uint64_t>(r);  // toward zero, in range
      if (n < y)
         return -1;
      if (n > y)
         return 1;
      return r - static_cast<double>(y) > 0 ? -1 : 0;  // the fraction: exact
   }
   int compareRow(std::uint64_t n, std::int64_t i)
   {
      if (i < 0)
         return 1;
      const auto u = static_cast<std::uint64_t>(i);
      return n < u ? -1 : n > u ? 1 : 0;
   }
   // Whether boundRow admits the row
   bool admitted(char op, ValueKind kind, std::int64_t i, double r, std::uint64_t n)
   {
      std::uint64_t low = 0, high = ~std::uint64_t{0};
      return boundRow(op, kind, i, r, low, high) && low <= n && n <= high;
   }
   // A row number and a real bound
   void rows_and_doubles(double v, const std::vector<std::uint64_t>& rows)
   {
      for (char op : ops)
         for (std::uint64_t n : rows)
            if (admitted(op, ValueKind::real, 0, v, n) != holds(op, compareRow(n, v)))
               fail("row number and real bound", static_cast<double>(n), v);
   }
   // and an integer bound
   void rows_and_integers(std::int64_t v, const std::vector<std::uint64_t>& rows)
   {
      for (char op : ops)
         for (std::uint64_t n : rows)
            if (admitted(op, ValueKind::integer, v, 0, n) != holds(op, compareRow(n, v)))
               fail("row number and integer bound", static_cast<double>(n), static_cast<double>(v));
   }
   // NULL admits no row; what is no number comes after every number
   void rows_and_the_rest(const std::vector<std::uint64_t>& rows)
   {
      for (char op : ops)
         for (std::uint64_t n : rows)
         {
            if (admitted(op, ValueKind::null, 0, 0, n))
               fail("row number and NULL", static_cast<double>(n), op);
            if (admitted(op, ValueKind::other, 0, 0, n) != (op == ')' || op == ']'))
               fail("row number and a text", static_cast<double>(n), op);
         }
   }
}  // namespace

int main()
{
   std::mt19937_64 rng(20261201);
   const double    dinf = std::numeric_limits<double>::infinity();
   const float     finf = std::numeric_limits<float>::infinity();
   const auto      imin = std::numeric_limits<std::int64_t>::min();
   const auto      imax = std::numeric_limits<std::int64_t>::max();

   // Integers where a double cannot hold every one, and the ends
   std::vector<std::int64_t> integers{0, 1, -1, 2, 3, imin, imin + 1, imax, imax - 1};
   for (int bit = 50; bit < 63; ++bit)
      for (std::int64_t d = -5; d <= 5; ++d)
      {
         integers.push_back((std::int64_t{1} << bit) + d);
         integers.push_back(-(std::int64_t{1} << bit) + d);
      }
   for (std::int64_t d = 0; d < 3000; ++d)
   {
      integers.push_back(imax - d);
      integers.push_back(imin + d);
      integers.push_back(std::int64_t{9007199254740992} + d - 1500);
   }
   for (int i = 0; i < 20000; ++i)
      integers.push_back(static_cast<std::int64_t>(rng()) >> (rng() % 12));

   for (std::int64_t v : integers)
   {
      // The doubles around v
      std::vector<double> rows{-dinf, dinf, 0.0, 0x1p63, -0x1p63};
      double              x = static_cast<double>(v);
      double              lo = x, hi = x;
      for (int i = 0; i < 4; ++i)
      {
         rows.push_back(lo);
         rows.push_back(hi);
         lo = std::nextafter(lo, -dinf);
         hi = std::nextafter(hi, dinf);
      }
      doubles_and_integers(v, rows);
   }

   // Reals around floats: the floats themselves, the doubles next to them and
   // the points between, with last bytes of every value (0xff among them)
   std::vector<float> floats{0.0f, -0.0f, 1.0f, -1.0f, std::numeric_limits<float>::max(),
                             -std::numeric_limits<float>::max(), std::numeric_limits<float>::min(),
                             std::numeric_limits<float>::denorm_min(), finf, -finf, 16777216.0f, 16777215.0f};
   for (int i = 0; i < 40000; ++i)
   {
      std::uint32_t bits = static_cast<std::uint32_t>(rng());
      if (i % 4 == 0)
         bits |= 0xff;  // a mantissa that ends in ff: the next float carries
      if (i % 16 == 0)
         bits |= 0xffff;
      float f;
      std::memcpy(&f, &bits, 4);
      if (f == f)
         floats.push_back(f);
   }
   for (float f : floats)
   {
      std::vector<float> rows{-finf, finf, 0.0f, -0.0f};
      float              lo = f, hi = f;
      for (int i = 0; i < 3; ++i)
      {
         rows.push_back(lo);
         rows.push_back(hi);
         lo = std::nextafterf(lo, -finf);
         hi = std::nextafterf(hi, finf);
      }
      const double d    = f;
      const double next = std::nextafterf(f, finf), prev = std::nextafterf(f, -finf);
      for (double v : {d, std::nextafter(d, dinf), std::nextafter(d, -dinf), (d + next) / 2, (d + prev) / 2,
                       d * 1.0000001, d * 0.9999999})
         if (v == v)
            floats_and_doubles(v, rows);
   }
   for (double v : {1e300, -1e300, 3.5e38, -3.5e38, dinf, -dinf, 1e-50, -1e-50, 1e-320, -1e-320})
      floats_and_doubles(v, floats);

   // Row numbers and reals: fractions, the ends, and beyond them
   const auto                 umax = ~std::uint64_t{0};
   std::vector<std::uint64_t> rows{0, 1, 2, 3, 4, 5, umax, umax - 1, umax - 2047, umax - 2048,
                                   static_cast<std::uint64_t>(imax), static_cast<std::uint64_t>(imax) + 1,
                                   static_cast<std::uint64_t>(imax) - 1, std::uint64_t{1} << 53,
                                   (std::uint64_t{1} << 53) + 1, (std::uint64_t{1} << 53) + 2};
   for (int i = 0; i < 2000; ++i)
      rows.push_back(rng() >> (rng() % 64));
   std::vector<double> reals{2.5, -2.5, 0.5, -0.5, 0.0, -0.0, 2.0, 3.0, 1e19, -1e19, 2e19, 0x1p63, -0x1p63,
                             0x1p64, std::nextafter(0x1p64, 0.0), std::nextafter(0x1p64, dinf),
                             std::nextafter(0x1p63, 0.0), std::nextafter(-0x1p63, 0.0),
                             std::nextafter(-0x1p63, -dinf), dinf, -dinf, 1e300, -1e300, 0x1p53 + 2, 4.9e-324};
   for (int i = 0; i < 4000; ++i)
   {
      reals.push_back(std::ldexp(static_cast<double>(rng()), -static_cast<int>(rng() % 70)));
      reals.push_back(static_cast<double>(rows[rng() % rows.size()]) + (static_cast<int>(rng() % 5) - 2) * 0.25);
   }
   for (double v : reals)
      rows_and_doubles(v, rows);
   std::vector<std::int64_t> bounds{0, 1, 2, 3, -1, -2, imin, imin + 1, imax, imax - 1};
   for (int i = 0; i < 4000; ++i)
   {
      bounds.push_back(static_cast<std::int64_t>(rng()) >> (rng() % 63));
      bounds.push_back(static_cast<std::int64_t>(rows[rng() % rows.size()] + rng() % 3 - 1));
   }
   for (std::int64_t v : bounds)
      rows_and_integers(v, rows);
   rows_and_the_rest(rows);

   // The reported cases, by name
   {
      const auto b = doubleAtOrAbove(9007199254740993);
      if (!(b.value == 9007199254740994.0 && b.above))
         fail("9007199254740993 is below 9007199254740994.0", b.value, b.above);
      const auto top = doubleAtOrAbove(imax);
      if (!(top.value == 0x1p63 && top.above))
         fail("INT64_MAX is below 2^63", top.value, top.above);
      // ROWID < 2.5 is ROWID <= 2, and ROWID > 2.5 is ROWID >= 3
      std::uint64_t low = 0, high = ~std::uint64_t{0};
      if (!(boundRow(')', ValueKind::real, 0, 2.5, low, high) && low == 0 && high == 2))
         fail("ROWID < 2.5 is ROWID <= 2", static_cast<double>(low), static_cast<double>(high));
      high = ~std::uint64_t{0};
      if (!(boundRow('(', ValueKind::real, 0, 2.5, low, high) && low == 3 && high == ~std::uint64_t{0}))
         fail("ROWID > 2.5 is ROWID >= 3", static_cast<double>(low), static_cast<double>(high));
      float ends_in_ff;
      const std::uint32_t bits = 0x3f8000ff;
      std::memcpy(&ends_in_ff, &bits, 4);
      const double between = (static_cast<double>(ends_in_ff) + std::nextafterf(ends_in_ff, finf)) / 2;
      const auto   f       = floatAtOrAbove(between);
      if (!(f.value == std::nextafterf(ends_in_ff, finf) && f.above))
         fail("the float after one whose last byte is ff", f.value, between);
   }

   if (failures)
   {
      std::printf("%d checks failed\n", failures);
      return 1;
   }
   std::printf("numeric bounds: all checks hold\n");
   return 0;
}
