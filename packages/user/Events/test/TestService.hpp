#include <cstdint>
#include <string>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/crypto.hpp>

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
   void sendHash(psibase::Checksum256 hash);
   // An event whose arguments are named as words of SQL are (`on`, `order`)
   void sendSwitch(psibase::AccountNumber account, std::uint32_t on, std::uint32_t order);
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

   // Rows [first, first + count) of the ledger table (ledgerRow)
   void fillLedger(std::uint32_t first, std::uint32_t count);

   // A table with the columns of tokens's `activity`, and the rows of an
   // account that is paid a fee by every billed transaction: `fees` is in
   // d of every row (and in c too of every other), fifty thousand of
   // them of token 1 and five of token 2. alice is in one row in 97, of
   // token 1 or 3, in the four shapes a wallet's filter tells apart.
   struct LedgerRow
   {
      std::uint32_t          token_id;
      std::uint8_t           kind;
      psibase::AccountNumber a, b, c, d;
      std::uint8_t           from_kind;
      std::uint8_t           to_kind;
      std::string            tag;
      std::uint64_t          amount;
      std::string            memo;
   };
   static constexpr std::uint32_t ledgerRows = 50005;
   static LedgerRow               ledgerRow(std::uint32_t i)
   {
      using psibase::AccountNumber;
      const auto vserver = AccountNumber{"vserver"};
      const auto fees    = AccountNumber{"fees"};
      const auto alice   = AccountNumber{"alice"};
      const auto payer   = AccountNumber{"u" + std::to_string(i % activityPayers)};
      // A fee: out of what is held for the payer as fuel, to the receiver
      LedgerRow row{.token_id  = 1,
                    .kind      = 0,
                    .a         = vserver,
                    .b         = payer,
                    .c         = i % 2 ? vserver : fees,
                    .d         = fees,
                    .from_kind = 2,
                    .to_kind   = 0,
                    .tag       = "",
                    .amount    = i,
                    .memo      = std::to_string(i)};
      if (i % 10001 == 77)
         row.token_id = 2;
      if (i % 97 == 3)
      {
         row.token_id = (i / 97) % 3 == 0 ? 3 : 1;
         switch ((i / 97) % 4)
         {
            case 0:  // alice's fuel, used: left out
               row.b = alice;
               break;
            case 1:  // alice takes her fuel out, into her balance: kept
               row.b = row.c = row.d = alice;
               break;
            case 2:  // part of a price given back into her fuel: left out
               row.a = row.b = row.c = vserver;
               row.d                 = alice;
               row.from_kind         = 0;
               row.to_kind           = 2;
               break;
            case 3:  // she pays someone: kept
               row.a = row.b = alice;
               row.c = row.d = payer;
               row.from_kind = 0;
               break;
         }
      }
      return row;
   }

   // Rows [first, first + count) of the escrow table (escrowRow)
   void fillEscrow(std::uint32_t first, std::uint32_t count);
   // One row of the escrow table
   void sendEscrow(std::uint32_t          token_id,
                   psibase::AccountNumber a,
                   psibase::AccountNumber b,
                   psibase::AccountNumber c,
                   psibase::AccountNumber d,
                   std::uint8_t           from_kind,
                   std::uint8_t           to_kind,
                   std::string            from_tag,
                   std::string            to_tag,
                   std::string            memo);

   // A table with exactly the columns of tokens's `activity`: the address
   // funds left is (a, b, from_kind, from_tag), the address they are at
   // now (c, d, to_kind, to_tag). One escrow address, `escrowAddress`, is
   // in rows on the from side, on the to side and on both; other rows
   // have addresses that differ from it in one of its four parts, or have
   // it in another token; most rows have nothing to do with it.
   struct EscrowRow
   {
      std::uint32_t          token_id;
      std::uint8_t           kind;
      psibase::AccountNumber a, b, c, d;
      std::uint8_t           from_kind;
      std::uint8_t           to_kind;
      std::string            from_tag;
      std::string            to_tag;
      std::uint64_t          amount;
      std::string            memo;
   };
   struct Address
   {
      psibase::AccountNumber trustee, beneficiary;
      std::uint8_t           kind;
      std::string            tag;
      friend bool            operator==(const Address&, const Address&) = default;
   };
   static constexpr const char* escrowTag = "00112233445566778899aabbccddeeff";
   static Address               escrowAddress()
   {
      return {psibase::AccountNumber{"bank"}, psibase::AccountNumber{"alice"}, 1, escrowTag};
   }
   // The addresses that have three of its four parts (j: which differs)
   static Address nearAddress(std::uint32_t j)
   {
      auto result = escrowAddress();
      switch (j % 4)
      {
         case 0: result.trustee = psibase::AccountNumber{"bank2"}; break;
         case 1: result.beneficiary = psibase::AccountNumber{"bob"}; break;
         case 2: result.kind = 2; break;
         case 3: result.tag = "00112233445566778899aabbccddeefe"; break;
      }
      return result;
   }
   static constexpr std::uint32_t escrowRows = 12000;
   static EscrowRow               escrowRow(std::uint32_t i)
   {
      using psibase::AccountNumber;
      const Address own{AccountNumber{"u" + std::to_string(i % 50)},
                        AccountNumber{"u" + std::to_string(i % 50)}, 0, ""};
      const Address fees{AccountNumber{"fees"}, AccountNumber{"fees"}, 0, ""};
      Address       from = own, to = fees;
      std::uint32_t token = 1;
      switch (i % 11)
      {
         case 1:  // out of the escrow
            from = escrowAddress();
            to   = own;
            break;
         case 2:  // into it
            to = escrowAddress();
            break;
         case 3:  // within it (both sides), every other time
            if (i % 2)
               from = to = escrowAddress();
            break;
         case 4:  // addresses that are nearly it
            from = nearAddress(i / 11);
            to   = nearAddress(i / 11 + 1);
            break;
         case 5:  // it, in another token
            from  = escrowAddress();
            token = 2;
            break;
         case 6:  // the address with no tag, every 20th time
            if ((i / 11) % 20 == 0)
            {
               to     = escrowAddress();
               to.tag = "";
            }
            break;
      }
      return {.token_id  = token,
              .kind      = 0,
              .a         = from.trustee,
              .b         = from.beneficiary,
              .c         = to.trustee,
              .d         = to.beneficiary,
              .from_kind = from.kind,
              .to_kind   = to.kind,
              .from_tag  = from.tag,
              .to_tag    = to.tag,
              .amount    = i,
              .memo      = std::to_string(i)};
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
         void hashed(psibase::Checksum256 hash);
         void switched(psibase::AccountNumber account, std::uint32_t on, std::uint32_t order);
         void activity(std::uint32_t          token_id,
                       std::uint8_t           kind,
                       psibase::AccountNumber a,
                       psibase::AccountNumber b,
                       psibase::AccountNumber c,
                       psibase::AccountNumber d,
                       std::string            memo);
         void ledger(std::uint32_t          token_id,
                     std::uint8_t           kind,
                     psibase::AccountNumber a,
                     psibase::AccountNumber b,
                     psibase::AccountNumber c,
                     psibase::AccountNumber d,
                     std::uint8_t           from_kind,
                     std::uint8_t           to_kind,
                     std::string            tag,
                     std::uint64_t          amount,
                     std::string            memo);
         void escrow(std::uint32_t          token_id,
                     std::uint8_t           kind,
                     psibase::AccountNumber a,
                     psibase::AccountNumber b,
                     psibase::AccountNumber c,
                     psibase::AccountNumber d,
                     std::uint8_t           from_kind,
                     std::uint8_t           to_kind,
                     std::string            from_tag,
                     std::string            to_tag,
                     std::uint64_t          amount,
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
             method(sendHash, hash),
             method(sendSwitch, account, on, order),
             method(fillActivity, first, count),
             method(fillLedger, first, count),
             method(fillEscrow, first, count),
             method(sendEscrow, token_id, a, b, c, d, from_kind, to_kind, from_tag, to_tag, memo))

PSIBASE_REFLECT_HISTORY_EVENTS(TestService,
                               method(testEvent, i, d, v, s),
                               method(opt, opt),
                               method(optb, opt),
                               method(str, s),
                               method(account, a),
                               method(time, t),
                               method(hashed, hash),
                               method(switched, account, on, order),
                               method(activity, token_id, kind, a, b, c, d, memo),
                               method(ledger,
                                      token_id,
                                      kind,
                                      a,
                                      b,
                                      c,
                                      d,
                                      from_kind,
                                      to_kind,
                                      tag,
                                      amount,
                                      memo),
                               method(escrow,
                                      token_id,
                                      kind,
                                      a,
                                      b,
                                      c,
                                      d,
                                      from_kind,
                                      to_kind,
                                      from_tag,
                                      to_tag,
                                      amount,
                                      memo));

PSIBASE_REFLECT_TABLES(TestService)
