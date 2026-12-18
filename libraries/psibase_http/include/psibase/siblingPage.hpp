#pragma once

// The page that the node names as the reader of an answer, and what the
// node does to an answer for it. The C++ node's twin of the Rust node's
// `sibling_page`, `fix_sibling_cors` and `failure_for_sibling`
// (rust/node/psinode-http/src/handle_request.rs), and the node's own names
// that the rule is given (`nodeHostNamesOf`).

#include <boost/beast/http/field.hpp>

#include <algorithm>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace psibase::http
{
   // A host as a request or an origin names it: the name in lower case, and
   // the port if one is given. Nothing: not a name with at most a port (an
   // address in brackets, a port that is not a number, a user, a path).
   inline std::optional<std::pair<std::string, std::optional<std::uint16_t>>> nameAndPort(
       std::string_view authority)
   {
      std::string_view             name = authority;
      std::optional<std::uint16_t> port;
      if (auto colon = authority.rfind(':'); colon != std::string_view::npos)
      {
         name                    = authority.substr(0, colon);
         std::string_view digits = authority.substr(colon + 1);
         // (as the Rust node reads a u16: a sign "+" may stand before it)
         if (digits.starts_with('+'))
            digits.remove_prefix(1);
         if (digits.empty())
            return std::nullopt;
         std::uint32_t value = 0;
         for (char c : digits)
         {
            if (c < '0' || c > '9')
               return std::nullopt;
            value = value * 10 + static_cast<std::uint32_t>(c - '0');
            if (value > 65535)
               return std::nullopt;
         }
         port = static_cast<std::uint16_t>(value);
      }
      auto allowed = [](char c)
      {
         return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
                c == '-' || c == '.' || c == '_';
      };
      if (name.empty() || !std::ranges::all_of(name, allowed))
         return std::nullopt;
      std::string lower(name);
      for (char& c : lower)
         if (c >= 'A' && c <= 'Z')
            c = static_cast<char>(c - 'A' + 'a');
      return std::pair{std::move(lower), port};
   }

   // `localhost` and the names under it: the names a browser takes as this
   // machine, where a page over plain HTTP is as good as one over TLS.
   inline bool isLocalhostName(std::string_view name)
   {
      return name == "localhost" || name.ends_with(".localhost");
   }

   // The label of `name` when `name` is one label under `host`
   // (`tokens.net.example` under `net.example`: `tokens`). `host` itself
   // and a name two labels under it have none.
   inline std::optional<std::string_view> labelUnder(std::string_view name, std::string_view host)
   {
      if (!name.ends_with(host))
         return std::nullopt;
      name.remove_suffix(host.size());
      if (!name.ends_with('.'))
         return std::nullopt;
      name.remove_suffix(1);
      if (name.empty() || name.find('.') != std::string_view::npos)
         return std::nullopt;
      return name;
   }

   // The pages that may ask any app's host: the Supervisor's, which acts
   // for the visitor in every app, and those of the node's own services
   // (their names begin with "x-", which no account's can). The same set as
   // the chain's HttpServer (`trustedSource`) and the page library
   // (`askedDirectly`, common-lib `rpc.ts`).
   inline bool asksAnyHost(std::string_view label)
   {
      return label == "supervisor" || label.starts_with("x-");
   }

   // Whether a proxy in front of the node says that the visitor's
   // connection is https: X-Forwarded-Proto where it is given, else a
   // `proto=https` of Forwarded. `nullopt`: the header is not there.
   inline bool proxySaysHttps(std::optional<std::string_view> xForwardedProto,
                              std::optional<std::string_view> forwarded)
   {
      auto lower = [](std::string_view s)
      {
         std::string out(s);
         for (char& c : out)
            if (c >= 'A' && c <= 'Z')
               c = static_cast<char>(c - 'A' + 'a');
         return out;
      };
      auto trim = [](std::string_view s, std::string_view what)
      {
         while (!s.empty() && what.find(s.front()) != std::string_view::npos)
            s.remove_prefix(1);
         while (!s.empty() && what.find(s.back()) != std::string_view::npos)
            s.remove_suffix(1);
         return s;
      };
      constexpr std::string_view space = " \t\r\n\v\f";
      if (xForwardedProto)
         return trim(lower(*xForwardedProto), space) == "https";
      if (!forwarded)
         return false;
      const std::string text = lower(*forwarded);
      std::string_view  rest = text;
      while (true)
      {
         auto             end  = rest.find_first_of(";,");
         std::string_view part = trim(trim(rest.substr(0, end), space), "\"");
         if (part == "proto=https")
            return true;
         if (end == std::string_view::npos)
            return false;
         rest.remove_prefix(end + 1);
      }
   }

   // Whether the page that asked is one that the node names as the reader
   // of the answer. `origin` and `host` are the request's Origin and Host
   // as they were given; `secure`: the connection is TLS; `proxyHttps`: a
   // proxy in front says https (`proxySaysHttps`); `hosts`: the node's own
   // names, lower case (the node's `--host`).
   //
   // A page is named only when all of this holds:
   //
   // 1. it is a page of the Supervisor or of a node-local service: its
   //    host is `supervisor.<host>` or `x-<...>.<host>` (`asksAnyHost`);
   // 2. `<host>` is one of this node's own names, and the host asked is
   //    another name one label under the same one. The node's name itself
   //    is neither a page that is named nor a host whose answers are
   //    rewritten;
   // 3. its origin is `https`, or `http` where its host is a localhost
   //    name (`isLocalhostName`);
   // 4. its port is the port of the host asked. A port that is not given
   //    is its scheme's (443, 80). For the host asked the scheme is `https`
   //    where the node knows it (`secure`, or a proxy in front says so);
   //    where it does not (a UNIX socket and no word from a proxy), a host
   //    asked without a port is taken to be at the default port of the
   //    page's own scheme.
   //
   // A node-local service (`x-...`) that is asked answers for itself and
   // its answers are left alone. A node that was not told its names names
   // no page.
   inline bool siblingPage(std::string_view             origin,
                           std::string_view             host,
                           bool                         secure,
                           bool                         proxyHttps,
                           std::span<const std::string> hosts)
   {
      auto sep = origin.find("://");
      if (sep == std::string_view::npos)
         return false;
      const std::string_view scheme = origin.substr(0, sep);
      auto                   from   = nameAndPort(origin.substr(sep + 3));
      auto                   to     = nameAndPort(host);
      if (!from || !to)
         return false;
      std::uint16_t defaultPort;
      if (scheme == "https")
         defaultPort = 443;
      else if (scheme == "http" && isLocalhostName(from->first))
         defaultPort = 80;
      else
         return false;
      const bool named = std::ranges::any_of(hosts,
                                             [&](const std::string& own)
                                             {
                                                auto page  = labelUnder(from->first, own);
                                                auto asked = labelUnder(to->first, own);
                                                return page && asked && asksAnyHost(*page) &&
                                                       *page != *asked && !asked->starts_with("x-");
                                             });
      if (!named)
         return false;
      const std::uint16_t askedDefault = (secure || proxyHttps) ? std::uint16_t{443} : defaultPort;
      return from->second.value_or(defaultPort) == to->second.value_or(askedDefault);
   }

   // The node's host names as `siblingPage` is given them, from the names
   // as they were given: without a dot at the end, lower case, none empty.
   inline std::vector<std::string> nodeHostNames(std::span<const std::string> given)
   {
      std::vector<std::string> result;
      for (std::string_view host : given)
      {
         while (host.ends_with('.'))
            host.remove_suffix(1);
         if (host.empty())
            continue;
         std::string lower(host);
         for (char& c : lower)
            if (c >= 'A' && c <= 'Z')
               c = static_cast<char>(c - 'A' + 'a');
         result.push_back(std::move(lower));
      }
      return result;
   }

   // THE NODE'S OWN HOST NAMES as psinode knows them, for `siblingPage`:
   // from the arguments psinode did not recognise (`argv`; null: none
   // were kept) and the `host` of the service part of its configuration
   // (`configHosts`; null: not there, or not a list).
   //
   // psinode has no --host of its own: the names are x-admin's to read.
   // THIS REPEATS x-admin's reading, packages/local/XAdmin/src/XAdmin.cpp,
   // XAdmin::startSession (the options of the command line, by its
   // `parseOption`: "-o"/"--host", "--peer", "--p2p" and the passkey
   // reset; the hosts given there hide the configuration's `host`), and
   // must be changed with it. Where the two could disagree this one names
   // FEWER hosts, never more: an argument that x-admin would not take, or
   // that this does not know, gives no names at all (x-admin stops such a
   // node), and so does a `host` that is not a list. No names: no page is
   // named.
   inline std::vector<std::string> nodeHostNamesOf(const std::vector<std::string>* argv,
                                                   const std::vector<std::string>* configHosts)
   {
      std::vector<std::string> cli;
      if (argv)
      {
         // x-admin's parseOption for a list: "-oNAME", "-o NAME",
         // "--host=NAME", "--host NAME"
         auto list = [&](std::string_view name, auto& iter, std::vector<std::string>* into)
         {
            std::string_view arg{*iter};
            if (!arg.starts_with(name))
               return false;
            arg.remove_prefix(name.size());
            std::string value;
            auto        next = iter;
            if (arg.empty())
            {
               ++next;
               if (next == argv->end())
                  return false;
               value = *next;
            }
            else if (name.size() == 2)
               value = std::string(arg);
            else if (arg.starts_with('='))
               value = std::string(arg.substr(1));
            else
               return false;
            if (into)
               into->push_back(std::move(value));
            iter = ++next;
            return true;
         };
         // x-admin's parseOption for a switch: "--name", "--name=VALUE"
         auto flag = [&](std::string_view name, auto& iter)
         {
            std::string_view arg{*iter};
            if (!arg.starts_with(name))
               return false;
            arg.remove_prefix(name.size());
            if (!arg.empty() && !arg.starts_with('='))
               return false;
            ++iter;
            return true;
         };
         for (auto iter = argv->begin(); iter != argv->end();)
         {
            if (!list("-o", iter, &cli) && !list("--host", iter, &cli) &&
                !list("--peer", iter, nullptr) && !flag("--p2p", iter) &&
                !flag("--admin-reset-passkey", iter))
               return {};
         }
      }
      if (!cli.empty())
         return nodeHostNames(cli);
      if (configHosts)
         return nodeHostNames(*configHosts);
      return {};
   }

   // Turns "any origin may read this" into "this sibling page may read
   // this, with the visitor's cookie attached". The app that produced the
   // reply was told nothing about the user for such a request (the chain's
   // HTTP service withholds it), so the reply is what an anonymous caller
   // would get and is as public as before. `siblingOrigin`: the origin of
   // the page that `siblingPage` named, or "".
   void fixSiblingCors(auto& res, std::string_view siblingOrigin, std::string_view requestedHeaders)
   {
      namespace bhttp = boost::beast::http;
      if (siblingOrigin.empty())
         return;
      auto allow = res.find(bhttp::field::access_control_allow_origin);
      // Either "anyone", or this very page named by the service itself.
      if (allow == res.end() || (allow->value() != "*" && allow->value() != siblingOrigin))
         return;
      res.set(bhttp::field::access_control_allow_origin, siblingOrigin);
      res.set(bhttp::field::access_control_allow_credentials, "true");
      res.insert(bhttp::field::vary, "Origin");
      // With credentials a browser reads "*" in these as a literal name.
      if (auto h = res.find(bhttp::field::access_control_allow_headers);
          h != res.end() && h->value().find('*') != std::string_view::npos &&
          !requestedHeaders.empty())
         res.set(bhttp::field::access_control_allow_headers, requestedHeaders);
   }

   // The node's own answer to a run of `serve` that failed, made readable
   // by the sibling page that asked (as fixSiblingCors makes a service's
   // answer): the service did not get to say who may read its answer, and
   // without this a browser gives the page no status and no body, only its
   // own error. Nobody else is named: no wildcard. (The Rust node's
   // failure_for_sibling.)
   void failureForSibling(auto& res, std::string_view siblingOrigin)
   {
      namespace bhttp = boost::beast::http;
      if (siblingOrigin.empty())
         return;
      res.set(bhttp::field::access_control_allow_origin, siblingOrigin);
      res.set(bhttp::field::access_control_allow_credentials, "true");
      res.insert(bhttp::field::vary, "Origin");
   }
}  // namespace psibase::http
