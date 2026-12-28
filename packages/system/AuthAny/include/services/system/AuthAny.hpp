#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psio/reflect.hpp>
#include <services/system/Transact.hpp>
#include <string>
#include <vector>

namespace SystemService
{
   /// What the node that hosts an account keeps for it: bytes that are the
   /// host's alone to read a meaning into. Nothing on the chain looks
   /// inside them.
   ///
   /// A row never holds a secret. It is public in three places: `getHost`
   /// answers anybody, the row lies in every node's state, and the
   /// transaction that carried `setHost` lies in a block. A value kept
   /// here must stand guessing by anybody.
   struct HostRecord
   {
      psibase::AccountNumber account;
      std::vector<char>      data;
   };
   PSIO_REFLECT(HostRecord, account, data)
   using HostTable = psibase::Table<HostRecord, &HostRecord::account>;
   PSIO_REFLECT_TYPENAME(HostTable)

   /// The `auth-any` service: the chain checks nothing for an account that
   /// selects it.
   ///
   /// An account with no host data is open: every transaction sent as it
   /// is authorized, everywhere.
   ///
   /// An account with host data (`setHost`) is left to the node that hosts
   /// it. In a block, and for a transaction received from another node,
   /// the answer is still yes. Where a node's own gateway asks
   /// ([AuthInterface::gatewayFlag]) the answer is yes only when the
   /// request carries that account's own sign-in.
   struct AuthAny : psibase::Service
   {
      static constexpr psibase::AccountNumber service = psibase::AccountNumber("auth-any");
      using Tables                                    = psibase::ServiceTables<HostTable>;

      /// The most bytes of host data an account has
      static constexpr std::size_t maxHostData = 2048;

      /// This is an implementation of the standard auth service interface
      /// defined in [SystemService::AuthInterface]
      ///
      /// * `signedIn`: the account whose sign-in the request carries, where
      ///   a node's gateway asks; otherwise none.
      ///
      /// Yes, unless a node's gateway asks about an account that has host
      /// data: then yes only when `signedIn` is `sender`.
      bool checkAuthSys(uint32_t                              flags,
                        psibase::AccountNumber                sender,
                        ServiceMethod                         action,
                        std::vector<psibase::Claim>           claims,
                        std::optional<psibase::AccountNumber> signedIn);

      void canAuthUserSys(psibase::AccountNumber user);

      std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber sender);

      bool isAuthSys(psibase::AccountNumber              sender,
                     std::vector<psibase::AccountNumber> authorizers);

      bool isRejectSys(psibase::AccountNumber              sender,
                       std::vector<psibase::AccountNumber> rejecters);

      /// Sets the host data of the sender's account
      ///
      /// `data` is kept as it is given, at most `maxHostData` bytes. Empty
      /// `data` removes what is kept: the account is open again. `data` is
      /// public: see [HostRecord].
      ///
      /// The account's number in `accounts` (`authSequence`), the number a
      /// sign-in's token is held to, moves on EVERY call that is not
      /// refused, also one that changes nothing, as it moves when a key is
      /// replaced. `accounts` moves it only for an account whose auth
      /// service this is.
      ///
      /// A sign-in made before is then no longer the account, and no new
      /// one is made at a node's door: `/login` and a push over HTTP ask
      /// with [AuthInterface::gatewayFlag] and with nobody signed in, and
      /// that is refused for an account with host data. What a block
      /// brings is not asked about with the flag: host data keeps an
      /// account from a node's gateway, not from the chain's producers.
      void setHost(std::vector<char> data);

      /// Makes the account `name` on this service with `data` as its host
      /// data, in one action
      ///
      /// The account is left to its host from the start and is open at no
      /// time. `data` as for `setHost`, and not empty: an account with no
      /// host data is an open account, which `accounts` makes. Refused if
      /// the name is an account already.
      ///
      /// Anybody may send it, as anybody may make an account: the rules
      /// of `accounts` for a new name hold (its length, its first
      /// characters). A numbered name of this service's own (`auth-any+1`
      /// to `auth-any+255`) is refused here, in the words `accounts` has
      /// for a numbered name: `accounts` lets a base make its numbered
      /// names, and the base it would see is this service, whoever asked.
      void newAccount(psibase::AccountNumber name, std::vector<char> data);

      /// `newAccount` for a name that is kept by its spelling (a name too
      /// long to be its own number)
      void newNamed(std::string name, std::vector<char> data);

      /// The host data of `account`, or none
      ///
      /// Answers anybody: a row never holds a secret (see [HostRecord]).
      std::optional<std::vector<char>> getHost(psibase::AccountNumber account);

     private:
      void createAccount(psibase::AccountNumber     name,
                         std::optional<std::string> spelling,
                         std::vector<char>          data);
   };
   PSIO_REFLECT(AuthAny,  //
                method(checkAuthSys, flags, sender, action, claims, signedIn),
                method(canAuthUserSys, user),
                method(getDlgsSys, sender),
                method(isAuthSys, sender, authorizers),
                method(isRejectSys, sender, rejecters),
                method(setHost, data),
                method(newAccount, name, data),
                method(newNamed, attr(name, utf8), data),
                method(getHost, account)
                //
   )
   PSIBASE_REFLECT_TABLES(AuthAny, AuthAny::Tables)
}  // namespace SystemService
