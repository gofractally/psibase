#pragma once
#include <psibase/Rpc.hpp>
#include <algorithm>

namespace SystemService::http_detail
{
   /// Authenticate the original request first, then remove every bearer secret
   /// before forwarding it to any application RPC or static server. Cookie names
   /// are case-sensitive: preserve ordinary application cookies such as session.
   inline void stripAuthenticationHeaders(psibase::HttpRequest& request)
   {
      request.removeCookies([](std::string_view name)
      {
         // Whitespace before '=' is malformed, but must not hide a sensitive
         // name from sanitization if a preceding Authorization header allowed
         // authentication without parsing the Cookie field.
         auto last = name.find_last_not_of(" \t");
         name = last == std::string_view::npos ? std::string_view{} : name.substr(0, last + 1);
         return name == "__Host-SESSION" || name == "__HOST-SESSION" || name == "SESSION" ||
                name == "__Secure-VISITOR" || name == "__Secure-ANON";
      });
      std::erase_if(request.headers,
                    [](const auto& header) { return header.matches("authorization"); });
   }

   /// The header by which a service is told which app's page a request was
   /// made through (gofractally/psibase#2328): the app whose host answered
   /// `/proxy/<service>/...`. Only the node sets it. Whatever a request
   /// carried under this name is removed before the request is routed.
   inline constexpr std::string_view viaHeader = "X-Psibase-Via";

   /// The header by which the entering route's switch is told that this
   /// host holds an account's session now, and whose
   /// (gofractally/psibase#2390). Only the node sets it, and only on a
   /// POST to that route: a service is otherwise never told whom a
   /// cookie names on a request from another origin's page. Whatever a
   /// request carried under this name is removed with the other.
   inline constexpr std::string_view hostSessionHeader = "X-Psibase-Host-Session";

   inline void stripViaHeader(psibase::HttpRequest& request)
   {
      std::erase_if(request.headers, [](const auto& header)
                    { return header.matches(viaHeader) || header.matches(hostSessionHeader); });
   }

   /// How long a browser may keep the answer to a preflight, in seconds.
   /// Without it a browser keeps one for 5 seconds, so every page load pays
   /// an OPTIONS before each request made across apps with a session (a
   /// client plugin's file, a query). What a preflight is answered does not
   /// depend on who asks or when (no credential reaches it), so it may be
   /// kept: 7200 is the longest Chromium keeps one; Firefox allows a day.
   /// A browser keeps it per (asking origin, address), in memory only.
   ///
   /// A preflight's answer is not an authorization: it decides only whether
   /// the browser sends the real request, which still meets the gate and
   /// the service. So an answer kept after a policy changed (an app closed
   /// its host, an origin is no longer allowed) loses nothing the node
   /// enforces. A service that wants a shorter life names it in its own
   /// answer, and that is left as it is.
   inline constexpr std::string_view preflightMaxAge = "7200";

   /// Says how long the answer to a preflight may be kept, unless the
   /// service that answered it said so itself.
   inline void setPreflightMaxAge(std::vector<psibase::HttpHeader>& headers)
   {
      for (const auto& header : headers)
         if (header.matches("access-control-max-age"))
            return;
      headers.push_back({"Access-Control-Max-Age", std::string(preflightMaxAge)});
   }

   /// Authorization is a CORS non-wildcard request header: '*' alone never
   /// authorizes it. Generic public preflight remains non-credentialed.
   inline std::vector<psibase::HttpHeader> defaultPreflightHeaders()
   {
      auto headers = psibase::allowCors();
      for (auto& header : headers)
         if (header.matches("access-control-allow-headers"))
            header.value = "*, Authorization";
      setPreflightMaxAge(headers);
      return headers;
   }
}  // namespace SystemService::http_detail
