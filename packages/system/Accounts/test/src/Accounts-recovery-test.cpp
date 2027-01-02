#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/Table.hpp>
#include <psibase/testerApi.hpp>
#include <services/system/Accounts.hpp>

using namespace SystemService;
using namespace psibase;

namespace
{
   std::vector<char> rowKey(AccountNumber account)
   {
      auto key = psibase::tablePrefix(Accounts::service, 1);
      key.push_back(0);
      psio::to_key(std::tuple{account}, key);
      return key;
   }

   void markFrozenByItsOwner(DefaultTestChain& t, AccountNumber account)
   {
      t.finishBlock();
      auto row = psio::from_pssz<Account>(t.kvGetRaw(DbId::service, rowKey(account)).value());
      row.state |= Account::ownerFrozen;
      t.kvPutRaw(DbId::service, rowKey(account), psio::to_pssz(row));
      tester::raw::commitState(t.nativeHandle());
   }
}  // namespace

TEST_CASE("accounts: the C++ Recovery is what recoveryOf answers")
{
   constexpr std::uint32_t day = 24 * 60 * 60;
   DefaultTestChain        t;
   auto                    alice = t.addAccount(AccountNumber{"alice"});
   auto                    bob   = t.addAccount(AccountNumber{"bob"});
   markFrozenByItsOwner(t, alice);

   auto asks  = t.from(bob).to<AccountOwnerReads>();
   auto terms = asks.recoveryOf(bob).returnVal();
   CHECK(terms.account == bob);
   CHECK(!terms.partner);
   CHECK(terms.changeDelay == 7 * day);
   CHECK(terms.noticeDelay == 30 * day);
   CHECK(terms.frozenNoticeDelay == 90 * day);
   CHECK(!terms.frozen);
   CHECK(asks.recoveryOf(alice).returnVal().frozen);
}
