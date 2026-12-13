#pragma once

#include <cstdint>
#include <vector>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>

// A service that writes whatever keys it is told to under the prefixes of
// its own tables, for the tests of what `packages` lets a service's schema
// become while its tables have rows.
struct TestService : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"alice"};
   // `key` is what follows the table's prefix: the number of an index
   // (0 holds the rows), then a key of that index
   void put(std::uint16_t table, std::vector<char> key);
   void remove(std::uint16_t table, std::vector<char> key);
};
PSIO_REFLECT(TestService, method(put, table, key), method(remove, table, key))
