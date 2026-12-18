#pragma once

#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/Transact.hpp>

// A test auth service whose answers are set per account and per role
// (gofractally/psibase#2593): what it answers `checkAuthSys` when asked as
// the manager (no owner flag) and as the owner (owner flag), and what it
// answers `isAuthSys`. An account with no row is refused. Who was asked,
// and with which flags, is read from the transaction's trace. It also has
// one settings action guarded the way an owner service guards its own.
struct ProbeAnswer
{
   psibase::AccountNumber account;
   bool                   asManager = false;
   bool                   asOwner   = false;
   bool                   isAuth    = false;
};
PSIO_REFLECT(ProbeAnswer, account, asManager, asOwner, isAuth)
using ProbeAnswerTable = psibase::Table<ProbeAnswer, &ProbeAnswer::account>;
PSIO_REFLECT_TYPENAME(ProbeAnswerTable)

// An account for which `checkAuthSys`, asked about this service's
// `settings`, answers what the transaction service says, at that moment, to
// `authorizedAsOwner(account)`; about anything else it answers as set
struct ProbeEcho
{
   psibase::AccountNumber account;
};
PSIO_REFLECT(ProbeEcho, account)
using ProbeEchoTable = psibase::Table<ProbeEcho, &ProbeEcho::account>;
PSIO_REFLECT_TYPENAME(ProbeEchoTable)

struct AuthProbe : psibase::Service
{
   // The same code is deployed on both
   static constexpr auto service = psibase::AccountNumber{"auth-prb-m"};
   static constexpr auto second  = psibase::AccountNumber{"auth-prb-o"};

   using Tables = psibase::ServiceTables<ProbeAnswerTable, ProbeEchoTable>;

   // Anyone may set an account's answers: a test's tool
   void setAnswer(psibase::AccountNumber account, bool asManager, bool asOwner, bool isAuth);
   // An action of this service that does nothing
   void touch();
   // An action that changes what the sender has with this service, as an
   // auth service guards one: `requireOwnerAuthority`, and nothing else
   void settings();
   // `transact::runAs(action, {})`, requested by this service
   void runAsUser(psibase::Action action);
   // `transact::runAs(action, allowed)`, requested by this service
   void runAsAllowing(psibase::Action action, std::vector<psibase::ServiceMethod> allowed);
   // Sends each action as this service: what an account's own code does.
   // Every action names this service as its sender.
   void script(std::vector<psibase::Action> actions);
   // From now on `checkAuthSys` for `account`, asked about `settings`,
   // answers what the transaction service says to
   // `authorizedAsOwner(account)` while it asks
   void setEcho(psibase::AccountNumber account);
   // `accounts::incAuthSeq(account)`, sent by this service
   void bump(psibase::AccountNumber account);

   void canAuthUserSys(psibase::AccountNumber user);
   bool checkAuthSys(std::uint32_t               flags,
                     psibase::AccountNumber      sender,
                     psibase::ServiceMethod      action,
                     std::vector<psibase::Claim> claims);
   std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber                sender,
                                                  std::optional<psibase::ServiceMethod> method);
   bool isAuthSys(psibase::AccountNumber                sender,
                  std::vector<psibase::AccountNumber>   authorizers,
                  std::optional<psibase::ServiceMethod> method);
   bool isRejectSys(psibase::AccountNumber                sender,
                    std::vector<psibase::AccountNumber>   rejecters,
                    std::optional<psibase::ServiceMethod> method);
};
PSIO_REFLECT(AuthProbe,
             method(setAnswer, account, asManager, asOwner, isAuth),
             method(touch),
             method(settings),
             method(runAsUser, action),
             method(runAsAllowing, action, allowed),
             method(script, actions),
             method(setEcho, account),
             method(bump, account),
             method(canAuthUserSys, user),
             method(checkAuthSys, flags, sender, action, claims),
             method(getDlgsSys, sender, method),
             method(isAuthSys, sender, authorizers, method),
             method(isRejectSys, sender, rejecters, method))
PSIBASE_REFLECT_TABLES(AuthProbe, AuthProbe::Tables)
