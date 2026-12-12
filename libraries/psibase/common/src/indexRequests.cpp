#include <psibase/indexRequests.hpp>

#include <psibase/UiEvent.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <bit>
#include <cstring>

namespace psibase
{
   auto indexConfigKey() -> KeyPrefixType
   {
      return std::tuple{indexConfigTable, nativeTablePrimaryIndex};
   }
   auto IndexConfigRow::key() const -> KeyPrefixType
   {
      return indexConfigKey();
   }

   std::optional<std::string> indexConfigRowRefusal(std::span<const char> key,
                                                    std::span<const char> value)
   {
      if (!psio::validate_strict<IndexConfigRow>(psio::pssz{}, value).ok())
         return "IndexConfigRow has invalid format";
      auto row      = psio::from_pssz<IndexConfigRow>(psio::trusted{value});
      auto expected = psio::to_key(row.key());
      if (key.size() != expected.size() || std::memcmp(key.data(), expected.data(), key.size()))
         return "IndexConfigRow has incorrect key";
      if (row.maxCannotFailEventsPerBlock > maxBlockIndexEvents)
         return "maxCannotFailEventsPerBlock is more than the index requests a block may hold";
      return std::nullopt;
   }

   std::optional<std::string> indexRequestRefusal(std::uint32_t thread,
                                                  std::uint64_t gas,
                                                  std::uint32_t keyLen,
                                                  std::uint32_t valueLen,
                                                  std::uint32_t flags)
   {
      if (flags > indexTombstone)
         return "unknown index request flags";
      if (thread >= numIndexThreads)
         return "no such index thread";
      // (the database of thread 0 is the history index's)
      if (thread == 0)
         return "index thread 0 takes no index requests";
      if (keyLen > maxIndexKey)
         return "index request key too long";
      if (valueLen > maxUiEventSize)
         return "index request value too large";
      // The work of a service that cannot fail is bounded by the number
      // of its events and by their size: the same on every node.
      if (thread == cannotFailIndexThread && valueLen > maxCannotFailEventValue)
         return "index request value exceeds MAX_CANNOT_FAIL_EVENT_VALUE (" +
                std::to_string(maxCannotFailEventValue) +
                "): the value of an index request to the services that cannot fail";
      // The thread of the services that cannot fail takes no gas: its
      // events are limited by their number.
      if (thread == cannotFailIndexThread && gas != 0)
         return "an index request to the thread of the services that cannot fail states no gas";
      return std::nullopt;
   }

   auto failedIndexEventPrefix() -> FailedIndexEventPrefixType
   {
      return std::tuple{AccountNumber{}, failedIndexEventTable, nativeTablePrimaryIndex};
   }
   auto failedIndexEventKey(BlockNum blockNum, std::uint32_t eventNum) -> FailedIndexEventKeyType
   {
      return std::tuple{AccountNumber{}, failedIndexEventTable, nativeTablePrimaryIndex, blockNum,
                        eventNum};
   }

   Action indexAction(AccountNumber service, const IndexArgs& args)
   {
      return Action{.sender  = AccountNumber{},
                    .service = service,
                    .method  = indexMethod,
                    .rawData = psio::to_pssz(args)};
   }
   Action endBlockAction(AccountNumber service, const EndBlockArgs& args)
   {
      return Action{.sender  = AccountNumber{},
                    .service = service,
                    .method  = endBlockMethod,
                    .rawData = psio::to_pssz(args)};
   }

   namespace
   {
      // The eight bytes of a word, least significant first
      std::array<unsigned char, 8> bytesOf(std::uint64_t word)
      {
         std::array<unsigned char, 8> bytes;
         for (auto& byte : bytes)
         {
            byte = static_cast<unsigned char>(word);
            word >>= 8;
         }
         return bytes;
      }
      std::uint64_t wordOf(const unsigned char* bytes)
      {
         std::uint64_t word = 0;
         for (int i = 7; i >= 0; --i)
            word = word << 8 | bytes[i];
         return word;
      }
      bool hasNoZeroByte(std::uint64_t word)
      {
         return std::ranges::none_of(bytesOf(word), [](unsigned char byte) { return byte == 0; });
      }

      std::uint32_t wordsFor(std::uint32_t count)
      {
         return (count + 63) / 64;
      }
      std::uint32_t bitsSet(std::span<const std::uint64_t> words)
      {
         std::uint32_t result = 0;
         for (auto word : words)
            result += static_cast<std::uint32_t>(std::popcount(word));
         return result;
      }
      // The words of `count` bits, each bit turned over
      std::vector<std::uint64_t> turned(std::span<const std::uint64_t> words, std::uint32_t count)
      {
         std::vector<std::uint64_t> out;
         out.reserve(words.size());
         for (auto word : words)
            out.push_back(~word);
         if (count % 64 != 0)
            out.back() &= (std::uint64_t{1} << (count % 64)) - 1;
         return out;
      }
   }  // namespace

   std::vector<char> packWords(std::span<const std::uint64_t> words)
   {
      std::vector<char> out;
      std::size_t       i = 0;
      while (i < words.size())
      {
         auto          bytes = bytesOf(words[i++]);
         unsigned char tag   = 0;
         for (int bit = 0; bit < 8; ++bit)
            if (bytes[bit] != 0)
               tag |= static_cast<unsigned char>(1 << bit);
         out.push_back(static_cast<char>(tag));
         for (auto byte : bytes)
            if (byte != 0)
               out.push_back(static_cast<char>(byte));
         if (tag == 0)
         {
            std::size_t run = 0;
            while (run < 255 && i + run < words.size() && words[i + run] == 0)
               ++run;
            out.push_back(static_cast<char>(run));
            i += run;
         }
         else if (tag == 0xff)
         {
            std::size_t run = 0;
            while (run < 255 && i + run < words.size() && hasNoZeroByte(words[i + run]))
               ++run;
            out.push_back(static_cast<char>(run));
            for (std::size_t k = 0; k < run; ++k)
               for (auto byte : bytesOf(words[i + k]))
                  out.push_back(static_cast<char>(byte));
            i += run;
         }
      }
      return out;
   }

   std::optional<std::vector<std::uint64_t>> unpackWords(std::span<const char> data,
                                                         std::size_t           count)
   {
      auto        at  = reinterpret_cast<const unsigned char*>(data.data());
      const auto  end = at + data.size();
      std::vector<std::uint64_t> words;
      words.reserve(count);
      while (words.size() < count)
      {
         if (at == end)
            return std::nullopt;
         const unsigned char tag = *at++;
         unsigned char       bytes[8] = {};
         for (int bit = 0; bit < 8; ++bit)
            if (tag & (1 << bit))
            {
               if (at == end)
                  return std::nullopt;
               bytes[bit] = *at++;
            }
         words.push_back(wordOf(bytes));
         if (tag == 0)
         {
            if (at == end)
               return std::nullopt;
            const std::size_t run = *at++;
            if (words.size() + run > count)
               return std::nullopt;
            words.resize(words.size() + run, 0);
         }
         else if (tag == 0xff)
         {
            if (at == end)
               return std::nullopt;
            const std::size_t run = *at++;
            if (words.size() + run > count || static_cast<std::size_t>(end - at) < run * 8)
               return std::nullopt;
            for (std::size_t k = 0; k < run; ++k, at += 8)
               words.push_back(wordOf(at));
         }
      }
      if (at != end)
         return std::nullopt;
      return words;
   }

   std::optional<std::vector<char>> packIndexRecord(const IndexRecord& record)
   {
      const auto failed = bitsSet(record.failed);
      if (failed == 0)
         return std::nullopt;
      const bool        indexed = failed > record.count - failed;
      std::vector<char> out{static_cast<char>(indexed ? recordBitsAreIndexed : recordBitsAreFailed),
                            static_cast<char>(record.count & 0xff),
                            static_cast<char>(record.count >> 8 & 0xff)};
      auto words = indexed ? packWords(turned(record.failed, record.count)) : packWords(record.failed);
      out.insert(out.end(), words.begin(), words.end());
      return out;
   }

   std::optional<IndexRecord> unpackIndexRecord(std::span<const char> record)
   {
      if (record.size() < 3 || static_cast<unsigned char>(record[0]) > recordBitsAreIndexed)
         return std::nullopt;
      const std::uint32_t count = static_cast<unsigned char>(record[1]) |
                                  static_cast<std::uint32_t>(static_cast<unsigned char>(record[2]))
                                      << 8;
      if (count == 0)
         return std::nullopt;
      const auto packed = record.subspan(3);
      auto       words  = unpackWords(packed, wordsFor(count));
      if (!words)
         return std::nullopt;
      if (count % 64 != 0 && words->back() >> (count % 64) != 0)
         return std::nullopt;
      // The one packing of those words
      if (!std::ranges::equal(packWords(*words), packed))
         return std::nullopt;
      const auto set     = bitsSet(*words);
      const bool indexed = static_cast<unsigned char>(record[0]) == recordBitsAreIndexed;
      const auto failed  = indexed ? count - set : set;
      if (failed == 0 || indexed != (failed > count - failed))
         return std::nullopt;
      return IndexRecord{count, indexed ? turned(*words, count) : std::move(*words)};
   }

   std::optional<std::string> standardOpenRefusal(AccountNumber         caller,
                                                  std::span<const char> prefix,
                                                  std::uint32_t         mode)
   {
      auto expected    = psio::to_key(caller);
      auto startsWith = [&](std::size_t size)
      {
         return prefix.size() >= size && !std::memcmp(prefix.data(), expected.data(), size);
      };
      switch (mode)
      {
         case 2:
         case 3:
            if (!startsWith(expected.size()))
               return caller.str() + " cannot write to another service's prefix";
            return std::nullopt;
         case 1:
            if (!startsWith(expected.size() - 1))
               return caller.str() + " cannot read from another service's prefix";
            return std::nullopt;
         default:
            return "invalid mode";
      }
   }
}  // namespace psibase
