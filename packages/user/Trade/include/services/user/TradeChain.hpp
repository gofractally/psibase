#pragma once

// How the three services of `trade` reach their rows: one call to the `db`
// service, written here as the bytes it is (53 of them, on the stack), then
// the handle it hands back. The SDK's own open (psibase::proxyKvOpen) packs
// the same call through the generic encoder, keeps a list of handles and
// derives a second handle from the first; an action of `trade` opens exactly
// one handle and needs none of that.
//
// The two calls `trade` makes to the token service are written the same way.
//
// The bytes are held to what the SDK writes by the tests (Chain-test.cpp,
// "the calls ... are the SDK's").

#include <psibase/api.hpp>

#include <cstdint>
#include <cstring>
#include <string_view>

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

      // The token service: `accept(token)` and
      // `transfer(token, from, to, amount, memo "", data empty, flags 0,
      // terms 0)` between two addresses whose tag is empty.
      namespace TokenCall
      {
         inline constexpr std::uint32_t acceptSize   = 37;
         inline constexpr std::uint32_t transferSize = 121;

         /// An address of the token service: {trustee, beneficiary, kind, ""}
         struct Address
         {
            std::uint64_t trustee;
            std::uint64_t beneficiary;
            std::uint8_t  kind;
         };

         namespace detail
         {
            template <typename T>
            inline char* put(char* out, T v)
            {
               std::memcpy(out, &v, sizeof(v));
               return out + sizeof(v);
            }
            inline char* head(char* out, std::uint64_t self, std::string_view method)
            {
               out = put(out, std::uint32_t{28});
               out = put(out, self);
               out = put(out, psibase::AccountNumber{"tokens"}.value);
               out = put(out, psibase::MethodNumber{method}.value);
               return put(out, std::uint32_t{28});
            }
            inline char* address(char* out, const Address& a)
            {
               out = put(out, std::uint32_t{21});  // its fixed part
               out = put(out, a.trustee);
               out = put(out, a.beneficiary);
               out = put(out, a.kind);
               return put(out, std::uint32_t{21});  // where its (empty) tag is
            }
         }  // namespace detail

         inline void acceptAction(char* out, std::uint64_t self, std::uint32_t token)
         {
            out = detail::head(out, self, "accept");
            out = detail::put(out, std::uint8_t{4});
            detail::put(out, token);
         }
         inline void transferAction(char*          out,
                                    std::uint64_t  self,
                                    std::uint32_t  token,
                                    const Address& from,
                                    const Address& to,
                                    std::uint64_t  amount)
         {
            using detail::put;
            out = detail::head(out, self, "transfer");
            out = put(out, std::uint32_t{26});  // the arguments' fixed part
            out = put(out, token);
            out = put(out, std::uint32_t{26});  // where `from` is
            out = put(out, std::uint32_t{51});  // `to`
            out = put(out, std::uint32_t{76});  // the amount
            out = put(out, std::uint32_t{85});  // the memo: empty
            out = put(out, std::uint32_t{85});  // the data: empty
            out = put(out, std::uint8_t{0});    // flags
            out = put(out, std::uint8_t{0});    // terms
            out = detail::address(out, from);
            out = detail::address(out, to);
            out = put(out, std::uint8_t{8});
            put(out, amount);
         }
      }  // namespace TokenCall
   }  // namespace TradeNs
}  // namespace UserService
