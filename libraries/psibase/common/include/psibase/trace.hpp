#pragma once

#include <psibase/block.hpp>

#include <chrono>

namespace psibase
{
   struct InnerTrace;

   struct ActionTrace
   {
      Action                     action;
      std::vector<char>          rawRetval;
      std::vector<InnerTrace>    innerTraces;
      std::chrono::nanoseconds   totalTime;  // elapsed time, including inner actions
      std::optional<std::string> error;
   };
   PSIO_REFLECT(ActionTrace, action, rawRetval, innerTraces, totalTime, error)

   struct ConsoleTrace
   {
      std::string console;
   };
   PSIO_REFLECT(ConsoleTrace, console)

   struct InnerTrace
   {
      std::variant<ConsoleTrace, ActionTrace> inner;
   };
   PSIO_REFLECT(InnerTrace, inner)

   struct TransactionTrace
   {
      std::vector<ActionTrace> actionTraces;
      // What the transaction failed with: for a service's abort the bytes
      // the top-level action's service gave, as they are; for the node's
      // own failure the node's text.
      std::optional<std::string> error;
      // Who failed it (doc/consensus/host-api.md, section 4, "what a pusher
      // is handed"): 0 a service's abort, otherwise the node's cause code
      // (`causes` of doc/consensus/host-api.json); none when there is no
      // error. The Rust twin is TransactionTrace in rust/psibase/src/trace.rs.
      std::optional<std::uint8_t> cause;
   };
   PSIO_REFLECT(TransactionTrace, actionTraces, error, cause)

   // What stands for a trace that cannot be packed (gofractally/psibase#2409):
   // its outcome (the error, or none) and one action trace, in nobody's
   // name, whose console output says why the rest is not there ("The
   // trace of this transaction <why>: its action traces are omitted"). A client
   // reads the outcome as from any trace. The text ends as the note of a
   // trace that was too large to keep does (RTransact): "its action traces
   // are omitted."
   TransactionTrace cutTrace(const TransactionTrace& trace, std::string_view why);
   // True if this is what cutTrace makes
   bool isCutTrace(const TransactionTrace& trace);

   // Why a trace without an encoding is cut, for cutTrace
   inline std::string noEncoding(std::string_view error)
   {
      return "could not be encoded (" + std::string{error} + ")";
   }

   // Packs make(trace) and cannot fail: whether a transaction's trace has
   // an encoding does not decide what becomes of the transaction, or of
   // the process. A trace that has none (it nests deeper than the encoding
   // allows, which the limit on call depth, ConfigRow::maxCallDepth, keeps
   // execution from producing) is packed as cutTrace; the outcome is kept.
   template <typename F>
   std::vector<char> packWithTrace(const TransactionTrace& trace, F&& make)
   {
      std::vector<char> out;
      auto              status = psio::encode_pssz_checked(psio::pssz{}, make(trace), out);
      if (status.ok())
         return out;
      out.clear();
      auto cut = cutTrace(trace, noEncoding(status.error().what));
      if (psio::encode_pssz_checked(psio::pssz{}, make(cut), out).ok())
         return out;
      // The error itself has no encoding: only that there was one is left.
      out.clear();
      if (cut.error)
         cut.error = "The transaction failed; its error cannot be encoded";
      if (!psio::encode_pssz_checked(psio::pssz{}, make(cut), out).ok())
         out.clear();
      return out;
   }
   // The packed trace, or the packed cutTrace if it has no encoding
   std::vector<char> packTrace(const TransactionTrace& trace);

   void             trimRawData(ActionTrace& t, size_t max = 32);
   TransactionTrace trimRawData(TransactionTrace t, size_t max = 32);

   struct ServiceSchema;
   using GetSchemaFn = std::function<const ServiceSchema*(AccountNumber)>;
   struct NoSchema
   {
      const ServiceSchema* operator()(AccountNumber) const { return nullptr; }
   };

   void        prettyTrace(std::string& dest, const std::string& s, const std::string& indent = "");
   void        prettyTrace(std::string&        dest,
                           const ConsoleTrace& t,
                           const GetSchemaFn&  schemas = NoSchema{},
                           const std::string&  indent  = "");
   void        prettyTrace(std::string&       dest,
                           const ActionTrace& atrace,
                           const GetSchemaFn& schemas = NoSchema{},
                           const std::string& indent  = "");
   void        prettyTrace(std::string&            dest,
                           const TransactionTrace& ttrace,
                           const GetSchemaFn&      schemas = NoSchema{},
                           const std::string&      indent  = "");
   std::string prettyTrace(const ActionTrace& atrace,
                           const GetSchemaFn& schemas = NoSchema{},
                           const std::string& indent  = "");
   std::string prettyTrace(const TransactionTrace& ttrace,
                           const GetSchemaFn&      schemas = NoSchema{},
                           const std::string&      indent  = "");
}  // namespace psibase
