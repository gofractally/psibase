#include <psibase/KvMerkle.hpp>

#include <psibase/api.hpp>

#include <cassert>

namespace
{
   std::size_t common_prefix_bits(unsigned char lhs, unsigned char rhs)
   {
      unsigned x = lhs ^ rhs;
      if (x == 0)
         return 8;
      else
         return __builtin_clz(x) - (std::numeric_limits<unsigned>::digits - 8);
   }
   std::size_t common_prefix_bits(std::span<const unsigned char> lhs,
                                  std::span<const unsigned char> rhs)
   {
      auto len = std::min(lhs.size(), rhs.size());
      for (std::size_t i = 0; i < len; ++i)
      {
         if (lhs[i] != rhs[i])
         {
            psibase::check(lhs[i] < rhs[i], "Keys must be inserted in increasing order");
            return i * 8 + common_prefix_bits(lhs[i], rhs[i]);
         }
      }
      psibase::check(len < rhs.size(), "Keys must be inserted in increasing order");
      return len * 8;
   }
   std::size_t get_stack_after(std::span<const unsigned char> key, std::size_t n)
   {
      std::size_t i = n / 8;
      if (i == key.size())
         return 0;
      std::size_t result = 1 + std::popcount(key[i] & (0xffu >> (n % 8)));
      ++i;
      for (; i != key.size(); ++i)
      {
         result += 1 + std::popcount(key[i]);
      }
      return result;
   }
   std::size_t get_stack_size(std::span<const unsigned char> key)
   {
      std::size_t result = 1 + key.size();
      for (unsigned char b : key)
      {
         result += std::popcount(b);
      }
      return result;
   }
}  // namespace

namespace psibase
{
   namespace
   {
      // The sizes in a leaf are 32-bit little-endian: the leaf is hashed, so
      // its bytes are the same on every host, whatever its byte order.
      void putSize(char* to, std::uint32_t size)
      {
         for (int i = 0; i < 4; ++i)
            to[i] = static_cast<char>(size >> (8 * i));
      }
      std::uint32_t getSize(const char* from)
      {
         std::uint32_t size = 0;
         for (int i = 0; i < 4; ++i)
            size |= static_cast<std::uint32_t>(static_cast<unsigned char>(from[i])) << (8 * i);
         return size;
      }
   }  // namespace

   KvMerkle::Item::Item() : data{0} {}
   KvMerkle::Item::Item(std::span<const char> key, std::span<const char> value)
   {
      from(key, value);
   }
   void KvMerkle::Item::resize(std::uint32_t keySize, std::uint32_t valueSize)
   {
      data.resize(9 + keySize + valueSize);
      putSize(data.data() + 1, keySize);
      putSize(data.data() + 5 + keySize, valueSize);
   }
   std::span<char> KvMerkle::Item::keyBytes()
   {
      return {data.data() + 5, getSize(data.data() + 1)};
   }
   std::span<char> KvMerkle::Item::valueBytes()
   {
      auto keySize = getSize(data.data() + 1);
      return {data.data() + 9 + keySize, getSize(data.data() + 5 + keySize)};
   }
   void KvMerkle::Item::from(std::span<const char> key, std::span<const char> value)
   {
      std::uint32_t keySize   = key.size();
      std::uint32_t valueSize = value.size();
      data.resize(9 + keySize + valueSize);
      putSize(data.data() + 1, keySize);
      if (keySize != 0)
         std::memcpy(data.data() + 5, key.data(), keySize);
      putSize(data.data() + 5 + keySize, valueSize);
      if (valueSize != 0)
         std::memcpy(data.data() + 9 + keySize, value.data(), valueSize);
   }
   void KvMerkle::Item::nextKey()
   {
      std::uint32_t keySize = getSize(data.data() + 1);
      keySize += 1;
      data.resize(5 + keySize);
      putSize(data.data() + 1, keySize);
      data.back() = 0;
   }
   std::span<const char> KvMerkle::Item::key() const
   {
      std::uint32_t keySize = getSize(data.data() + 1);
      return std::span{data.data() + 5, keySize};
   }
   std::span<const char> KvMerkle::Item::value() const
   {
      std::uint32_t keySize = getSize(data.data() + 1);
      std::uint32_t valueSize = getSize(data.data() + 5 + keySize);
      return std::span{data.data() + 9 + keySize, valueSize};
   }
   Checksum256 KvMerkle::Item::get_hash() const
   {
      return sha256(data.data(), data.size());
   }

   Checksum256 KvMerkle::root() &&
   {
      if (stack.empty())
         return {};
      pop_n(stack.size() - 1);
      auto result = stack.back();
      stack.clear();
      current_key.clear();
      return result;
   }
   void KvMerkle::push(const Item& item)
   {
      push_hash({reinterpret_cast<const unsigned char*>(item.key().data()), item.key().size()},
                item.get_hash());
   }
   void KvMerkle::push_hash(std::span<const unsigned char> key, const Checksum256& value)
   {
      if (stack.empty())
      {
         if (key.empty())
         {
            stack.push_back(value);
            return;
         }
         else
         {
            stack.push_back(Checksum256{});
         }
      }
      auto        n              = common_prefix_bits(current_key, key);
      std::size_t bits_to_remove = get_stack_after(current_key, n);
      std::size_t bits_to_add    = get_stack_after(key, n);
      std::size_t new_stack_size = stack.size() - bits_to_remove + bits_to_add;
      if (bits_to_remove)
         pop_n(bits_to_remove - 1);
      assert(stack.size() < new_stack_size);
      stack.resize(new_stack_size);
      stack.back() = value;
      // make current_key = key
      std::size_t bytes_kept = n / 8;
      current_key.resize(bytes_kept);
      auto new_key_part = key.subspan(bytes_kept);
      current_key.insert(current_key.end(), new_key_part.begin(), new_key_part.end());
      // sanity check
      assert(get_stack_size(current_key) == stack.size());
   }
   Checksum256 KvMerkle::combine(const Checksum256& lhs, const Checksum256& rhs)
   {
      if (lhs == Checksum256{})
         return rhs;
      if (rhs == Checksum256{})
         return lhs;
      return Merkle::combine(lhs, rhs);
   }
   void KvMerkle::pop_n(std::size_t n)
   {
      auto top = stack.back();
      stack.pop_back();
      for (std::size_t i = 0; i < n; ++i)
      {
         auto node = stack.back();
         top       = combine(node, top);
         stack.pop_back();
      }
      stack.push_back(top);
   }
}  // namespace psibase
