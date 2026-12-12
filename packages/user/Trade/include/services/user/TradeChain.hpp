#pragma once

// How the three services of `trade` reach their rows: one call to the `db`
// service, written here as the bytes it is (53 of them, on the stack), then
// the handle it hands back. The SDK's own open (psibase::proxyKvOpen) packs
// the same call through the generic encoder, keeps a list of handles and
// derives a second handle from the first; an action of `trade` opens exactly
// one handle and needs none of that.
//
// The bytes are held to what the SDK writes by the tests (Trade-test.cpp).

#include <psibase/api.hpp>

#include <cstdint>
#include <cstring>

namespace UserService
{
   namespace TradeNs
   {
      namespace Rows
      {
         inline constexpr std::uint32_t serviceDb = 0;  // DbId::service
         inline constexpr std::uint8_t  read      = 1;  // KvMode::read
         inline constexpr std::uint8_t  readWrite = 3;  // KvMode::readWrite
         inline constexpr std::uint32_t openSize  = 53;

         /// The packed action `db.open(database, prefix, mode)` sent by
         /// `self`, the prefix being the account `owner` as a key
         inline void openAction(char*         out,
                                std::uint64_t self,
                                std::uint32_t database,
                                std::uint8_t  mode,
                                std::uint64_t owner)
         {
            constexpr std::uint64_t dbService  = psibase::AccountNumber{"db"}.value;
            constexpr std::uint64_t openMethod = psibase::MethodNumber{"open"}.value;
            const auto put = [&](auto v)
            {
               std::memcpy(out, &v, sizeof(v));
               out += sizeof(v);
            };
            put(std::uint32_t{28});  // the action's fixed part
            put(self);
            put(dbService);
            put(openMethod);
            put(std::uint32_t{28});  // where its arguments are
            put(std::uint32_t{9});   // the arguments' fixed part
            put(database);
            put(std::uint32_t{9});  // where the prefix is
            put(mode);
            for (int i = 0; i < 8; ++i)
               put(static_cast<std::uint8_t>(owner >> (56 - 8 * i)));
         }

         /// Opens the rows under `owner`'s account in `database`. The `db`
         /// service decides whether `self` may (its own rows to write, those
         /// of the accounts of its app to read); on an index thread the node
         /// answers in its place.
         inline psibase::KvHandle open(std::uint64_t self,
                                       std::uint32_t database,
                                       std::uint8_t  mode,
                                       std::uint64_t owner)
         {
            char action[openSize];
            openAction(action, self, database, mode, owner);
            psibase::callOrAbort(action, openSize, psibase::CallFlags::none);
            // What the call returns is the handle's place among those it
            // hands over
            std::uint32_t place = 0;
            psibase::raw::getResult(reinterpret_cast<char*>(&place), 4, 0);
            std::uint32_t       handles[4];
            const std::uint32_t size = psibase::raw::importHandles();
            if (size == ~std::uint32_t{0} || place >= 4 || size < 4 * (place + 1))
               psibase::abortMessage("no handle from db.open");
            psibase::raw::getResult(reinterpret_cast<char*>(handles), sizeof(handles), 0);
            return static_cast<psibase::KvHandle>(handles[place]);
         }
      }  // namespace Rows
   }  // namespace TradeNs
}  // namespace UserService
