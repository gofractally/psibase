#include "services/system/CommonApi.hpp"

#include <psibase/HttpHeaders.hpp>
#include <psibase/check.hpp>
#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/json.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>

#include <algorithm>
#include <set>
#include <string_view>

static constexpr bool enable_print = false;

using namespace psibase;
using namespace LocalService;

namespace SystemService
{
   // The body of POST /common/set-host-cookie. The first four members are
   // in every request: a body without one of them is not read. `keep` is
   // the one member a request may leave out (KEEP WHAT STANDS, at the
   // route), and so the one that is optional here: a body without it is
   // read as it always was.
   struct CookieData
   {
      std::string         name;
      std::string         value;
      int                 maxAge   = 0;
      bool                httpOnly = false;
      std::optional<bool> keep;
   };
   PSIO_REFLECT(CookieData, name, value, maxAge, httpOnly, keep);

   // What the route answers a request with `keep`
   struct CookieKept
   {
      // The request carried a value of this cookie
      bool stood = false;
      // What the browser holds under the cookie's name once it has taken
      // this answer
      std::string value;
   };
   PSIO_REFLECT(CookieKept, stood, value);

   namespace
   {
      template <typename T>
      T extractData(HttpRequest& request)
      {
         return psio::from_ijson<T>(request.body);
      }

      bool isAllowedChar(char ch, std::string_view excluded)
      {
         auto c = static_cast<unsigned char>(ch);
         return c >= 0x21 && c <= 0x7E && excluded.find(ch) == std::string_view::npos;
      }

      bool isTokenChar(char ch)
      {
         return isAllowedChar(ch, "()<>@,;:\\\"/[]?={}");
      }

      bool isCookieOctet(char ch)
      {
         return isAllowedChar(ch, "\",;\\");
      }

      bool isValidCookieName(std::string_view name)
      {
         return !name.empty() && std::ranges::all_of(name, isTokenChar);
      }

      bool isValidCookieValue(std::string_view value)
      {
         if (value.size() >= 2 && value.front() == '"' && value.back() == '"')
            value = value.substr(1, value.size() - 2);
         return std::ranges::all_of(value, isCookieOctet);
      }

      // The form of a login token: three parts of base64url, none empty. What
      // is not of that form is never set as a session (it could only ever be
      // read back as "no session").
      bool isTokenForm(std::string_view token)
      {
         int parts = 0;
         while (true)
         {
            auto part = token.substr(0, token.find('.'));
            if (part.empty() || !std::ranges::all_of(part, [](unsigned char c) {
                   return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
                          (c >= '0' && c <= '9') || c == '-' || c == '_';
                }))
               return false;
            ++parts;
            if (part.size() == token.size())
               break;
            token.remove_prefix(part.size() + 1);
         }
         return parts == 3;
      }

      HttpHeader setCookieHeader(const std::string& name,
                                 const std::string& value,
                                 int                maxAge,
                                 bool               httpOnly)
      {
         std::string cookieName = "__Host-" + name;

         std::string cookieAttribs;
         cookieAttribs += "; Path=/";
         cookieAttribs += "; SameSite=Strict";
         cookieAttribs += "; Secure";
         cookieAttribs += "; Max-Age=" + std::to_string(maxAge);
         if (httpOnly)
            cookieAttribs += "; HttpOnly";

         std::string cookieValue = cookieName + "=" + value + cookieAttribs;
         return HttpHeader{"Set-Cookie", cookieValue};
      }

      // application/x-www-form-urlencoded value
      std::string formDecode(std::string_view in)
      {
         auto hex = [](char c) -> int
         {
            if (c >= '0' && c <= '9')
               return c - '0';
            if (c >= 'a' && c <= 'f')
               return c - 'a' + 10;
            if (c >= 'A' && c <= 'F')
               return c - 'A' + 10;
            return -1;
         };
         std::string out;
         for (std::size_t i = 0; i < in.size(); ++i)
         {
            if (in[i] == '+')
               out += ' ';
            else if (in[i] == '%' && i + 2 < in.size() && hex(in[i + 1]) >= 0 &&
                     hex(in[i + 2]) >= 0)
            {
               out += static_cast<char>(hex(in[i + 1]) * 16 + hex(in[i + 2]));
               i += 2;
            }
            else
               out += in[i];
         }
         return out;
      }

      std::optional<std::string> formField(std::string_view body, std::string_view name)
      {
         while (!body.empty())
         {
            auto item = body.substr(0, body.find('&'));
            body.remove_prefix(std::min(body.size(), item.size() + 1));
            auto eq = item.find('=');
            if (eq != std::string_view::npos && item.substr(0, eq) == name)
               return formDecode(item.substr(eq + 1));
         }
         return std::nullopt;
      }

      // ---------------------------------------------------------------
      // The entering page (gofractally/psibase#2380).
      //
      // A signed-out visit to an app starts here, on the app's own host: a
      // page of the node's that holds the vault's frame and nothing else.
      // LEAVING, it asks the frame for a one-time request and goes to the
      // sign-in page with it. RETURNING (the sign-in page posts the
      // session's token here, with the sealed grant in the address's
      // fragment), the node sets the session exactly as
      // `/common/accept-session` does, the page hands the grant to the
      // frame, and goes on to the app when the frame has answered.
      //
      // The session is set by the NODE, on a request from the sign-in page
      // only. This page never holds the token and cannot set a session: it
      // runs on an app's origin, and an app's origin is not trusted to say
      // who its visitor is (the page could be replaced by an app's service
      // worker, and anything it could do the app's own script could do).
      // A visitor can therefore be signed in to an app whose partition has
      // no key yet (the frame failed, or the browser later cleared the
      // partition while the session's cookie lived on): the page says so
      // and offers the hop again, and the vault's frame answers "no key"
      // to the app until it is taken.
      //
      // The page runs with the app origin's authority, so it is the node's
      // bytes only: one script, served here; nothing inline, nothing of the
      // app's. Its content policy is set here and is not the app's or the
      // site's.
      //
      // ONE THING IS KEPT IN THE APP ORIGIN'S STORAGE: the fragment the
      // visitor's address came with, when it is not this page's own carrier
      // (an app's link such as `/c/<slug>/join#<secret>`). The page is left
      // for the sign-in page and loaded again on the way back, and a
      // fragment does not travel with either step; so it is put in this
      // tab's sessionStorage on this origin, under one key, with the path
      // it came with and for ten minutes, and put back on that same path
      // when the page goes on to it. It is the app's own value: the app's
      // script would have read it from the address had the visitor been
      // signed in, and can read this origin's storage in any case. It is
      // never put in a query, sent to the sign-in page, the vault or the
      // node, or written to a log. NOT CARRIED: a new person who goes on
      // from here to sign up (`signup=1`) arrives in Home, not back here;
      // what was kept for them is never used and expires.

      // A path on this host and nowhere else.
      bool isLocalPath(std::string_view path)
      {
         return !path.empty() && path.size() <= 2048 && path[0] == '/' &&
                !path.starts_with("//") && path.find('\\') == std::string_view::npos &&
                std::ranges::none_of(path,
                                     [](unsigned char c) { return c < 0x20 || c == 0x7f; });
      }

      std::string htmlAttr(std::string_view in)
      {
         std::string out;
         for (char c : in)
         {
            switch (c)
            {
               case '&':
                  out += "&amp;";
                  break;
               case '"':
                  out += "&quot;";
                  break;
               case '\'':
                  out += "&#39;";
                  break;
               case '<':
                  out += "&lt;";
                  break;
               case '>':
                  out += "&gt;";
                  break;
               default:
                  out += c;
            }
         }
         return out;
      }

      // The value of `name` in a target's query, decoded.
      std::optional<std::string> queryField(std::string_view target, std::string_view name)
      {
         auto q = target.find('?');
         if (q == std::string_view::npos)
            return std::nullopt;
         return formField(target.substr(q + 1), name);
      }

      // What the page is told, as attributes of its body.
      struct Entering
      {
         std::string root;  // the network's host, with its port if it has one
         std::string app;   // this host's app
         std::string path;  // where the visitor was going, on this host
         bool        returning = false;  // the sign-in page returned here
         bool        again     = false;  // ... for the second time
      };

      HttpReply enteringPage(const Entering& e, std::vector<HttpHeader> headers = {})
      {
         std::string page =
             "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
             "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">"
             // (As a meta: Referrer-Policy is not a header http-server lets a
             // service's reply carry.)
             "<meta name=\"referrer\" content=\"no-referrer\">"
             "<title>Signing in</title>"
             "<link rel=\"stylesheet\" href=\"/common/enter.css\"></head><body data-root=\"" +
             htmlAttr(e.root) + "\" data-app=\"" + htmlAttr(e.app) + "\" data-path=\"" +
             htmlAttr(e.path) + "\"";
         if (e.returning)
            page += " data-returning=\"1\"";
         if (e.again)
            page += " data-again=\"1\"";
         // The status line is in the page from the start, empty (it takes no
         // room): a live region is announced when its text changes while it
         // is there, and one that appears with its text can be missed.
         // (The mark turns only while the status line says something and no
         // choice is offered: an ordinary pass through this page shows
         // nothing, so nothing flickers. All of it is the stylesheet's.)
         page += "><main><div class=\"mark\" aria-hidden=\"true\"></div>"
                 "<p id=\"status\" role=\"status\"></p>"
                 "<p id=\"ways\" hidden><a id=\"again\">Try again</a> &middot; "
                 "<a id=\"on\">Go on without it</a></p></main>"
                 "<script src=\"/common/enter.js\"></script></body></html>";
         headers.push_back({"Cache-Control", "no-store"});
         // (No connect-src: the page makes no request of its own.)
         headers.push_back({"Content-Security-Policy",
                            // (The supervisor's frame is held only for a visitor who
                            // arrives with a new account from the vault's own page:
                            // gofractally/psibase#2390.)
                            "default-src 'none'; script-src 'self'; style-src 'self'; frame-src vault." + e.root +
                                " supervisor." + e.root +
                                "; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"});
         headers.push_back({"X-Content-Type-Options", "nosniff"});
         return HttpReply{.status      = HttpStatus::ok,
                          .contentType = "text/html",
                          .body        = std::vector(page.begin(), page.end()),
                          .headers     = std::move(headers)};
      }

      // The page's script. The frame's messages are the contract of
      // gofractally/psibase#2334 (section 2d): every message carries `v: 1`
      // and the page's `id`; the page speaks only to the vault's origin and
      // hears only the frame's own window at that origin, one answer a
      // question; anything else is ignored.
      // The page's looks: one small sheet of its own, served from this host
      // (the page's policy allows nothing else, and no inline style). The
      // network's own pages cannot lend theirs: another origin's.
      constexpr std::string_view enteringStyle = R"css(:root { color-scheme: light dark; }
html, body { height: 100%; margin: 0; }
body {
  font: 16px/1.5 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  background: #fafbf9; color: #142629;
  display: flex; align-items: center; justify-content: center;
}
main { max-width: 26rem; padding: 1.5rem; text-align: center; }
#status { margin: 0; font-weight: 500; }
#status:empty { display: none; }
#ways { margin: 1rem 0 0; font-size: 0.9375rem; color: #52525b; }
a { color: #2563eb; text-decoration: underline; text-underline-offset: 2px; cursor: pointer; }
a:focus-visible { outline: 2px solid #2563eb; outline-offset: 2px; border-radius: 2px; }
.mark {
  box-sizing: border-box; width: 32px; height: 32px; margin: 0 auto 16px; border-radius: 50%;
  border: 3px solid #d7dfdc; border-top-color: #ffac32;
  animation: turn 0.9s linear infinite;
}
main:has(#status:empty) .mark, main:has(#ways:not([hidden])) .mark { display: none; }
@keyframes turn { to { transform: rotate(360deg); } }
@media (prefers-reduced-motion: reduce) { .mark { animation: none; } }
@media (prefers-color-scheme: dark) {
  body { background: #0f191b; color: #f4f7f6; }
  #ways { color: #a1a1aa; }
  a { color: #60a5fa; }
  a:focus-visible { outline-color: #60a5fa; }
  .mark { border-color: #344445; border-top-color: #ffac32; }
}
)css";

      constexpr std::string_view enteringScript = R"js("use strict";
(() => {
  const d = document.body.dataset;
  const scheme = location.protocol + "//";
  const vault = scheme + "vault." + d.root;
  const signIn = scheme + "supervisor." + d.root + "/sign-in.html";
  const returning = d.returning === "1";
  // The fragment is read once and removed before anything else runs.
  const arrivedWith = location.hash.slice(1);
  const fragment = new URLSearchParams(arrivedWith);
  history.replaceState(null, "", location.pathname + location.search);
  const grant = fragment.get("grant");

  // AN APP'S OWN FRAGMENT (its link was `<path>#<something>`) is kept for
  // the way back: see the node's note above this script. This page's own
  // carrier is `grant=<sealed>` and nothing else, on the returning page;
  // a fragment of exactly that shape is never the app's. Kept: in this
  // tab's storage on this origin, with the path it came with, for ten
  // minutes, at most 4096 characters. It goes nowhere else.
  const KEPT = "psibase.enter.fragment";
  const KEPT_MS = 10 * 60 * 1000;
  const KEPT_MAX = 4096;
  const OWN = /^grant=[A-Za-z0-9._-]{1,16384}$/;
  if (!returning && arrivedWith && !OWN.test(arrivedWith) && arrivedWith.length <= KEPT_MAX) {
    try {
      sessionStorage.setItem(KEPT, JSON.stringify({ path: d.path, fragment: arrivedWith, until: Date.now() + KEPT_MS }));
    } catch {
      // (A browser that refuses the storage: the visitor signs in, without it.)
    }
  }
  // What goes after `d.path` when the visitor goes on to it: "#" and the
  // kept fragment, or nothing. Taken ONCE, and the record is removed
  // whatever it says: one for another path, an old one, or a path that
  // has a fragment of its own puts nothing on the address.
  let taken;
  const kept = () => {
    if (taken !== undefined) return taken;
    taken = "";
    try {
      const text = sessionStorage.getItem(KEPT);
      if (text === null) return taken;
      sessionStorage.removeItem(KEPT);
      const was = JSON.parse(text);
      if (was && was.path === d.path && typeof was.fragment === "string" && was.fragment.length <= KEPT_MAX && !OWN.test(was.fragment) &&
          typeof was.until === "number" && Date.now() <= was.until && !d.path.includes("#")) taken = "#" + was.fragment;
    } catch {
      // (No storage, or a record that is not one: nothing is put back.)
    }
    return taken;
  };

  const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
  // A hidden frame of another origin of this network, and when it has loaded.
  const hold = (origin, path) => {
    const frame = document.createElement("iframe");
    frame.hidden = true;
    const loaded = new Promise((done) => frame.addEventListener("load", done, { once: true }));
    frame.src = origin + path;
    document.body.append(frame);
    return { origin, frame, loaded };
  };
  const vaultFrame = hold(vault, "/enter.html");

  // One question, one answer; no answer is a failure. Two waits: for the
  // frame to be THERE (a name to look up, a connection, a page and its
  // script: as long as any page load, so `FRAME_MS`), and then `ms` for its
  // answer, counted from the frame's load event, after which the work is
  // local. A vault that is down still lets the visitor through, late.
  const FRAME_MS = 10000;
  const ask = (message, ms, to = vaultFrame) =>
    new Promise((resolve) => {
      const { origin, frame, loaded } = to;
      let over = false;
      let timer = 0;
      const end = (answer) => {
        if (over) return;
        over = true;
        clearTimeout(timer);
        removeEventListener("message", hear);
        resolve(answer);
      };
      const hear = (e) => {
        if (e.origin !== origin || e.source !== frame.contentWindow) return;
        const a = e.data;
        if (!a || a.v !== 1 || a.id !== id || typeof a.type !== "string") return;
        end(a);
      };
      addEventListener("message", hear);
      timer = setTimeout(() => end({ type: "enter/failed", reason: "no-frame" }), FRAME_MS);
      loaded.then(() => {
        if (over) return;
        clearTimeout(timer);
        timer = setTimeout(() => end({ type: "enter/failed", reason: "timeout" }), ms);
        frame.contentWindow.postMessage({ v: 1, id, ...message }, origin);
      });
    });

  const status = document.getElementById("status");
  const opening = d.app === "home" ? "Opening Home\u2026" : "Opening " + d.app + "\u2026";
  const signup = new URLSearchParams(location.search).get("signup") === "1";
  const slow = returning ? undefined : setTimeout(() => {
    status.textContent = signup ? "Starting sign-up\u2026" : "Signing in\u2026";
  }, 1000);
  if (returning) status.textContent = opening;

  // Reached on the returning page only, where the vault's frame, asked to
  // finish, said neither that the key is kept nor that none was needed: it
  // failed, it did not answer in time, or it asked for one more round on
  // the page that IS the second round (the first time the page goes round
  // by itself: the last lines of this script).
  // The visitor IS signed in here (this page is the node's answer to the
  // sign-in page's form, and that answer set the session, or left the one
  // that stood where the form says `visitorOnly`); what failed is the key.
  // Two ways on: once more from the start with a fresh request, or into
  // the app without the key. A call there that has to be signed and finds
  // no key is not sent, and is answered that the visitor's passkey is
  // needed first (`key-needed`).
  const stop = () => {
    clearTimeout(slow);
    status.textContent = "You are signed in, but this browser did not get your key for this app, so nothing can be sent from it yet.";
    // (An app's fragment goes with both: once more round, it is kept anew.)
    document.getElementById("again").href = "/common/enter?path=" + encodeURIComponent(d.path) + kept();
    // The path was checked by the node before it was put in this page.
    document.getElementById("on").href = d.path + kept();
    document.getElementById("ways").hidden = false;
  };

  // INTO THE APP, at the path the visitor asked for (the node checked it
  // before it was put in this page). A page there replaces this one. What
  // is there may not be a page: a file the browser keeps instead of showing
  // (a download) leaves this document in the tab, as does a reply with no
  // content. Nothing tells a page that this happened, and it used to wait
  // for ever under "Signing in..." (gofractally/psibase#2442). So: a
  // document that is still here `LANDED_MS` after it sent the browser on
  // says where things stand and offers the ways on. A page that is only
  // slow to come replaces this one when it comes, whatever is shown.
  const LANDED_MS = 4000;
  const enterApp = () => {
    location.replace(d.path + kept());
    setTimeout(() => {
      clearTimeout(slow);
      status.textContent = "You are signed in. What you asked for did not open as a page: if it is a file, your browser has downloaded it.";
      const again = document.getElementById("again");
      again.textContent = "Ask for it again";
      again.href = d.path + kept();
      const on = document.getElementById("on");
      on.textContent = "Go to this app\u2019s front page";
      on.href = "/";
      document.getElementById("ways").hidden = false;
    }, LANDED_MS);
  };

  // To the sign-in page. `request` is the vault's and is carried unread.
  const leave = (request, again) => {
    // (`via`: the sign-in page is told that it was this page that sent the
    // visitor, and so that the vault's frame HERE has left its one-time
    // key for this app with the node; a page of the app's own that sends a
    // visitor to sign in has not.)
    const to = new URLSearchParams({ app: d.app, path: d.path, via: "enter" });
    if (typeof request === "string" && request.length <= 512 && /^[A-Za-z0-9._~-]+$/.test(request)) to.set("enter", request);
    if (again) to.set("enterAgain", "1");
    location.replace(signIn + "?" + to);
  };

  // ARRIVING WITH A NEW ACCOUNT (gofractally/psibase#2390): the vault's own
  // page made the account and sent the visitor here, with no sign-in page
  // on the way. What it left with the node for this app is collected by
  // the two frames, and by nothing of this page: the vault's frame takes
  // the keys for this app's pages, and the supervisor's frame takes the
  // account's signed sign-in, exchanges it and has the node set this
  // host's session. This page is told only that it was done. `arrived` is
  // anybody's to write in an address: it only makes the page ask, and
  // where nothing waits the visitor signs in as ever.
  const arrive = async () => {
    history.replaceState(null, "", location.pathname + "?path=" + encodeURIComponent(d.path));
    clearTimeout(slow);
    status.textContent = opening;
    // (Whatever the vault's frame found: where no keys waited, the app's own
    // pages have the visitor fetch them, signed in by then.)
    await ask({ type: "enter/collect" }, 10000);
    const done = await ask({ type: "arrive/finish" }, 30000, hold(scheme + "supervisor." + d.root, "/arrive.html"));
    return done.type === "arrive/done";
  };

  (async () => {
    if (!returning && new URLSearchParams(location.search).get("arrived") === "1") {
      if (await arrive()) {
        enterApp();
        return;
      }
    }
    if (!returning) {
      // Making a key pair is local work: a frame that is loaded and has
      // not answered in 3 s is not going to, and the visitor signs in
      // without a request.
      const a = await ask({ type: "enter/begin" }, 3000);
      // `signup=1`: the sign-in page sent the visitor round by here so that
      // the vault's frame leaves its one-time key for this app before an
      // account is made (gofractally/psibase#2390); on to the node's
      // sign-up service, which is told the app and the path and no more:
      // `next` is the two as one value, where the visitor was going, which
      // the new account's arrival at Home carries (gofractally/psibase#2532).
      if (new URLSearchParams(location.search).get("signup") === "1") {
        location.replace(scheme + "x-signup." + d.root + "/?" + new URLSearchParams({ app: d.app, path: d.path, next: d.app + d.path }));
        return;
      }
      leave(a.type === "enter/begun" ? a.request : undefined, false);
      return;
    }
    const a = await ask({ type: "enter/finish", grant: grant || null }, 10000);
    if (a.type === "enter/kept" || a.type === "enter/direct") {
      enterApp();
    } else if (a.type === "enter/again" && d.again !== "1") {
      leave(a.request, true);
    } else {
      stop();
    }
  })();
})();
)js";

      HttpHeader allowCredentials()
      {
         return HttpHeader{"Access-Control-Allow-Credentials", "true"};
      }

      void reflectRequestedHeaders(std::vector<HttpHeader>& headers, const HttpRequest& req)
      {
         if (auto requested = req.getHeader("access-control-request-headers"); requested)
         {
            for (auto& h : headers)
            {
               if (h.name == "Access-Control-Allow-Headers")
               {
                  h.value = *requested;
                  break;
               }
            }
         }
      }

      std::vector<HttpHeader> allowCorsFrom(const HttpRequest& req, AccountNumber subdomain)
      {
         bool hostIsSubdomain = to<XHttp>().rootHost(req.host) != req.host;
         return allowCors(req, subdomain, hostIsSubdomain);
      }

      // The value of one cookie of the request, if it has it exactly once.
      std::optional<std::string> cookieValue(const HttpRequest& req, std::string_view name)
      {
         std::optional<std::string> found;
         for (const auto& header : req.headers)
         {
            if (!header.matches("cookie"))
               continue;
            std::string_view rest{header.value};
            while (!rest.empty())
            {
               auto item = rest.substr(0, rest.find(';'));
               rest.remove_prefix(std::min(rest.size(), item.size() + 1));
               while (!item.empty() && item.front() == ' ')
                  item.remove_prefix(1);
               auto eq = item.find('=');
               if (eq != std::string_view::npos && item.substr(0, eq) == name)
               {
                  if (found)
                     return std::nullopt;
                  found = std::string{item.substr(eq + 1)};
               }
            }
         }
         return found;
      }

      // EVERY value a request carries under one cookie's name, in the
      // request's order: each `Cookie` header, each item of it. Blanks
      // around a name and around a value are part of neither. (An item
      // with no `=` has no name, and is no value of any.)
      std::vector<std::string_view> carriedValues(const HttpRequest& req, std::string_view name)
      {
         auto trimmed = [](std::string_view text) -> std::string_view
         {
            auto first = text.find_first_not_of(" \t");
            if (first == std::string_view::npos)
               return {};
            return text.substr(first, text.find_last_not_of(" \t") - first + 1);
         };
         std::vector<std::string_view> values;
         for (const auto& header : req.headers)
         {
            if (!header.matches("cookie"))
               continue;
            std::string_view rest{header.value};
            while (!rest.empty())
            {
               auto item = rest.substr(0, rest.find(';'));
               rest.remove_prefix(std::min(rest.size(), item.size() + 1));
               auto eq = item.find('=');
               if (eq != std::string_view::npos && trimmed(item.substr(0, eq)) == name)
                  values.push_back(trimmed(item.substr(eq + 1)));
            }
         }
         return values;
      }

      // THE COOKIES `keep` IS FOR (POST /common/set-host-cookie; KEEP WHAT
      // STANDS, at the route): those that pages are MEANT to read, each by
      // the name a body gives it (no prefix), whole and as written. A
      // request with `keep` for any other name is refused. A name is put
      // here when a cookie is made for scripts to read; one that scripts
      // are not shown is never put here.
      //   HOSTDB-KEY  the supervisor's client key, in a browser where a
      //               cookie set by a server is the storage that lasts:
      //               its pages read it in their own cookie text
      constexpr std::string_view cookiesPagesRead[] = {"HOSTDB-KEY"};

      // What POST /common/set-host-cookie refuses a request with `keep`
      // for (KEEP WHAT STANDS, at the route), each in its own words
      constexpr std::string_view keepOwnHostWords =
          "Only a page of this host itself keeps what stands";
      constexpr std::string_view keepNotForWords =
          "keep is only for a cookie that pages are meant to read";
      constexpr std::string_view keepHttpOnlyWords = "keep is not for an HttpOnly cookie";
      constexpr std::string_view keepRemovalWords =
          "keep removes nothing: a max age of 0 is refused with it";
      constexpr std::string_view keepTwiceWords =
          "The request carries this cookie more than once with different values";
      constexpr std::string_view keepNoValueWords =
          "The request carries a value that is no cookie value";

      // The cookies that sign a visitor in to this host, from the form the
      // sign-in page posts (token, maxAge, visitorOnly); nothing if the form
      // is not one. Used by the two steps that end a sign-in, both of which
      // take it from the sign-in page only.
      //
      // `visitorCookie`: whether the network-wide cookie is among them. A
      // step that was asked to leave one that stands as it is says no
      // (/common/accept-session, `ifNoVisitor`). The form is judged the
      // same either way.
      std::optional<std::vector<HttpHeader>> sessionCookies(const HttpRequest& request,
                                                            std::string_view   body,
                                                            bool               visitorCookie = true)
      {
         auto token  = formField(body, "token");
         auto maxAge = formField(body, "maxAge").value_or("0");
         int  age    = 0;
         for (char c : maxAge)
         {
            if (c < '0' || c > '9' || age > 100'000'000)
               return std::nullopt;
            age = age * 10 + (c - '0');
         }
         // Of a token's form, or it is not set (gofractally/psibase#2383): for
         // both steps that share this.
         if (!token || !isTokenForm(*token))
            return std::nullopt;
         // A second cookie, for the whole network's hosts, says who to
         // bill when a page of this app queries another app's host. Apps
         // never see it and nothing treats it as the user speaking.
         std::string root{to<XHttp>().rootHost(request.host)};
         root = root.substr(0, root.find(':'));
         std::vector<HttpHeader> cookies;
         if (visitorCookie)
            cookies.push_back(
                {"Set-Cookie",
                 "__Secure-VISITOR=" + *token + "; Domain=" + root +
                     "; Path=/; SameSite=Lax; Secure; HttpOnly; Max-Age=" + std::to_string(age)});
         // "visitorOnly": this host already holds an account's session,
         // set by the supervisor when it signed the account in. Only the
         // billing identity is refreshed; the session is left alone.
         if (formField(body, "visitorOnly").value_or("") != "1")
            cookies.push_back(setCookieHeader("SESSION", *token, age, true));
         return cookies;
      }

      // Whether that form's max age is one to live by: not 0, which a form
      // without the field has too. (A max age that is not digits has
      // something other than a 0 in it; `sessionCookies` refuses that form.)
      bool livingMaxAge(std::string_view body)
      {
         auto maxAge = formField(body, "maxAge").value_or("0");
         return std::ranges::any_of(maxAge, [](char c) { return c != '0'; });
      }

      // Whether that form asks for this host's session to be set: the
      // session and not the billing identity alone, and one that is to
      // live (a max age of 0 takes a session away). For a form that
      // `sessionCookies` took: its max age is digits.
      bool setsSession(std::string_view body)
      {
         if (formField(body, "visitorOnly").value_or("") == "1")
            return false;
         return livingMaxAge(body);
      }

      // WHETHER THIS BROWSER HAS A VISITOR'S COOKIE THAT STANDS
      // (gofractally/psibase#3532), as the chain's HTTP service says it;
      // nothing where this copy of the code was not told. No service is
      // shown that cookie. The chain's HTTP service reads it, removes
      // whatever the request carried under the header's name, and says one
      // of two values on the route that asks (HttpServer.cpp, serve;
      // http_detail::visitorStandsHeader): the reading its own gate goes
      // by, so nothing is judged here.
      //
      // THE HEADER IS THAT SERVICE'S WORD ONLY ON A CALL IT MADE. The
      // node's own copy of this code (x-common) is called by x-http, which
      // hands a request on as it came: a header of this name is then
      // whatever the client wrote. So who called is looked at first, here
      // and nowhere else in this service.
      std::optional<bool> visitorStands(const HttpRequest& request)
      {
         if (getSender() != HttpServer::service)
            return std::nullopt;
         auto told = request.getHeader(SystemService::http_detail::visitorStandsHeader);
         if (told && *told == "1")
            return true;
         if (told && *told == "0")
            return false;
         return std::nullopt;
      }

      // WHETHER `token` WOULD STAND AS A VISITOR'S COOKIE AT THIS HOST
      // (gofractally/psibase#3532): the transaction service's answer for a
      // request to this host that carries that cookie and nothing else.
      // It is the question the chain's HTTP service asks of every request
      // for its gate (HttpServer.cpp, sessionOf), put to the same action,
      // so nothing of what makes a token stand is judged in this service.
      //
      // Of the answer only whether it names a visitor is taken. Nobody is
      // served as anyone by it, and the cookie in the request is one this
      // code wrote from a form: no browser's.
      //
      // For a token of a token's form (isTokenForm): nothing in it ends a
      // cookie's value.
      bool standsAsVisitor(const HttpRequest& request, std::string_view token)
      {
         auto session = to<SystemService::RTransact>().getSession(
             HttpRequest{.host    = request.host,
                         .method  = "GET",
                         .target  = "/",
                         .headers = {{"Cookie", "__Secure-VISITOR=" + std::string{token}}}});
         return !session.visitor.empty();
      }

      // NO SESSION AT A HOST OF THE NODE'S OWN SERVICES
      // (gofractally/psibase#3386). The doors that set a host's session
      // answer at every host, and so at the hosts of the node's own
      // services (x-events, x-peers, x-usage, ...). No page there says who
      // its visitor is by that cookie, and a browser sends a host's cookie
      // with every request that a page of any app makes of the host. So no
      // door sets one there. What stays answered at every host: the
      // network-wide billing identity (`visitorOnly`), and taking a
      // session away (a max age of 0, /common/end-session).
      //
      // x-admin's host is left as it was: an account listed as an
      // administrator acts by that cookie there.
      //
      // HOW A HOST OF THE NODE'S SERVICES IS KNOWN: BY ITS NAME, in both
      // copies of this code (x-common, with which the node answers the
      // hosts it has a server for, and common-api, the chain's). The
      // host's label under the network's name begins with "x-", which is
      // how the node's services are named, and which the chain's account
      // service reserves: it lets nobody but itself make an account so
      // named (Accounts.cpp). Not by whether this node has a service of
      // the name: where it has none (a service it has not installed; a
      // name nobody has), x-http hands the request to the chain's HTTP
      // service, the chain's copy answers /common/ at any well-formed
      // name, and a session set there would wait for the service to be
      // installed, or reach another node behind the same name that has
      // it. And not by which copy runs: nothing here checks who called.
      //
      // An app's host that an operator routes through x-proxy is answered
      // by the node's copy too, and is an app's host all the same: its
      // label does not begin with "x-". (The label as it is written, not
      // an account's number turned back into a name: a name too long for
      // a number is kept as a hash, which spells nothing.)
      //
      // THE LETTERS. x-http reads a host as it is written: a label in
      // other letters (X-Events) is no account's name there, is given to
      // no service, and never comes here. Should one come all the same,
      // the prefix is taken in either case, and the one exception is
      // "x-admin" as written.
      //
      // TWO REFUSALS, IN THIS ORDER (sessionRefusal, which the three
      // doors ask): this one, by the host's name alone (403); then a name
      // no account holds (404; gofractally/psibase#3443, heldByNoAccount
      // below), which asks the chain. A name of the node's services is
      // never put to the second: the chain holds no account so named, and
      // x-admin's host, the one such host that takes a session, would
      // fail it.
      constexpr std::string_view noSessionWords =
          "No session is set at a host of the node's own services";

      // The label of a request's host under the network's name, as it is
      // written (a view of the request's own host). Nothing at the
      // network's own name, and at a host that is not under it.
      std::string_view hostLabel(const HttpRequest& request)
      {
         std::string      root{to<XHttp>().rootHost(request.host)};
         std::string_view host{request.host};
         if (root.empty() || host.size() <= root.size() + 1 || !host.ends_with(root) ||
             host[host.size() - root.size() - 1] != '.')
            return {};
         return host.substr(0, host.size() - root.size() - 1);
      }

      // A name of the node's own services, in either case (THE LETTERS).
      bool namesNodeService(std::string_view label)
      {
         return label.size() >= 2 && (label[0] == 'x' || label[0] == 'X') && label[1] == '-';
      }

      // (of a host's label: hostLabel)
      bool takesNoSession(std::string_view label)
      {
         return namesNodeService(label) && label != "x-admin";
      }

      // WHETHER AN ACCOUNT HOLDS A NAME (gofractally/psibase#3443): the
      // one place in this service that says so, for the answer that
      // /common/account-exists gives and for the doors (heldByNoAccount).
      //
      // An account's name AS IT IS WRITTEN is `text`. It is the sign-up
      // service's rule (XSignup.cpp, serveCheckName): a text that can be
      // an account's, the row its number names, and the name that
      // account's number is written with (services/system/Accounts.hpp,
      // numberedName). So a name too long for a number, which is kept as a
      // hash, is compared as it is written; a sub-account holds
      // `<primary>+N`, whatever label it has; and an account's number
      // written out ("#" and 13 characters) is nobody's name.
      //
      // Asked of the chain's account service as the head is now, by both
      // copies of this code. A node with no chain has no such service: the
      // call fails there and the request with it, which is no answer.
      bool accountExists(std::string_view text)
      {
         if (text.empty() || text.starts_with('#') || !isAccountNumberText(text))
            return false;
         return numberedName(AccountNumber{text}) == text;
      }

      // NO SESSION AT A NAME NO ACCOUNT HOLDS (gofractally/psibase#3443).
      // A host under the network's name reaches the doors whether or not
      // an account holds its label (where it does not is below). A
      // session set at a name nobody holds would wait there for whoever
      // makes an account of that name later: their pages would find
      // browsers already entered, as other people's accounts, by a choice
      // made before the name was anybody's. So no door sets one at a host
      // that reaches it and whose label no account holds. What stays
      // answered is what stays answered at a host of the node's services,
      // above.
      //
      // THE STATUS IS 404, NOT 403: the refusal is a statement about the
      // host. 403 is what /common/set-host-cookie answers for a token
      // that is no session of this network, and the code that signs a
      // browser in reads that status so: it deletes the token it kept and
      // signs a log-in anew (packages/user/Host/plugin/auth/src/
      // cookie.rs). Any other status is to it an error that changes
      // nothing.
      //
      // WHERE A HOST DOES NOT REACH THE DOORS. No session is set there
      // either: what answers sets no cookie, and a request that is sent
      // on is answered by the door of the host it arrives at, by that
      // host's own name.
      //  - A name too long for an account's number that nobody holds:
      //    the chain's HTTP service finds no account of that spelling
      //    behind the number and sends the request on to the front
      //    page's host (307).
      //  - A label that can be no account's name: x-http sends the
      //    request on to the network's own name (302).
      //  - A host whose account has a redirect set (setRedirect): the
      //    chain's HTTP service sends the request on (307) before
      //    /common/ is routed.
      //
      // Not asked of the network's own name (no label), which is as it
      // was; nor of a name of the node's services, which is ruled above
      // and of which only x-admin's host passes: the chain holds no
      // account so named, and that host's session is the node's matter.
      constexpr std::string_view noAccountWords = "No account holds this host's name";

      // (of a host's label: hostLabel)
      bool heldByNoAccount(std::string_view label)
      {
         return !label.empty() && !namesNodeService(label) && !accountExists(label);
      }

      // What a door that is asked to set this host's session refuses with,
      // or nothing where it may be set: a host of the node's services
      // first, as before, then a name no account holds. Each refusal has
      // its own status and its own words.
      struct DoorRefusal
      {
         HttpStatus       status;
         std::string_view words;
      };

      std::optional<DoorRefusal> sessionRefusal(const HttpRequest& request)
      {
         auto label = hostLabel(request);
         if (takesNoSession(label))
            return DoorRefusal{HttpStatus::forbidden, noSessionWords};
         if (heldByNoAccount(label))
            return DoorRefusal{HttpStatus::notFound, noAccountWords};
         return std::nullopt;
      }

      // How much may be in transit on one host at once, in characters of
      // values: the slots are cookies, sent with every request to the host.
      constexpr std::size_t transitBudget = 4096;

      // How many transit slots one request clears at most. The bound is of
      // the reply: one header for each name.
      constexpr std::size_t mostTransitNames = 256;

      // The names (without the `__Host-` prefix) of the transit cookies a
      // request carries: `TRANSIT-<slot>`, slot as the transit routes take it.
      // Each name once, in the request's order. Where a request carries
      // more than `mostTransitNames`, the LAST that many: a browser lists a
      // host's cookies oldest first (RFC 6265, 5.4; one written again keeps
      // its place), and what was left most lately is what a sign-out is for
      // (a signed sign-in left for an app lives five minutes). The names
      // before them are left to their own time.
      std::vector<std::string> transitCookies(const HttpRequest& req)
      {
         std::vector<std::string>   names;
         std::set<std::string_view> seen;
         constexpr std::string_view prefix = "__Host-TRANSIT-";
         for (const auto& header : req.headers)
         {
            if (!header.matches("cookie"))
               continue;
            std::string_view rest{header.value};
            while (!rest.empty())
            {
               auto item = rest.substr(0, rest.find(';'));
               rest.remove_prefix(std::min(rest.size(), item.size() + 1));
               while (!item.empty() && item.front() == ' ')
                  item.remove_prefix(1);
               auto name = item.substr(0, item.find('='));
               if (!name.starts_with(prefix))
                  continue;
               auto slot = name.substr(prefix.size());
               // A name, or a kind and an app (`otk-tokens`)
               if (!slot.empty() && slot.size() <= 31 &&
                   std::ranges::all_of(slot, [](char c)
                                       { return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-'; }) &&
                   seen.insert(slot).second)
                  names.push_back("TRANSIT-" + std::string{slot});
            }
         }
         if (names.size() > mostTransitNames)
            names.erase(names.begin(), names.end() - static_cast<std::ptrdiff_t>(mostTransitNames));
         return names;
      }

      // The request says it comes from a page of this very host, over a
      // secure origin (as every origin this service believes: https, or a
      // localhost name).
      bool fromOwnHost(const HttpRequest& req)
      {
         auto origin = req.getHeader("origin");
         if (!origin)
            return false;
         // The host as the browser named it: with the port it came on, when
         // that is not the scheme's own (`req.host` carries none).
         std::string      host = req.host + std::string{hostHeaderPortSuffix(req)};
         std::string_view o{*origin};
         if (o.starts_with("https://"))
            return o.substr(8) == host;
         if (o.starts_with("http://") && o.substr(7) == host)
            return req.host == "localhost" || req.host.ends_with(".localhost");
         return false;
      }

      // Empty unless the request's Origin is the subdomain.
      std::vector<HttpHeader> allowCredentialedCorsFrom(const HttpRequest& req,
                                                        AccountNumber      subdomain)
      {
         auto headers = allowCorsFrom(req, subdomain);
         if (!headers.empty())
            headers.push_back(allowCredentials());
         return headers;
      }
   }  // namespace

   std::optional<HttpReply> CommonApi::serveSys(HttpRequest request)
   {
      auto to_json = [](const auto& obj)
      {
         auto json = psio::to_ijson(obj);
         return HttpReply{
             .contentType = "application/json",
             .body        = {json.begin(), json.end()},
             .headers     = allowCors(),
         };
      };

      // A value in transit between two documents of this one host that
      // do not share storage: a page of the host and a frame of it under
      // another site's page (gofractally/psibase#2380, #2376). One puts,
      // the other takes, once; the value rides in an HttpOnly cookie that
      // no script reads. Only `__Host-TRANSIT-<slot>` can be reached this
      // way, never the session's cookie or any other.
      //
      // Only a request from this very host: a SameSite=Strict cookie is
      // still sent on a request from another subdomain of the network, so
      // without this an app could have a visitor's browser take, and so
      // destroy, another host's value.
      if (std::string_view target{request.target}; target.starts_with("/common/transit/"))
      {
         auto plain = [](HttpStatus status, std::string_view msg,
                         std::vector<HttpHeader> headers = {})
         {
            headers.push_back({"Cache-Control", "no-store"});
            return HttpReply{.status      = status,
                             .contentType = "text/plain",
                             .body        = std::vector(msg.begin(), msg.end()),
                             .headers     = std::move(headers)};
         };
         auto rest = target.substr(std::string_view{"/common/transit/"}.size());
         bool take = rest.ends_with("/take");
         bool peek = !take && rest.ends_with("/peek");
         if (take || peek)
            rest.remove_suffix(5);
         // A slot is a name (the first slots: one of a kind per host, two
         // minutes), or a kind and an app (gofractally/psibase#2390: one of
         // each kind per app, so that two apps' rounds do not meet; the
         // kind decides how long it lasts and how large it may be).
         //
         // The route cannot tell which app a frame of this host is under:
         // its requests name this host as their origin whoever holds the
         // frame. So the app in the name is this host's own code's word,
         // and what is enforced here is only that it is this host's own
         // pages asking.
         struct Kind
         {
            std::string_view name;
            int              seconds;
            std::size_t      size;
            bool             peekable;
         };
         // (`intent`: the vault's note of what its passkey page is asked for,
         // one per visit to that page: the name after it is that visit's
         // own, not an app's. Two tabs on their way there at once do not
         // write over each other's.)
         static constexpr Kind kinds[] = {{"otk", 1800, 256, true},
                                          {"keys", 600, 1024, false},
                                          {"login", 300, 1024, false},
                                          {"intent", 120, 256, false}};
         Kind        kind{"", 120, 2048, false};
         std::string name = "TRANSIT-";
         if (auto slash = rest.find('/'); slash != std::string_view::npos)
         {
            auto app   = rest.substr(slash + 1);
            auto which = std::ranges::find(kinds, rest.substr(0, slash), &Kind::name);
            if (which == std::end(kinds) || app.empty() || app.size() > 24 ||
                !std::ranges::all_of(app, [](char c)
                                     { return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-'; }))
               return plain(HttpStatus::notFound, "No such slot");
            kind = *which;
            name += std::string{kind.name} + "-" + std::string{app};
         }
         else
         {
            if (rest.empty() || rest.size() > 16 ||
                !std::ranges::all_of(rest, [](char c) { return c >= 'a' && c <= 'z'; }))
               return plain(HttpStatus::notFound, "No such slot");
            name += std::string{rest};
         }
         if (peek && !kind.peekable)
            return plain(HttpStatus::notFound, "No such slot");
         if (!fromOwnHost(request))
            return plain(HttpStatus::forbidden, "Only this host's own pages");
         if (take || peek)
         {
            if (request.method != "POST")
               return plain(HttpStatus::methodNotAllowed, "POST");
            auto value = cookieValue(request, "__Host-" + name);
            if (!value || value->empty())
               return plain(HttpStatus::notFound, "Nothing in transit");
            if (peek)
               return plain(HttpStatus::ok, *value);
            return plain(HttpStatus::ok, *value, {setCookieHeader(name, "", 0, true)});
         }
         if (request.method != "PUT")
            return plain(HttpStatus::methodNotAllowed, "PUT");
         std::string value{request.body.data(), request.body.size()};
         if (value.empty() || value.size() > kind.size || !isValidCookieValue(value))
            return plain(HttpStatus::badRequest, "Not a value that can be carried");
         // Every slot of this host travels with every request to it, and a
         // request's headers are bounded: what is in transit at once is
         // too. The slot being replaced counts at its new size.
         std::size_t carried = value.size();
         for (const auto& header : request.headers)
         {
            if (!header.matches("cookie"))
               continue;
            std::string_view all{header.value};
            while (!all.empty())
            {
               auto item = all.substr(0, all.find(';'));
               all.remove_prefix(std::min(all.size(), item.size() + 1));
               while (!item.empty() && item.front() == ' ')
                  item.remove_prefix(1);
               auto eq = item.find('=');
               if (eq == std::string_view::npos || !item.starts_with("__Host-TRANSIT-"))
                  continue;
               if (item.substr(0, eq) != "__Host-" + name)
                  carried += item.size() - eq - 1;
            }
         }
         if (carried > transitBudget)
            return plain(HttpStatus::conflict, "Too much in transit");
         return HttpReply{.status  = HttpStatus::noContent,
                          .headers = {setCookieHeader(name, value, kind.seconds, true),
                                      {"Cache-Control", "no-store"}}};
      }
      if (request.target == "/common/enter.css" &&
          (request.method == "GET" || request.method == "HEAD"))
      {
         return HttpReply{.contentType = "text/css",
                          .body = std::vector(enteringStyle.begin(), enteringStyle.end()),
                          .headers = {{"Cache-Control", "no-cache"},
                                      {"X-Content-Type-Options", "nosniff"}}};
      }
      if (request.target == "/common/enter.js" &&
          (request.method == "GET" || request.method == "HEAD"))
      {
         return HttpReply{.contentType = "text/javascript",
                          .body = std::vector(enteringScript.begin(), enteringScript.end()),
                          // Checked with the node every time: the page is
                          // never kept, and after an upgrade it must not
                          // meet an older script.
                          .headers = {{"Cache-Control", "no-cache"},
                                      {"X-Content-Type-Options", "nosniff"}}};
      }
      if (std::string_view{request.target}.substr(0, request.target.find('?')) ==
          "/common/enter")
      {
         auto plain = [](HttpStatus status, std::string_view msg)
         {
            return HttpReply{.status      = status,
                             .contentType = "text/plain",
                             .body        = std::vector(msg.begin(), msg.end()),
                             .headers     = {{"Cache-Control", "no-store"}}};
         };
         Entering    e;
         std::string root{to<XHttp>().rootHost(request.host)};
         // This host's app: the page exists on an app's host only.
         if (request.host.size() <= root.size() + 1 || !request.host.ends_with("." + root))
            return plain(HttpStatus::notFound, "Not an app's host");
         // With the port the browser came on: the vault's frame and the
         // sign-in page are reached on the same one.
         e.root = root + std::string{hostHeaderPortSuffix(request)};
         e.app  = request.host.substr(0, request.host.size() - root.size() - 1);
         if (request.method == "GET" || request.method == "HEAD")
         {
            // Leaving: the gate sent a signed-out visitor here.
            e.path = queryField(request.target, "path").value_or("/");
            if (!isLocalPath(e.path))
               return plain(HttpStatus::badRequest, "Bad path");
            return enteringPage(e);
         }
         if (request.method == "POST")
         {
            // Returning: only the sign-in page says who the visitor is.
            // Any other page posting here could have the visitor entered
            // as an account of its choosing. The session is set here, by
            // the node, as /common/accept-session sets it.
            if (allowCorsFrom(request, "supervisor"_a).empty())
               return plain(HttpStatus::forbidden,
                            "This step has to come straight from the sign-in page");
            if (request.contentType != "application/x-www-form-urlencoded")
               return plain(HttpStatus::unsupportedMediaType, "Expected a form post");
            std::string_view body{request.body.data(), request.body.size()};
            e.path      = formField(body, "path").value_or("/");
            e.again     = formField(body, "again").value_or("") == "1";
            e.returning = true;
            auto cookies = sessionCookies(request, body);
            if (!cookies || !isLocalPath(e.path))
               return plain(HttpStatus::badRequest, "Bad sign-in request");
            // This step does not take `ifNoVisitor` (gofractally/psibase#3532;
            // /common/accept-session does). A field this step does not know
            // is passed over, and a form that asked here would have had a
            // standing cookie replaced without a word: it is refused.
            if (formField(body, "ifNoVisitor"))
               return plain(HttpStatus::badRequest, "Bad sign-in request");
            if (setsSession(body))
            {
               if (auto refusal = sessionRefusal(request))
                  return plain(refusal->status, refusal->words);
            }
            // Switching in place (gofractally/psibase#2390), `mode=switch`:
            // the visitor pressed another account in the supervisor's
            // frame, and that frame posted this form to the top window.
            // The session is set and the visitor is sent straight to the
            // path: no entering page, because the app's pages already hold
            // that account's keys. Only for a host an account is entered
            // on now: a first entry goes by the entering page, which is
            // where the keys come from.
            if (auto mode = formField(body, "mode"))
            {
               if (*mode != "switch" || formField(body, "visitorOnly").value_or("") == "1")
                  return plain(HttpStatus::badRequest, "Bad sign-in request");
               if (!request.getHeader(SystemService::http_detail::hostSessionHeader))
                  return plain(HttpStatus::forbidden,
                               "No account is entered on this host: enter by the sign-in page");
               // The token has to be a live session of an account of this
               // network before anything is set: a switch that fails leaves
               // the host entered as it was, never signed out. Asked as
               // the transaction service reads any request's token.
               auto token = formField(body, "token");
               auto named = to<SystemService::RTransact>().getUser(
                   HttpRequest{.host    = request.host,
                               .method  = "GET",
                               .target  = "/",
                               .headers = {{"Authorization", "Bearer " + std::string{*token}}}});
               if (!named)
                  return plain(HttpStatus::forbidden, "Not an account's session");
               cookies->push_back({"Location", e.path});
               cookies->push_back({"Cache-Control", "no-store"});
               return HttpReply{.status      = HttpStatus::seeOther,
                                .contentType = "text/plain",
                                .headers     = std::move(*cookies)};
            }
            return enteringPage(e, std::move(*cookies));
         }
         return plain(HttpStatus::methodNotAllowed, "GET or POST");
      }
      if (request.method == "GET")
      {
         if (request.target == "/common/thisservice")
         {
            auto        rootHost = to<XHttp>().rootHost(request.host);
            std::string serviceName;
            if (request.host.size() > rootHost.size() + 1 && request.host.ends_with(rootHost) &&
                request.host[request.host.size() - rootHost.size() - 1] == '.')
               serviceName.assign(request.host.begin(), request.host.end() - rootHost.size() - 1);
            else
            {
               abortMessage("Invalid host");
            }
            return to_json(serviceName);
         }
         if (request.target == "/common/rootdomain")
            return to_json(to<XHttp>().rootHost(request.host));
         if (request.target == "/common/tapos/head")
         {
            // What a signer reads before it signs (doc/consensus/claims.md,
            // section 8), all of it from ONE state, the head: the block to
            // name with its whole id, the head's number, the head's TIME,
            // which is what a signer counts from (never its own clock),
            // and the pair its budget is counted in. One packed record,
            // SigningHead (psibase/claims.hpp), 67 bytes.
            // Neither answer may come out of a cache: a head that is not
            // the node's now names a block the record no longer holds.
            auto headers = allowCors();
            headers.push_back({"Cache-Control", "no-store"});
            const auto& status = getOptionalStatus();
            if (!status || !status->head)
            {
               std::string_view msg = "There is no head block yet";
               return HttpReply{.status      = HttpStatus::notFound,
                                .contentType = "text/plain",
                                .body        = std::vector(msg.begin(), msg.end()),
                                .headers     = std::move(headers)};
            }
            return HttpReply{
                .contentType = "application/octet-stream",
                .body        = psio::to_pssz(to<Transact>().signingHead()),
                .headers     = std::move(headers),
            };
         }
         if (request.target == "/common/checkers")
         {
            // The checkers of this chain and the code each holds now
            // (doc/consensus/claims-build.md, 3.4; psibase/checker.hpp):
            // what a signer reads to name the checker of a key no auth
            // service has stored. 40 bytes for each entry (the account's
            // number and the 32 bytes of the hash of what it holds) and
            // nothing else, so a chain with no checker answers no bytes,
            // with the same status and content type. Answered to anybody:
            // the first claim a new person signs is of this kind, and that
            // person has no session. Never out of a cache: the hash of
            // what the account no longer holds signs for nothing.
            auto headers = allowCors();
            headers.push_back({"Cache-Control", "no-store"});
            return HttpReply{
                .contentType = "application/octet-stream",
                .body        = psio::to_pssz(checkers()),
                .headers     = std::move(headers),
            };
         }
         if (request.target == "/common/chainid")
         {
            // Never out of a cache: by this answer alone a page tells a
            // chain started anew under an address it knows from the chain
            // it knew, and what it keeps on the device is filed by it. A
            // copy kept by a browser or by a proxy in front of the node
            // would let it take one chain for the other
            // (gofractally/psibase#3552).
            auto reply = to_json(getStatus().chainId);
            reply.headers.push_back({"Cache-Control", "no-store"});
            return reply;
         }
         // WHETHER AN ACCOUNT HOLDS A NAME (gofractally/psibase#3443):
         // `/common/account-exists?name=<name>`, the bare JSON `true` or
         // `false` (accountExists: the name as it is written; a text that
         // cannot be an account's name is nobody's). It is there for a
         // page to ask before it offers to enter an app of that name, and
         // the doors below refuse by the same function. (No page asks it
         // yet: the pages' half of the same issue follows.) No name, or
         // an empty one, is no question.
         //
         // Answered at every host that reaches /common/ (not where a host
         // does not reach the doors: heldByNoAccount), to anybody: whether
         // a name is taken is what the sign-up service tells whoever picks
         // one. Never out of a cache: a name is free until the block that
         // makes its account. And no page is named as a reader of the
         // answer: a page is to ask at its own host.
         if (std::string_view target{request.target};
             target.substr(0, target.find('?')) == "/common/account-exists")
         {
            auto name = queryField(target, "name");
            if (!name || name->empty())
            {
               std::string_view msg = "Expected /common/account-exists?name=<name>";
               return HttpReply{.status      = HttpStatus::badRequest,
                                .contentType = "text/plain",
                                .body        = std::vector(msg.begin(), msg.end()),
                                .headers     = {{"Cache-Control", "no-store"}}};
            }
            std::string_view answer = accountExists(*name) ? "true" : "false";
            return HttpReply{.contentType = "application/json",
                             .body        = std::vector(answer.begin(), answer.end()),
                             .headers     = {{"Cache-Control", "no-store"}}};
         }
      }

      if (request.method == "OPTIONS")
      {
         if (request.target == "/common/set-host-cookie")
         {
            auto headers = allowCredentialedCorsFrom(request, "supervisor"_a);
            reflectRequestedHeaders(headers, request);

            return HttpReply{.headers = headers};
         }
      }

      if (request.method == "POST")
      {
         auto requireJson = [&] -> std::optional<HttpReply>
         {
            if (request.contentType != "application/json")
            {
               // A refusal in plain words is plain text, and says that
               // its type is not to be guessed.
               auto headers = allowCors();
               headers.push_back({"Allow", "application/json"});
               headers.push_back({"X-Content-Type-Options", "nosniff"});
               auto msg = std::string_view("Content-Type must be application/json");
               return HttpReply{
                   .status      = HttpStatus::unsupportedMediaType,
                   .contentType = "text/plain",
                   .body        = {msg.begin(), msg.end()},
                   .headers     = std::move(headers),
               };
            }
            return {};
         };
         if (request.target == "/common/pack/Transaction")
         {
            if (auto result = requireJson())
               return result;
            return HttpReply{
                .contentType = "application/octet-stream",
                .body        = psio::to_pssz(extractData<Transaction>(request)),
                .headers     = allowCors(),
            };
         }
         if (request.target == "/common/pack/SignedTransaction")
         {
            if (auto result = requireJson())
               return result;
            return HttpReply{
                .contentType = "application/octet-stream",
                .body        = psio::to_pssz(extractData<SignedTransaction>(request)),
                .headers     = allowCors(),
            };
         }
         // The last step of sign-in. The supervisor's sign-in page sends the
         // browser here with a top-level form post, so the session cookie is
         // set first-party and every browser keeps it; the reply returns the
         // browser to the page it asked for.
         //
         // Only the supervisor origin may do this. Any other page posting
         // here could plant its own session in the visitor's browser: an
         // app's own page included. An app's origin is not trusted to say
         // who its visitor is, and this step also sets the identity that
         // usage is counted under for the whole network's hosts.
         if (request.target == "/common/accept-session")
         {
            auto plain = [](HttpStatus status, std::string_view msg)
            {
               return HttpReply{.status      = status,
                                .contentType = "text/plain",
                                .body        = std::vector(msg.begin(), msg.end()),
                                .headers     = {{"Cache-Control", "no-store"}}};
            };
            if (allowCorsFrom(request, "supervisor"_a).empty())
            {
               // Never a dead end: the visitor can carry on from the app.
               std::string_view page =
                   "<!doctype html><html><head><meta charset=\"utf-8\">"
                   "<title>Sign-in not completed</title></head>"
                   "<body style=\"font:16px system-ui;max-width:28em;margin:15vh auto;"
                   "padding:0 20px\"><h2>Sign-in wasn't completed</h2>"
                   "<p>This step has to come straight from the sign-in page.</p>"
                   "<p><a href=\"/\">Continue to the app</a></p></body></html>";
               return HttpReply{.status      = HttpStatus::forbidden,
                                .contentType = "text/html",
                                .body        = std::vector(page.begin(), page.end()),
                                .headers     = {{"Cache-Control", "no-store"}}};
            }
            if (request.contentType != "application/x-www-form-urlencoded")
               return plain(HttpStatus::unsupportedMediaType, "Expected a form post");

            std::string_view body{request.body.data(), request.body.size()};
            // `ifNoVisitor=1` (gofractally/psibase#3532): the visitor's
            // cookie is set only if this browser has none that stands. The
            // sign-in page posts this form to its own host before the person
            // has finished signing in, with a short max age, and a cookie
            // the browser already holds is not to be made shorter by it.
            // Where one stands the answer is the same page with the same
            // headers, and no cookie.
            //
            // A 200 TO SUCH A FORM MEANS THAT THE BROWSER HAS A VISITOR'S
            // COOKIE THAT STANDS once the answer is taken: one stood, or the
            // one set here stands. The sign-in page goes on only on a 200.
            // So a max age of 0 is refused, whether or not one stands (such
            // a form asks for nothing); and where none stands, the form's
            // token is set only if it would stand (below).
            //
            // The field is `1` or it is not there, and it comes with
            // `visitorOnly=1` only: a form that sets a session is not one
            // that may leave a cookie out. Whether a cookie stands is not
            // read here (visitorStands); a copy of this code that was not
            // told refuses the form, and never sets the cookie all the same.
            bool leaveVisitor = false;
            // Whether the cookie that is set has to be one that stands
            bool mustStand = false;
            if (auto ifNoVisitor = formField(body, "ifNoVisitor"))
            {
               if (*ifNoVisitor != "1" || formField(body, "visitorOnly").value_or("") != "1" ||
                   !livingMaxAge(body))
                  return plain(HttpStatus::badRequest, "Bad sign-in request");
               auto stands = visitorStands(request);
               if (!stands.has_value())
                  return plain(HttpStatus::badRequest, "Bad sign-in request");
               leaveVisitor = *stands;
               mustStand    = !*stands;
            }
            auto path    = formField(body, "path").value_or("/");
            auto cookies = sessionCookies(request, body, !leaveVisitor);
            // The destination stays on this host.
            if (!cookies || !isLocalPath(path))
               return plain(HttpStatus::badRequest, "Bad sign-in request");
            // A token that would name nobody is not set, and the page is
            // told so: 401, where a form that did not come from the sign-in
            // page is 403 (above). Where a cookie stands the form's token
            // is not asked about. (The form has a token: `sessionCookies`
            // took it.)
            //
            // THE SIGN FOR A TOKEN THAT WAS PASSED OVER (`WWW-Authenticate`,
            // `Bearer error="invalid_token"`) IS NOT SET HERE. No service
            // can set it (HttpServer.cpp, allowedHeaders). The node's own
            // HTTP service puts it on this answer, as on any other, where
            // the token the REQUEST carried as its session was passed over
            // (XHttp.cpp, signPassedOver).
            if (mustStand && !standsAsVisitor(request, formField(body, "token").value_or("")))
               return plain(HttpStatus::unauthorized, "Not a session of this network");
            if (setsSession(body))
            {
               if (auto refusal = sessionRefusal(request))
                  return plain(refusal->status, refusal->words);
            }

            // Not a redirect: the cookie is SameSite=Strict, so it is only
            // sent on a navigation this host starts itself. This page is
            // served by this host and continues to the destination.
            std::string escaped;
            for (char c : path)
            {
               switch (c)
               {
                  case '&':
                     escaped += "&amp;";
                     break;
                  case '"':
                     escaped += "&quot;";
                     break;
                  case '\'':
                     escaped += "&#39;";
                     break;
                  case '<':
                     escaped += "&lt;";
                     break;
                  case '>':
                     escaped += "&gt;";
                     break;
                  default:
                     escaped += c;
               }
            }
            std::string page =
                "<!doctype html><html><head><meta charset=\"utf-8\">"
                "<meta name=\"referrer\" content=\"no-referrer\">"
                "<meta http-equiv=\"refresh\" content=\"0;url=" +
                escaped +
                "\"><title>Signing in</title></head><body><a href=\"" + escaped +
                "\">Continue</a></body></html>";
            HttpReply reply{
                .status      = HttpStatus::ok,
                .contentType = "text/html",
                .body        = std::vector(page.begin(), page.end()),
                .headers     = std::move(*cookies)};
            reply.headers.push_back({"Cache-Control", "no-store"});
            reply.headers.push_back(
                {"Content-Security-Policy",
                 "default-src 'none'; base-uri 'none'; form-action 'none'"});
            return reply;
         }
         if (request.target == "/common/end-session")
         {
            // Signing out: the supervisor asks this host to drop its session
            // and the network-wide billing identity, which only a host can
            // do because scripts cannot see either cookie. No body, so no
            // preflight, and so the check is made here: a reply's cookies
            // are taken whether or not the asking page may read the reply.
            // Asked by the supervisor's page, or by a page of this very
            // host for this host's own cookies (the vault's page ends what
            // is in transit on the vault's host). Refused from anywhere
            // else, and where no origin is named: any app's page could
            // otherwise sign a visitor out of any host with a request it
            // cannot read (`no-cors`, cookies sent within the site), and
            // any site at all with a form; aimed at the vault's host that
            // removed a sign-in's values in transit, which the transit
            // routes refuse to everyone but the host itself.
            bool bySupervisor = !allowCorsFrom(request, "supervisor"_a).empty();
            if (request.method != "POST" || (!bySupervisor && !fromOwnHost(request)))
            {
               std::string_view msg = "Only the supervisor or this host's own page ends its session";
               return HttpReply{.status      = HttpStatus::forbidden,
                                .contentType = "text/plain",
                                .body        = {msg.begin(), msg.end()},
                                .headers     = {{"Cache-Control", "no-store"}}};
            }
            auto headers = allowCredentialedCorsFrom(request, "supervisor"_a);
            headers.push_back(setCookieHeader("SESSION", "", 0, true));
            // The network-wide identity is not one host's to drop: an app's
            // own page ends its own host's session and nothing wider.
            if (bySupervisor)
            {
               std::string root{to<XHttp>().rootHost(request.host)};
               root = root.substr(0, root.find(':'));
               headers.push_back({"Set-Cookie", "__Secure-VISITOR=; Domain=" + root +
                                                    "; Path=/; SameSite=Lax; Secure; HttpOnly; "
                                                    "Max-Age=0"});
            }
            // ... and whatever of a sign-in was in transit on this host:
            // signing out leaves nothing of a sign-in in flight.
            for (const auto& name : transitCookies(request))
               headers.push_back(setCookieHeader(name, "", 0, true));
            headers.push_back({"Cache-Control", "no-store"});
            return HttpReply{.status      = HttpStatus::ok,
                             .contentType = "text/plain",
                             .body        = {},
                             .headers     = std::move(headers)};
         }
         if (request.target == "/common/set-host-cookie")
         {
            if (auto result = requireJson())
               return result;

            // Only the supervisor's origin sets a cookie of a host
            // (gofractally/psibase#2393). A page of the app's own origin
            // may not: through this route it could replace the host's
            // HttpOnly session, which its script cannot do. A request
            // that names no origin is refused with the rest.
            if (allowCorsFrom(request, "supervisor"_a).empty())
            {
               std::string_view msg = "Only the supervisor sets a host's cookies";
               return HttpReply{.status      = HttpStatus::forbidden,
                                .contentType = "text/plain",
                                .body        = {msg.begin(), msg.end()},
                                .headers     = {{"Cache-Control", "no-store"}}};
            }

            auto headers = allowCredentialedCorsFrom(request, "supervisor"_a);

            auto data = extractData<CookieData>(request);

            // cookie-name and cookie-value per RFC 6265; maxAge must be non-negative.
            if (!isValidCookieName(data.name) || !isValidCookieValue(data.value) || data.maxAge < 0)
            {
               return HttpReply{.status      = HttpStatus::badRequest,
                                .contentType = "text/plain",
                                .body        = {},
                                .headers     = headers};
            }

            // KEEP WHAT STANDS (gofractally/psibase#2378). Without `keep`
            // the request's value is set whatever the browser holds: two
            // pages that both found no cookie each set one, and the later
            // request wins. A page that seals what it stores under a key
            // kept in such a cookie then holds records that no key opens.
            //
            // With `keep: true` the route goes by the cookie THE REQUEST
            // CARRIED under this name, which is the browser's own word of
            // what it holds:
            //   - none carried: the request's value is set, as without it;
            //   - the same value: it is set again, which renews it;
            //   - another value: the request's value is NOT set. The value
            //     that stands is set again, with the request's max age.
            // The answer says which (CookieKept): whether a value stood,
            // and the value the browser holds once it has taken the
            // answer. No request with `keep` replaces a value that stands.
            //
            // AN EMPTY VALUE IS NO VALUE THAT STANDS: the request's is
            // set over it, as the transit routes take an empty slot for
            // nothing in transit. It is no key of anybody's, and a page
            // told that it stands would take it for one.
            //
            // THE ANSWER NAMES A COOKIE'S VALUE, and the value that stands
            // is set again as a cookie that scripts are shown. So `keep`
            // is only for a cookie that pages read, asked for by a page
            // that reads it, and is refused (400, and why) otherwise:
            //   - Only from a page of this very host. The supervisor's
            //     page may SET a cookie of any host, and is shown none of
            //     them: a cookie that a host's pages read is for those
            //     pages, and at another host the supervisor's page is
            //     none of them.
            //   - Only for a name on the list of the cookies that pages
            //     are MEANT to read (cookiesPagesRead: `HOSTDB-KEY`, and
            //     no other today). Every other name is refused in one
            //     sentence, which names none of them.
            //     A LIST OF NAMES, AND OF THOSE THAT ARE TAKEN. A request
            //     does not say whether a cookie it carries was set
            //     HttpOnly, and its own `httpOnly` is the asking script's
            //     word for what is to be set, not the cookie's. A list of
            //     the names that are refused would be open to every name
            //     it does not know: a cookie that scripts are not shown,
            //     added later or never listed (a value in transit at the
            //     vault's host, an admin's session at the node's), would
            //     be told to a script here and set again without
            //     HttpOnly. So nothing is taken that is not named.
            //   - Not for a cookie that is to be HttpOnly: its value
            //     would be in an answer a script reads. (No name on the
            //     list is one; it is refused whatever the list holds.)
            // And where what stands cannot be told, or would be undone:
            //   - Not with a max age of 0. That removes, and with another
            //     value standing it would remove the value to be kept.
            //   - Not where the request carries the cookie more than once
            //     with different values: which of them the browser holds
            //     is not known. (More than once with one value is that
            //     value.)
            //   - Not where the carried value is one this route would not
            //     set (isValidCookieValue): it is not set again, and not
            //     written into an answer.
            // A refusal sets nothing.
            //
            // The session's cookie could not be kept in any case: the
            // chain's HTTP service takes it off a request before a
            // service is shown the request (stripAuthenticationHeaders).
            // Every other `__Host-` cookie reaches this route as the
            // browser sent it.
            const bool  keep  = data.keep.value_or(false);
            bool        stood = false;
            std::string kept  = data.value;
            if (keep)
            {
               auto refuse = [&](std::string_view words)
               {
                  headers.push_back({"Cache-Control", "no-store"});
                  return HttpReply{.status      = HttpStatus::badRequest,
                                   .contentType = "text/plain",
                                   .body        = {words.begin(), words.end()},
                                   .headers     = headers};
               };
               if (!fromOwnHost(request))
                  return refuse(keepOwnHostWords);
               if (std::ranges::none_of(cookiesPagesRead, [&](std::string_view listed)
                                        { return listed == data.name; }))
                  return refuse(keepNotForWords);
               if (data.httpOnly)
                  return refuse(keepHttpOnlyWords);
               if (data.maxAge == 0)
                  return refuse(keepRemovalWords);
               auto carried = carriedValues(request, "__Host-" + data.name);
               if (std::ranges::any_of(
                       carried, [&](std::string_view value) { return value != carried.front(); }))
                  return refuse(keepTwiceWords);
               if (!carried.empty() && !isValidCookieValue(carried.front()))
                  return refuse(keepNoValueWords);
               if (!carried.empty() && !carried.front().empty())
               {
                  stood = true;
                  kept  = std::string{carried.front()};
               }
            }

            // The session is set only to a live session of this network,
            // an account's or a guest's, as the transaction service reads
            // any request's token. Removing it (maxAge 0) needs none.
            if (data.name == "SESSION" && data.maxAge > 0)
            {
               if (auto refusal = sessionRefusal(request))
               {
                  headers.push_back({"Cache-Control", "no-store"});
                  return HttpReply{.status      = refusal->status,
                                   .contentType = "text/plain",
                                   .body        = {refusal->words.begin(), refusal->words.end()},
                                   .headers     = headers};
               }
               auto session = to<SystemService::RTransact>().getSession(
                   HttpRequest{.host    = request.host,
                               .method  = "GET",
                               .target  = "/",
                               .headers = {{"Authorization", "Bearer " + data.value}}});
               if (!session.user && session.guest.empty())
               {
                  std::string_view msg = "Not a session of this network";
                  headers.push_back({"Cache-Control", "no-store"});
                  return HttpReply{.status      = HttpStatus::forbidden,
                                   .contentType = "text/plain",
                                   .body        = {msg.begin(), msg.end()},
                                   .headers     = headers};
               }
            }

            // (`kept`: the request's value, or with `keep` the one that stands)
            headers.push_back(setCookieHeader(data.name, kept, data.maxAge, data.httpOnly));

            if (keep)
            {
               // Never kept by a cache, and written by the JSON writer: a
               // cookie value may hold quotes.
               headers.push_back({"Cache-Control", "no-store"});
               auto json = psio::to_ijson(CookieKept{.stood = stood, .value = kept});
               return HttpReply{.status      = HttpStatus::ok,
                                .contentType = "application/json",
                                .body        = {json.begin(), json.end()},
                                .headers     = headers};
            }

            return HttpReply{.status      = HttpStatus::ok,
                             .contentType = "text/plain",
                             .body        = {},
                             .headers     = headers};
         }
      }
      return std::nullopt;
   }  // CommonApi::serveSys

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::CommonApi)
