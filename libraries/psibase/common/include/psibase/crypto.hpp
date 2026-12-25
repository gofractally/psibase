#pragma once

#include <psio/pssz.hpp>
#include <psio/reflect.hpp>

#include <array>
#include <cstdint>
#include <span>
#include <vector>

namespace psibase
{
   using Checksum160 = std::array<uint8_t, 20>;
   using Checksum256 = std::array<uint8_t, 32>;
   using Checksum512 = std::array<uint8_t, 64>;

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
