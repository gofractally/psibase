#pragma once

// A reply whose body is the values of rows of the chain's state, sent in
// order (gofractally/psibase#2431, piece 2): a file kept as chunks. The
// twin of rust/node/psinode-http/src/rows.rs.
//
// A query service answers with status 200, the header sendRowsHeader and a
// packed HttpRows as its body. planRows turns that and the request into
// what is sent: the whole body, a range of it (206), 304, 416, or a
// refusal. The connection then reads one row at a time, when the client
// has taken the one before (rows_body), so a large file is never in
// memory.
//
// Each row is read at the state published when it is about to be sent:
// nothing is held for the length of a download. A row that is gone, or is
// not as long as the record says, ends the reply: with a 500 if nothing
// was sent yet, by closing the connection otherwise.

#include <psibase/Rpc.hpp>
#include <psibase/db.hpp>

#include <boost/asio/buffer.hpp>
#include <boost/beast/core/error.hpp>
#include <boost/beast/http/error.hpp>
#include <boost/beast/http/message.hpp>
#include <boost/optional.hpp>

#include <cstdint>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace psibase::http
{
   // The longest row a reply may name.
   inline constexpr std::uint64_t maxRowSize = 8 * 1024 * 1024;
   // The most rows a reply may name.
   inline constexpr std::size_t maxRows = 65536;

   // One row and the part of it that is sent.
   struct RowPart
   {
      DbId              db;
      std::vector<char> key;
      // How long the row must be.
      std::uint64_t rowLen = 0;
      // The bytes of the row that are sent: [from, to)
      std::uint64_t from = 0;
      std::uint64_t to   = 0;
      friend bool   operator==(const RowPart&, const RowPart&) = default;
   };

   // What is to be sent for a reply that names rows.
   struct RowsPlan
   {
      // 200 or 206 with rows; 304 or 416 with none
      unsigned status = 200;
      // Headers that are set on the reply as the service gave it
      std::vector<std::pair<std::string, std::string>> set;
      // What Content-Length says: the bytes of `parts`, or of the body a
      // GET would have had when the request is a HEAD. 0 for 304 and 416.
      std::uint64_t length = 0;
      // Empty for a HEAD, a 304 and a 416
      std::vector<RowPart> parts;
   };

   // What the request says that matters here
   struct RowsRequest
   {
      std::string_view                method;
      std::optional<std::string_view> range;
      std::optional<std::string_view> ifRange;
      std::optional<std::string_view> ifNoneMatch;
   };

   // If `reply` names rows: takes the header and the record off it (its
   // body is then empty) and says what to send. nullopt: an ordinary
   // reply. Throws std::runtime_error with the words of the refusal (a
   // 500).
   std::optional<RowsPlan> planRows(const RowsRequest& req, HttpReply& reply);

   // The words for a row that cannot be sent
   std::string rowMissing(const RowPart& part);
   std::string rowWrongLength(const RowPart& part, std::uint64_t actual);

   // The names of `set`, added to a list of exposed headers that does not
   // have them ("*" has them all)
   std::string exposeRowsHeaders(std::string_view                                        exposed,
                                 const std::vector<std::pair<std::string, std::string>>& set);

   // The body of a reply that is sent from rows.
   struct rows_body
   {
      // Reads a row of the state published now. nullopt: no such row.
      using read_type =
          std::function<std::optional<std::vector<char>>(DbId, std::span<const char>)>;
      struct value_type
      {
         std::uint64_t        length = 0;
         std::vector<RowPart> parts;
         read_type            read;
         // The first part, if it was read before the reply was started
         std::optional<std::vector<char>> first;
         // Told why a reply was cut short
         std::function<void(const std::string&)> fault;
      };

      static std::uint64_t size(const value_type& body) { return body.length; }

      class writer
      {
        public:
         using const_buffers_type = boost::asio::const_buffer;

         template <bool isRequest, class Fields>
         writer(boost::beast::http::header<isRequest, Fields>&, value_type& body) : body_(body)
         {
         }

         void init(boost::beast::error_code& ec) { ec = {}; }

         boost::optional<std::pair<const_buffers_type, bool>> get(boost::beast::error_code& ec)
         {
            ec = {};
            if (next_ == body_.parts.size())
               return boost::none;
            const auto& part = body_.parts[next_];
            if (next_ == 0 && body_.first)
            {
               buf_ = std::move(*body_.first);
               body_.first.reset();
            }
            else
            {
               std::optional<std::vector<char>> value;
               std::string                      why;
               try
               {
                  value = body_.read(part.db, part.key);
                  if (!value)
                     why = rowMissing(part);
                  else if (value->size() != part.rowLen)
                     why = rowWrongLength(part, value->size());
               }
               catch (std::exception& e)
               {
                  why = e.what();
               }
               if (!why.empty())
               {
                  if (body_.fault)
                     body_.fault(why);
                  // Fewer bytes than the headers promised
                  ec = boost::beast::http::error::short_read;
                  return boost::none;
               }
               buf_ = std::move(*value);
            }
            ++next_;
            return {{const_buffers_type{buf_.data() + part.from,
                                        static_cast<std::size_t>(part.to - part.from)},
                     next_ != body_.parts.size()}};
         }

        private:
         value_type&       body_;
         std::size_t       next_ = 0;
         std::vector<char> buf_;
      };
   };
}  // namespace psibase::http
