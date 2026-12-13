#pragma once
#include <psibase/Rpc.hpp>
#include <algorithm>
#include <cctype>
#include <string>
#include <string_view>
#include <vector>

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

   /// A cookie name that is this network's to give: every name under the
   /// `__Host-` and `__Secure-` prefixes. All the cookies the node and the
   /// platform's services set are named so (the session, the billing and
   /// anonymous ids, the admin's session, values in transit during a
   /// sign-in, sign-up tickets), so the rule covers the ones not yet
   /// thought of. A browser applies the prefixes' rules whatever the case
   /// of the prefix; so does this.
   inline bool isPlatformCookieName(std::string_view name)
   {
      auto first = name.find_first_not_of(" \t");
      auto last  = name.find_last_not_of(" \t");
      name = first == std::string_view::npos ? std::string_view{}
                                             : name.substr(first, last - first + 1);
      auto begins = [&](std::string_view prefix)
      {
         return name.size() >= prefix.size() &&
                std::ranges::equal(name.substr(0, prefix.size()), prefix,
                                   [](unsigned char a, unsigned char b)
                                   { return std::tolower(a) == std::tolower(b); });
      };
      return begins("__host-") || begins("__secure-");
   }

   /// For a request that leaves the network (to a server an administrator
   /// named, which is not the node's and not a service's): removes every
   /// cookie this network could have set (isPlatformCookieName) and the
   /// Authorization header. Every other cookie stays: it is the outside
   /// site's own. A site that names its own cookies `__Host-...` or
   /// `__Secure-...` does not get them back through the node.
   ///
   /// Unlike removeCookies, an item without `=` is not an error here: the
   /// request is somebody else's site's, and is passed on as it came.
   inline void stripPlatformCredentials(psibase::HttpRequest& request)
   {
      for (auto iter = request.headers.begin(); iter != request.headers.end();)
      {
         if (iter->matches("authorization"))
         {
            iter = request.headers.erase(iter);
            continue;
         }
         if (iter->matches("cookie"))
         {
            std::string      kept;
            std::string_view rest{iter->value};
            while (!rest.empty())
            {
               auto item = rest.substr(0, rest.find(';'));
               rest.remove_prefix(std::min(rest.size(), item.size() + 1));
               auto start = item.find_first_not_of(" \t");
               if (start == std::string_view::npos)
                  continue;
               item = item.substr(start);
               if (isPlatformCookieName(item.substr(0, item.find('='))))
                  continue;
               // An item whose name is empty (`=value`) is nobody's cookie
               // by name: it is judged by its value, as the item with no
               // `=` is above, so that nothing written as this network's
               // names leaves in either form.
               if (item.starts_with('=') && isPlatformCookieName(item.substr(1)))
                  continue;
               if (!kept.empty())
                  kept += "; ";
               kept += item;
            }
            if (kept.empty())
            {
               iter = request.headers.erase(iter);
               continue;
            }
            iter->value = std::move(kept);
         }
         ++iter;
      }
   }

   /// For a reply that an outside server gives on a host of this network:
   /// removes every Set-Cookie that names a cookie this network could
   /// have set (isPlatformCookieName), and from the others the `Domain`
   /// attribute, so that what the site sets is for the host it answered
   /// on and no other host of the network.
   ///
   /// A COOKIE WITHOUT A NAME. A browser that keeps one sends it back as
   /// its bare value, and `Cookie: __Host-SESSION=x` reads the same
   /// whichever cookie it came from. It is written two ways: with no `=`
   /// at all (the whole pair is the value; judged as a name here, since
   /// that is how it would be read back), and with nothing before the
   /// `=` (`=__Host-SESSION=x`). The second is removed whatever its value:
   /// a site has no use for a cookie with no name on a host of this
   /// network, and no rule about its value has to be right.
   inline void stripPlatformSetCookies(std::vector<psibase::HttpHeader>& headers)
   {
      std::erase_if(headers,
                    [](psibase::HttpHeader& header)
                    {
                       if (!header.matches("set-cookie"))
                          return false;
                       std::string_view rest{header.value};
                       auto             pair = rest.substr(0, rest.find(';'));
                       auto             name = pair.substr(0, pair.find('='));
                       if (isPlatformCookieName(name))
                          return true;
                       if (pair.find('=') != std::string_view::npos &&
                           name.find_first_not_of(" \t") == std::string_view::npos)
                          return true;
                       std::string kept{pair};
                       rest.remove_prefix(std::min(rest.size(), pair.size() + 1));
                       while (!rest.empty())
                       {
                          auto item = rest.substr(0, rest.find(';'));
                          rest.remove_prefix(std::min(rest.size(), item.size() + 1));
                          auto name  = item.substr(0, item.find('='));
                          auto first = name.find_first_not_of(" \t");
                          auto last  = name.find_last_not_of(" \t");
                          name = first == std::string_view::npos
                                     ? std::string_view{}
                                     : name.substr(first, last - first + 1);
                          if (std::ranges::equal(name, std::string_view{"domain"},
                                                 [](unsigned char a, unsigned char b)
                                                 { return std::tolower(a) == b; }))
                             continue;
                          kept += ';';
                          kept += item;
                       }
                       header.value = std::move(kept);
                       return false;
                    });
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

   /// WHAT A REPLY THROUGH `/proxy/<service>/...` MAY BE
   /// (gofractally/psibase#2328, 4.3). Such a reply is another service's
   /// answer delivered on the asking host's origin, for that host's page
   /// to read: a query's result, a picture. On that origin it must never
   /// be a document or code, or the other service's page and script would
   /// run with what the asking host holds (its session, its storage; on
   /// the hosts that act for every app, everybody's). So only types that
   /// a browser neither renders as a document nor runs are let through,
   /// and this is the one list of them. Not on it, and not to be added:
   /// text/html, application/xhtml+xml, image/svg+xml and every XML type
   /// (documents, which may carry script), text/javascript and its
   /// aliases, application/wasm, text/css. A type not named here is
   /// refused, as is a reply with a body and no type. (One exception,
   /// for one kind of request: see isProxiedPictureOnlyType.)
   ///
   /// application/octet-stream is what the binary query formats (PSSZ, a
   /// compiled query's answer) and files of no known kind are sent as,
   /// and application/zip is a package file, which a page reads to
   /// install it; both are delivered marked as a download
   /// (proxiedReplyHeaders), which a page's script reading them, and a
   /// picture, do not notice.
   ///
   /// Sorted: searched by binary search.
   inline constexpr std::string_view proxiedDataTypes[] = {
       "application/json", "application/octet-stream", "application/zip", "image/avif",
       "image/gif",        "image/jpeg",               "image/png",       "image/webp",
       "image/x-icon",     "text/plain"};
   static_assert(std::ranges::is_sorted(proxiedDataTypes));

   /// The media type of a Content-Type value: without parameters, in lower case
   inline std::string mediaTypeOf(std::string_view contentType)
   {
      contentType = contentType.substr(0, contentType.find(';'));
      auto first  = contentType.find_first_not_of(" \t");
      auto last   = contentType.find_last_not_of(" \t");
      std::string result{first == std::string_view::npos
                             ? std::string_view{}
                             : contentType.substr(first, last - first + 1)};
      for (auto& ch : result)
         ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
      return result;
   }

   inline bool isProxiedDataType(std::string_view contentType)
   {
      auto type = mediaTypeOf(contentType);
      return std::ranges::binary_search(proxiedDataTypes, std::string_view{type});
   }

   /// THE ONE TYPE THAT DEPENDS ON WHO ASKS: image/svg+xml. A raster
   /// picture (PNG, JPEG, ...) is pixels whatever loads it. A drawing is
   /// a document: opened as a page, or read by a script and put into
   /// one, it can carry script and run it on the asking host's origin.
   /// Drawn by a picture element it runs nothing and loads nothing
   /// outside itself. So it is delivered only to a request the browser
   /// itself says is a picture being drawn (`Sec-Fetch-Dest: image`,
   /// which a page cannot set), and refused to a script's fetch, to a
   /// navigation, and to a client that says nothing of what it is for.
   /// (The dock draws the app store's listing icons, which are drawings,
   /// this way.)
   inline bool isProxiedPictureRequest(const psibase::HttpRequest& request)
   {
      auto dest = request.getHeader("sec-fetch-dest");
      return dest && *dest == "image";
   }
   inline bool isProxiedPictureOnlyType(std::string_view contentType)
   {
      return mediaTypeOf(contentType) == "image/svg+xml";
   }

   /// What the node says of every reply through `/proxy/`, in place of
   /// whatever the answering service said under these names (its content
   /// policy is for its own pages and means nothing on another origin):
   /// should a browser ever be brought to show the reply as a page, the
   /// page can run nothing and load nothing, and the type the reply names
   /// is the type it is taken as.
   inline constexpr std::string_view proxiedReplyPolicy = "sandbox; default-src 'none'";
   inline std::vector<psibase::HttpHeader> proxiedReplyHeaders(std::string_view contentType)
   {
      std::vector<psibase::HttpHeader> result{
          {"Content-Security-Policy", std::string{proxiedReplyPolicy}},
          {"X-Content-Type-Options", "nosniff"}};
      if (auto type = mediaTypeOf(contentType);
          type == "application/octet-stream" || type == "application/zip")
         result.push_back({"Content-Disposition", "attachment"});
      return result;
   }

   /// Whether a request to `/proxy/` is one that is answered there at all:
   /// a page's script reading data (fetch), or a picture. A browser says
   /// what a request is for (Sec-Fetch-Dest, Sec-Fetch-Mode), and a page
   /// cannot change that. A navigation, a frame, an embedded object, a
   /// script, a style, a worker, a worklet, a font, a media element or
   /// anything else is refused whatever the answer would have been. A
   /// client that says nothing of it is not a browser loading a page, and
   /// is judged by the type of the reply alone.
   inline bool proxiedDestinationAllowed(const psibase::HttpRequest& request)
   {
      if (auto mode = request.getHeader("sec-fetch-mode"); mode && *mode == "navigate")
         return false;
      auto dest = request.getHeader("sec-fetch-dest");
      return !dest || *dest == "empty" || *dest == "image";
   }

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
