#pragma once

#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/psibase.hpp>

#include <cstdint>
#include <optional>
#include <string>
#include <tuple>
#include <vector>

namespace TestService
{
   // The SDK conformance service (account `sdkconform`; a second instance
   // of the same module is `sdkpeer`), written with the C++ SDK. Its twin,
   // written with the Rust SDK, is rust/node/conformance/sdk/src/lib.rs:
   // the same actions and the same tables. The Rust node's test runs one
   // script against each (rust/node/psinode-native/tests/
   // system_services.rs, `the_sdks_agree` and
   // `the_sdks_agree_in_the_second_round`) and compares every answer,
   // refusal and stored row.
   //
   // Each action is one thing an SDK does above the host API: decoding
   // arguments, encoding a return value, tables and their keys, calls,
   // refusals, events. Change neither service alone.
   //
   // The module the test reads is stored beside the Rust one
   // (rust/node/psinode-native/tests/data/sdkconform-cpp.wasm): the
   // release build of this target, SdkConform.wasm, copied there. Build
   // and copy it again with every change to this service or to the SDK.

   // Text. A Rust `String` is UTF-8 by its type and the Rust SDK refuses
   // bytes that are not; its C++ counterpart is psio::utf8_string<>. A
   // std::string is raw bytes (a Rust `RawString`): a service that takes
   // one takes any bytes.
   using SdkText = psio::utf8_string<>;

   struct SdkNote
   {
      std::uint32_t          id;
      psibase::AccountNumber owner;
      SdkText                note;
      using ByOwner = psibase::CompositeKey<&SdkNote::owner, &SdkNote::id>;
      // (a key as long as the note: the SDK's rule for a long key)
      using ByNote = psibase::CompositeKey<&SdkNote::note, &SdkNote::id>;
   };
   PSIO_REFLECT(SdkNote, id, owner, note)
   using SdkNoteTable =
       psibase::Table<SdkNote, &SdkNote::id, SdkNote::ByOwner{}, SdkNote::ByNote{}>;
   PSIO_REFLECT_TYPENAME(SdkNoteTable)

   // One row after table 0: a walk of table 0 with a wrong upper bound
   // would reach it
   struct SdkNext
   {
      std::uint32_t id;
   };
   PSIO_REFLECT(SdkNext, id)
   using SdkNextTable = psibase::Table<SdkNext, &SdkNext::id>;
   PSIO_REFLECT_TYPENAME(SdkNextTable)

   // A singleton: its key is no bytes
   struct SdkOne
   {
      std::uint64_t value;
   };
   PSIO_REFLECT(SdkOne, value)
   using SdkOneTable = psibase::Table<SdkOne, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SdkOneTable)

   // Table 3 is the raw rows of putNew / putExisting / rawPut: written
   // through a handle on its prefix, never through this type (the tables
   // of a service are numbered without a gap).
   struct SdkRaw
   {
      std::vector<std::uint8_t> key;
   };
   PSIO_REFLECT(SdkRaw, key)
   using SdkRawTable = psibase::Table<SdkRaw, &SdkRaw::key>;
   PSIO_REFLECT_TYPENAME(SdkRawTable)

   // A secondary key that is the tag alone: two rows cannot share one
   struct SdkTag
   {
      std::uint32_t id;
      SdkText       tag;
   };
   PSIO_REFLECT(SdkTag, id, tag)
   using SdkTagTable = psibase::Table<SdkTag, &SdkTag::id, &SdkTag::tag>;
   PSIO_REFLECT_TYPENAME(SdkTagTable)

   struct SdkConform : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"sdkconform"};
      using Tables =
          psibase::ServiceTables<SdkNoteTable, SdkNextTable, SdkOneTable, SdkRawTable, SdkTagTable>;

      using Pairs = std::vector<std::tuple<psibase::AccountNumber, SdkText>>;
      using Echo  = std::tuple<std::uint8_t,
                               std::uint32_t,
                               std::uint64_t,
                               SdkText,
                               std::optional<std::uint32_t>,
                               Pairs>;

      struct Events
      {
         struct History
         {
            void noted(std::uint32_t a, SdkText s);
         };
      };

      // 1. Arguments in, the same out
      Echo echo(std::uint8_t                 a,
                std::uint32_t                b,
                std::uint64_t                c,
                SdkText                      s,
                std::optional<std::uint32_t> o,
                Pairs                        v);
      // 2. No arguments
      void nothing();

      // 5, 6. A table with secondary indexes
      void                   put(std::uint32_t id, psibase::AccountNumber owner, SdkText note);
      std::optional<SdkNote> get(std::uint32_t id);
      void                   remove(std::uint32_t id);
      std::vector<SdkNote>   byOwner(psibase::AccountNumber owner);
      /// The rows with lower <= id < upper, from the low end or the high,
      /// at most `limit`
      std::vector<SdkNote> range(std::uint32_t lower,
                                 std::uint32_t upper,
                                 bool          reverse,
                                 std::uint32_t limit);
      /// Removes the rows with lower <= id < upper: how many
      std::uint32_t removeRange(std::uint32_t lower, std::uint32_t upper);
      void          nextPut(std::uint32_t id);

      // The singleton
      void                         onePut(std::uint64_t value);
      std::optional<std::uint64_t> oneGet();
      void                         oneRemove();

      // A row written only if there is none / only if there is one, in a
      // table of raw rows (table 3): whether it was written
      bool putNew(std::vector<char> key, std::vector<char> value);
      bool putExisting(std::vector<char> key, std::vector<char> value);

      // 7. Who is asking, and of whom
      std::tuple<psibase::AccountNumber, psibase::AccountNumber> who();

      // 8. A typed call of another instance, and of this one
      SdkText callEcho(psibase::AccountNumber service, SdkText s);
      void    callSelf();
      // The same with the guard lifted: the call back is let in
      std::tuple<psibase::AccountNumber, psibase::AccountNumber> callSelfAllowed();
      // The order of the refusals: this service re-entered with a method
      // it does not have, and with a method it has and bytes that do not
      // decode
      void reenter(psibase::MethodNumber method, std::vector<char> args, bool allowed);

      // 9. A callee that aborts
      void fail(SdkText text);
      void callFail(psibase::AccountNumber service, SdkText text);

      // 10. The SDK's check, and a failure that is no abort of the service's
      void check(bool ok, SdkText text);
      void trap();

      // 11. A return value of any size, here and through a call
      std::vector<std::uint8_t> big(std::uint32_t n);
      std::uint32_t             callBig(psibase::AccountNumber service, std::uint32_t n);

      // 12. Events
      void emit(std::uint32_t a, SdkText s);

      // 13. The status row
      std::tuple<std::uint32_t, std::int64_t> status();

      // SECOND ROUND

      // 15. A secondary key two rows would share
      void tagPut(std::uint32_t id, SdkText tag);

      // 16. Raw rows (table 3) written whatever is there, and a range of
      // them removed by the host: how many, and whether more are left
      void                            rawPut(std::vector<char> key, std::vector<char> value);
      std::tuple<std::uint32_t, bool> rawRemoveRange(std::vector<char> lower,
                                                     std::vector<char> upper,
                                                     std::uint32_t     maxRows);

      // 17. Who is asking is the same after a call returned
      std::tuple<psibase::AccountNumber, psibase::AccountNumber> callThenWho(
          psibase::AccountNumber service);

      // 18. This service calling itself `depth` times more: how deep it got
      std::uint32_t nest(std::uint32_t depth);

      // 14. A handle the db service granted, used
      std::optional<std::vector<char>> readRaw(std::uint32_t     db,
                                               std::vector<char> prefix,
                                               std::vector<char> key);
   };
   PSIO_REFLECT(SdkConform,
                method(echo, a, b, c, s, o, v),
                method(nothing),
                method(put, id, owner, note),
                method(get, id),
                method(remove, id),
                method(byOwner, owner),
                method(range, lower, upper, reverse, limit),
                method(removeRange, lower, upper),
                method(nextPut, id),
                method(onePut, value),
                method(oneGet),
                method(oneRemove),
                method(putNew, key, value),
                method(putExisting, key, value),
                method(who),
                method(callEcho, service, s),
                method(callSelf),
                method(callSelfAllowed),
                method(reenter, method, args, allowed),
                method(fail, text),
                method(callFail, service, text),
                method(check, ok, text),
                method(trap),
                method(big, n),
                method(callBig, service, n),
                method(emit, a, s),
                method(status),
                method(tagPut, id, tag),
                method(rawPut, key, value),
                method(rawRemoveRange, lower, upper, maxRows),
                method(callThenWho, service),
                method(nest, depth),
                method(readRaw, db, prefix, key))
   PSIBASE_REFLECT_HISTORY_EVENTS(SdkConform, method(noted, a, s))
   PSIBASE_REFLECT_TABLES(SdkConform, SdkConform::Tables)
}  // namespace TestService
