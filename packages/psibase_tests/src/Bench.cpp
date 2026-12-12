#include <services/test/Bench.hpp>

#include <psibase/Actor.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>

#include <tuple>

using namespace psibase;
using namespace TestService;

namespace
{
   constexpr std::uint64_t longA = 0x0102030405060708ull;
   constexpr std::uint64_t longB = 0x1112131415161718ull;
   constexpr std::uint64_t longC = 0x2122232425262728ull;
   constexpr std::uint64_t longD = 0x3132333435363738ull;

   std::uint32_t dataSize(std::uint8_t table)
   {
      // (packed, the row is 12 bytes and the vector's)
      switch (table)
      {
         case Bench::value64:
            return 64 - 12;
         case Bench::value512:
            return 512 - 12;
         case Bench::value4096:
            return 4096 - 12;
         default:
            abortMessage("not a table of values");
      }
   }

   // The scattered order of point reads: a stride that shares no factor with
   // the spans used
   std::uint32_t scattered(std::uint32_t i, std::uint32_t span)
   {
      return static_cast<std::uint32_t>((std::uint64_t{i} * 7919u) % span);
   }

   template <typename Index>
   std::uint64_t walkIndex(const Index& index, std::uint32_t repeat, std::uint32_t limit)
   {
      std::uint64_t rows = 0, sum = 0;
      for (std::uint32_t r = 0; r < repeat; ++r)
      {
         std::uint32_t left = limit ? limit : ~std::uint32_t{0};
         for (auto it = index.begin(), end = index.end(); left && it != end; ++it, --left)
         {
            auto row = *it;
            sum += row.id;
            ++rows;
         }
      }
      check(repeat == 0 || sum != 0 || rows <= repeat, "rows were not read");
      return rows;
   }

   template <typename Index>
   std::uint64_t stepIndex(const Index& index, std::uint32_t repeat, std::uint32_t limit)
   {
      std::uint64_t rows = 0;
      for (std::uint32_t r = 0; r < repeat; ++r)
      {
         std::uint32_t left = limit ? limit : ~std::uint32_t{0};
         for (auto it = index.begin(), end = index.end(); left && it != end; ++it, --left)
            ++rows;
      }
      return rows;
   }

   template <typename Table>
   void fillValues(Table table, std::uint8_t which, std::uint32_t first, std::uint32_t count)
   {
      BenchValue row{.id = 0, .data = std::vector<char>(dataSize(which), 'v')};
      for (std::uint32_t i = first; i < first + count; ++i)
      {
         row.id = i;
         table.put(row);
      }
   }

   template <typename Table>
   std::uint64_t getValues(Table table, std::uint32_t span, std::uint32_t count)
   {
      auto          index = table.template getIndex<0>();
      std::uint64_t bytes = 0;
      for (std::uint32_t i = 0; i < count; ++i)
      {
         auto row = index.get(scattered(i, span));
         check(row.has_value(), "no such row");
         bytes += row->data.size();
      }
      return bytes;
   }

   template <typename Table>
   std::uint64_t sizesOf(Table table)
   {
      // The key as the node has it: the table's prefix (in the handle), the
      // index's byte and the key itself (both passed at each call)
      auto       index  = table.template getIndex<0>();
      auto       it     = index.begin();
      const auto prefix = tablePrefix(getReceiver(), 0).size();
      const auto passed = 1 + it.keyWithoutPrefix().size();
      return (std::uint64_t{prefix + passed} << 48) | (std::uint64_t{passed} << 32) |
             it.valueSize();
   }
}  // namespace

void Bench::fill(std::uint8_t table, std::uint32_t first, std::uint32_t count)
{
   Tables tables{getReceiver()};
   if (table == shortKeys)
   {
      auto       t = tables.open<BenchShortTable>();
      BenchShort row{};
      row.fill.fill(0x5a);
      for (std::uint32_t i = first; i < first + count; ++i)
      {
         row.id = i;
         t.put(row);
      }
   }
   else if (table == longKeys)
   {
      auto      t = tables.open<BenchLongTable>();
      BenchLong row{.a = longA, .b = longB, .c = longC, .d = longD};
      row.fill.fill(0x5a);
      for (std::uint32_t i = first; i < first + count; ++i)
      {
         row.id = i;
         t.put(row);
      }
   }
   else if (table == value64)
      fillValues(tables.open<2>(), table, first, count);
   else if (table == value512)
      fillValues(tables.open<3>(), table, first, count);
   else if (table == value4096)
      fillValues(tables.open<4>(), table, first, count);
   else
      abortMessage("no such table");
}

std::uint64_t Bench::sizes(std::uint8_t table)
{
   Tables tables{getReceiver()};
   switch (table)
   {
      case shortKeys:
         return sizesOf(tables.open<BenchShortTable>());
      case longKeys:
         return sizesOf(tables.open<BenchLongTable>());
      case value64:
         return sizesOf(tables.open<2>());
      case value512:
         return sizesOf(tables.open<3>());
      case value4096:
         return sizesOf(tables.open<4>());
      default:
         abortMessage("no such table");
   }
}

std::uint64_t Bench::walk(std::uint8_t table, std::uint32_t repeat, std::uint32_t limit)
{
   Tables tables{getReceiver()};
   if (table == shortKeys)
      return walkIndex(tables.open<BenchShortTable>().getIndex<0>(), repeat, limit);
   if (table == longKeys)
      return walkIndex(tables.open<BenchLongTable>().getIndex<0>(), repeat, limit);
   abortMessage("not a table to walk");
}

std::uint64_t Bench::steps(std::uint8_t table, std::uint32_t repeat, std::uint32_t limit)
{
   Tables tables{getReceiver()};
   if (table == shortKeys)
      return stepIndex(tables.open<BenchShortTable>().getIndex<0>(), repeat, limit);
   if (table == longKeys)
      return stepIndex(tables.open<BenchLongTable>().getIndex<0>(), repeat, limit);
   abortMessage("not a table to walk");
}

std::uint64_t Bench::gets(std::uint8_t table, std::uint32_t span, std::uint32_t count)
{
   Tables tables{getReceiver()};
   if (table == shortKeys)
   {
      auto          index = tables.open<BenchShortTable>().getIndex<0>();
      std::uint64_t bytes = 0;
      for (std::uint32_t i = 0; i < count; ++i)
      {
         auto row = index.get(std::tuple(scattered(i, span), std::uint8_t{0}));
         check(row.has_value(), "no such row");
         bytes += sizeof(*row);
      }
      return bytes;
   }
   if (table == value64)
      return getValues(tables.open<2>(), span, count);
   if (table == value512)
      return getValues(tables.open<3>(), span, count);
   if (table == value4096)
      return getValues(tables.open<4>(), span, count);
   abortMessage("not a table to read from");
}

void Bench::nothing() {}

std::uint64_t Bench::calls(AccountNumber callee,
                           std::uint8_t  mode,
                           std::uint32_t n,
                           std::uint32_t argBytes,
                           std::uint32_t retBytes)
{
   static constexpr std::size_t echoIndex = *findAction<Bench>(MethodNumber{"echo"});
   const auto                   self      = getReceiver();
   const std::vector<char>      data(argBytes, 'a');
   auto                         pack = [&]
   {
      return psio::to_pssz(Action{.sender  = self,
                                  .service = callee,
                                  .method  = MethodNumber{"echo"},
                                  .rawData = psio::to_pssz(std::tuple(data, retBytes))});
   };
   const auto         packed = pack();
   const Actor<Bench> to{self, callee};
   // (how an Actor packs: the arguments written into the action, one buffer)
   const ActionViewBuilder<Bench> packer{self, callee};
   std::uint64_t      bytes = 0;
   for (std::uint32_t i = 0; i < n; ++i)
   {
      if (mode == packOnly)
         bytes += packer.echo(data, retBytes).bytes().size();
      else if (mode == callOnly)
         bytes += raw::call(packed.data(), packed.size(), CallFlags::none);
      else if (mode == callAndFetch)
         bytes += psibase::call(packed.data(), packed.size()).size();
      else if (mode == actor)
         bytes += to.echo(data, retBytes).size();
      else if (mode == crossing)
         bytes += raw::getResult(nullptr, 0, 0);
      else if (mode == calleeWork)
      {
         // As dispatch and callAction do it, without the three host calls
         // (getCurrentAction, getResult, setRetval): the bytes of the
         // action in a buffer of its own, checked; the arguments checked
         // and unpacked; the method; its result packed.
         auto act = psio::shared_pssz<Action>::unchecked(std::vector<char>(packed));
         check(psio::validate_strict<Action>(psio::pssz{}, std::span<const char>(packed)).ok(),
               "invalid action format");
         std::span<const char> args = act->rawData();
         check(psio::validate_method_args<Bench, echoIndex>(args).ok(), "invalid arguments");
         std::vector<char> result;
         check(psio::call_method_pssz<Bench, echoIndex>(*this, psio::trusted{args}, result).ok(),
               "cannot encode the result");
         bytes += result.size();
      }
      else
         abortMessage("no such mode");
   }
   return bytes;
}

std::vector<char> Bench::echo(std::vector<char> data, std::uint32_t retBytes)
{
   return std::vector<char>(retBytes, static_cast<char>('r' + (data.size() & 1)));
}

PSIBASE_DISPATCH(Bench)
