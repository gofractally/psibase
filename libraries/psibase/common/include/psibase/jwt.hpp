#pragma once

#include <optional>
#include <psibase/check.hpp>
#include <psio/json.hpp>
#include <span>
#include <string>
#include <string_view>

namespace psibase
{
   using JWTKey = std::span<const char>;

   std::string                encodeJWT(const JWTKey&, std::string_view json);
   std::optional<std::string> decodeJWT(const JWTKey&, std::string_view token);

   /// What a value of a token's form says, and whether the key signed it.
   struct ParsedJWT
   {
      /// The payload as it was written. NOT TO BE BELIEVED unless
      /// `signedByKey`: anybody can write one.
      std::string payload;
      bool        signedByKey = false;
   };
   /// Reads a value of the form `encodeJWT` writes: three parts, of which
   /// the first is this library's header and the second is base64url.
   /// Nothing for any other value. Whether the third part is `key`'s
   /// signature of the first two is SAID, not required: `decodeJWT` is
   /// this reading with the signature required.
   ///
   /// For a caller that has to tell a token that is not taken from what
   /// is no token at all (gofractally/psibase#2817): a token made under
   /// another key has the form, and whoever holds it should be told that
   /// it is not taken.
   std::optional<ParsedJWT> parseJWT(const JWTKey&, std::string_view token);

   template <typename T>
   std::optional<T> decodeJWT(const JWTKey& key, std::string_view token)
   {
      auto result = decodeJWT(key, token);
      // A token whose payload is not a T is not a token
      T value;
      if (result &&
          psio::decode_json_checked(psio::ijson{}, std::span<const char>{*result}, value).ok())
         return value;
      return std::nullopt;
   }

   template <typename T>
      requires psio::Reflected<T>
   std::string encodeJWT(const JWTKey& key, const T& token)
   {
      return encodeJWT(key, psio::to_ijson(token));
   }
}  // namespace psibase
