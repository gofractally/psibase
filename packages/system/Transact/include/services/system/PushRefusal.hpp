#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/trace.hpp>
#include <psio/psio.hpp>

#include <algorithm>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>

// The answer to a refused push (doc/consensus/host-api.md, section 16): one
// object, the REFUSAL, and the ONE function that makes it (makePushRefusal).
// RTransact writes it as the body of a push it refuses itself (status 500)
// and as `refusal` of the PushReply of a failed trial (status 200).
//
// Nothing here calls the host: a native test makes the same objects from
// the same bytes (libraries/psibase/common/tests/push_refusal.cpp).
namespace SystemService
{
   /// What was refused and with what. The Rust twin is `PushRefusalError`
   /// (rust/psibase/src/rpc.rs): the same members in this order.
   struct PushRefusalError
   {
      /// The transaction id, 64 lower-case hex digits
      std::string trxId;
      /// The action of the transaction that failed, from 0, with its
      /// service and method: Transact's statement of what it called. None
      /// of the three when the failure is outside an action
      /// (authorization, expiry, a duplicate), and when what was kept of
      /// the run does not say which action it was.
      std::optional<std::uint32_t> actionIndex;
      std::optional<std::string>   service;
      std::optional<std::string>   method;
      /// Lower-case hex. A service's: its bytes as they are. The node's:
      /// the cause code (`causes` of doc/consensus/host-api.json) as a
      /// u32, low byte first.
      std::string bytes;
      friend bool operator==(const PushRefusalError&, const PushRefusalError&) = default;
   };
   PSIO_REFLECT(PushRefusalError,
                attr(trxId, utf8),
                actionIndex,
                service,
                method,
                attr(bytes, utf8))

   /// The refusal: one type for the JSON text and for the packed reply,
   /// every member text. The Rust twin is `PushRefusal`
   /// (rust/psibase/src/rpc.rs).
   struct PushRefusal
   {
      /// "service" or "node". The node's code is `error.bytes` and nowhere
      /// else in this object.
      std::string      cause;
      PushRefusalError error;
      /// A service's: the bytes read as UTF-8 (empty when they are not
      /// text). The node's: its text where a trace is kept, otherwise the
      /// cause's name.
      std::string text;
      friend bool operator==(const PushRefusal&, const PushRefusal&) = default;
   };
   PSIO_REFLECT(PushRefusal, attr(cause, utf8), error, attr(text, utf8))

   /// The name of a node's cause code, or nothing for a number that is not
   /// one. The names are the table's (`causes` of
   /// doc/consensus/host-api.json), which the test holds this list to.
   constexpr std::string_view pushCauseName(std::uint8_t cause)
   {
      constexpr std::string_view names[] = {"timeout", "stack",   "trap",     "memory",
                                            "storage", "gas",     "refused",  "argument",
                                            "alloc",   "code",    "limit",    "node"};
      return cause >= 1 && cause <= std::size(names) ? names[cause - 1] : std::string_view{};
   }

   /// The action of a transaction that failed: which of its actions, from
   /// 0, and the action's service and method.
   struct PushRefusalAction
   {
      std::uint32_t          index = 0;
      psibase::AccountNumber service;
      psibase::MethodNumber  method;
   };

   namespace push_refusal_detail
   {
      // Whether the bytes are text a JSON reply can carry: UTF-8 (no
      // overlong form, no surrogate) with no noncharacter, which
      // psio::ijson does not write.
      constexpr bool isText(std::string_view s)
      {
         std::size_t i = 0;
         while (i < s.size())
         {
            const auto    b0 = static_cast<unsigned char>(s[i]);
            std::uint32_t c  = 0;
            std::size_t   n  = 0;
            if (b0 < 0x80)
            {
               ++i;
               continue;
            }
            else if (b0 >= 0xc2 && b0 <= 0xdf)
               c = b0 & 0x1f, n = 1;
            else if (b0 >= 0xe0 && b0 <= 0xef)
               c = b0 & 0x0f, n = 2;
            else if (b0 >= 0xf0 && b0 <= 0xf4)
               c = b0 & 0x07, n = 3;
            else
               return false;
            if (s.size() - i <= n)
               return false;
            for (std::size_t k = 1; k <= n; ++k)
            {
               const auto b = static_cast<unsigned char>(s[i + k]);
               if ((b & 0xc0) != 0x80)
                  return false;
               c = (c << 6) | (b & 0x3f);
            }
            if ((n == 2 && c < 0x800) || (n == 3 && (c < 0x10000 || c > 0x10ffff)))
               return false;
            if (c >= 0xd800 && c <= 0xdfff)
               return false;
            if ((c >= 0xfdd0 && c <= 0xfdef) || (c & 0xfffe) == 0xfffe)
               return false;
            i += n + 1;
         }
         return true;
      }

      template <typename Bytes>
      std::string hex(const Bytes& bytes)
      {
         static constexpr char digits[] = "0123456789abcdef";
         std::string           result;
         result.reserve(std::size(bytes) * 2);
         for (auto byte : bytes)
         {
            const auto b = static_cast<unsigned char>(byte);
            result.push_back(digits[b >> 4]);
            result.push_back(digits[b & 0xf]);
         }
         return result;
      }

   }  // namespace push_refusal_detail

   /// The action of `trx` whose call failed, from the trace of the run of
   /// the transaction (`transact` is the account of the service that runs
   /// transactions). Transact's own action is the trace's first of that
   /// service, and what Transact called is that action's inner action
   /// traces, in order. Among them are its own calls (authorization,
   /// billing, callbacks), so the transaction's actions are found by
   /// walking the two lists together: inner trace by inner trace, the next
   /// action of the transaction is the one whose sender, service, method
   /// and arguments the trace repeats. None if the failed call is not one
   /// of the transaction's actions, or the trace does not show the calls
   /// (a node that keeps no trace of calls; a trace that was cut).
   inline std::optional<PushRefusalAction> failedPushAction(
       psio::pssz_view<psibase::TransactionTrace> trace,
       psio::pssz_view<psibase::Transaction>      trx,
       psibase::AccountNumber                     transact)
   {
      const auto actions = trx.actions();
      for (const auto& top : trace.actionTraces())
      {
         psibase::AccountNumber service = top.action().service();
         if (service != transact)
            continue;
         std::uint32_t                    next = 0;
         std::optional<PushRefusalAction> result;
         bool                             done = false;
         for (const auto& inner : top.innerTraces())
         {
            inner.inner().visit(
                [&](const auto& item)
                {
                   if constexpr (requires { item.action(); })
                   {
                      if (done || next >= actions.size())
                         return;
                      const auto             expected = actions[next];
                      const auto             called   = item.action();
                      psibase::AccountNumber sender   = called.sender();
                      psibase::AccountNumber callee   = called.service();
                      psibase::MethodNumber  method   = called.method();
                      std::span<const char>  args     = called.rawData();
                      psibase::AccountNumber wantFrom = expected.sender();
                      psibase::AccountNumber wantTo   = expected.service();
                      psibase::MethodNumber  wantWhat = expected.method();
                      std::span<const char>  wantArgs = expected.rawData();
                      if (sender != wantFrom || callee != wantTo || method != wantWhat ||
                          !std::ranges::equal(args, wantArgs))
                         return;
                      if (item.error())
                      {
                         result = PushRefusalAction{next, callee, method};
                         done   = true;
                      }
                      ++next;
                   }
                });
            if (done)
               break;
         }
         return result;
      }
      return std::nullopt;
   }

   /// THE maker of a refusal: every refusal RTransact hands out is made
   /// here, whatever the status of the reply that carries it.
   ///
   /// - `trace`: of the run that failed, when one was kept. With an error
   ///   in it the refusal is the trace's: the cause it names (a trace with
   ///   an error and no cause is from a node that does not say who failed
   ///   it; nothing is claimed for the node then: it reads as a service's),
   ///   the bytes and the text.
   /// - `words`: RTransact's own, for a refusal with no failed trace (a
   ///   duplicate, a sequence that is used up): a service's refusal whose
   ///   bytes and text are the words.
   /// - `action`: the action of the transaction that failed in that trace
   ///   (failedPushAction), where it is known. It is found while the
   ///   transaction is at hand, which the trace may outlive.
   inline PushRefusal makePushRefusal(
       const psibase::Checksum256&                               trxId,
       std::optional<psio::pssz_view<psibase::TransactionTrace>> trace,
       std::string_view                                          words,
       const std::optional<PushRefusalAction>&                   action = {})
   {
      using namespace push_refusal_detail;
      PushRefusal result;
      result.error.trxId = hex(trxId);
      if (trace)
      {
         if (auto error = trace->error())
         {
            const std::string_view text = static_cast<std::string_view>(*error);
            const std::uint8_t     code = trace->cause().value_or(0);
            if (code == 0)
            {
               result.cause       = "service";
               result.error.bytes = hex(text);
               if (isText(text))
                  result.text = text;
            }
            else
            {
               // The code as a u32, low byte first
               const std::uint8_t packed[4] = {code, 0, 0, 0};
               result.cause                 = "node";
               result.error.bytes           = hex(packed);
               if (!text.empty() && isText(text))
                  result.text = text;
               else if (auto name = pushCauseName(code); !name.empty())
                  result.text = name;
               else
                  result.text = "cause " + std::to_string(code);
            }
            if (action)
            {
               result.error.actionIndex = action->index;
               result.error.service     = action->service.str();
               result.error.method      = action->method.str();
            }
            return result;
         }
      }
      result.cause       = "service";
      result.error.bytes = hex(words);
      if (isText(words))
         result.text = words;
      return result;
   }
}  // namespace SystemService
