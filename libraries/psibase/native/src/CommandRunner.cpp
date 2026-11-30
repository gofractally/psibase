#include <psibase/CommandRunner.hpp>

#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
#include <chrono>
#include <fstream>
#include <random>

#ifdef __APPLE__
#include <libproc.h>
#endif

extern char** environ;

namespace psibase
{
   namespace
   {
      std::filesystem::path siblingProgram(const char* name)
      {
#ifdef __APPLE__
         char pathbuf[PROC_PIDPATHINFO_MAXSIZE];
         int  ret = proc_pidpath(getpid(), pathbuf, sizeof(pathbuf));
         if (ret <= 0)
            return name;
         return std::filesystem::path(std::string(pathbuf, ret)).parent_path() / name;
#else
         std::error_code ec;
         auto            self = std::filesystem::read_symlink("/proc/self/exe", ec);
         return ec ? std::filesystem::path{name} : self.parent_path() / name;
#endif
      }

      std::int64_t nowMs()
      {
         return std::chrono::duration_cast<std::chrono::milliseconds>(
                    std::chrono::steady_clock::now().time_since_epoch())
             .count();
      }

      // Options that say where the runner reads and writes. The node sets
      // them; a service may not.
      bool reserved(std::string_view option)
      {
         return option == "--store" || option == "--scratch" || option == "--result" ||
                option == "--service" || option == "--time-limit" || option == "--";
      }
   }  // namespace

   CommandRunner::CommandRunner(std::filesystem::path store)
       : store_(std::move(store)), program_(siblingProgram("psibase-wasi-run"))
   {
      // Numbers do not repeat after a restart and cannot be guessed.
      std::random_device rd;
      next_ = (std::uint64_t{rd()} << 20) ^ rd();
      next_ &= (std::uint64_t{1} << 52) - 1;
   }

   CommandRunner::~CommandRunner()
   {
      std::lock_guard lock{mutex_};
      for (auto& [id, job] : jobs_)
         if (!job.done && job.pid > 0)
         {
            ::kill(job.pid, SIGKILL);
            int status;
            ::waitpid(job.pid, &status, 0);
         }
   }

   void CommandRunner::reap(Job& job)
   {
      if (job.done || job.pid <= 0)
         return;
      int  status = 0;
      auto r      = ::waitpid(job.pid, &status, WNOHANG);
      if (r == 0)
      {
         // Past the time it was given, and the runner's own limit did not
         // end it: stop it.
         if (nowMs() > job.deadline)
         {
            ::kill(job.pid, SIGKILL);
            ::waitpid(job.pid, &status, 0);
            job.done = true;
            job.exit = -1;
         }
         return;
      }
      job.done = true;
      job.exit = r == job.pid && WIFEXITED(status) ? WEXITSTATUS(status) : -1;
   }

   std::optional<std::uint64_t> CommandRunner::start(AccountNumber                   service,
                                                     const std::vector<std::string>& options,
                                                     const std::vector<std::string>& arguments,
                                                     std::uint64_t                   timeLimitMs,
                                                     std::string&                    error)
   {
      for (const auto& option : options)
         if (reserved(option))
         {
            error = "option " + option + " is set by the node";
            return std::nullopt;
         }
      if (timeLimitMs == 0 || timeLimitMs > maxTimeLimitMs)
         timeLimitMs = maxTimeLimitMs;

      std::lock_guard lock{mutex_};
      std::size_t     running = 0;
      for (auto& [id, job] : jobs_)
      {
         reap(job);
         running += !job.done;
      }
      if (running >= maxRunning)
      {
         error = "the node is running as many commands as it allows; try again shortly";
         return std::nullopt;
      }

      auto            id  = next_++;
      auto            dir = store_ / service.str() / "jobs" / std::to_string(id);
      std::error_code ec;
      std::filesystem::remove_all(dir, ec);
      std::filesystem::create_directories(dir, ec);
      if (ec)
      {
         error = "could not make a folder for the command";
         return std::nullopt;
      }

      std::vector<std::string> argv{program_.string()};
      argv.insert(argv.end(), options.begin(), options.end());
      for (auto [name, value] : std::initializer_list<std::pair<const char*, std::string>>{
               {"--store", store_.string()},
               {"--service", service.str()},
               {"--scratch", (dir / "scratch").string()},
               {"--result", (dir / "result.json").string()},
               {"--time-limit", std::to_string(timeLimitMs)}})
      {
         argv.push_back(name);
         argv.push_back(value);
      }
      argv.push_back("--");
      argv.insert(argv.end(), arguments.begin(), arguments.end());
      std::vector<char*> raw;
      for (auto& a : argv)
         raw.push_back(a.data());
      raw.push_back(nullptr);

      // The command's output goes to one file; it gets no input.
      auto console = (dir / "console").string();
      posix_spawn_file_actions_t actions;
      posix_spawn_file_actions_init(&actions);
      posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0);
      posix_spawn_file_actions_addopen(&actions, 1, console.c_str(),
                                       O_WRONLY | O_CREAT | O_TRUNC | O_APPEND, 0644);
      posix_spawn_file_actions_adddup2(&actions, 1, 2);
      // It is given nothing of the node's environment.
      char* noEnvironment[] = {nullptr};
      pid_t pid             = -1;
      int   rc = ::posix_spawn(&pid, raw[0], &actions, nullptr, raw.data(), noEnvironment);
      posix_spawn_file_actions_destroy(&actions);
      if (rc != 0)
      {
         std::filesystem::remove_all(dir, ec);
         error = "could not start the command runner (" + program_.string() + ")";
         return std::nullopt;
      }
      // The runner stops the command at its limit and still has to collect
      // what it made; past that, the node stops the runner.
      jobs_[id] = Job{.service  = service,
                      .dir      = dir,
                      .pid      = pid,
                      .deadline = nowMs() + static_cast<std::int64_t>(timeLimitMs) + 60'000};
      return id;
   }

   std::optional<CommandRunner::Status> CommandRunner::status(AccountNumber service,
                                                              std::uint64_t id,
                                                              std::uint64_t offset,
                                                              std::uint32_t length)
   {
      std::lock_guard lock{mutex_};
      auto            it = jobs_.find(id);
      if (it == jobs_.end() || it->second.service != service)
         return std::nullopt;
      auto& job = it->second;
      reap(job);

      Status out;
      struct stat st;
      if (::stat((job.dir / "console").c_str(), &st) == 0)
         out.consoleSize = st.st_size;
      if (length && offset < out.consoleSize)
      {
         std::ifstream in{job.dir / "console", std::ios::binary};
         in.seekg(static_cast<std::streamoff>(offset));
         out.console.resize(std::min<std::uint64_t>(length, out.consoleSize - offset));
         in.read(out.console.data(), static_cast<std::streamsize>(out.console.size()));
         out.console.resize(static_cast<std::size_t>(in.gcount()));
      }
      if (!job.done)
         return out;
      std::ifstream result{job.dir / "result.json", std::ios::binary};
      if (job.exit == 0 && result)
      {
         out.state = Status::finished;
         out.result.assign(std::istreambuf_iterator<char>(result), {});
      }
      else
      {
         out.state  = Status::failed;
         out.result = job.exit == -1 ? "the command was stopped" : "the command could not be run";
      }
      return out;
   }

   bool CommandRunner::remove(AccountNumber service, std::uint64_t id)
   {
      std::lock_guard lock{mutex_};
      auto            it = jobs_.find(id);
      if (it == jobs_.end() || it->second.service != service)
         return false;
      auto& job = it->second;
      reap(job);
      if (!job.done && job.pid > 0)
      {
         ::kill(job.pid, SIGKILL);
         int status;
         ::waitpid(job.pid, &status, 0);
      }
      std::error_code ec;
      std::filesystem::remove_all(job.dir, ec);
      jobs_.erase(it);
      return true;
   }
}  // namespace psibase
