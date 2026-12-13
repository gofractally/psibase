#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <psio/key.hpp>
#include <services/test/TestKV.hpp>

using namespace psibase;
using namespace TestService;

static constexpr bool enable_print = false;

struct item
{
   std::vector<unsigned char> key;
   uint8_t                    value;
   bool                       add;
   bool                       keep;

   std::optional<uint8_t> lt4;
   std::optional<uint8_t> lt5;
   std::optional<uint8_t> lt6;

   std::optional<uint8_t> ge4;
   std::optional<uint8_t> ge5;
   std::optional<uint8_t> ge6;

   std::optional<uint8_t> max;

   auto getKey() const { return std::vector<char>{key.begin(), key.end()}; }
};

auto    none = std::nullopt;
uint8_t skip = 0xff;  // TODO: verify abort

// clang-format off
std::vector<item> items = {
   //                         add    keep       lt4   lt5   lt6      ge4   ge5   ge6      max
   {{},                 0x00, false, false,     none, skip, skip,    0x10, skip, skip,    0x19},
   {{0x10},             0x10, true,  true,      none, none, skip,    0x10, 0x10, skip,    0x15},
   {{0x10, 0x00},       0x11, true,  true,      0x10, 0x10, none,    0x11, 0x11, 0x11,    0x11},
   {{0x10, 0x01},       0x12, true,  true,      0x11, 0x11, none,    0x12, 0x12, 0x12,    0x12},
   {{0x10, 0x10},       0x13, true,  false,     0x12, 0x12, none,    0x14, 0x14, 0x14,    0x15},
   {{0x10, 0x10, 0x00}, 0x14, true,  true,      0x12, 0x12, none,    0x14, 0x14, 0x14,    0x14},
   {{0x10, 0x10, 0x01}, 0x15, true,  true,      0x14, 0x14, 0x14,    0x15, 0x15, 0x15,    0x15},
   {{0x11, 0x10, 0x02}, 0x16, true,  false,     0x15, none, none,    0x17, 0x17, none,    none},
   {{0x11, 0x11},       0x17, true,  true,      0x15, none, none,    0x17, 0x17, 0x17,    0x17},
   {{0x12, 0x10, 0x02}, 0x18, false, false,     0x17, none, none,    0x19, none, none,    none},
   {{0x13, 0x11},       0x19, true,  true,      0x17, none, none,    0x19, 0x19, 0x19,    0x19},
   {{0x20},             0x20, false, false,     0x19, none, skip,    none, none, skip,    none},
};
// clang-format on

void TestKV::test()
{
   auto thisService = getReceiver();
   if (enable_print)
      printf("kvPut\n");

   auto handle = kvOpen(DbId::service, psio::encode(psio::key{}, thisService), KvMode::readWrite);

   for (const auto& item : items)
      if (item.add)
         kvPutRaw(handle, item.getKey(), psio::to_pssz(item.value));

   if (enable_print)
      printf("kvRemove\n");
   for (const auto& item : items)
      if (!item.keep)
         kvRemoveRaw(handle, item.getKey());

   auto run = [&](auto matchKeySize, auto expected, const auto& key, auto f)
   {
      if (expected == skip)
      {
         if (enable_print)
            printf("skip ");
         return;
      }
      // The row found, with its key: there is no key to read after a
      // search that found nothing (getKey is gone)
      std::optional<KvRowView> result = f(handle, key, matchKeySize);
      if (!result && !expected)
      {
         if (enable_print)
            printf("ok   ");
         return;
      }
      check(!!result, "missing result");
      check(!!expected, "result exists");
      auto val = psio::from_pssz<uint8_t>(result->value);
      if (val != *expected)
      {
         if (enable_print)
            printf("0x%02x\n", val);
         abortMessage("mismatched result");
      }
      bool found = false;
      for (auto& item : items)
      {
         if (item.value != *expected)
            continue;
         check(std::ranges::equal(item.getKey(), result->key), "the key found does not match");
         found = true;
      }
      check(found, "matching value missing in items");
      if (enable_print)
         printf("ok   ");
   };

   auto lessThan = [](KvHandle db, std::span<const char> key, std::uint32_t matchKeySize)
   { return kvLessThanRow(db, key, matchKeySize); };
   auto greaterEqual = [](KvHandle db, std::span<const char> key, std::uint32_t matchKeySize)
   { return kvGreaterEqualRow(db, key, matchKeySize); };

   if (enable_print)
      printf("kvLessThan\n");
   for (const auto& item : items)
   {
      auto key = item.getKey();
      if (enable_print)
      {
         printf("    0x%02x ", item.value);
         fflush(stdout);
      }
      run(0, item.lt4, key, lessThan);
      run(1, item.lt5, key, lessThan);
      run(2, item.lt6, key, lessThan);
      if (enable_print)
         printf("\n");
   }  // kvLessThan

   if (enable_print)
      printf("kvGreaterEqual\n");
   for (const auto& item : items)
   {
      auto key = item.getKey();
      if (enable_print)
      {
         printf("    0x%02x ", item.value);
         fflush(stdout);
      }
      run(0, item.ge4, key, greaterEqual);
      run(1, item.ge5, key, greaterEqual);
      run(2, item.ge6, key, greaterEqual);
      if (enable_print)
         printf("\n");
   }  // kvGreaterEqual

   if (enable_print)
      printf("kvMax\n");
   for (const auto& item : items)
   {
      auto key = item.getKey();
      if (enable_print)
      {
         printf("    0x%02x ", item.value);
         fflush(stdout);
      }
      run(0, item.max, key,
          [](KvHandle db, std::span<const char> key, size_t) { return kvMaxRow(db, key); });
      if (enable_print)
         printf("\n");
   }  // kvMax

}  // test()

PSIBASE_DISPATCH(TestKV)
