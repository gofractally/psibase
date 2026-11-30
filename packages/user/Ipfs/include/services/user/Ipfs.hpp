#pragma once

#include <psibase/psibase.hpp>

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace UserService
{
   /// C++ view of the `ipfs` service, which is written in Rust
   /// (packages/user/Ipfs/service). Checked against the published schema by
   /// Ipfs-test.cpp. gofractally/psibase#2320.
   ///
   /// The service records each account's home directory (one IPFS root),
   /// the accounts that run jobs and their domains, and jobs: reserved by an
   /// account, reported by a provider.
   namespace IpfsTypes
   {
      /// A directory the command sees read-only beside its own folder.
      struct Mount
      {
         std::string path;
         std::string root;
         PSIO_REFLECT(Mount, attr(path, utf8), attr(root, utf8))
      };

      /// The sizes of what a job refers to.
      struct Sizes
      {
         std::uint64_t              wasm = 0;
         std::uint64_t              root = 0;
         std::vector<std::uint64_t> mounts;
         PSIO_REFLECT(Sizes, wasm, root, mounts)
      };

      /// What is computed: two providers given the same of these must
      /// produce the same result.
      struct JobSpec
      {
         std::string              wasm;
         std::vector<std::string> args;
         std::vector<std::string> env;
         std::string              root;
         std::vector<std::string> keep;
         std::uint64_t            memory = 0;
         std::vector<Mount>       mounts;
         PSIO_REFLECT(JobSpec,
                      attr(wasm, utf8),
                      attr(args, element(utf8)),
                      attr(env, element(utf8)),
                      attr(root, utf8),
                      attr(keep, element(utf8)),
                      memory,
                      mounts)
      };

      /// The most an account will be billed for a job.
      struct Budget
      {
         std::uint64_t                max_run_ms = 0;
         std::uint64_t                max_growth = 0;
         std::optional<std::uint64_t> max_gas;
         std::uint32_t                wait_seconds = 0;
         PSIO_REFLECT(Budget, max_run_ms, max_growth, max_gas, wait_seconds)
      };

      struct Provider
      {
         psibase::AccountNumber account;
         std::string            domain;
         std::string            tools;
         std::uint64_t          tools_size = 0;
         PSIO_REFLECT(Provider, account, attr(domain, utf8), attr(tools, utf8), tools_size)
      };

      struct Job
      {
         std::uint64_t          id = 0;
         psibase::AccountNumber account;
         psibase::AccountNumber provider;

         std::string              wasm;
         std::vector<std::string> args;
         std::vector<std::string> env;
         std::string              root;
         std::vector<std::string> keep;
         std::uint64_t            memory = 0;
         std::vector<Mount>       mounts;
         std::string              job_hash;

         std::uint64_t                max_run_ms = 0;
         std::uint64_t                max_growth = 0;
         std::optional<std::uint64_t> max_gas;
         std::uint32_t                created = 0;
         std::uint32_t                expires = 0;

         /// 0 pending, 1 complete, 2 failed, 3 cancelled
         std::uint8_t state = 0;

         std::string                  status;
         std::int32_t                 exit_code = 0;
         std::string                  output_root;
         std::uint64_t                output_size = 0;
         std::string                  console_hash;
         std::string                  result_hash;
         std::uint64_t                run_ms = 0;
         std::uint64_t                growth = 0;
         std::optional<std::uint64_t> gas_used;
         std::uint32_t                completed = 0;
         bool                         applied   = false;
         PSIO_REFLECT(Job,
                      id,
                      account,
                      provider,
                      attr(wasm, utf8),
                      attr(args, element(utf8)),
                      attr(env, element(utf8)),
                      attr(root, utf8),
                      attr(keep, element(utf8)),
                      memory,
                      mounts,
                      attr(job_hash, utf8),
                      max_run_ms,
                      max_growth,
                      max_gas,
                      created,
                      expires,
                      state,
                      attr(status, utf8),
                      exit_code,
                      attr(output_root, utf8),
                      output_size,
                      attr(console_hash, utf8),
                      attr(result_hash, utf8),
                      run_ms,
                      growth,
                      gas_used,
                      completed,
                      applied)
      };
   }  // namespace IpfsTypes

   class Ipfs : public psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("ipfs");

      static constexpr std::uint8_t pending   = 0;
      static constexpr std::uint8_t complete_ = 1;
      static constexpr std::uint8_t failed    = 2;
      static constexpr std::uint8_t cancelled = 3;

      /// Makes the directory `root`, `size` bytes in all, the sender's home.
      void setHome(std::string root, std::uint64_t size);

      /// Says where jobs addressed to the sender are run.
      void setDomain(std::string domain);

      /// Reserves a run of `job` with `provider`, within `budget`.
      std::uint64_t reserve(psibase::AccountNumber provider,
                            IpfsTypes::JobSpec     job,
                            IpfsTypes::Sizes       sizes,
                            IpfsTypes::Budget      budget);

      /// Offers a directory of tools to jobs.
      void setTools(std::string root, std::uint64_t size);

      /// The provider's report of a job.
      void complete(std::uint64_t                id,
                    std::string                  status,
                    std::int32_t                 exit_code,
                    std::string                  output_root,
                    std::uint64_t                output_size,
                    std::string                  console_hash,
                    std::uint64_t                run_ms,
                    std::uint64_t                growth,
                    std::optional<std::uint64_t> gas_used);

      void cancel(std::uint64_t id);
      void release(std::uint64_t id);

      /// The size of `cid` if a home or a job holds it.
      std::optional<std::uint64_t> heldSize(std::string cid);

      std::optional<IpfsTypes::Job> getJob(std::uint64_t id);

      /// Up to `limit` of a provider's waiting jobs with numbers above `after`.
      std::vector<IpfsTypes::Job> waiting(psibase::AccountNumber provider,
                                          std::uint64_t          after,
                                          std::uint32_t          limit);

      std::optional<IpfsTypes::Provider> getProvider(psibase::AccountNumber account);

      // clang-format off
      struct Events
      {
         struct History
         {
            void homeSet(psibase::AccountNumber account, std::string root, std::uint64_t size) {}
            void reserved(std::uint64_t id, psibase::AccountNumber account, psibase::AccountNumber provider) {}
            void completed(std::uint64_t id, psibase::AccountNumber account, psibase::AccountNumber provider, std::uint8_t state, std::uint64_t run_ms) {}
         };
      };
      // clang-format on
   };

   // clang-format off
   PSIO_REFLECT(Ipfs,
      method(setHome, attr(root, utf8), size),
      method(setDomain, attr(domain, utf8)),
      method(setTools, attr(root, utf8), size),
      method(reserve, provider, job, sizes, budget),
      method(complete, id, attr(status, utf8), exit_code, attr(output_root, utf8), output_size, attr(console_hash, utf8), run_ms, growth, gas_used),
      method(cancel, id),
      method(release, id),
      method(heldSize, attr(cid, utf8)),
      method(getJob, id),
      method(waiting, provider, after, limit),
      method(getProvider, account)
   );
   PSIBASE_REFLECT_HISTORY_EVENTS(Ipfs,
      method(homeSet, account, attr(root, utf8), size),
      method(reserved, id, account, provider),
      method(completed, id, account, provider, state, run_ms),
   );
   // clang-format on

}  // namespace UserService
