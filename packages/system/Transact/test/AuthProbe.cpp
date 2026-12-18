#include "AuthProbe.hpp"

#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>

using namespace psibase;

void AuthProbe::setAnswer(AccountNumber account, bool asManager, bool asOwner, bool isAuth)
{
   Tables{getReceiver()}.open<ProbeAnswerTable>().put(
       ProbeAnswer{account, asManager, asOwner, isAuth});
}

void AuthProbe::touch() {}

void AuthProbe::settings()
{
   SystemService::requireOwnerAuthority();
}

void AuthProbe::runAsUser(Action action)
{
   // (The action may be one of this service.)
   auto _ = recurse();
   to<SystemService::Transact>().runAs(std::move(action), std::vector<ServiceMethod>{});
}

void AuthProbe::runAsAllowing(Action action, std::vector<ServiceMethod> allowed)
{
   auto _ = recurse();
   to<SystemService::Transact>().runAs(std::move(action), std::move(allowed));
}

void AuthProbe::bump(AccountNumber account)
{
   to<SystemService::Accounts>().incAuthSeq(account);
}

void AuthProbe::canAuthUserSys(AccountNumber) {}

bool AuthProbe::checkAuthSys(std::uint32_t      flags,
                             AccountNumber      sender,
                             ServiceMethod      action,
                             std::vector<Claim> claims)
{
   auto row = Tables{getReceiver(), KvMode::read}.open<ProbeAnswerTable>().get(sender);
   if (!row)
      return false;
   return (flags & SystemService::AuthInterface::ownerFlag) ? row->asOwner : row->asManager;
}

std::vector<AccountNumber> AuthProbe::getDlgsSys(AccountNumber, std::optional<ServiceMethod>)
{
   return {};
}

bool AuthProbe::isAuthSys(AccountNumber sender,
                          std::vector<AccountNumber>,
                          std::optional<ServiceMethod>)
{
   auto row = Tables{getReceiver(), KvMode::read}.open<ProbeAnswerTable>().get(sender);
   return row && row->isAuth;
}

bool AuthProbe::isRejectSys(AccountNumber, std::vector<AccountNumber>, std::optional<ServiceMethod>)
{
   return false;
}

PSIBASE_DISPATCH(AuthProbe)
