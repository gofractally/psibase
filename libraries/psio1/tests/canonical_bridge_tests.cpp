// Types declared with the in-tree PSIO1_REFLECT grammar must work as canonical
// PSIO records, encoded as PSSZ at their type-derived width, with no per-type
// code. Exit status 0 means every check passed.
#include <psio1/canonical.hpp>

#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <cstdint>
#include <cstdio>
#include <optional>
#include <span>
#include <string>
#include <tuple>
#include <variant>
#include <vector>

namespace app
{
   // In-class reflection, private members, DWNC.
   class Inner
   {
      std::uint64_t value_ = 0;
      std::uint32_t tag_   = 0;

     public:
      Inner() = default;
      Inner(std::uint64_t v, std::uint32_t t) : value_(v), tag_(t) {}
      std::uint64_t value() const { return value_; }
      std::uint32_t tag() const { return tag_; }
      friend bool   operator==(const Inner&, const Inner&) = default;
      PSIO1_REFLECT(Inner, definitionWillNotChange(), value_, tag_)
   };

   // Namespace-scope reflection with optional / vector / variant members.
   struct Msg
   {
      Inner                                    a;
      std::string                              s;
      std::vector<Inner>                       v;
      std::variant<std::uint32_t, std::string> var;
      std::optional<std::uint32_t>             o;
      friend bool operator==(const Msg&, const Msg&) = default;
   };
   PSIO1_REFLECT(Msg, a, s, v, var, o)

   // Service-like class: methods only, zero data members.
   struct Svc
   {
      void          act(std::uint32_t, std::string) {}
      std::uint32_t get() const { return 0; }
      PSIO1_REFLECT(Svc, method(act, amount, memo), method(get))
   };

   // Evolution pair: V2 appends one optional.
   struct V1
   {
      std::uint32_t id = 0;
      std::string   name;
   };
   PSIO1_REFLECT(V1, id, name)
   struct V2
   {
      std::uint32_t              id = 0;
      std::string                name;
      std::optional<std::string> note;
   };
   PSIO1_REFLECT(V2, id, name, note)

   // PSIO1_REFLECT_TYPENAME names a type; it does not reflect it.
   struct OnlyNamed
   {
      int x;
   };
   PSIO1_REFLECT_TYPENAME(OnlyNamed)

   struct Projection
   {
      template <std::uint32_t I, auto M>
      std::uint32_t get() const
      {
         return I;
      }
   };
}  // namespace app

using Args = std::tuple<std::uint32_t, std::string, std::optional<app::Inner>>;

static_assert(psio::Reflected<app::Inner>);
static_assert(psio::Reflected<app::Msg>);
static_assert(psio::Reflected<app::Svc>);
static_assert(!psio::Reflected<app::OnlyNamed>);
static_assert(!psio::Reflected<std::string>);
static_assert(!psio::Reflected<int>);
static_assert(psio::is_dwnc_v<app::Inner>);
static_assert(!psio::is_dwnc_v<app::Msg>);
static_assert(!psio::is_dwnc_v<int>);
static_assert(psio::reflect<app::Svc>::member_count == 0);
static_assert(psio::reflect<app::Msg>::member_count == 5);
static_assert(psio::reflect<app::Msg>::name == "Msg");
static_assert(psio::reflect<app::Msg>::member_name<1> == "s");
static_assert(psio::reflect<app::Msg>::member_pointer<1> == &app::Msg::s);
static_assert(std::is_same_v<psio::reflect<app::Msg>::member_type<4>, std::optional<std::uint32_t>>);
static_assert(std::is_same_v<psio::reflect<app::Inner>::member_type<0>, std::uint64_t>);
static_assert(psio::reflect<app::Msg>::field_number<2> == 3);
static_assert(psio::reflect<app::Msg>::index_of("var") == 3);
static_assert(!psio::reflect<app::Msg>::index_of("nope"));
static_assert(psio::reflect<app::Msg>::index_of_field_number(5) == 4);
static_assert(!psio::reflect<app::Svc>::index_of_field_number(1));
static_assert(std::is_same_v<psio::reflect<app::Msg>::type, app::Msg>);
// An appended optional must not change the lineage's type-derived width.
static_assert(psio::auto_pssz_width_v<app::V1> == psio::auto_pssz_width_v<app::V2>);

static int failures = 0;
#define CHECK(cond)                                            \
   do                                                          \
   {                                                           \
      if (!(cond))                                             \
      {                                                        \
         ++failures;                                           \
         std::printf("FAILED line %d: %s\n", __LINE__, #cond); \
      }                                                        \
   } while (0)

template <typename T>
static bool roundTrip(const T& value)
{
   std::vector<char>     bytes = psio::encode(psio::pssz{}, value);
   std::span<const char> s(bytes);
   if (psio::size_of(psio::pssz{}, value) != bytes.size())
      return false;
   if (!psio::validate<T>(psio::pssz{}, s).ok())
      return false;
   bool unknown = true;
   if (!psio::validate_pssz_compatible<T>(psio::pssz{}, s, unknown).ok() || unknown)
      return false;
   T back = psio::decode<T>(psio::pssz{}, s);
   return back == value && psio::encode(psio::pssz{}, back) == bytes;
}

int main()
{
   // Round trips.
   CHECK(roundTrip(app::Inner{42, 7}));
   CHECK(psio::encode(psio::pssz{}, app::Inner{42, 7}).size() == 12);  // DWNC: no header
   CHECK(roundTrip(app::Msg{}));
   CHECK(roundTrip(app::Msg{{1, 2}, "hello", {{3, 4}, {5, 6}}, std::string("alt"), 9}));
   CHECK(roundTrip(app::Msg{{1, 2}, "", {}, std::uint32_t{5}, std::nullopt}));
   CHECK(roundTrip(Args{}));
   CHECK(roundTrip(Args{1, "memo", app::Inner{8, 9}}));

   // Truncated input is rejected by the checked path.
   {
      auto bytes =
          psio::encode(psio::pssz{}, app::Msg{{1, 2}, "hello", {{3, 4}}, std::uint32_t{1}, 9});
      bytes.resize(bytes.size() / 2);
      CHECK(!psio::validate<app::Msg>(psio::pssz{}, std::span<const char>(bytes)).ok());
   }

   // Zero-field (methods-only) class.
   {
      auto bytes = psio::encode(psio::pssz{}, app::Svc{});
      CHECK(psio::validate<app::Svc>(psio::pssz{}, std::span<const char>(bytes)).ok());
      (void)psio::decode<app::Svc>(psio::pssz{}, std::span<const char>(bytes));
   }

   // Reflection walkers.
   {
      app::Msg    m{{1, 2}, "hello", {}, std::uint32_t{0}, 3};
      std::size_t count = 0;
      std::string names;
      psio::reflect<app::Msg>::for_each_field(m, [&](auto idx, std::string_view n, auto&)
                                              {
                                                 CHECK(idx.value == count);
                                                 ++count;
                                                 names += n;
                                              });
      CHECK(count == 5 && names == "asvvaro");
      bool hit = false;
      CHECK(psio::reflect<app::Msg>::visit_field_by_name(
          m, "s", [&](auto& f) { hit = std::is_same_v<decltype(f), std::string&>; }));
      CHECK(hit);
      CHECK(!psio::reflect<app::Msg>::visit_field_by_name(m, "zz", [](auto&) {}));
      hit = false;
      CHECK(psio::reflect<app::Msg>::visit_field_by_number(
          m, 2, [&](auto& f) { hit = std::is_same_v<decltype(f), std::string&>; }));
      CHECK(hit);
      CHECK(!psio::reflect<app::Msg>::visit_field_by_number(m, 6, [](auto&) {}));
      psio::reflect<app::Msg>::proxy<app::Projection> p;
      CHECK(p.s() == 1 && p.o() == 4);
   }

   // Canonical record view over bridged reflection.
   {
      app::Msg m{{11, 22}, "hello", {}, std::uint32_t{0}, 3};
      auto     bytes = psio::encode(psio::pssz{}, m);
      psio::view<app::Msg, psio::pssz, psio::storage::const_borrow> v{
          std::span<const char>(bytes)};
      CHECK(v.get<0>().get<0>() == 11);
      CHECK(v.get<0>().get<1>() == 22);
   }

   // Evolution: V2 = V1 + appended optional.
   {
      app::V1 v1{7, "abc"};
      app::V2 v2none{7, "abc", std::nullopt};
      app::V2 v2some{7, "abc", "extra"};
      auto    b1     = psio::encode(psio::pssz{}, v1);
      auto    b2none = psio::encode(psio::pssz{}, v2none);
      auto    b2some = psio::encode(psio::pssz{}, v2some);

      // Trailing None is pruned: identical bytes.
      CHECK(b1 == b2none);
      CHECK(b2some.size() > b1.size());

      // Old bytes, new reader.
      bool unknown = true;
      CHECK(psio::validate_pssz_compatible<app::V2>(psio::pssz{}, std::span<const char>(b1), unknown)
                .ok());
      CHECK(!unknown);
      auto up = psio::decode<app::V2>(psio::pssz{}, std::span<const char>(b1));
      CHECK(up.id == 7 && up.name == "abc" && !up.note);

      // New bytes, old reader.
      unknown = false;
      CHECK(psio::validate_pssz_compatible<app::V1>(psio::pssz{}, std::span<const char>(b2some),
                                                    unknown)
                .ok());
      CHECK(unknown);
      auto down = psio::decode<app::V1>(psio::pssz{}, std::span<const char>(b2some));
      CHECK(down.id == 7 && down.name == "abc");
      CHECK(psio::encode(psio::pssz{}, down) == b1);

      // Same rule for tuples (action arguments).
      using A1 = std::tuple<std::uint32_t, std::string>;
      using A2 = std::tuple<std::uint32_t, std::string, std::optional<app::Inner>>;
      CHECK(psio::encode(psio::pssz{}, A1{1, "x"}) ==
            psio::encode(psio::pssz{}, A2{1, "x", std::nullopt}));
   }

   if (failures == 0)
      std::printf("psio1 canonical bridge: all checks passed\n");
   return failures;
}
