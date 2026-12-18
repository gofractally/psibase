#pragma once
#include <psibase/siteFiles.hpp>
#include <psio/adapter.hpp>
#include <psio/reflect.hpp>

#include <span>
#include <string>
#include <string_view>

namespace psibase
{
   /// The handle of a file in the content store (the Files app, `ipfs`), as
   /// a query answers it: a token's icon is one. It is the content id the
   /// store gives the file's bytes (`site_files::Cid`).
   ///
   /// In every binary format it is its 36 bytes (`site_files::Handle`: the
   /// version, the codec, the hash's code and length, the 32 bytes of the
   /// hash). In JSON it is the content id's text (59 characters, `b` and
   /// then base32 in lower case), and in a schema it is the custom type
   /// `ContentId` over that record. The Rust twin:
   /// `psibase::services::token_types::ContentId`.
   struct ContentId
   {
      site_files::Handle bytes{};

      friend bool operator==(const ContentId&, const ContentId&) = default;
      PSIO_REFLECT(ContentId, definitionWillNotChange(), bytes)
   };

   /// The text form of a ContentId: the content id's text
   /// (`site_files::handleToString`). Read strictly
   /// (`site_files::handleFromString`): text that is no content id is not a
   /// value. (Bytes that are no content id are written in hex, which does
   /// not read back.)
   struct ContentIdText
   {
      static constexpr std::string_view schema_id = "ContentId";

      static std::size_t packsize(const ContentId& id)
      {
         return site_files::handleToString(id.bytes).size();
      }
      static void encode(const ContentId& id, std::string& out)
      {
         out += site_files::handleToString(id.bytes);
      }
      static ContentId decode(std::span<const char> text)
      {
         ContentId out;
         if (auto handle = site_files::handleFromString(std::string_view{text.data(), text.size()}))
            out.bytes = *handle;
         return out;
      }
      static psio::codec_status validate(std::span<const char> text) noexcept
      {
         if (site_files::handleFromString(std::string_view{text.data(), text.size()}))
            return psio::codec_ok();
         return psio::codec_fail("ContentId: not a content id", 0, "ContentId");
      }
      static psio::codec_status validate_strict(std::span<const char> text) noexcept
      {
         return validate(text);
      }
   };
}  // namespace psibase

PSIO_ADAPTER(psibase::ContentId, psio::text_category, psibase::ContentIdText)
