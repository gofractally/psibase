#pragma once

#include <psibase/AccountNumber.hpp>

#include <cstdint>
#include <filesystem>
#include <map>
#include <mutex>
#include <optional>
#include <string>
#include <vector>

namespace psibase
{
   /// Runs WebAssembly commands for node-local services, each in a process of
   /// its own (psibase-wasi-run; gofractally/psibase#2320).
   ///
   /// A command works on a folder taken from the service's files in the
   /// FileStore and puts what it produced back there. It is a separate
   /// process so that one that runs away, or brings its engine down, takes
   /// nothing of the node with it, and so that stopping it is certain.
   ///
   /// A service starts a command and asks about it later; nothing here waits.
   /// What is running is forgotten when the node stops.
   class CommandRunner
   {
     public:
      /// `store` is the FileStore's directory. Scratch folders and console
      /// output live under `<store>/<service>/jobs`.
      explicit CommandRunner(std::filesystem::path store);
      ~CommandRunner();

      struct Status
      {
         enum State : std::uint8_t
         {
            running = 0,
            finished = 1,  // the runner described the run: `result` is its JSON
            failed = 2,    // the runner did not: `result` is why
         };
         State             state = running;
         std::string       result;
         std::uint64_t     consoleSize = 0;  // so far
         std::vector<char> console;          // from the offset asked for
      };

      /// Starts a command. `options` are psibase-wasi-run's own (not the
      /// ones that say where things are, which are refused), `arguments` the
      /// command's. Returns its number, or nothing with `error` set.
      std::optional<std::uint64_t> start(AccountNumber                   service,
                                         const std::vector<std::string>& options,
                                         const std::vector<std::string>& arguments,
                                         std::uint64_t                   timeLimitMs,
                                         std::string&                    error);

      /// How a command the service started is doing, with up to `length`
      /// bytes of its console output from `offset`.
      std::optional<Status> status(AccountNumber service,
                                   std::uint64_t id,
                                   std::uint64_t offset,
                                   std::uint32_t length);

      /// Stops a command if it is running and removes what it left.
      bool remove(AccountNumber service, std::uint64_t id);

      /// The most commands that run at once; more are refused.
      static constexpr std::size_t maxRunning = 4;
      /// The longest a command may run, whatever was asked.
      static constexpr std::uint64_t maxTimeLimitMs = 10 * 60 * 1000;

     private:
      struct Job
      {
         AccountNumber         service;
         std::filesystem::path dir;
         int                   pid      = -1;
         bool                  done     = false;
         int                   exit     = 0;
         std::int64_t          deadline = 0;  // steady clock, ms
      };
      void                  reap(Job& job);
      std::filesystem::path store_;
      std::filesystem::path program_;
      std::mutex            mutex_;
      std::map<std::uint64_t, Job> jobs_;
      std::uint64_t         next_;
   };
}  // namespace psibase
