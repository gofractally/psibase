#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceState.hpp>
#include <psio/graphql/pql.hpp>

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

namespace psibase
{
   namespace detail
   {
      // The hash of the code this service runs, in lowercase hex; nullopt
      // where the chain has no code row for it (the schema is then not
      // tagged). The twin of Rust's `own_code_hash`.
      inline std::optional<std::string> ownCodeHashHex()
      {
         auto row = Native::tables(KvMode::read).open<CodeTable>().get(getReceiver());
         if (!row)
            return std::nullopt;
         static constexpr char digits[] = "0123456789abcdef";
         std::string           hex;
         hex.reserve(2 * row->codeHash.size());
         for (std::uint8_t byte : row->codeHash)
         {
            hex.push_back(digits[byte >> 4]);
            hex.push_back(digits[byte & 0xf]);
         }
         return hex;
      }

      // ASCII letters compared without case; everything else exactly.
      inline bool pqlEqualIgnoreAsciiCase(std::string_view a, std::string_view b)
      {
         if (a.size() != b.size())
            return false;
         auto lower = [](char c)
         { return c >= 'A' && c <= 'Z' ? static_cast<char>(c + ('a' - 'A')) : c; };
         for (std::size_t i = 0; i < a.size(); ++i)
            if (lower(a[i]) != lower(b[i]))
               return false;
         return true;
      }

      // Whether the query string (what follows the first `?`) has the
      // item `v=<code>`: the address then names the code.
      inline bool pqlSchemaNamed(std::string_view query, std::string_view code)
      {
         while (true)
         {
            auto end  = query.find('&');
            auto part = query.substr(0, end);
            if (part.starts_with("v=") && pqlEqualIgnoreAsciiCase(part.substr(2), code))
               return true;
            if (end == std::string_view::npos)
               return false;
            query.remove_prefix(end + 1);
         }
      }

      // Whether an `If-None-Match` value names the code: any of its
      // comma-separated tags, the weak prefix `W/` and the quotes taken
      // off, is the code's hash, or is `*`.
      inline bool pqlSchemaUnchanged(std::string_view value, std::string_view code)
      {
         auto isSpace = [](char c)
         { return c == ' ' || c == '\t' || c == '\n' || c == '\v' || c == '\f' || c == '\r'; };
         while (true)
         {
            auto end = value.find(',');
            auto tag = value.substr(0, end);
            while (!tag.empty() && isSpace(tag.front()))
               tag.remove_prefix(1);
            while (!tag.empty() && isSpace(tag.back()))
               tag.remove_suffix(1);
            if (tag.starts_with("W/"))
               tag.remove_prefix(2);
            if (tag == "*")
               return true;
            while (!tag.empty() && tag.front() == '"')
               tag.remove_prefix(1);
            while (!tag.empty() && tag.back() == '"')
               tag.remove_suffix(1);
            if (tag == code)
               return true;
            if (end == std::string_view::npos)
               return false;
            value.remove_prefix(end + 1);
         }
      }
   }  // namespace detail

   /// Handle pql requests
   ///
   /// pql is a GraphQL query in binary form (`psio::graphql::pql`): a client
   /// compiles query text against the schema this service publishes, the
   /// service parses no text, and the answer is the PSSZ of what the query
   /// selects, which the client reads as typed values or turns back into
   /// the JSON a GraphQL client expects. The same reflected root answers
   /// both this and [serveGraphQL]: a service that calls
   /// `serveGraphQL(request, Query{...})` adds
   /// `servePql(request, Query{...})` with the same object.
   ///
   /// This is the twin of Rust's `psibase::serve_pql`: the same routes, the
   /// same request, answer and schema bytes, the same headers.
   ///
   /// * `POST /pql`: the body is a request as a pql client writes it (the
   ///   query's signature, then the query). The reply is the answer's bytes
   ///   (`application/octet-stream`, status 200): the data and the field
   ///   errors, or why the query was refused, or that it was compiled for
   ///   other field definitions than this service has (the client then
   ///   fetches the schema again).
   /// * `GET /pql-schema`: the schema, as bytes. It changes only when the
   ///   service's code does, so the reply's `ETag` is the hash of the code
   ///   this service runs (lowercase hex, quoted): a browser keeps the
   ///   schema and asks each time whether it is still that one
   ///   (`Cache-Control: no-cache`; `304` with no body to a matching
   ///   `If-None-Match`, before the schema is even written). At
   ///   `/pql-schema?v=<that hash, hex>` the address names the code, and the
   ///   reply is kept without asking again (`max-age=31536000, immutable`);
   ///   another `v` is answered as no `v`. `Access-Control-Expose-Headers:
   ///   ETag` lets a page of another origin read the tag. A service with no
   ///   code row answers the schema with none of these three headers.
   ///
   /// The path is the target before its first `?`. Everything else is
   /// somebody else's: `std::nullopt`. Every reply has the headers of
   /// `allowCors()`.
   ///
   /// A field whose type the engine cannot write is NOT in the published
   /// schema, and that is not a compile error: a service checks, in a test,
   /// that every root field it has under GraphQL is in the schema it
   /// publishes here.
   ///
   /// `limits` bound a request: by default a query of at most 8192 units
   /// and an answer of at most 8 MiB (`psio::graphql::pql::limits`); the
   /// engine itself refuses selection sets nested more than 32 deep. A
   /// query that is refused is answered with status 200 and the engine's
   /// reason in the answer's bytes, as in Rust. Rust's one refusal of its
   /// own, status 500 "the schema cannot be written: ...", has no twin
   /// here: this engine's schema is made from the types at compile time
   /// and writing it cannot fail.
   ///
   /// NOT YET: a bound on what a query may cost that is written down and
   /// the same for both doors (`limits.max_complexity` is off by default;
   /// the text door has its own, different limits). Until that is settled,
   /// turn this on for a service deliberately.
   template <typename QueryRoot>
   std::optional<HttpReply> servePql(const HttpRequest&                request,
                                     const QueryRoot&                  queryRoot,
                                     const psio::graphql::pql::limits& limits = {})
   {
      using Pql = psio::graphql::pql::service<std::remove_cvref_t<QueryRoot>>;
      std::string_view target{request.target};
      auto             mark = target.find('?');
      auto             base = target.substr(0, mark);
      if (base == "/pql" && request.method == "POST")
      {
         return HttpReply{
             .status      = HttpStatus::ok,
             .contentType = "application/octet-stream",
             .body        = Pql::answer(queryRoot, request.body, limits),
             .headers     = allowCors(),
         };
      }
      if (base == "/pql-schema" && request.method == "GET")
      {
         auto headers = allowCors();
         // Which code this is: what the schema is a function of.
         if (auto code = detail::ownCodeHashHex())
         {
            bool named = mark != std::string_view::npos &&
                         detail::pqlSchemaNamed(target.substr(mark + 1), *code);
            headers.push_back({"ETag", "\"" + *code + "\""});
            headers.push_back(
                {"Cache-Control", named ? "max-age=31536000, immutable" : "no-cache"});
            // Readable by a page of another origin (the supervisor asks
            // from its own), which may keep the schema under it.
            headers.push_back({"Access-Control-Expose-Headers", "ETag"});
            if (auto asked = request.getHeader("if-none-match");
                asked && detail::pqlSchemaUnchanged(*asked, *code))
            {
               return HttpReply{
                   .status  = HttpStatus::notModified,
                   .headers = std::move(headers),
               };
            }
         }
         return HttpReply{
             .status      = HttpStatus::ok,
             .contentType = "application/octet-stream",
             .body        = Pql::schema_bytes(),
             .headers     = std::move(headers),
         };
      }
      return std::nullopt;
   }  // servePql
}  // namespace psibase
