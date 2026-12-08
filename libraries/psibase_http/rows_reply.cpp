#include "rows_reply.hpp"

#include <psio/pssz.hpp>

#include <algorithm>
#include <cctype>

namespace psibase::http
{
   namespace
   {
      bool iequals(std::string_view a, std::string_view b)
      {
         return a.size() == b.size() &&
                std::equal(a.begin(), a.end(), b.begin(),
                           [](unsigned char x, unsigned char y)
                           { return std::tolower(x) == std::tolower(y); });
      }

      std::string_view trim(std::string_view s)
      {
         auto space = [](unsigned char c) { return std::isspace(c) != 0; };
         while (!s.empty() && space(s.front()))
            s.remove_prefix(1);
         while (!s.empty() && space(s.back()))
            s.remove_suffix(1);
         return s;
      }

      std::string hex(std::span<const char> bytes)
      {
         static constexpr char digits[] = "0123456789abcdef";
         std::string           result;
         result.reserve(bytes.size() * 2);
         for (unsigned char c : bytes)
         {
            result.push_back(digits[c >> 4]);
            result.push_back(digits[c & 15]);
         }
         return result;
      }

      std::optional<std::uint64_t> number(std::string_view text)
      {
         if (text.empty())
            return std::nullopt;
         std::uint64_t result = 0;
         for (unsigned char c : text)
         {
            if (c < '0' || c > '9')
               return std::nullopt;
            if (result > (UINT64_MAX - (c - '0')) / 10)
               return std::nullopt;
            result = result * 10 + (c - '0');
         }
         return result;
      }

      struct Unsatisfiable
      {
      };

      // One Range of bytes of a body of `size` bytes. nullopt: no range
      // this node answers (absent, another unit, several ranges, bad
      // syntax): the whole body. Throws Unsatisfiable for a range that
      // cannot be satisfied.
      std::optional<std::pair<std::uint64_t, std::uint64_t>> byteRange(
          std::optional<std::string_view> header,
          std::uint64_t                   size)
      {
         if (!header)
            return std::nullopt;
         auto text = trim(*header);
         if (!text.starts_with("bytes="))
            return std::nullopt;
         auto spec = trim(text.substr(6));
         if (spec.find(',') != std::string_view::npos)
            return std::nullopt;
         auto dash = spec.find('-');
         if (dash == std::string_view::npos)
            return std::nullopt;
         auto first = trim(spec.substr(0, dash));
         auto last  = trim(spec.substr(dash + 1));
         if (first.empty())
         {
            // the last n bytes
            auto n = number(last);
            if (!n)
               return std::nullopt;
            if (*n == 0)
               throw Unsatisfiable{};
            return std::pair{*n > size ? 0 : size - *n, size - 1};
         }
         auto from = number(first);
         if (!from)
            return std::nullopt;
         std::uint64_t to;
         if (last.empty())
            to = size - 1;
         else
         {
            auto n = number(last);
            if (!n || *n < *from)
               return std::nullopt;
            to = std::min(*n, size - 1);
         }
         if (*from >= size)
            throw Unsatisfiable{};
         return std::pair{*from, to};
      }

      std::string_view strong(std::string_view tag)
      {
         tag = trim(tag);
         if (tag.starts_with("W/"))
            tag.remove_prefix(2);
         return tag;
      }

      // Whether an If-None-Match value names `etag` (weak comparison, as
      // RFC 9110 has it)
      bool noneMatchNames(std::string_view header, std::string_view etag)
      {
         if (trim(header) == "*")
            return true;
         while (true)
         {
            auto comma = header.find(',');
            if (strong(header.substr(0, comma)) == strong(etag))
               return true;
            if (comma == std::string_view::npos)
               return false;
            header.remove_prefix(comma + 1);
         }
      }

      // If-Range: a strong comparison with one tag
      bool ifRangeNames(std::string_view header, std::string_view etag)
      {
         return trim(header) == trim(etag) && !trim(etag).starts_with("W/");
      }
   }  // namespace

   std::string rowMissing(const RowPart& part)
   {
      return "row " + hex(part.key) + " of the reply is not in the state";
   }

   std::string rowWrongLength(const RowPart& part, std::uint64_t actual)
   {
      return "row " + hex(part.key) + " of the reply has " + std::to_string(actual) +
             " bytes, not " + std::to_string(part.rowLen);
   }

   std::optional<RowsPlan> planRows(const RowsRequest& req, HttpReply& reply)
   {
      auto marked = [](const HttpHeader& h) { return iequals(h.name, sendRowsHeader); };
      if (std::ranges::none_of(reply.headers, marked))
         return std::nullopt;
      std::erase_if(reply.headers, marked);
      auto code = static_cast<std::uint16_t>(reply.status);
      if (code != 200)
         throw std::runtime_error("a reply that names rows has status " + std::to_string(code) +
                                  ", not 200");
      HttpRows record;
      {
         auto body = std::move(reply.body);
         reply.body.clear();
         try
         {
            record = psio::from_pssz<HttpRows>(body);
         }
         catch (std::exception& e)
         {
            throw std::runtime_error(
                std::string("a reply that names rows: its body is not an HttpRows: ") + e.what());
         }
      }
      const auto size    = record.size;
      const auto rowSize = record.rowSize;
      auto&      rows    = record.rows;
      if (rowSize == 0 || rowSize > maxRowSize)
         throw std::runtime_error("a reply that names rows: rowSize " + std::to_string(rowSize) +
                                  " is not in 1..=" + std::to_string(maxRowSize));
      if (rows.size() > maxRows)
         throw std::runtime_error("a reply that names rows: " + std::to_string(rows.size()) +
                                  " rows, more than " + std::to_string(maxRows));
      if (size == 0 || size / rowSize + (size % rowSize != 0) != rows.size())
         throw std::runtime_error("a reply that names rows: " + std::to_string(rows.size()) +
                                  " rows for " + std::to_string(size) + " bytes in rows of " +
                                  std::to_string(rowSize));
      for (const auto& row : rows)
         if (row.db != static_cast<std::uint32_t>(DbId::service) &&
             row.db != static_cast<std::uint32_t>(DbId::writeOnly))
            throw std::runtime_error("a reply that names rows: database " +
                                     std::to_string(row.db) + " is not service or writeOnly");

      std::optional<std::string> etag;
      for (const auto& h : reply.headers)
         if (iequals(h.name, "ETag"))
         {
            etag = h.value;
            break;
         }
      RowsPlan result;
      bool     conditional = req.method == "GET" || req.method == "HEAD";
      if (conditional && etag && req.ifNoneMatch && noneMatchNames(*req.ifNoneMatch, *etag))
      {
         result.status = 304;
         return result;
      }
      result.set.emplace_back("Accept-Ranges", "bytes");
      // A range is answered for a GET, and not when If-Range names another
      // version of the file.
      bool ranged =
          req.method == "GET" && (!req.ifRange || (etag && ifRangeNames(*req.ifRange, *etag)));
      std::optional<std::pair<std::uint64_t, std::uint64_t>> range;
      if (ranged)
      {
         try
         {
            range = byteRange(req.range, size);
         }
         catch (Unsatisfiable&)
         {
            result.set.emplace_back("Content-Range", "bytes */" + std::to_string(size));
            result.status = 416;
            return result;
         }
      }
      std::uint64_t first = 0, last = size - 1;
      if (range)
      {
         std::tie(first, last) = *range;
         result.set.emplace_back("Content-Range", "bytes " + std::to_string(first) + "-" +
                                                      std::to_string(last) + "/" +
                                                      std::to_string(size));
         result.status = 206;
      }
      result.length = last - first + 1;
      if (req.method == "HEAD")
         return result;
      const std::uint64_t count = rows.size();
      for (std::uint64_t index = 0; index < count; ++index)
      {
         auto start  = index * rowSize;
         auto rowLen = index + 1 == count ? size - start : rowSize;
         auto end    = start + rowLen;  // exclusive
         if (end <= first || start > last)
            continue;
         result.parts.push_back(RowPart{.db     = static_cast<DbId>(rows[index].db),
                                        .key    = std::move(rows[index].key),
                                        .rowLen = rowLen,
                                        .from   = first > start ? first - start : 0,
                                        .to     = std::min(last + 1, end) - start});
      }
      return result;
   }

   std::string exposeRowsHeaders(std::string_view                                        exposed,
                                 const std::vector<std::pair<std::string, std::string>>& set)
   {
      std::string result{trim(exposed)};
      if (result == "*")
         return result;
      for (const auto& [name, value] : set)
      {
         bool             found = false;
         std::string_view rest  = result;
         while (!found)
         {
            auto comma = rest.find(',');
            found      = iequals(trim(rest.substr(0, comma)), name);
            if (comma == std::string_view::npos)
               break;
            rest.remove_prefix(comma + 1);
         }
         if (!found)
         {
            if (!result.empty())
               result += ", ";
            result += name;
         }
      }
      return result;
   }
}  // namespace psibase::http
