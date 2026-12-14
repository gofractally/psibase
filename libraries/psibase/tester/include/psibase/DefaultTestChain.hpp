#pragma once

#include <psibase/tester.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>

namespace psibase
{
   /**
    * Manages a chain that uses the default system services.
    */
   class DefaultTestChain : public TestChain
   {
     public:
      // default excludes Docs and TestUsers
      static std::vector<std::string> defaultPackages();
      DefaultTestChain();
      DefaultTestChain(const std::vector<std::string>& packageNames,
                       bool                            installUI = false,
                       const DatabaseConfig&           dbconfig  = {},
                       bool                            pub       = true,
                       // A test node's chain: its vault unlocked as
                       // --insecure-test-mode unlocks one. false: a node
                       // nobody signed in to (no vault, and nothing is an
                       // admin's but a session).
                       bool testNode = true);

      AccountNumber addService(const char* acc, const char* filename, bool show = false);
      AccountNumber addService(AccountNumber acc, const char* filename, bool show = false);
      AccountNumber addService(AccountNumber acc,
                               const char*   filename,
                               std::uint64_t flags,
                               bool          show = false);
      template <typename Service>
      auto addService(const char* filename, bool show = false)
      {
         if constexpr (requires { Service::serviceFlags; })
         {
            return addService(Service::service, filename, Service::serviceFlags, show);
         }
         else
         {
            return addService(Service::service, filename, show);
         }
      }

      /// Makes `name` an auth-sig account that `pubkey` controls completely:
      /// it is both the owner and the active key.
      template <typename AuthService>
      void setAuth(AccountNumber name, const auto& pubkey)
      {
         using SystemService::AuthSig::KeySpec;
         auto n  = name.str();
         auto t1 = this->from(name).to<AuthService>().setKeys(KeySpec::of(pubkey),
                                                             KeySpec::of(pubkey));
         check(psibase::show(false, t1.trace()) == "", "Failed to setkey for " + n);
         auto t2 = this->from(name).to<SystemService::Accounts>().setAuthServ(AuthService::service);
         check(psibase::show(false, t2.trace()) == "", "Failed to setAuthServ for " + n);
      }

      AccountNumber addAccount(const char*                                         name,
                               const SystemService::AuthSig::SubjectPublicKeyInfo& public_key,
                               bool                                                show = false);
      AccountNumber addAccount(AccountNumber                                       name,
                               const SystemService::AuthSig::SubjectPublicKeyInfo& public_key,
                               bool                                                show = false);

      AccountNumber addAccount(const char*   acc,
                               AccountNumber authService = AccountNumber("auth-any"),
                               bool          show        = false);

      AccountNumber addAccount(AccountNumber acc,
                               AccountNumber authService = AccountNumber("auth-any"),
                               bool          show        = false);
   };
}  // namespace psibase
