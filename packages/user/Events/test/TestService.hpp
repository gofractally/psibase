#include <cstdint>
#include <string>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>

struct TestService : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"test-svc"};
   //
   void send(int i, double d, std::vector<int32_t> v, std::string s);
   void sendOptional(std::optional<std::int32_t> opt);
   void sendOptional8(std::optional<std::uint8_t> opt);
   void sendString(const std::string& s);
   void sendAccount(psibase::AccountNumber account);
   void sendTime(psibase::TimePointSec t);
   // Rows [first, first + count) of the activity table (activityRow)
   void fillActivity(std::uint32_t first, std::uint32_t count);

   // A table shaped as a token service's history is: four account
   // columns, where funds were (a, b) and where they went (c, d). One
   // account, the system's, is in a and c of every row, and another in d
   // of every third; an ordinary account is in one column (b or d) of a
   // handful of rows, and every other of those is one a wallet leaves out
   // (kind 2).
   struct ActivityRow
   {
      std::uint32_t          token_id;
      std::uint8_t           kind;
      psibase::AccountNumber a, b, c, d;
      std::string            memo;
   };
   static constexpr std::uint32_t activityPayers = 500;
   static ActivityRow             activityRow(std::uint32_t i)
   {
      using psibase::AccountNumber;
      const auto  vserver = AccountNumber{"vserver"};
      ActivityRow row{.token_id = 1 + i % 3,
                      .kind     = static_cast<std::uint8_t>(i % 2 ? 2 : 0),
                      .a        = vserver,
                      .b        = AccountNumber{"u" + std::to_string(i % activityPayers)},
                      .c        = vserver,
                      .d        = i % 3 == 0 ? AccountNumber{"fees"} : vserver,
                      .memo     = std::to_string(i)};
      // Eight rows in fifty thousand name `rare`, as the payer
      if (i % 7001 == 13)
         row.b = AccountNumber{"rare"};
      // and one row in 613 names alice: as the payer, or as who is paid
      if (i % 613 == 5)
         (i % 2 ? row.b : row.d) = AccountNumber{"alice"};
      return row;
   }

   struct Events
   {
      struct History
      {
         void testEvent(int32_t i, double d, std::vector<int32_t> v, std::string s) {}
         void opt(std::optional<std::int32_t> opt);
         void optb(std::optional<std::uint8_t> opt);
         void str(std::string s);
         void account(psibase::AccountNumber a);
         void time(psibase::TimePointSec t);
         void activity(std::uint32_t          token_id,
                       std::uint8_t           kind,
                       psibase::AccountNumber a,
                       psibase::AccountNumber b,
                       psibase::AccountNumber c,
                       psibase::AccountNumber d,
                       std::string            memo);
      };
   };
};
PSIO_REFLECT(TestService,
             method(send, i, d, v, s),
             method(sendOptional, opt),
             method(sendOptional8, opt),
             method(sendString, s),
             method(sendAccount, a),
             method(sendTime, t),
             method(fillActivity, first, count))

PSIBASE_REFLECT_HISTORY_EVENTS(TestService,
                               method(testEvent, i, d, v, s),
                               method(opt, opt),
                               method(optb, opt),
                               method(str, s),
                               method(account, a),
                               method(time, t),
                               method(activity, token_id, kind, a, b, c, d, memo));

PSIBASE_REFLECT_TABLES(TestService)
