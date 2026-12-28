#pragma once
#include <psibase/AccountNumber.hpp>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <algorithm>
#include <cctype>
#include <optional>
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

   /// The header by which the last step of a sign-in
   /// (`POST /common/accept-session`) is told whether this browser has a
   /// visitor's cookie that stands (gofractally/psibase#3532): `1` where
   /// the node reads the cookie as somebody, `0` where the browser has
   /// none or the one it has names nobody. A service is never shown that
   /// cookie (stripAuthenticationHeaders), and the route may be asked to
   /// leave one that stands as it is. Only the node sets it, only on a
   /// POST to that route, and always one of the two values there: a route
   /// that finds neither was not told. Whatever a request carried under
   /// this name is removed with the other two.
   inline constexpr std::string_view visitorStandsHeader = "X-Psibase-Visitor-Stands";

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
      std::erase_if(request.headers,
                    [](const auto& header)
                    {
                       return header.matches(viaHeader) || header.matches(hostSessionHeader) ||
                              header.matches(visitorStandsHeader);
                    });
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
   // ---------------------------------------------------------------------
   // WHO A REQUEST IS SERVED AS, AND WHETHER IT IS SERVED AT ALL, as far as
   // that is read from the request's own headers. It is here, and not in
   // the chain's HTTP service alone, because two services go by it and
   // must agree: the chain's HTTP service, which serves the request, and
   // the node's (x-http), which says whose usage the request is before
   // the chain's service is called. A request is charged to an account
   // only when it is served as that account; both read that from the
   // functions below. They take any request type (a request with its
   // body, or one that refers to it).
   // ---------------------------------------------------------------------

   /// The hosts this rule names. The same names as the chain's HTTP
   /// service's own (supervisorService, vaultService, ...).
   inline constexpr auto             supervisorHost = psibase::AccountNumber{"supervisor"};
   inline constexpr auto             vaultHost      = psibase::AccountNumber{"vault"};
   inline constexpr std::string_view vaultEnterFramePath = "/enter.html";
   inline constexpr std::string_view vaultOwnFramePath   = "/frame.html";
   /// The dock's account (packages/user/Home): the same name as
   /// common-lib's `DOCK_APP` (dock.ts).
   inline constexpr std::string_view dockHost = "home";

   /// The host part of a URL or an origin, without the port; nothing if
   /// the text has no scheme (`null`) or no host.
   inline std::optional<std::string_view> hostOfUrl(std::string_view url)
   {
      auto pos = url.find("://");
      if (pos == std::string_view::npos)
         return std::nullopt;
      auto host = url.substr(pos + 3);
      host      = host.substr(0, host.find('/'));
      host      = host.substr(0, host.find(':'));
      if (host.empty())
         return std::nullopt;
      return host;
   }

   /// The label of the host `source` under the root host `root` (which
   /// names no port), if it is a host under it.
   inline std::optional<std::string_view> labelUnder(std::string_view source, std::string_view root)
   {
      if (source.size() > root.size() + 1 &&
          psibase::iequal(source.substr(source.size() - root.size()), root) &&
          source[source.size() - root.size() - 1] == '.')
         return source.substr(0, source.size() - root.size() - 1);
      return std::nullopt;
   }

   /// Whether `origin`, the text of an Origin header, names a host of the
   /// network whose root host is `root`: the root host, or a host under
   /// it. THE HOST IS READ OUT OF THE TEXT AS THE RULE BETWEEN TWO APPS'
   /// HOSTS READS IT (hostOfUrl and labelUnder, which fromAnotherSubdomain
   /// goes by). A door that lets a page in by its Origin and then holds
   /// the page to that rule asks this, so that no text is a host of the
   /// network to the door and something else to the rule
   /// (gofractally/psibase#3424: the handshake of the events socket, which
   /// read `https://other.example/.<root>` as ending in the root).
   inline bool originOfNetwork(std::string_view origin, std::string_view root)
   {
      root        = root.substr(0, root.find(':'));
      auto source = hostOfUrl(origin);
      if (!source)
         return false;
      return psibase::iequal(*source, root) || labelUnder(*source, root).has_value();
   }

   /// True for a top-level page load, where a redirect is the right answer.
   template <typename Request>
   bool isNavigation(const Request& req)
   {
      if (req.method != "GET")
         return false;
      if (auto mode = req.getHeader("sec-fetch-mode"))
         return *mode == "navigate";
      // Clients that do not send fetch metadata: go by what they accept.
      if (auto accept = req.getHeader("accept"))
         return accept->find("text/html") != std::string_view::npos;
      return false;
   }

   /// The host a browser says a request came from: the Origin header, or
   /// the origin part of Referer for requests that carry no Origin (an
   /// image, a script). A page's script can leave either out; it cannot
   /// set either to another origin.
   template <typename Request>
   std::optional<std::string_view> sourceHost(const Request& req)
   {
      if (auto origin = req.getHeader("origin"))
         if (auto host = hostOfUrl(*origin))
            return host;
      if (auto referer = req.getHeader("referer"))
         return hostOfUrl(*referer);
      return std::nullopt;
   }

   /// True when the request names an origin other than its own host.
   template <typename Request>
   bool crossOrigin(const Request& req)
   {
      auto origin = req.getHeader("origin");
      if (!origin)
         return false;
      auto pos = origin->find("://");
      if (pos == std::string_view::npos)
         return true;
      auto host = origin->substr(pos + 3);
      host      = host.substr(0, host.find(':'));
      std::string_view own = req.host;
      own                  = own.substr(0, own.find(':'));
      return !psibase::iequal(host, own);
   }

   /// WHETHER A REQUEST'S SESSION SPEAKS FOR THE REQUEST. A session cookie
   /// that comes with a request naming another origin does not: it is
   /// nobody, account or guest, at every service. Browsers send a host's
   /// cookies along when a page of another origin asks them to, so the
   /// cookie is not whoever it names speaking. A caller that attaches a
   /// token itself (`bearer`; the supervisor does) means it, wherever it
   /// asks from.
   ///
   /// `sessionUser` is this rule for the account of a session. A reader of
   /// anything else a session holds (the guest of a passkey that has no
   /// account, `SessionInfo::guest`) asks this, and takes the session as
   /// none where the answer is false.
   ///
   /// WHAT THIS DOES NOT COVER: a request that names no origin. A cookie
   /// counts on a request of the host's own page, and on one that names no
   /// page at all: a program that is no browser, and also what a page of
   /// another host has a browser ask without an Origin (a picture, a
   /// script, a frame, a link, a fetch in `no-cors` mode). An app's host
   /// has to take those: every entry into an app is a navigation from the
   /// sign-in page's host, and the supervisor's page fetches apps' files
   /// ahead in `no-cors` mode, both with the cookie and no Origin. What a
   /// page of another app may ask of an app's host at all is
   /// `betweenHosts`'. A host of the node's own services is held to more:
   /// `nodeSessionSpeaks`.
   template <typename Request>
   bool sessionSpeaks(bool bearer, const Request& req)
   {
      return bearer || !crossOrigin(req);
   }

   /// A REQUEST THAT A PAGE OF ANOTHER HOST CAUSED WITHOUT NAMING ITSELF, as
   /// far as the browser says. It labels every request with where the page
   /// that caused it stands to the host asked (Sec-Fetch-Site), and a
   /// page's script can neither set nor remove the label: `same-site` and
   /// `cross-site` are a page of another host.
   ///
   /// A top-level navigation by GET is left out (a link, or `location`:
   /// Sec-Fetch-Mode `navigate` with Sec-Fetch-Dest `document`). Its answer
   /// goes to the person's own tab, and the page that linked reads nothing.
   /// A frame is a navigation too, and is not left out: the page that
   /// holds the frame put it there.
   ///
   /// False for a request that names an Origin (`crossOrigin` judges that
   /// one); for the labels `same-origin` (the host's own page) and `none`
   /// (the address bar, a bookmark); and where there is no label: a
   /// program that is no browser, or something between the browser and the
   /// node that took the label off.
   template <typename Request>
   bool unnamedFromAnotherPage(const Request& req)
   {
      if (req.getHeader("origin"))
         return false;
      auto site = req.getHeader("sec-fetch-site");
      if (!site || !(psibase::iequal(*site, "same-site") || psibase::iequal(*site, "cross-site")))
         return false;
      auto mode     = req.getHeader("sec-fetch-mode");
      auto dest     = req.getHeader("sec-fetch-dest");
      bool topLevel = req.method == "GET" && mode && psibase::iequal(*mode, "navigate") && dest &&
                      psibase::iequal(*dest, "document");
      return !topLevel;
   }

   /// WHETHER A REQUEST'S SESSION SPEAKS FOR THE REQUEST AT A HOST OF THE
   /// NODE'S OWN SERVICES (x-usage, x-signup, x-peers, ...): the rule of
   /// `sessionSpeaks`, and one look more. A session cookie is nobody there
   /// also on a request that names no origin and that the browser labels
   /// as caused by a page of another host (`unnamedFromAnotherPage`). So a
   /// cookie counts on a request of the host's own page, on a link the
   /// person followed, and on one that names no page at all (a program
   /// that is no browser).
   ///
   /// ONLY A NODE SERVICE THAT ANSWERS ITS OWN HOST ASKS THIS. An app's
   /// host cannot be held to the label (`sessionSpeaks` says why), so this
   /// is a second function and not a look inside the first: no request to
   /// an app's host passes through here. The service that asks knows that
   /// it is one of the node's own; nothing here reads that out of the
   /// host's name. x-http asks it too, for who is CHARGED for a request to
   /// such a host (its `identifyUser`, which knows from the node's own
   /// tables that the host's account is node-local code): an account is
   /// charged only for a request that is served as that account.
   ///
   /// x-admin has a narrower rule of its own for its cookie (AdminLogin,
   /// `fromAdminPage` and `cookieMayAct`): a request with no Origin counts
   /// there only where the browser says that the host's own page asked,
   /// or, for a page on the admin host, the address bar. A program that is
   /// no browser and a link from another host's page do not count there.
   template <typename Request>
   bool nodeSessionSpeaks(bool bearer, const Request& req)
   {
      return bearer || !(crossOrigin(req) || unnamedFromAnotherPage(req));
   }

   /// `nodeSessionSpeaks` for the account of a session, as `sessionUser`
   /// is `sessionSpeaks` for it.
   template <typename Request>
   std::optional<psibase::AccountNumber> nodeSessionUser(
       std::optional<psibase::AccountNumber> user,
       bool                                  bearer,
       const Request&                        req)
   {
      if (!nodeSessionSpeaks(bearer, req))
         return std::nullopt;
      return user;
   }

   /// THE ACCOUNT A REQUEST IS SERVED AS: the one its session names
   /// (`user`), unless the request is a page of one origin asking another
   /// host. Browsers send that host's cookies along when the page asks
   /// them to, so the cookie is not taken as the user speaking: the
   /// request is nobody's (`sessionSpeaks`). A caller that attaches a token
   /// itself (`bearer`; the supervisor does) means it.
   ///
   /// This is also whose usage the request is: a request that is nobody's
   /// is charged to no account (x-http's identifyUser).
   template <typename Request>
   std::optional<psibase::AccountNumber> sessionUser(std::optional<psibase::AccountNumber> user,
                                                     bool                                  bearer,
                                                     const Request&                        req)
   {
      if (!sessionSpeaks(bearer, req))
         return std::nullopt;
      return user;
   }

   /// A request made by a page of another subdomain of this network
   /// (gofractally/psibase#2328, 4.2). An app's page talks to its own
   /// host; what it wants of another service it asks for through its own
   /// host (`/proxy/<service>/...`), so that the request names the app's
   /// user and is recorded as made through that app. A request sent
   /// straight to another app's host carries that host's session or none.
   ///
   /// The browser says so in two ways, and either is enough:
   ///
   ///  - It labels every request with Sec-Fetch-Site, and a page's script
   ///    can neither change nor remove the label. With the label
   ///    `same-site`, which subdomain the request came from is read from
   ///    Origin, or Referer where there is no Origin; a page can leave
   ///    those out, not set them to another's. A source that cannot be
   ///    told is another subdomain.
   ///
   ///  - It names the asking page's origin in the Origin header of every
   ///    request a script makes of another origin, and of every request
   ///    that is not a GET or a HEAD; a page cannot set that either. An
   ///    Origin that names the network's bare name or another of its
   ///    hosts is a page of that host asking, whatever label the request
   ///    carries and where it carries none (a browser that sends no
   ///    labels; something between the browser and the node that removed
   ///    them).
   ///
   /// A request with neither (no label, and no Origin naming a host of
   /// the network) was not made by a page of another subdomain as far as
   /// can be told (the command line tool, a script, another node; this
   /// host's own page; the address bar; another site entirely) and is
   /// not what this is about.
   struct CrossSubdomain
   {
      bool             is = false;
      std::string_view from;  // the other subdomain's label, when known
   };
   template <typename Request>
   CrossSubdomain fromAnotherSubdomain(const Request& req, std::string_view root)
   {
      std::string_view own = req.host;
      own                  = own.substr(0, own.find(':'));
      root                 = root.substr(0, root.find(':'));
      // The label of `source` under the root, if it is a host under it
      auto labelOf = [&](std::string_view source) { return labelUnder(source, root); };
      auto site    = req.getHeader("sec-fetch-site");
      if (site && *site == "same-site")
      {
         auto source = sourceHost(req);
         if (!source)
            return {.is = true};
         if (psibase::iequal(*source, own))
            return {};
         if (auto label = labelOf(*source))
            return {.is = true, .from = *label};
         return {.is = true};
      }
      // No label, or any other: what Origin says, if it names a host of
      // this network other than the one asked.
      if (auto origin = req.getHeader("origin"))
      {
         if (auto source = hostOfUrl(*origin); source && !psibase::iequal(*source, own))
         {
            if (psibase::iequal(*source, root))
               return {.is = true};
            if (auto label = labelOf(*source))
               return {.is = true, .from = *label};
         }
      }
      return {};
   }

   /// The sources that may ask any app's host: the supervisor, which acts
   /// for the user in every app, and the node's own services (their names
   /// begin with "x-", which no ordinary account's can).
   inline bool trustedSource(std::string_view label)
   {
      return psibase::iequal(label, "supervisor") || label.starts_with("x-") ||
             label.starts_with("X-");
   }

   /// NO REQUESTS BETWEEN APP SUBDOMAINS: whether a request to the host
   /// of `target` (an account under the root host `root`) is refused
   /// because a page of another app's host makes it. The one place that
   /// decides it; the chain's HTTP service answers such a request 403, and
   /// x-http charges it to no account. A query over the events socket is
   /// asked the same (HttpServer::query): it is a request of the page that
   /// opened the socket, whose origin x-events names on it. So is what a
   /// message on that socket asks of a service's events, before anything
   /// of the message is applied (HttpServer::hostsRefusal).
   ///
   /// What is let through:
   ///  - every request to the supervisor's host (every app embeds its
   ///    frame);
   ///  - what the supervisor's pages and the node's own services' pages
   ///    ask (trustedSource);
   ///  - a link from one app to another: a top-level page navigation;
   ///  - the vault's two frame documents, as the document of a frame;
   ///  - the document of a frame the dock's page (`home`) asks for
   ///    (`dockFrame` says that this request is one).
   /// The reasons are where the chain's HTTP service applies this (serve).
   struct BetweenHosts
   {
      bool refused   = false;
      bool dockFrame = false;
   };
   /// What a refused request is answered (403, JSON, never kept), by
   /// whichever service answers for the host.
   inline constexpr std::string_view betweenHostsRefusal =
       R"({"error":"a page may not ask another app's host; use /proxy/<service>/ on its own host"})";
   template <typename Request>
   BetweenHosts betweenHosts(const Request&         req,
                             std::string_view       root,
                             psibase::AccountNumber target)
   {
      if (target == supervisorHost)
         return {};
      auto cross = fromAnotherSubdomain(req, root);
      if (!cross.is || trustedSource(cross.from))
         return {};
      auto dest       = req.getHeader("sec-fetch-dest");
      bool navigation = isNavigation(req);
      // A browser's navigation by GET carries no Origin. A GET that
      // carries one and no word of what it is (Sec-Fetch-Mode) is a
      // script's, whatever it says it accepts.
      if (!req.getHeader("sec-fetch-mode") && req.getHeader("origin"))
         navigation = false;
      bool topLevel   = navigation && (!dest || *dest == "document");
      bool enterFrame = false;
      if (target == vaultHost && (req.method == "GET" || req.method == "HEAD") && dest &&
          *dest == "iframe")
      {
         auto path  = req.path();
         enterFrame = path == vaultEnterFramePath || path == vaultOwnFramePath;
      }
      bool dockFrame = psibase::iequal(cross.from, dockHost) && navigation && dest &&
                       *dest == "iframe";
      return {.refused = !topLevel && !enterFrame && !dockFrame, .dockFrame = dockFrame};
   }
}  // namespace SystemService::http_detail
