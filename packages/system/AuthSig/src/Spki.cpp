#include "services/system/Spki.hpp"

#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/pem.hpp>

namespace SystemService
{
   namespace AuthSig
   {
      bool SubjectPublicKeyInfo::validate(const std::vector<unsigned char>& data)
      {
         return psibase::hasSubjectPublicKeyInfoShape(data);
      }

      // The one reading of a public key's text, and the one place that
      // says what a text is not: the three sentences
      // `parseSubjectPublicKeyInfo` aborts with, looked for in this order.
      PublicKeyText readSubjectPublicKeyInfo(std::string_view s)
      {
         if (!s.starts_with("-----BEGIN"))
            return {std::nullopt, "Expected public key"};
         auto der = psibase::pemDecode(s, "PUBLIC KEY");
         if (!der.has_value())
            return {std::nullopt, "Pem->SPKI: Expected a PEM encoded PUBLIC KEY"};
         if (!SubjectPublicKeyInfo::validate(*der))
            return {std::nullopt, "Pem->SPKI: not a SubjectPublicKeyInfo"};
         return {std::move(der), {}};
      }

      std::vector<unsigned char> parseSubjectPublicKeyInfo(std::string_view s)
      {
         auto read = readSubjectPublicKeyInfo(s);
         psibase::check(read.der.has_value(), read.why);
         return std::move(*read.der);
      }

      std::string to_string(const SubjectPublicKeyInfo& key)
      {
         return psibase::pemEncode(key.data, "PUBLIC KEY");
      }

      psibase::Checksum256 keyFingerprint(const SubjectPublicKeyInfo& key)
      {
         return psibase::sha256(key.data.data(), key.data.size());
      }

      psibase::Checksum256 SubjectPublicKeyInfo::fingerprint() const
      {
         return psibase::sha256(data.data(), data.size());
      }
   }  // namespace AuthSig
}  // namespace SystemService
