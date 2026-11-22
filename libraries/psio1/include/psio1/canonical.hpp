#pragma once
// psio1/canonical.hpp -- makes every PSIO1_REFLECT'd type a canonical PSIO
// record (psio::reflect<T>, psio::Reflected<T>, psio::is_dwnc_v<T>) with no
// per-type code.
//
// Must be the first header that brings canonical PSIO into a translation
// unit: psio::reflect<T> only sees psio_reflect_helper overloads that are
// declared before <psio/reflect.hpp> or that ADL finds in T's own namespace,
// and the annotate<> partial specialization below must precede the first use
// of annotate<type<T>{}>.
#if defined(PSIO_REFLECT) || defined(PSIO_TYPE_ATTRS)
#error "<psio1/canonical.hpp> must be included before any canonical <psio/...> header"
#endif

#include <psio1/reflect.hpp>

#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>

namespace psio1::canonical_detail
{
   // Canonical reflection surface (see the list at the top of canonical
   // <psio/reflect.hpp>) derived from the legacy psio1::reflect<T> metadata.
   template <typename T, typename Members>
   struct impl;

   template <typename T, auto... M>
   struct impl<T, ::psio1::MemberList<M...>>
   {
      using type   = T;
      using legacy = ::psio1::reflect<T>;

      static constexpr bool is_reflected = true;
      // Backed by FixedString::buf, so name.data() is NUL-terminated as
      // canonical get_type_name() requires.
      static constexpr std::string_view name{legacy::name.c_str(), legacy::name.size()};
      static constexpr std::size_t      member_count = sizeof...(M);

      template <std::size_t... Is>
      static constexpr std::array<std::string_view, sizeof...(M)> make_names(
          std::index_sequence<Is...>) noexcept
      {
         // Bind a reference first.  legacy::data_member_names is declared
         // `const char* [] = {...}` inside a class template; indexing it
         // directly in a constant expression before its definition has been
         // instantiated fails in clang ("array without known bound").
         const auto& all = legacy::data_member_names;
         (void)all;
         return {std::string_view{all[Is]}...};
      }
      static constexpr std::array<std::string_view, sizeof...(M)> _names_array_ =
          make_names(std::make_index_sequence<sizeof...(M)>{});

      // Explicitly typed through std::tuple.  A `static constexpr auto`
      // variable template is not usable inside decltype() on clang >= 20,
      // and a recursive `auto`-returning selector over the M pack is
      // miscompiled by clang 22.
      using member_pointer_tuple = std::tuple<decltype(M)...>;

      template <std::size_t Idx>
      using member_pointer_type = std::tuple_element_t<Idx, member_pointer_tuple>;

      template <std::size_t Idx>
      static constexpr member_pointer_type<Idx> member_pointer =
          std::get<Idx>(member_pointer_tuple{M...});

      template <std::size_t Idx>
      static constexpr std::string_view member_name = _names_array_[Idx];

      template <std::size_t Idx>
      using member_type = std::remove_reference_t<
          decltype(std::declval<T&>().*std::declval<member_pointer_type<Idx>>())>;

      template <std::size_t Idx>
      static constexpr std::uint32_t field_number = static_cast<std::uint32_t>(Idx + 1);

      static constexpr std::optional<std::size_t> index_of(std::string_view name_) noexcept
      {
         for (std::size_t i = 0; i < member_count; ++i)
            if (_names_array_[i] == name_)
               return i;
         return std::nullopt;
      }

      static constexpr std::optional<std::size_t> index_of_field_number(std::uint32_t n) noexcept
      {
         if (n < 1 || n > member_count)
            return std::nullopt;
         return static_cast<std::size_t>(n - 1);
      }

      template <typename Obj, typename F>
      static constexpr bool visit_field_by_name(Obj& obj, std::string_view lookup_name, F&& fn)
      {
         std::size_t i = 0;
         (void)i;
         (void)obj;
         (void)fn;
         (void)lookup_name;
         return (... || (lookup_name == _names_array_[i++] && (std::invoke(fn, obj.*M), true)));
      }

      template <typename Obj, typename F>
      static constexpr bool visit_field_by_number(Obj& obj, std::uint32_t lookup_num, F&& fn)
      {
         std::uint32_t i = 0;
         (void)i;
         (void)obj;
         (void)fn;
         (void)lookup_num;
         return (... || (lookup_num == ++i && (std::invoke(fn, obj.*M), true)));
      }

      template <typename Obj, typename F, std::size_t... Is>
      static constexpr void for_each_field_impl(Obj& obj, F& fn, std::index_sequence<Is...>)
      {
         (void)obj;
         (void)fn;
         (std::invoke(fn, std::integral_constant<std::size_t, Is>{}, _names_array_[Is], obj.*M),
          ...);
      }

      template <typename Obj, typename F>
      static constexpr void for_each_field(Obj& obj, F&& fn)
      {
         for_each_field_impl(obj, fn, std::make_index_sequence<sizeof...(M)>{});
      }

      // Legacy proxy: holds the projection as a member instead of deriving
      // from it, but offers the same named accessors, get<I, &T::f>() and
      // psio_get_proxy() that canonical's _psio_record_proxy does.
      template <typename Projection>
      using proxy = typename legacy::template proxy<Projection>;
   };
}  // namespace psio1::canonical_detail

namespace psio
{
   // More constrained than canonical's unconstrained fallback, so it wins
   // for every psio1-reflected type; a canonical PSIO_REFLECT on the same
   // type (a non-template found by ADL) would win over this one.
   template <typename T>
      requires ::psio1::Reflected<T>
   constexpr ::psio1::canonical_detail::impl<T, typename ::psio1::reflect<T>::data_members>
   psio_reflect_helper(T*) noexcept
   {
      return {};
   }
}  // namespace psio

#include <psio/reflect.hpp>

#include <psio/annotate.hpp>

namespace psio
{
   // definitionWillNotChange() -> psio::definition_will_not_change, for all
   // psio1-reflected types at once (T is deduced from the type of V).
   template <typename T, type<T> V>
      requires ::psio1::reflect<T>::definitionWillNotChange
   inline constexpr auto annotate<V> = std::tuple{definition_will_not_change{}};
}  // namespace psio
