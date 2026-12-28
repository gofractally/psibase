// SIGNING OUT EVERYWHERE (`accounts.signOut`). The sender's own number
// (`authSequence`) moves by one. A sign-in's token is held to the number,
// so every sign-in of the account made before ends, on every node that has
// the block. It takes no argument: the account is the sender, and nobody
// moves another account's number by it. Whatever auth service the account
// has: the number is the accounts service's own.
// (The case of the Rust form:
// `sign_out_moves_the_senders_number_by_one_and_says_so` of
// rust/node/psinode-native/tests/system_services.rs. That the move is said
// to the account, as an event, is held there and not here.)
// FAULT this keeps out: the number is left as it was, so a token made
// before goes on being the account.
// FAULT: the number that moves is not the sender's alone.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>

#include <string>

using namespace SystemService;
using namespace psibase;

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto pub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
       "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
       "-----END PUBLIC KEY-----\n");
   auto priv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
       "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
       "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
       "-----END PRIVATE KEY-----\n");
}  // namespace

TEST_CASE("accounts: signOut moves the sender's own number by one")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   auto             bob   = t.addAccount("bob"_a);
   auto             keyed = t.addAccount("keyed"_a, pub);
   const auto       keys  = KeyList{{pub, priv}};
   // The number of `account`, as accounts answers bob
   auto number = [&](AccountNumber account)
   {
      auto row = t.from(bob).to<Accounts>().getAccount(account).returnVal();
      REQUIRE(row.has_value());
      return row->authSequence;
   };
   const auto alices = number(alice);
   const auto bobs   = number(bob);
   const auto keyeds = number(keyed);

   // alice: her number by one, and nobody else's
   REQUIRE(t.from(alice).to<Accounts>().signOut().succeeded());
   CHECK(number(alice) == alices + 1);
   CHECK(number(bob) == bobs);
   CHECK(number(keyed) == keyeds);

   // again: by one each time
   REQUIRE(t.from(alice).to<Accounts>().signOut().succeeded());
   CHECK(number(alice) == alices + 2);

   // an account whose key decides signs out the same way
   REQUIRE(t.from(keyed).with(keys).to<Accounts>().signOut().succeeded());
   CHECK(number(keyed) == keyeds + 1);
   CHECK(number(alice) == alices + 2);
   CHECK(number(bob) == bobs);
}
