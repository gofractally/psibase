#pragma once

#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <services/system/Spki.hpp>

namespace LocalService
{
   /// The chain account this node runs jobs as (gofractally/psibase#2320),
   /// and the key it signs that account's transactions with. The key is
   /// held by x-keys; this is its public half.
   struct IpfsProviderRow
   {
      psibase::AccountNumber                       account;
      SystemService::AuthSig::SubjectPublicKeyInfo key;
      PSIO_REFLECT(IpfsProviderRow, account, key)
   };
   using IpfsProviderTable = psibase::Table<IpfsProviderRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(IpfsProviderTable)

   /// A job this node took up. The chain has the job; this is the node's
   /// own record of running it, which is also what it bills from.
   struct IpfsRunRow
   {
      std::uint64_t          job = 0;
      psibase::AccountNumber account;
      /// 0 running, 1 result posted, 2 could not be run
      std::uint8_t  state   = 0;
      std::uint64_t command = 0;  // the runner's number while it runs
      std::string   status;       // as posted
      std::string   detail;       // what the runner said, for the account to read
      std::string   outputRoot;
      std::uint64_t runMs       = 0;
      std::uint64_t consoleSize = 0;
      std::string   console;  // the beginning of it, kept after the run
      PSIO_REFLECT(IpfsRunRow,
                   job,
                   account,
                   state,
                   command,
                   attr(status, utf8),
                   attr(detail, utf8),
                   attr(outputRoot, utf8),
                   runMs,
                   consoleSize,
                   attr(console, utf8))
   };
   using IpfsRunTable = psibase::Table<IpfsRunRow, &IpfsRunRow::job>;
   PSIO_REFLECT_TYPENAME(IpfsRunTable)

   struct XIpfs : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-ipfs"};
      using Subjective              = psibase::SubjectiveTables<IpfsProviderTable, IpfsRunTable>;

      // The size of a part of a file. A content id depends on it: this is
      // what `ipfs add --cid-version=1 --raw-leaves --chunker=size-1048576`
      // produces.
      static constexpr std::uint64_t partSize = 1024 * 1024;
      // A node (a directory listing, or the list of a file's parts) is at
      // most this large; it is read into this service to be interpreted.
      static constexpr std::size_t maxNodeSize = 2 * 1024 * 1024;
      // How much of a job's console output is kept after it has run.
      static constexpr std::size_t keptConsole = 256 * 1024;

      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest        req,
                                                 std::optional<std::int32_t> socket);
      /// Looks at the jobs this node is running and posts the results of
      /// those that have ended.
      void onTimer(std::uint64_t timerId);
   };
   PSIO_REFLECT(XIpfs, method(serveSys, req, socket), method(onTimer, timerId))
   PSIBASE_REFLECT_TABLES(XIpfs, XIpfs::Subjective)
}  // namespace LocalService
