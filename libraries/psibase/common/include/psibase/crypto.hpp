#pragma once

#include <psio/adapter.hpp>
#include <psio/pssz.hpp>
#include <psio/reflect.hpp>
#include <psio/to_hex.hpp>

#include <array>
#include <compare>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace psibase
{
   using Checksum160 = std::array<uint8_t, 20>;
   using Checksum512 = std::array<uint8_t, 64>;

   /// A hash of 32 bytes: a SHA-256, and so the id of a block or of a
   /// transaction, the hash of a service's code, the root of a Merkle tree.
   ///
   /// In every binary format, and as a key, it is its 32 bytes, as the array
   /// of 32 bytes is. In JSON it is 64 hex digits, in plain JSON and in
   /// I-JSON alike: capitals when written, either case when read, and text
   /// of any other length is not a value. In a schema it is the custom type
   /// `Checksum256` over those bytes. The Rust twin: `psibase::Checksum256`.
   ///
   /// It has the array's interface and converts to and from the array.
   struct Checksum256
   {
      using Bytes           = std::array<std::uint8_t, 32>;
      using value_type      = Bytes::value_type;
      using size_type       = Bytes::size_type;
      using difference_type = Bytes::difference_type;
      using reference       = Bytes::reference;
      using const_reference = Bytes::const_reference;
      using pointer         = Bytes::pointer;
      using const_pointer   = Bytes::const_pointer;
      using iterator        = Bytes::iterator;
      using const_iterator  = Bytes::const_iterator;

      Bytes bytes{};

      constexpr Checksum256() = default;
      constexpr Checksum256(const Bytes& value) : bytes(value) {}
      constexpr operator const Bytes&() const { return bytes; }

      constexpr pointer          data() { return bytes.data(); }
      constexpr const_pointer    data() const { return bytes.data(); }
      static constexpr size_type size() { return 32; }
      static constexpr size_type max_size() { return 32; }
      static constexpr bool      empty() { return false; }
      constexpr iterator         begin() { return bytes.begin(); }
      constexpr const_iterator   begin() const { return bytes.begin(); }
      constexpr const_iterator   cbegin() const { return bytes.cbegin(); }
      constexpr iterator         end() { return bytes.end(); }
      constexpr const_iterator   end() const { return bytes.end(); }
      constexpr const_iterator   cend() const { return bytes.cend(); }
      constexpr reference        operator[](size_type i) { return bytes[i]; }
      constexpr const_reference  operator[](size_type i) const { return bytes[i]; }
      constexpr reference        front() { return bytes.front(); }
      constexpr const_reference  front() const { return bytes.front(); }
      constexpr reference        back() { return bytes.back(); }
      constexpr const_reference  back() const { return bytes.back(); }
      constexpr void             fill(value_type value) { bytes.fill(value); }

      friend constexpr auto operator<=>(const Checksum256&, const Checksum256&) = default;
      PSIO_REFLECT(Checksum256, transparent(), bytes)
   };

   /// The text form of a Checksum256: its 64 hex digits, in capitals. Read
   /// in either case, and strictly: text that is not exactly 64 hex digits
   /// is not a value.
   struct Checksum256Text
   {
      static constexpr std::string_view schema_id = "Checksum256";

      static std::size_t packsize(const Checksum256&) { return 64; }
      static void        encode(const Checksum256& hash, std::string& out)
      {
         psio::to_hex(hash.begin(), hash.end(), std::back_inserter(out));
      }
      static Checksum256 decode(std::span<const char> text)
      {
         Checksum256 out;
         if (!psio::from_hex(std::string_view{text.data(), text.size()}, out.bytes))
            out = Checksum256{};
         return out;
      }
      static psio::codec_status validate(std::span<const char> text) noexcept
      {
         Checksum256::Bytes out;
         if (psio::from_hex(std::string_view{text.data(), text.size()}, out))
            return psio::codec_ok();
         return psio::codec_fail("Checksum256: not 64 hex digits", 0, "Checksum256");
      }
      static psio::codec_status validate_strict(std::span<const char> text) noexcept
      {
         return validate(text);
      }
   };
}  // namespace psibase

PSIO_ADAPTER(psibase::Checksum256, psio::text_category, psibase::Checksum256Text)

namespace psibase
{
   Checksum256 sha256(const char* data, size_t length);

   // SHA-256 of bytes given a piece at a time. It can be copied, and
   // asked for the hash of what it was given so far any number of times.
   struct Sha256Stream
   {
      Sha256Stream();
      void        update(std::span<const char> data);
      Checksum256 digest() const;

     private:
      alignas(8) unsigned char state[128];
   };

   inline Checksum256 sha256(const unsigned char* data, size_t length)
   {
      return sha256(reinterpret_cast<const char*>(data), length);
   }

   template <typename T>
   Checksum256 sha256(const T& obj)
   {
      auto bin = psio::to_pssz(obj);
      return sha256(bin.data(), bin.size());
   }

   Checksum256 hmacSha256(const char* key,
                          std::size_t keyLen,
                          const char* data,
                          std::size_t dataLen);

   Checksum256 hmacSha256(std::span<const char> key, std::span<const char> data);

   // The Merkle class incrementally constructs a merkle tree
   //
   // An empty tree is represented by the zero hash
   // A leaf node is sha256(00 || pssz(value))
   // An internal node is sha256(01 || lhs || rhs)
   //
   // The tree has the minimum depth for a given number of elements, and left
   // subtrees are filled first.
   /*
       /\       /\     / \         /\
      1  2     /\ 3   /   \       /  5
              1 2    /\   /\     / \
                    1  2 3  4   /   \
                               /\   /\
                              1  2 3  4
   */
   struct Merkle
   {
      std::uint64_t            i = 0;
      std::vector<Checksum256> stack;
      // Returns the root of all the nodes that have been inserted so far
      Checksum256 root() const;
      // Appends a leaf node at the right edge of the tree
      template <typename T>
      void push(const T& value)
      {
         push_impl(hash_leaf(value));
      }
      template <typename T>
      static Checksum256 hash_leaf(const T& value)
      {
         std::vector<char>   result{'\0'};
         psio::to_pssz(value, result);
         return sha256(result.data(), result.size());
      }

      static Checksum256 combine(const Checksum256& lhs, const Checksum256& rhs);
      void               push_impl(const Checksum256& hash);
      PSIO_REFLECT(Merkle, i, stack)
   };

}  // namespace psibase
