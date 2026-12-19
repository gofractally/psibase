#pragma once

// `--insecure-test-mode`: where the node refuses it, and what it says.
//
// The Rust node's rule (rust/node/psinode/src/run.rs, `attach_vault`), with
// its sentences word for word: a test node's keys are behind a value every
// build has, so the option is taken only by a node that nobody but this
// machine reaches. Everything here is a function of what the node was
// given, so that the rule can be tested without starting a node.

#include <psibase/http.hpp>

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace psibase::http
{
   // The option's name. Command line only: a word about one process, which
   // a config file must not be able to give.
   inline constexpr std::string_view insecureTestModeOption = "insecure-test-mode";

   // The variable an earlier test node was started with. A node that finds
   // it does not start: a script that still sets it would otherwise get a
   // node that is not the test node it expects.
   inline constexpr const char* oldDevSecretVariable = "PSINODE_DEV_VAULT_SECRET";

   inline std::string oldDevSecretRefusal()
   {
      return std::string(oldDevSecretVariable) +
             " is not read any more: a test node is started with --insecure-test-mode";
   }

   // Said in the log at every start of a test node.
   inline constexpr std::string_view insecureTestModeWarning =
       "INSECURE TEST MODE: the node's vault is unlocked without a passkey, from a value that is "
       "not secret, and no admin's touch is asked for. Its keys protect nothing";

   // A name others resolve: one with a dot that is neither `localhost`, a
   // name under `.localhost`, `lvh.me` nor a name under `.lvh.me` (everybody's
   // name for 127.0.0.1: what a test chain is called for a browser that
   // keeps each name under `.localhost` apart). A node behind a reverse
   // proxy listens on this machine alone and is reached by everybody: its
   // host name says so.
   inline bool testModeHostIsPublic(std::string_view given)
   {
      while (given.ends_with('.'))
         given.remove_suffix(1);
      std::string host(given);
      for (char& c : host)
         if (c >= 'A' && c <= 'Z')
            c = static_cast<char>(c - 'A' + 'a');
      std::string_view h{host};
      return h.find('.') != std::string_view::npos && h != "localhost" &&
             !h.ends_with(".localhost") && h != "lvh.me" && !h.ends_with(".lvh.me");
   }

   // A TCP listener that only this machine reaches: 127.x.x.x or ::1.
   // (`::ffff:127.0.0.1` is not: the Rust node's rule.)
   inline bool testModeAddressIsLocal(const boost::asio::ip::address& address)
   {
      if (address.is_v4())
         return address.to_v4().to_bytes()[0] == 127;
      return address.to_v6() == boost::asio::ip::address_v6::loopback();
   }

   // Every host name the node was given: each `-o NAME`, `-oNAME`,
   // `--host NAME` and `--host=NAME` among the arguments that go to x-admin,
   // and each `host` of the config file. BOTH, although x-admin lets the
   // command line hide the file: a name that is in either may become the
   // node's name, and this list is what a refusal is decided from.
   inline std::vector<std::string> testModeHostNames(const std::vector<std::string>* argv,
                                                     const std::vector<std::string>* configHosts)
   {
      std::vector<std::string> result;
      if (argv)
      {
         for (auto iter = argv->begin(); iter != argv->end(); ++iter)
         {
            std::string_view arg{*iter};
            if (arg == "-o" || arg == "--host")
            {
               if (iter + 1 != argv->end())
                  result.push_back(*++iter);
            }
            else if (arg.starts_with("--host="))
               result.emplace_back(arg.substr(7));
            else if (arg.starts_with("-o") && !arg.starts_with("--"))
               result.emplace_back(arg.substr(2));
         }
      }
      if (configHosts)
         result.insert(result.end(), configHosts->begin(), configHosts->end());
      return result;
   }

   // Why a node with these names and these listeners does not take
   // `--insecure-test-mode`; nothing when it does.
   inline std::optional<std::string> testModeRefusal(std::span<const std::string> hosts,
                                                     std::span<const listen_spec> listen)
   {
      for (const auto& host : hosts)
      {
         if (testModeHostIsPublic(host))
            return "--insecure-test-mode is refused on a node whose host is " + host +
                   " (only localhost, a name under .localhost or under lvh.me, or a name "
                   "without a dot). Unlock the vault with the admin passkey";
      }
      for (const auto& spec : listen)
      {
         std::optional<std::string> open;
         auto                       tcp = [&](const char* protocol, const auto& endpoint)
         {
            if (!testModeAddressIsLocal(endpoint.address()))
            {
               auto address = endpoint.address().to_string();
               if (endpoint.address().is_v6())
                  address = "[" + address + "]";
               open = std::string(protocol) + " " + address + ":" + std::to_string(endpoint.port());
            }
         };
         if (auto* plain = std::get_if<tcp_listen_spec<false>>(&spec))
            tcp("http", plain->endpoint);
         else if (auto* secure = std::get_if<tcp_listen_spec<true>>(&spec))
            tcp("https", secure->endpoint);
         if (open)
            return "--insecure-test-mode is refused on a node that listens beyond this machine (" +
                   *open + "). Unlock the vault with the admin passkey";
      }
      return std::nullopt;
   }
}  // namespace psibase::http
