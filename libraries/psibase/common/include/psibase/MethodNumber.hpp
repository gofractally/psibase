#pragma once
#include <psio/adapter.hpp>
#include <psio/compress_name.hpp>
#include <psio/reflect.hpp>

#include <compare>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <span>
#include <string>
#include <string_view>
#include <utility>

namespace psibase
{
   /// A method number or name
   ///
   /// Method identifiers are 1 to 256 ASCII letters, digits or underscores.
   /// ASCII case folds to lowercase. The PSIO model encodes common components
   /// and literal characters into 63 bits. If the name does not fit, bit 63
   /// marks a XXH64 of its canonical spelling. The diagnostic text of such
   /// a value is # and 13 lowercase base32 characters. The text round trips
   /// to the original ID. A schema can supply the full method spelling.
   ///
   /// The empty name `""` is value 0.
   ///
   /// In every binary format a method is its 64-bit value: 8 bytes,
   /// little-endian, in PSSZ; 8 bytes, big-endian, as a key. In JSON it is
   /// its name, and in a schema it is the custom type `MethodNumber` over
   /// that record.
   struct MethodNumber
   {
      /// Number form
      uint64_t value = 0;

      /// Construct the empty name
      constexpr MethodNumber() : value(0) {}

      /// Construct from 64-bit value
      ///
      /// This doesn't do any checking; if `value` isn't valid, then
      /// [str] returns an empty string.
      constexpr explicit MethodNumber(uint64_t v) : value(v) {}

      /// Construct from string (name)
      ///
      /// Invalid text gives zero.
      constexpr explicit MethodNumber(std::string_view s) : value(psio::detail::method_to_number(s))
      {
      }

      /// Get string (name)
      std::string str() const { return psio::detail::number_to_method(value); }

      /// Comparisons
      ///
      /// Compares by 64-bit `value`. This does not sort by the
      /// string (name) form.
      auto operator<=>(const MethodNumber&) const = default;
      PSIO_REFLECT(MethodNumber, definitionWillNotChange(), value)
   };

   /// Maps a method's name to its [MethodNumber]
   ///
   /// The hash `psio::reflect<T>::index_of_method_hash` looks a method up
   /// by.
   struct MethodNumberOf
   {
      constexpr std::uint64_t operator()(std::string_view name) const
      {
         return MethodNumber{name}.value;
      }
   };

   namespace detail
   {
      template <typename T, std::size_t... I>
      constexpr bool everyMethodHasNumber(std::index_sequence<I...>)
      {
         return ((MethodNumber{psio::reflect<T>::template method_name<I>}.value != 0) && ...);
      }
   }  // namespace detail

   /// Whether every reflected method of `T` has a number
   ///
   /// A name the method codec refuses (one of more than 256 characters,
   /// say) is the number 0, which is also the empty name and what any
   /// text that names no method reads as. A method of that number would
   /// be the one every such text finds.
   template <typename T>
   inline constexpr bool everyMethodHasNumber =
       detail::everyMethodHasNumber<T>(std::make_index_sequence<psio::reflect<T>::method_count>{});

   /// The methods of `T` are told apart by their numbers, or this does
   /// not compile
   ///
   /// `T` is what a number is looked up in: a service (its actions) or
   /// the events of one kind of a service. No method of it has the number
   /// 0 ([everyMethodHasNumber]), and no two have one number: two names
   /// that differ only in upper and lower case, or two names with one
   /// hash. The second is the refusal of PSIO's table of the numbers
   /// (`psio: two names of one type collide under the supplied hash`).
   template <typename T>
   constexpr void requireDistinctMethodNumbers()
   {
      static_assert(everyMethodHasNumber<T>,
                    "psibase: a reflected method has no number (its name is the number 0): the "
                    "method codec does not take the name");
      static_cast<void>(
          psio::reflect<T>::template index_of_method_hash<MethodNumberOf>(std::uint64_t{0}));
   }

   /// The text form of a [MethodNumber]: its name.
   ///
   /// Writing produces [MethodNumber::str]. Reading accepts every spelling
   /// that names a method: the written form, and an identifier as it appears
   /// in source (`setCode`), which compresses, or falls back to its hash,
   /// exactly as `MethodNumber{"setCode"}` does. It rejects text that names
   /// no method: a character outside the method alphabet, and a `#` form
   /// that is not the 13 base32 characters `str()` writes for a hashed name.
   struct MethodNumberText
   {
      static constexpr std::string_view schema_id = "MethodNumber";

      static std::size_t packsize(const MethodNumber& value) { return value.str().size(); }
      static void encode(const MethodNumber& value, std::string& out) { out += value.str(); }
      static MethodNumber decode(std::span<const char> text)
      {
         return MethodNumber{std::string_view{text.data(), text.size()}};
      }
      static psio::codec_status validate(std::span<const char> text) noexcept
      {
         const std::string_view name{text.data(), text.size()};
         if (name.empty())
            return psio::codec_ok();
         const MethodNumber method{name};
         const bool         ok = name[0] == '#' ? method.str() == name : method.value != 0;
         if (ok)
            return psio::codec_ok();
         return psio::codec_fail("MethodNumber: not a method name", 0, "MethodNumber");
      }
      static psio::codec_status validate_strict(std::span<const char> text) noexcept
      {
         return validate(text);
      }
   };

   inline namespace literals
   {
      inline constexpr psibase::MethodNumber operator""_m(const char* s, std::size_t size)
      {
         auto num = psibase::MethodNumber(std::string_view{s, size});
         if (not num.value)
         {
            std::abort();  // failed_to_compress_name
         }
         return num;
      }
   }  // namespace literals
}  // namespace psibase

PSIO_ADAPTER(psibase::MethodNumber, psio::text_category, psibase::MethodNumberText)
