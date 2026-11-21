#pragma once

#include <psio/adapter.hpp>
#include <psio/reflect.hpp>

#include <span>
#include <string>
#include <string_view>

namespace psibase::detail
{
   // Presentation only: binary and key formats continue to use the reflected
   // DWNC u64. Name construction retains the SDK's existing normalization.
   template <typename Name>
   struct NameTextAdapter
   {
      static std::size_t packsize(const Name& value) { return value.str().size(); }
      static void encode(const Name& value, std::string& out) { out += value.str(); }
      static Name decode(std::span<const char> bytes)
      {
         return Name{std::string_view{bytes.data(), bytes.size()}};
      }
      static psio::codec_status validate(std::span<const char>) noexcept
      {
         return psio::codec_ok();
      }
      static psio::codec_status validate_strict(std::span<const char> bytes) noexcept
      {
         return validate(bytes);
      }
   };
}
