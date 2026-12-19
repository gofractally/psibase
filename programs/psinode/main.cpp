#include <boost/asio/steady_timer.hpp>
#include <csignal>
#include <psibase/ActivityLog.hpp>
#include <psibase/ConfigFile.hpp>
#include <psibase/EventIndexer.hpp>
#include <psibase/HealthSampler.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/LogSocket.hpp>
#include <psibase/Mount.hpp>
#include <psibase/OpenSSLProver.hpp>
#include <psibase/PKCS11Prover.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/RunQueue.hpp>
#include <psibase/Secrets.hpp>
#include <psibase/TestVault.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/deltaJoin.hpp>
#include <psibase/deltaProofVerify.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/finally.hpp>
#include <psibase/http.hpp>
#include <psibase/siblingPage.hpp>
#include <psibase/log.hpp>
#include <psibase/node.hpp>
#include <psibase/node_status.hpp>
#include <psibase/prefix.hpp>
#include <psibase/proveKey.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/storageDiagnostics.hpp>
#include <psibase/testMode.hpp>
#include <psibase/verifier.hpp>
#include <psibase/version.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <psio/untagged.hpp>

#include "MachPerf.hpp"
#include "psinode.hpp"

#include <boost/algorithm/string/replace.hpp>
#include <boost/log/core/core.hpp>
#include <boost/preprocessor/stringize.hpp>
#include <psibase/VmEngine.hpp>
#include <boost/program_options/cmdline.hpp>
#include <boost/program_options/options_description.hpp>
#include <boost/program_options/parsers.hpp>
#include <boost/program_options/variables_map.hpp>

#include <boost/asio/signal_set.hpp>
#include <boost/asio/ssl/host_name_verification.hpp>

#include <charconv>
#ifdef __APPLE__
#include <crt_externs.h>
#endif
#include <filesystem>
#include <fstream>
#include <functional>
#include <iostream>
#include <mutex>
#include <thread>

#include <fcntl.h>
#include <sys/file.h>
#include <unistd.h>

using namespace psibase;
using namespace psibase::net;

using http::listen_spec;

#define PSIBASE_VERSION_STRING \
   BOOST_PP_STRINGIZE(PSIBASE_VERSION_MAJOR) "." BOOST_PP_STRINGIZE(PSIBASE_VERSION_MINOR) "." BOOST_PP_STRINGIZE(PSIBASE_VERSION_PATCH)

// Whether a writer holds the store in `dir`: an exclusive lock on any of its
// files (directly in `dir` and one directory down; the engine locks every
// file it maps). False when there is no store there. What the Rust engine's
// `sal::store_lock_held` does; the C++ engine has no such call yet.
static bool storeLockHeld(const std::filesystem::path& dir, bool deeper = true)
{
   std::error_code ec;
   for (std::filesystem::directory_iterator it{dir, ec}, end; !ec && it != end; it.increment(ec))
   {
      std::error_code kind;
      if (it->is_regular_file(kind))
      {
         int fd = ::open(it->path().c_str(), O_RDONLY | O_CLOEXEC);
         if (fd < 0)
            continue;
         bool refused = ::flock(fd, LOCK_SH | LOCK_NB) != 0 && errno == EWOULDBLOCK;
         ::close(fd);
         if (refused)
            return true;
      }
      else if (deeper && it->is_directory(kind))
      {
         if (storeLockHeld(it->path(), false))
            return true;
      }
   }
   return false;
}

// Waits until no writer holds the store in `dir` or `timeout` has passed;
// true when none does. A node restarted right after its last process was
// killed can find the store locked for an instant by nobody that exists: the
// operating system can give a dead process's file locks up slightly after
// the process is reaped (Linux closes an exiting task's files from a work
// queue). The Rust node does the same through its engine's `wait_unlocked`.
static bool waitStoreUnlocked(const std::filesystem::path& dir, std::chrono::milliseconds timeout)
{
   auto end = std::chrono::steady_clock::now() + timeout;
   while (storeLockHeld(dir))
   {
      if (std::chrono::steady_clock::now() >= end)
         return false;
      std::this_thread::sleep_for(std::chrono::milliseconds(2));
   }
   return true;
}

struct MountArg
{
   std::string hostPath;
   std::string mountPath;
};

void validate(boost::any& v, const std::vector<std::string>& values, MountArg*, int)
{
   boost::program_options::validators::check_first_occurrence(v);
   const std::string& s = boost::program_options::validators::get_single_string(values);

   auto pos = s.find(':');
   if (pos == std::string::npos)
      v = MountArg{std::string(s), std::string(s)};
   else
      v = MountArg{s.substr(0, pos), s.substr(pos + 1)};
}

struct byte_size
{
   std::size_t value;
};

void validate(boost::any& v, const std::vector<std::string>& values, byte_size*, int)
{
   boost::program_options::validators::check_first_occurrence(v);
   std::string_view s = boost::program_options::validators::get_single_string(values);

   byte_size result;
   auto      err = std::from_chars(s.begin(), s.end(), result.value);
   if (err.ec != std::errc())
   {
      throw boost::program_options::invalid_option_value(std::string(s));
   }
   s = {err.ptr, s.end()};
   if (!s.empty())
   {
      s = s.substr(std::min(s.find_first_not_of(" \t"), s.size()));
      if (s == "B")
      {
      }
      else if (s == "KiB" || s == "K")
      {
         result.value <<= 10;
      }
      else if (s == "MiB" || s == "M")
      {
         result.value <<= 20;
      }
      else if (s == "GiB" || s == "G")
      {
         result.value <<= 30;
      }
      else if (s == "TiB" || s == "T")
      {
         result.value <<= 40;
      }
      else if (s == "KB")
      {
         result.value *= 1000;
      }
      else if (s == "MB")
      {
         result.value *= 1000000;
      }
      else if (s == "GB")
      {
         result.value *= 1000000000;
      }
      else if (s == "TB")
      {
         result.value *= 1000000000000;
      }
      else
      {
         throw boost::program_options::invalid_option_value(std::string(s));
      }
   }
   v = result;
};

struct Timeout
{
   std::chrono::microseconds duration = std::chrono::seconds(-1);
   static Timeout            none() { return {}; }
   friend bool               operator==(const Timeout&, const Timeout&) = default;
};

void validate(boost::any& v, const std::vector<std::string>& values, Timeout*, int)
{
   boost::program_options::validators::check_first_occurrence(v);
   std::string_view s = boost::program_options::validators::get_single_string(values);

   if (s == "" || s == "inf" || s == "off" || s == "no" || s == "false")
   {
      v = Timeout::none();
      return;
   }

   std::uint64_t value   = 0;
   bool          frac    = false;
   std::uint64_t divisor = 1;
   auto          iter    = s.begin();
   auto          end     = s.end();
   for (; iter != end; ++iter)
   {
      char ch = *iter;
      if (ch == '.' && !frac)
      {
         frac = true;
      }
      else if (ch >= '0' && ch <= '9')
      {
         value = value * 10 + (ch - '0');
         if (frac)
            divisor *= 10;
      }
      else
      {
         break;
      }
   }
   s = {iter, end};
   if (!s.empty())
   {
      s = s.substr(std::min(s.find_first_not_of(" \t"), s.size()));
      if (s == "s")
      {
      }
      else if (s == "ms")
      {
         divisor *= 1000;
      }
      else if (s == "us" || s == "µs" || s == "μs")
      {
         divisor *= 1000000;
      }
      else if (s == "ns")
      {
         divisor *= 1000000000;
      }
      else
      {
         throw boost::program_options::invalid_option_value(std::string(s));
      }
   }
   v = Timeout{std::chrono::microseconds{value * 1000000 / divisor}};
};

std::string to_string(const Timeout& timeout)
{
   if (timeout == Timeout::none())
   {
      return "inf";
   }
   auto us = std::chrono::duration_cast<std::chrono::microseconds>(timeout.duration).count();
   if (us % 1000000 == 0)
   {
      return std::to_string(us / 1000000) + " s";
   }
   else if (us % 1000 == 0)
   {
      return std::to_string(us / 1000) + " ms";
   }
   else
   {
      return std::to_string(us) + " us";
   }
}

// In JSON a Timeout is its number of microseconds; no timeout is null (or
// the member left out).
std::optional<std::chrono::microseconds> toJson(const Timeout& obj)
{
   if (obj == Timeout::none())
      return std::nullopt;
   return obj.duration;
}

Timeout timeoutFromJson(const std::optional<std::chrono::microseconds>& us)
{
   if (us)
      return Timeout{*us};
   return Timeout::none();
}

std::filesystem::path option_path;
ConfigFileOptions     config_options{.expandValue =
                                         [](std::string_view key)
                                     {
                                    // shell commands are processed by the shell. They should not go
                                    // through another round of expansion.
                                    return !key.ends_with(".command");
                                     },
                                     .allowUnregistered = true};
std::filesystem::path parse_path(std::string_view             s,
                                 const std::filesystem::path& context = option_path)
{
   if (s.empty())
   {
      return std::filesystem::path();
   }
   else
   {
      return context / s;
   }
}

std::filesystem::path config_template_path()
{
   return installPrefix() / "share" / "psibase" / "config.in";
}

std::filesystem::path database_template_path()
{
   return installPrefix() / "share" / "psibase" / "services";
}

std::filesystem::path package_path()
{
   return installPrefix() / "share" / "psibase" / "packages";
}

void initialize_database(SystemContext& context, const std::string& template_);

void load_environment(Database& db)
{
#ifdef __APPLE__
   const char* const* environment = *_NSGetEnviron();
#else
   const char* const* environment = ::environ;
#endif
   for (const char* const* iter = environment; *iter; ++iter)
   {
      std::string_view entry{*iter};
      auto             pos = entry.find('=');
      if (pos != std::string_view::npos)
      {
         EnvRow row{.name  = std::string(entry.substr(0, pos)),
                    .value = std::string{entry.substr(pos + 1)}};
         db.kvPut(EnvRow::db, row.key(), row);
      }
   }
}

namespace psibase
{
   void validate(boost::any&                     v,
                 const std::vector<std::string>& values,
                 std::shared_ptr<Prover>*,
                 int)
   {
      boost::program_options::validators::check_first_occurrence(v);
      const auto& s = boost::program_options::validators::get_single_string(values);
      if (s.starts_with('{'))
      {
         auto                    key = psio::from_ijson<ClaimKey>(s);
         std::shared_ptr<Prover> result;

         if (verifiedKeyType(key.service))
         {
            result = std::make_shared<OpenSSLProver>(key.service, key.rawData);
         }
         else
         {
            throw std::runtime_error("Not implemented: keys from service " + key.service.str());
         }
         v = result;
      }
      else if (looksLikeWif(s))
      {
         // A secp256k1 private key in WIF, as `psibase key generate` writes it
         WifError error{};
         auto     key = wifDecode(s, &error);
         if (!key)
            throw std::runtime_error(std::string(wifErrorMessage(error)));
         v = std::shared_ptr<Prover>(std::make_shared<OpenSSLProver>(*key));
      }
      else
      {
         throw std::runtime_error(
             "Not implemented: Key must be a ClaimKey object or a secp256k1 private key in WIF");
      }
   }

   namespace http
   {
      void validate(boost::any& v, const std::vector<std::string>& values, listen_spec*, int)
      {
         boost::program_options::validators::check_first_occurrence(v);
         const auto& s = boost::program_options::validators::get_single_string(values);
         try
         {
            v = parse_listen(s);
         }
         catch (std::exception& e)
         {
            throw boost::program_options::invalid_option_value(s);
         }
      }
   }  // namespace http

   namespace pkcs11
   {
      void validate(boost::any& v, const std::vector<std::string>& values, URI*, int)
      {
         boost::program_options::validators::check_first_occurrence(v);
         const auto& s = boost::program_options::validators::get_single_string(values);
         try
         {
            v = URI(s);
         }
         catch (std::exception& e)
         {
            throw boost::program_options::invalid_option_value(s);
         }
      }
   }  // namespace pkcs11
}  // namespace psibase

#define RETHROW_BAD_ALLOC  \
   catch (std::bad_alloc&) \
   {                       \
      throw;               \
   }

#define CATCH_IGNORE \
   catch (...) {}

std::vector<std::string> translate_endpoints(std::vector<std::string> urls)
{
   for (auto& url : urls)
   {
      if (url.find('/') == std::string::npos)
      {
         url = "http://" + url + "/";
      }
   }
   return urls;
}

struct ShutdownArgs
{
   std::optional<std::vector<std::string>> restart;
   bool                                    soft = false;
   std::optional<std::int64_t>             deadline;
};
PSIO_REFLECT(ShutdownArgs, restart, soft, deadline)

// connect,disconnect

struct ConnectRequest
{
   std::string url;
};
PSIO_REFLECT(ConnectRequest, url);

struct DisconnectRequest
{
   peer_id id;
};
PSIO_REFLECT(DisconnectRequest, id);

struct NewKeyRequest
{
   AccountNumber                    service;
   std::optional<std::vector<char>> rawData;
   // The PKCS #11 token that holds the key; absent or empty: a key file
   std::optional<std::string> device;
};
PSIO_REFLECT(NewKeyRequest, service, rawData, device);

struct UnlockKeyringRequest
{
   // Absent: the empty PIN
   std::optional<std::string> pin;
   std::string                device;
};
PSIO_REFLECT(UnlockKeyringRequest, pin, device);

struct LockKeyringRequest
{
   std::string device;
};
PSIO_REFLECT(LockKeyringRequest, device);

std::vector<char> pkcs11TokenKey(const std::string& uri)
{
   return psio::to_key(std::tuple{std::uint16_t{0}, std::uint8_t{0}, uri});
}

std::vector<char> pkcs11TokenKey(const pkcs11::token_info& token)
{
   return pkcs11TokenKey(pkcs11::makeURI(token));
}

struct UnlockKeyringRow
{
   std::string device;
   std::string pin;
};
PSIO_REFLECT(UnlockKeyringRow, device, pin);

struct PKCS11TokenInfo
{
   std::string name;
   std::string id;
   bool        unlocked;
};
PSIO_REFLECT(PKCS11TokenInfo, name, id, unlocked);

struct RestartInfo
{
   // If the server stops for any reason other than an explicit
   // shutdown request, then all the other parameters should be ignored.
   std::optional<ShutdownArgs> args;
   // We need to track these to filter command line arguments on restart
   bool keysChanged   = false;
   bool configChanged = false;
};

struct ThreadInfo
{
   pid_t       id;
   std::string group;
   uint64_t    user;
   uint64_t    system;
   uint64_t    pageFaults;
   uint64_t    read;
   uint64_t    written;
};
PSIO_REFLECT(ThreadInfo, id, group, user, system, pageFaults, read, written)

struct MemStats
{
   std::optional<uint64_t> database;
   std::string             databaseAttribution = "unavailable";
   uint64_t                code;
   uint64_t                data;
   uint64_t                wasmMemory;
   uint64_t                wasmCode;
   uint64_t                unclassified;
};
PSIO_REFLECT(MemStats,
             database,
             databaseAttribution,
             code,
             data,
             wasmMemory,
             wasmCode,
             unclassified)

// What the chain thread did for the readers of the event ring since the
// node started (gofractally/psibase#2311): the sockets' dispatch thread
// and the history indexer. Times are microseconds the chain thread waited.
struct EventStats
{
   std::uint64_t written              = 0;  // events copied into the ring
   std::uint64_t skipped              = 0;  // events no reader wanted
   std::uint64_t published            = 0;  // transactions and block ends published
   std::uint64_t dispatchWaits        = 0;  // waits for the dispatch thread (at most the budget)
   std::uint64_t dispatchWaitMicros   = 0;
   std::uint64_t dispatchLate         = 0;  // of those, given up on
   std::uint64_t dispatchLapped       = 0;  // the dispatch thread was written over
   std::uint64_t subscribers          = 0;  // sockets subscribed now: counted against the limit
   std::uint64_t answerOnly           = 0;  // sockets over the limit that only answer queries, now
   std::uint64_t socketsShed          = 0;  // connections closed "too slow" for their backlog
   std::uint64_t socketsRefused       = 0;  // subscriptions over --max-websockets
   std::uint64_t indexedBlocks        = 0;
   std::uint64_t indexLagWaits        = 0;  // waits for the indexer between transactions
   std::uint64_t indexLagWaitMicros   = 0;
   std::uint64_t indexLate            = 0;
   std::uint64_t indexRoomWaits       = 0;  // waits rather than write over what it had not read
   std::uint64_t indexRoomWaitMicros  = 0;
   std::uint64_t indexEndWaitMicros   = 0;  // waits for the index at the end of a block
};
PSIO_REFLECT(EventStats,
             written,
             skipped,
             published,
             dispatchWaits,
             dispatchWaitMicros,
             dispatchLate,
             dispatchLapped,
             subscribers,
             answerOnly,
             socketsShed,
             socketsRefused,
             indexedBlocks,
             indexLagWaits,
             indexLagWaitMicros,
             indexLate,
             indexRoomWaits,
             indexRoomWaitMicros,
             indexEndWaitMicros)

struct Perf
{
   std::int64_t                           timestamp;
   std::optional<MemStats>                memory;
   std::optional<std::vector<ThreadInfo>> tasks;
   std::optional<EventStats>              events;
   // Queries that named a block (gofractally/psibase#2425)
   psibase::http::QueryWaits              queryWaits;
};
PSIO_REFLECT(Perf, timestamp, memory, tasks, events, queryWaits)

// The I-JSON of a reply body. It is written on an HTTP thread, where
// nothing catches: a value without a JSON text (a string that is not UTF-8,
// such as the label of a PKCS #11 token may be) is answered as null.
template <typename T>
std::vector<char> jsonBody(const T& value)
{
   std::vector<char> json;
   if (!psio::encode_json_checked(psio::ijson{}, value, json).ok())
      json = {'n', 'u', 'l', 'l'};
   return json;
}

// Appends text to a buffer
struct TextWriter
{
   std::vector<char>& out;
   void               write(char ch) { out.push_back(ch); }
   void write(const char* data, std::size_t size) { out.insert(out.end(), data, data + size); }
};

void write_om_descriptor(std::string_view name,
                         std::string_view type,
                         std::string_view unit,
                         std::string_view help,
                         auto&            stream)
{
   stream.write("# TYPE ", 7);
   stream.write(name.data(), name.size());
   stream.write(' ');
   stream.write(type.data(), type.size());
   stream.write('\n');

   if (!unit.empty())
   {
      stream.write("# UNIT ", 7);
      stream.write(name.data(), name.size());
      stream.write(' ');
      stream.write(unit.data(), unit.size());
      stream.write('\n');
   }

   stream.write("# HELP ", 7);
   stream.write(name.data(), name.size());
   stream.write(' ');
   stream.write(help.data(), help.size());
   stream.write('\n');
}

// A label value: a quoted string, escaped as a JSON string
void write_om_label(std::string_view value, auto& stream)
{
   auto text = psio::to_ijson(value);
   stream.write(text.data(), text.size());
}

void write_om_mem(std::string_view name, std::int64_t v, auto& stream)
{
   std::string_view prefix = "psinode_memory_bytes{category=";
   stream.write(prefix.data(), prefix.size());
   write_om_label(name, stream);
   stream.write("} ", 2);
   auto value = std::to_string(v);
   stream.write(value.data(), value.size());
   stream.write('\n');
}

void write_om_mem(const Perf& perf, auto& stream)
{
   if (!perf.memory)
      return;
   const auto& memory = *perf.memory;
   write_om_descriptor("psinode_memory_bytes", "gauge", "bytes", "Resident Memory", stream);
   if (memory.database)
      write_om_mem("database", *memory.database, stream);
   write_om_mem("code", memory.code, stream);
   write_om_mem("data", memory.data, stream);
   write_om_mem("wasm_code", memory.wasmCode, stream);
   write_om_mem("wasm_memory", memory.wasmMemory, stream);
   write_om_mem("unclassified", memory.unclassified, stream);
}

std::string usec_as_sec(std::int64_t time)
{
   return std::to_string(time) + "e-6";
}

void write_om_sample(std::string_view name, std::string_view value, auto& stream)
{
   stream.write(name.data(), name.size());
   stream.write(' ');
   stream.write(value.data(), value.size());
   stream.write('\n');
}

void write_om_task_sample(std::string_view  name,
                          const ThreadInfo& task,
                          std::string_view  value,
                          auto&             stream)
{
   stream.write(name.data(), name.size());
   stream.write("{group=", 7);
   write_om_label(task.group, stream);
   stream.write(",task=", 6);
   write_om_label(std::to_string(task.id), stream);
   stream.write("} ", 2);
   stream.write(value.data(), value.size());
   stream.write('\n');
}

void write_om_tasks(const Perf& perf, auto& stream)
{
   if (!perf.tasks)
      return;
   write_om_descriptor("psinode_cpu_user_seconds", "counter", "seconds", "CPU Time (User)", stream);
   for (const auto& task : *perf.tasks)
   {
      write_om_task_sample("psinode_cpu_user_seconds_total", task, usec_as_sec(task.user), stream);
   }
   write_om_descriptor("psinode_cpu_system_seconds", "counter", "seconds", "CPU Time (System)",
                       stream);
   for (const auto& task : *perf.tasks)
   {
      write_om_task_sample("psinode_cpu_system_seconds_total", task, usec_as_sec(task.system),
                           stream);
   }
   write_om_descriptor("psinode_page_faults", "counter", "", "Page Faults", stream);
   for (const auto& task : *perf.tasks)
   {
      write_om_task_sample("psinode_page_faults_total", task, std::to_string(task.pageFaults),
                           stream);
   }
   write_om_descriptor("psinode_read_bytes", "counter", "bytes", "Bytes Read", stream);
   for (const auto& task : *perf.tasks)
   {
      write_om_task_sample("psinode_read_bytes_total", task, std::to_string(task.read), stream);
   }
   write_om_descriptor("psinode_written_bytes", "counter", "bytes", "Bytes Written", stream);
   for (const auto& task : *perf.tasks)
   {
      write_om_task_sample("psinode_written_bytes_total", task, std::to_string(task.written),
                           stream);
   }
}

template <typename S>
void to_openmetrics_text(const Perf& perf, S& stream)
{
   write_om_mem(perf, stream);
   write_om_tasks(perf, stream);
   stream.write("# EOF\n", 6);
}

// Usage metering (gofractally/psibase#2270): totals per kind of identity.
// No per-identity labels: their number is not bounded by anything the
// operator controls, and client addresses would leave the node.
// The event ring's counters (gofractally/psibase#2311): what the chain
// thread wrote, and how long it waited for the ring's two readers
void write_om_events(const Perf& perf, auto& stream)
{
   if (!perf.events)
      return;
   const auto& e       = *perf.events;
   auto        counter = [&](std::string_view name, std::string_view unit, std::string_view help,
                      const std::string& value)
   {
      write_om_descriptor(name, "counter", unit, help, stream);
      std::string line{name};
      line += "_total ";
      line += value;
      line += '\n';
      stream.write(line.data(), line.size());
   };
   auto count   = [](std::uint64_t n) { return std::to_string(n); };
   auto seconds = [](std::uint64_t us) { return std::to_string(us) + "e-6"; };
   counter("psinode_events_written", "", "Events copied into the event ring", count(e.written));
   counter("psinode_events_skipped", "", "Events no reader wanted", count(e.skipped));
   counter("psinode_events_published", "", "Transactions and block ends published to the ring",
           count(e.published));
   counter("psinode_events_dispatch_waits", "",
           "Times the chain thread waited for the socket dispatch thread", count(e.dispatchWaits));
   counter("psinode_events_dispatch_wait_seconds", "seconds",
           "Time the chain thread waited for the socket dispatch thread",
           seconds(e.dispatchWaitMicros));
   counter("psinode_events_dispatch_late", "",
           "Times the chain thread went on without the socket dispatch thread",
           count(e.dispatchLate));
   counter("psinode_events_dispatch_lapped", "",
           "Times the socket dispatch thread was written over", count(e.dispatchLapped));
   {
      write_om_descriptor("psinode_events_subscribers", "gauge", "",
                          "Sockets subscribed to events now (counted against --max-websockets)",
                          stream);
      auto line = "psinode_events_subscribers " + std::to_string(e.subscribers) + "\n";
      stream.write(line.data(), line.size());
   }
   {
      write_om_descriptor("psinode_events_answer_only_sockets", "gauge", "",
                          "Sockets over --max-websockets that only answer queries until they "
                          "are closed, now",
                          stream);
      auto line = "psinode_events_answer_only_sockets " + std::to_string(e.answerOnly) + "\n";
      stream.write(line.data(), line.size());
   }
   counter("psinode_events_sockets_shed", "",
           "Connections closed as too slow while the socket dispatch thread was behind",
           count(e.socketsShed));
   counter("psinode_events_sockets_refused", "",
           "Subscriptions refused because the node had as many subscribers as it takes",
           count(e.socketsRefused));
   counter("psinode_events_indexed_blocks", "", "Blocks whose history was indexed",
           count(e.indexedBlocks));
   counter("psinode_events_index_lag_waits", "",
           "Times the chain thread waited for the history indexer between transactions",
           count(e.indexLagWaits));
   counter("psinode_events_index_lag_wait_seconds", "seconds",
           "Time the chain thread waited for the history indexer between transactions",
           seconds(e.indexLagWaitMicros));
   counter("psinode_events_index_late", "",
           "Times the chain thread went on within a block without the history indexer",
           count(e.indexLate));
   counter("psinode_events_index_room_waits", "",
           "Times the chain thread waited rather than write over unread history",
           count(e.indexRoomWaits));
   counter("psinode_events_index_room_wait_seconds", "seconds",
           "Time the chain thread waited rather than write over unread history",
           seconds(e.indexRoomWaitMicros));
   counter("psinode_events_index_end_wait_seconds", "seconds",
           "Time the chain thread waited for the history index at the end of a block",
           seconds(e.indexEndWaitMicros));
}

void write_om_usage(const std::vector<psibase::UsageMeter::KindTotal>& totals, auto& stream)
{
   if (totals.empty())
      return;
   auto sample = [&](std::string_view name, psibase::UsageKind kind, const std::string& value)
   {
      std::string line{name};
      line += "{kind=\"";
      line += to_string(kind);
      line += "\"} ";
      line += value;
      line += '\n';
      stream.write(line.data(), line.size());
   };
   auto seconds = [](std::uint64_t ns) { return std::to_string(ns) + "e-9"; };
   using C      = psibase::UsageCounters;
   auto counter = [&](std::string_view name, std::string_view unit, std::string_view help,
                      std::uint64_t C::* member, bool time)
   {
      write_om_descriptor(name, "counter", unit, help, stream);
      for (const auto& item : totals)
         sample(std::string(name) + "_total", item.kind,
                time ? seconds(item.total.*member) : std::to_string(item.total.*member));
   };
   write_om_descriptor("psinode_usage_identities", "gauge", "", "Identities with a usage record",
                       stream);
   for (const auto& item : totals)
      sample("psinode_usage_identities", item.kind, std::to_string(item.records));
   counter("psinode_usage_requests", "", "HTTP requests", &C::requests, false);
   counter("psinode_usage_received_bytes", "bytes", "Bytes received", &C::bytesIn, false);
   counter("psinode_usage_sent_bytes", "bytes", "Bytes sent", &C::bytesOut, false);
   counter("psinode_usage_received_messages", "", "Websocket messages received", &C::messagesIn,
           false);
   counter("psinode_usage_sent_messages", "", "Websocket messages sent", &C::messagesOut, false);
   counter("psinode_usage_request_seconds", "seconds", "Wall clock of handling requests",
           &C::requestNs, true);
   counter("psinode_usage_pushed_transactions", "", "Trial runs started", &C::trxPushed, false);
   counter("psinode_usage_trial_seconds", "seconds", "Wall clock of trial runs", &C::trialNs,
           true);
   counter("psinode_usage_compile_seconds", "seconds", "Compile time started by trial runs",
           &C::compileNs, true);
   counter("psinode_usage_verify_seconds", "seconds", "Wall clock of signature checks",
           &C::verifyNs, true);
}

// Writes the usage counters to the node's storage every interval and once
// more when the node stops.
//
// The writing is done on the chain thread, the thread that owns `ctx`,
// which reads and writes the database already: the storage engine has a
// limited number of session slots and metering must not bring a thread of
// its own to the database (gofractally/psibase#2273). The chain thread also
// produces blocks, so it is given as little as possible: the thread here
// keeps time and prepares the rows (no storage), and the chain thread
// writes them one batch of 128 per task, with whatever else it has to do in
// between. Measured (UsageMeterTests "[.bench]"): a batch is well under a
// millisecond; every record of a full table dirty is about 85 batches.
struct UsageFlusher
{
   UsageFlusher(boost::asio::io_context&             ctx,
                psibase::SharedDatabase              db,
                std::shared_ptr<psibase::UsageMeter> meter)
       : ctx(ctx), db(std::move(db)), meter(std::move(meter))
   {
      if (!this->meter->enabled())
         return;
      auto interval =
          std::chrono::seconds(std::max<std::uint64_t>(this->meter->settings().flushSeconds, 1));
      ticker = std::jthread{[this, interval]
                            {
                               std::unique_lock l{mutex};
                               while (!cond.wait_for(l, interval, [this] { return done; }))
                               {
                                  // One flush at a time: a busy chain thread
                                  // is not given a queue of them.
                                  if (writing.exchange(true))
                                     continue;
                                  if (this->meter->prepareFlush())
                                     boost::asio::post(this->ctx, [this] { writeBatch(); });
                                  else
                                     writing = false;
                               }
                            }};
   }
   // Runs on the thread that ran `ctx`, after it has stopped running it and
   // before `ctx` is destroyed.
   ~UsageFlusher()
   {
      {
         std::lock_guard l{mutex};
         done = true;
      }
      cond.notify_one();
      if (ticker.joinable())
         ticker.join();
      if (!meter->enabled())
         return;
      try
      {
         auto writer = db.createWriter();
         // What was prepared and not written, then what was counted since
         meter->writeFlush(db, *writer);
         meter->flush(db, *writer);
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), warning)
             << "Usage counters not written: " << e.what();
      }
   }
   // On the chain thread
   void writeBatch()
   {
      try
      {
         auto writer = db.createWriter();
         if (meter->writeFlush(db, *writer, psibase::UsageMeter::batchRows).remaining)
         {
            boost::asio::post(ctx, [this] { writeBatch(); });
            return;
         }
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), warning)
             << "Usage counters not written: " << e.what();
      }
      writing = false;
   }
   boost::asio::io_context&             ctx;
   psibase::SharedDatabase              db;
   std::shared_ptr<psibase::UsageMeter> meter;
   std::condition_variable              cond;
   std::mutex                           mutex;
   bool                                 done = false;
   std::atomic<bool>                    writing{false};
   std::jthread                         ticker;
};

std::int64_t read_as_microseconds(std::istream& is, long clk_tck)
{
   std::int64_t value;
   is >> value;
   return value / clk_tck * 1000000 + (value % clk_tck) * 1000000 / clk_tck;
}

ThreadInfo getThreadInfo(const std::filesystem::path& name, long clk_tck)
{
   ThreadInfo result = {};
   {
      std::ifstream in(name / "stat");
      in >> result.id;
      std::string tmp;
      for (int i = 0; i < 10; ++i)
      {
         in >> tmp;
      }
      // (12) majflt
      in >> result.pageFaults;
      in >> tmp;
      // (14) utime
      result.user = read_as_microseconds(in, clk_tck);
      // (15) stime
      result.system = read_as_microseconds(in, clk_tck);
   }
   if (result.id == getpid())
   {
      result.group = "chain";
   }
   else
   {
      std::ifstream in(name / "comm");
      char          buf[17] = {};
      in.read(buf, 16);
      std::string_view thread_name(buf);
      if (thread_name.starts_with("http"))
      {
         result.group = "http";
      }
      else if (thread_name.starts_with("swap"))
      {
         result.group = "database";
      }
   }
   {
      std::ifstream in(name / "io");
      std::string   line;
      auto          split = [](std::string_view line)
      {
         auto pos = line.find(": ");
         if (pos == std::string_view::npos)
         {
            return std::pair{std::string_view{}, std::string_view{}};
         }
         else
         {
            return std::pair{line.substr(0, pos), line.substr(pos + 2)};
         }
      };
      auto parse_int = [](std::string_view s)
      {
         std::int64_t result = 0;
         std::from_chars(s.begin(), s.end(), result);
         return result;
      };
      while (std::getline(in, line))
      {
         auto [key, value] = split(line);
         if (key == "read_bytes")
         {
            result.read = parse_int(value);
         }
         else if (key == "write_bytes")
         {
            result.written = parse_int(value);
         }
      }
   }
   return result;
}

struct MappingInfo
{
   std::uintptr_t begin;
   std::uintptr_t end;
   std::size_t    rss;
   bool           executable;
   bool           anonymous;
   bool           special;
   std::string    pathname;
};

bool parse_map_line(const char* begin, const char* end, MappingInfo& mapping)
{
   auto res = std::from_chars(begin, end, mapping.begin, 16);
   if (res.ec != std::errc())
      return false;
   begin = res.ptr;
   if (begin == end || *begin != '-')
      return false;
   ++begin;
   res = std::from_chars(begin, end, mapping.end, 16);
   if (res.ec != std::errc())
      return false;
   begin = res.ptr;

   auto read_field = [&]
   {
      while (begin != end && *begin == ' ')
      {
         ++begin;
      }
      const char* start = begin;
      while (begin != end && *begin != ' ')
      {
         ++begin;
      }
      return std::string_view{start, begin};
   };
   auto flags         = read_field();
   mapping.executable = flags.find('x') != std::string_view::npos;
   auto offset        = read_field();
   auto dev           = read_field();
   auto inode         = read_field();
   while (begin != end && *begin == ' ')
      ++begin;
   const auto pathname = std::string_view(begin, end);
   mapping.pathname    = pathname;
   mapping.anonymous   = pathname == "";
   mapping.special     = pathname.starts_with('[') && pathname.ends_with(']');
   return true;
}

bool parse_mapping_field(std::string_view line, std::size_t& value)
{
   auto pos = line.find(':');
   if (pos == std::string_view::npos)
      return false;
   pos      = line.find_first_not_of(' ', pos + 1);
   auto res = std::from_chars(line.begin() + pos, line.end(), value);
   if (res.ec != std::errc())
      return false;
   if (std::string_view(res.ptr, line.end()) != " kB")
      return false;
   value *= 1024;
   return true;
}

std::istream& operator>>(std::istream& is, MappingInfo& info)
{
   std::string line;
   if (!std::getline(is, line))
      return is;
   if (!parse_map_line(line.data(), line.data() + line.size(), info))
      throw std::runtime_error("Failed to parse mapping");
   info.rss = 0;
   while (std::getline(is, line))
   {
      if (line.starts_with("VmFlags:"))
         break;
      else if (line.starts_with("Rss:"))
      {
         if (!parse_mapping_field(line, info.rss))
            throw std::runtime_error("Failed to parse Rss");
      }
   }
   return is;
}

enum class RegionGroup
{
   unknown,
   database,
   wasmMemory,
   wasmCode,
};

struct RegionInfo
{
   struct Region
   {
      std::uintptr_t begin;
      std::uintptr_t end;
      RegionGroup    group;
   };
   // Returns the first region that intersects the given range
   RegionGroup get(std::uintptr_t begin, std::uintptr_t end)
   {
      auto pos = std::partition_point(regions.begin(), regions.end(),
                                      [begin](const auto& r) { return r.end <= begin; });
      if (pos != regions.end() && pos->begin < end)
         return pos->group;
      return RegionGroup::unknown;
   }
   void add(std::span<const char> range, RegionGroup group)
   {
      regions.push_back({reinterpret_cast<std::uintptr_t>(range.data()),
                         reinterpret_cast<std::uintptr_t>(range.data() + range.size()), group});
   }
   void prepare()
   {
      std::sort(regions.begin(), regions.end(),
                [](const auto& lhs, const auto& rhs) { return lhs.begin < rhs.begin; });
   }
   std::vector<Region> regions;
};

#ifdef __APPLE__
// The thread the node runs on: the first of the process, which is the one
// that initializes this. (On Linux it is the thread whose id is the
// process's.)
const std::uint64_t chainThreadId = psibase::mach_perf::currentThreadId();
#endif

// `cached` false: for the health sampler, which keeps its own measurement
// for 100 times what it cost and must not wait for the lock a request holds
// while it measures.
std::optional<MemStats> getMemStats(const SharedState& state, bool cached = true)
{
   RegionInfo regions;
   const auto directory = std::filesystem::weakly_canonical(state.databaseDirectory());
   for (auto span : state.codeSpan())
   {
      regions.add(span, RegionGroup::wasmCode);
   }
   for (auto span : state.linearMemorySpan())
   {
      regions.add(span, RegionGroup::wasmMemory);
   }
   regions.prepare();
   MemStats result = {};
#ifdef __APPLE__
   // MachPerf.hpp; the algorithm is described in
   // rust/node/psinode-http/src/perf.rs. The kernel looks at every page of
   // the regions it counts, so a measurement is kept and reused until 100
   // times the time it took has passed: at most 1% of one core.
   namespace mp = psibase::mach_perf;
   using clock  = std::chrono::steady_clock;
   struct Cached
   {
      clock::time_point         at;
      clock::duration           cost;
      std::optional<mp::Memory> value;
   };
   static std::mutex            cacheMutex;
   static std::optional<Cached> cache;
   std::optional<mp::Memory>    memory;
   if (!cached)
   {
      std::vector<mp::Range> ranges;
      for (const auto& r : regions.regions)
         ranges.push_back({r.begin, r.end,
                           r.group == RegionGroup::wasmCode ? mp::Group::wasmCode
                                                             : mp::Group::wasmMemory});
      memory = mp::measureMemory(ranges, directory);
   }
   else
   {
      std::lock_guard lock{cacheMutex};
      if (!cache || clock::now() - cache->at >= cache->cost * 100)
      {
         std::vector<mp::Range> ranges;
         for (const auto& r : regions.regions)
            ranges.push_back({r.begin, r.end,
                              r.group == RegionGroup::wasmCode ? mp::Group::wasmCode
                                                                : mp::Group::wasmMemory});
         const auto start = clock::now();
         auto       value = mp::measureMemory(ranges, directory);
         const auto end   = clock::now();
         cache            = Cached{end, end - start, std::move(value)};
      }
      memory = cache->value;
   }
   if (!memory)
      return std::nullopt;
   result.database = memory->database;
   if (memory->database)
      result.databaseAttribution = "file-backed";
   result.code         = memory->code;
   result.data         = memory->data;
   result.wasmMemory   = memory->wasmMemory;
   result.wasmCode     = memory->wasmCode;
   result.unclassified = memory->unclassified;
#else
   {
      std::ifstream in("/proc/self/smaps");
      if (!in)
         return std::nullopt;
      result.database            = 0;
      result.databaseAttribution = "file-backed";
      MappingInfo info;
      while (in >> info)
      {
         auto group = regions.get(info.begin, info.end);
         if (group == RegionGroup::unknown &&
             psibase::storage::databaseMapping(info.pathname, directory))
            group = RegionGroup::database;
         switch (group)
         {
            case RegionGroup::database:
               if (result.database)
                  *result.database += info.rss;
               break;
            case RegionGroup::wasmCode:
               result.wasmCode += info.rss;
               break;
            case RegionGroup::wasmMemory:
               result.wasmMemory += info.rss;
               break;
            default:
            {
               if (info.executable)
               {
                  result.code += info.rss;
               }
               else if (!info.anonymous && !info.special)
               {
                  result.data += info.rss;
               }
               else
               {
                  result.unclassified += info.rss;
               }
               break;
            }
         }
      }
   }
#endif
   return result;
}

Perf get_perf(const SharedState& state)
{
   Perf result;
   result.timestamp = std::chrono::duration_cast<std::chrono::microseconds>(
                          std::chrono::steady_clock::now().time_since_epoch())
                          .count();
   result.memory    = getMemStats(state);
   result.queryWaits = psibase::http::queryWaits();
   if (auto hub = const_cast<SharedState&>(state).uiEvents())
   {
      const auto& c    = hub->counters;
      auto        read = [](const std::atomic<std::uint64_t>& v)
      { return v.load(std::memory_order_relaxed); };
      result.events = EventStats{
          .written             = read(c.written),
          .skipped             = read(c.skipped),
          .published           = read(c.published),
          .dispatchWaits       = read(c.lagWaits),
          .dispatchWaitMicros  = read(c.lagWaitMicros),
          .dispatchLate        = read(c.lagExceeded),
          .dispatchLapped      = read(c.lapped),
          .subscribers         = hub->subscribers(),
          .answerOnly          = psibase::eventLimits().answerOnly.load(),
          .socketsShed         = read(c.shed),
          .socketsRefused      = read(c.refused),
          .indexedBlocks       = read(c.indexedBlocks),
          .indexLagWaits       = read(c.indexLagWaits),
          .indexLagWaitMicros  = read(c.indexLagWaitMicros),
          .indexLate           = read(c.indexLagExceeded),
          .indexRoomWaits      = read(c.indexRoomWaits),
          .indexRoomWaitMicros = read(c.indexRoomWaitMicros),
          .indexEndWaitMicros  = read(c.indexEndWaitMicros),
      };
   }
#ifdef __APPLE__
   if (auto threads = psibase::mach_perf::threads())
   {
      result.tasks.emplace();
      for (const auto& thread : *threads)
      {
         // The id is the system's thread id, as debuggers show it, reduced
         // to the 31 bits a pid_t holds. macOS counts major faults and
         // bytes read and written for the process, not per thread: they
         // stay 0 (there is no value for "unknown").
         ThreadInfo info = {};
         info.id         = static_cast<pid_t>(thread.id & 0x7fffffff);
         info.group = psibase::mach_perf::threadGroup(thread.id == chainThreadId, thread.name);
         info.user  = thread.user;
         info.system = thread.system;
         result.tasks->push_back(std::move(info));
      }
   }
#else
   long                                clk_tck = ::sysconf(_SC_CLK_TCK);
   std::error_code                     error;
   std::filesystem::directory_iterator tasks("/proc/self/task", error);
   if (!error)
   {
      result.tasks.emplace();
      for (const auto& entry : tasks)
         result.tasks->push_back(getThreadInfo(entry, clk_tck));
   }
#endif
   return result;
}

inline constexpr std::size_t ceil_log2(std::size_t v)
{
   std::size_t result = 0;
   while ((std::size_t(1) << result) < v)
   {
      ++result;
   }
   return result;
}

struct DbConfig
{
   static psibase::storage::durability parseSync(const std::string& sync)
   {
      if (sync == "none")
         return psibase::storage::durability::none;
      if (sync == "flush")
         return psibase::storage::durability::flush;
      if (sync == "full")
         return psibase::storage::durability::full;
      throw std::runtime_error("Unsupported database-sync; expected none, flush, or full");
   }
   DbConfig(const std::string& policy, const std::string& syncName)
       : sync(parseSync(syncName)), syncName(syncName)
   {
      if (policy != "disabled")
         throw std::runtime_error(
             "Unsupported database-cache-policy; this candidate supports only disabled");
   }
   // Compatibility sizing arguments for the tester-era SharedDatabase API.
   // They do not reserve RAM or configure independent psitri storage tiers.
   uint64_t hot_bytes  = 32 * 1024 * 1024;
   uint64_t warm_bytes = 32 * 1024 * 1024;
   uint64_t cool_bytes = 32 * 1024 * 1024;
   uint64_t cold_bytes = 32 * 1024 * 1024;
   psibase::storage::durability sync;
   std::string                  syncName;
   // The bounds of the store (gofractally/psibase#2322). 0: no limit.
   uint64_t max_bytes      = 0;
   uint64_t min_free_bytes = uint64_t{1} << 30;
};

// Leaves the run loop when the store is full. Not a std::exception, like
// consensus_failure: nothing between the handler that throws it and main
// may take it for a request that failed.
struct storage_full_stop
{
};

// Leaves the run loop when the merge thread has ended by itself
// (doc/consensus/state-deltas.md, section 12): a node does not run
// without it. Not a std::exception, as storage_full_stop is not.
struct merge_thread_stop
{
};

struct TLSConfig
{
   std::string              certificate;
   std::string              key;
   std::vector<std::string> trustfiles;
};
PSIO_REFLECT(TLSConfig, certificate, key, trustfiles)

// The value of a service-defined option: a string, or a list of strings for
// an option that was given more than once. Its JSON is the bare string or
// the bare array (an untagged variant).
using ExtraConfigField = std::variant<std::string, std::vector<std::string>>;
namespace psio
{
   constexpr bool psio_is_untagged(const ::ExtraConfigField*)
   {
      return true;
   }
}  // namespace psio

using ExtraConfigFields = std::map<std::string, ExtraConfigField>;

ExtraConfigFields extraConfig(const std::vector<boost::program_options::option>& opts)
{
   ExtraConfigFields result;
   for (const auto& option : opts)
   {
      if (!option.unregistered || option.value.empty())
         continue;
      std::string_view prefix{"service."};
      std::string_view key{option.string_key};
      if (key.starts_with(prefix))
         key.remove_prefix(prefix.size());
      auto [pos, inserted] = result.try_emplace(std::string(key), option.value);
      if (!inserted)
      {
         auto& value = std::get<std::vector<std::string>>(pos->second);
         value.insert(value.end(), option.value.begin(), option.value.end());
      }
   }
   return result;
}

struct PsinodeServiceConfig
{
   // The command line arguments that psinode did not recognize. A
   // configuration written through x-admin does not carry them.
   std::optional<std::vector<std::string>> argv;
   ExtraConfigFields                       config;
   PSIO_REFLECT(PsinodeServiceConfig, argv, config)
};

// `--insecure-test-mode`: why a node with these names and listeners does
// not take it (psibase/testMode.hpp). `argv` and `config` are x-admin's
// options: its `host` is the node's name.
std::optional<std::string> testModeRefusal(const std::vector<std::string>* argv,
                                           const ExtraConfigFields&        config,
                                           const std::vector<listen_spec>& listen)
{
   std::vector<std::string> configHosts;
   if (auto pos = config.find("host"); pos != config.end())
   {
      if (auto* one = std::get_if<std::string>(&pos->second))
         configHosts.push_back(*one);
      else
         configHosts = std::get<std::vector<std::string>>(pos->second);
   }
   return psibase::http::testModeRefusal(psibase::http::testModeHostNames(argv, &configHosts),
                                         listen);
}

struct PsinodeConfig
{
   AccountNumber            producer;
   std::vector<std::string> pkcs11_modules;
   std::vector<listen_spec> listen;
   TLSConfig                tls;
   Timeout                  http_timeout;
   std::uint64_t            service_threads;
   psibase::loggers::Config loggers;

   // Whether a line of the config file (`section.key`) is the document's
   // to write: an option of the host configuration, a logger, or a service
   // option that the document has (under either spelling: `key` or
   // `[service] key`). Every other line is kept as it is when the file is
   // rewritten.
   template <typename ServiceOptions>
   static bool isDocumentKey(std::string_view key, const ServiceOptions& service)
   {
      constexpr std::string_view opts[] = {"producer",     "pkcs11-module",
                                           "listen",
#ifdef PSIBASE_ENABLE_SSL
                                           "tls-key",      "tls-cert", "tls-trustfile",
#endif
                                           "http-timeout", "service-threads"};
      if (std::ranges::find(opts, key) != std::end(opts) || key.starts_with("logger."))
         return true;
      if (key.starts_with("service."))
         key.remove_prefix(8);
      return service.find(std::string(key)) != service.end();
   }

   static bool isNative(std::string_view name)
   {
      constexpr std::string_view opts[] = {
          "producer", "pkcs11-modules",        "listen",       "tls-key",
          "tls-cert", "tls-trustfile",         "http-timeout", "service-threads",
          "key",      "database-cache-policy", "mount",        "passphrase-file",
          "database-sync", "database-max-size",  "database-min-free-space",
          "consensus-record-wait-min", "consensus-record-wait-max",
          "confirm-retention",
          "health-span", "health-recorder"};
      return std::ranges::find(opts, name) != std::end(opts) || name.starts_with("logger.") ||
             name.starts_with("service.");
   }
};
// The JSON of a PsinodeConfig: the "host" member of the configuration
// document in HostConfigRow::config.
struct PsinodeConfigJson
{
   AccountNumber                            producer;
   std::vector<std::string>                 pkcs11_modules;
   std::vector<http::any_listen_spec>       listen;
   TLSConfig                                tls;
   std::optional<std::chrono::microseconds> http_timeout;
   std::uint64_t                            service_threads;
   psio::json_value                         loggers;
};
PSIO_REFLECT(PsinodeConfigJson,
             producer,
             pkcs11_modules,
             listen,
#ifdef PSIBASE_ENABLE_SSL
             tls,
#endif
             http_timeout,
             service_threads,
             loggers);

PsinodeConfigJson toJson(const PsinodeConfig& config)
{
   PsinodeConfigJson result{
       .producer        = config.producer,
       .pkcs11_modules  = config.pkcs11_modules,
       .tls             = config.tls,
       .http_timeout    = toJson(config.http_timeout),
       .service_threads = config.service_threads,
       .loggers         = config.loggers.toJson(),
   };
   for (const auto& l : config.listen)
      result.listen.push_back(http::to_any_listen_spec(l));
   return result;
}

// Throws std::runtime_error for a listen entry or a logger configuration
// that is not valid.
PsinodeConfig fromJson(PsinodeConfigJson&& config)
{
   PsinodeConfig result{
       .producer        = config.producer,
       .pkcs11_modules  = std::move(config.pkcs11_modules),
       .tls             = std::move(config.tls),
       .http_timeout    = timeoutFromJson(config.http_timeout),
       .service_threads = config.service_threads,
       .loggers         = psibase::loggers::Config::fromJson(config.loggers),
   };
   for (const auto& l : config.listen)
      result.listen.push_back(http::from_any_listen_spec(l));
   return result;
}

void to_config(const PsinodeConfig& config, ConfigFile& file)
{
   if (config.producer != AccountNumber())
   {
      file.set("", "producer", config.producer.str(), "The name to use for block production");
   }
   if (!config.pkcs11_modules.empty())
   {
      file.set(
          "", "pkcs11-module", config.pkcs11_modules,
          [](std::string_view text) { return std::string(text); }, "PKCS #11 modules to load");
   }
   if (!config.listen.empty())
   {
      std::vector<std::string> listen;
      for (const auto& l : config.listen)
      {
         listen.push_back(to_string(l));
      }
      file.set(
          "", "listen", listen, [](std::string_view text) { return std::string(text); },
          "TCP or local socket endpoint on which the server accepts connections");
   }
#ifdef PSIBASE_ENABLE_SSL
   if (!config.tls.certificate.empty())
   {
      file.set("", "tls-cert", config.tls.certificate,
               "A file containing the server's certificate chain");
   }
   if (!config.tls.key.empty())
   {
      file.set("", "tls-key", config.tls.key,
               "A file containing the key corresponding to tls-cert");
   }
   if (!config.tls.trustfiles.empty())
   {
      file.set(
          "", "tls-trustfile", config.tls.trustfiles, [](std::string_view text)
          { return std::string(text); }, "A file containing trusted certificate authorities");
   }
#endif
   if (config.http_timeout != Timeout::none())
   {
      file.set("", "http-timeout", to_string(config.http_timeout),
               "The maximum time for HTTP clients to send or receive a message");
   }
   file.set("", "service-threads", std::to_string(config.service_threads),
            "The number of threads that run async actions posted by services");

   // TODO: Not implemented yet.  Sign needs some thought,
   // because it's probably a bad idea to reveal the
   // private keys.
   file.keep("", "key");
   file.keep("", "database-cache-policy");
   file.keep("", "database-sync");
   file.keep("", "database-max-size");
   file.keep("", "database-min-free-space");
   file.keep("", "mount");
   file.keep("", "passphrase-file");
   // (read when the node starts, not part of the host configuration that
   // x-admin shows and edits: a line in the file stays as it is)
   file.keep("", "consensus-record-wait-min");
   file.keep("", "consensus-record-wait-max");
   file.keep("", "confirm-retention");
   // (the same; `health-recorder` is also the node's to write, when the
   // recorder is turned on or off through its route)
   file.keep("", "health-span");
   file.keep("", "health-recorder");
   //
   to_config(config.loggers, file);
}

struct PsinodeCombinedConfig
{
   PsinodeConfig        host;
   PsinodeServiceConfig service;
};

// The configuration document in HostConfigRow::config:
// {"host": PsinodeConfigJson, "service": PsinodeServiceConfig}
struct PsinodeCombinedConfigJson
{
   PsinodeConfigJson    host;
   PsinodeServiceConfig service;
   PSIO_REFLECT(PsinodeCombinedConfigJson, host, service)
};

// Reads the configuration document. Throws std::runtime_error with the
// reason when `text` is not one.
PsinodeCombinedConfig parseCombinedConfig(std::string_view text)
{
   PsinodeCombinedConfigJson json;
   if (auto status = psio::decode_json_checked(
           psio::ijson{}, std::span<const char>{text.data(), text.size()}, json);
       !status.ok())
      throw std::runtime_error("host config: " + std::string(status.error().what));
   return {.host = fromJson(std::move(json.host)), .service = std::move(json.service)};
}

void to_config(const PsinodeCombinedConfig& config, ConfigFile& file)
{
   to_config(config.host, file);
   for (const auto& [key, value] : config.service.config)
   {
      // In `[service]` if its name is one of the node's own, or if that
      // is where the file has it (and only there): a line is edited where
      // it stands, not written a second time at the top level.
      std::string_view section =
          PsinodeConfig::isNative(key) || (file.has("service", key) && !file.has("", key))
              ? "service"
              : "";
      if (auto* s = std::get_if<std::string>(&value))
         file.set(section, key, *s, "Service defined option");
      else if (auto* v = std::get_if<std::vector<std::string>>(&value))
         file.set(
             section, key, *v, [](std::string_view text) { return std::string(text); },
             "Service defined option");
   }
   // A rewrite keeps every line it read and does not own
   // (gofractally/psibase#2389): only a key of the document that the
   // document no longer has is commented out. Before this every option
   // that was not listed above (usage-*, ui-events, transaction-traces,
   // proof-timeout-ms, max-websockets, ..., and any key the node does not
   // know) was commented out by the first change made through x-admin.
   file.keepIf([&config](std::string_view key)
               { return !PsinodeConfig::isDocumentKey(key, config.service.config); });
}

HostConfigRow toHostConfig(const PsinodeConfig& config, const PsinodeServiceConfig& extra)
{
   HostConfigRow result{
       .hostVersion = "psinode-" PSIBASE_VERSION_STRING,
   };
   result.config = psio::to_ijson(PsinodeCombinedConfigJson{toJson(config), extra});
   return result;
}

// The node's own host names for the HTTP layer (http_config::hosts), from
// the service part of the configuration. psinode has no --host of its own:
// see psibase::http::nodeHostNamesOf, which repeats x-admin's reading
// (packages/local/XAdmin/src/XAdmin.cpp, XAdmin::startSession).
void setNodeHostNames(psibase::http::http_config& http_config, const PsinodeServiceConfig& service)
{
   const std::vector<std::string>* configHosts = nullptr;
   if (auto pos = service.config.find("host"); pos != service.config.end())
      configHosts = std::get_if<std::vector<std::string>>(&pos->second);
   auto hosts =
       psibase::http::nodeHostNamesOf(service.argv ? &*service.argv : nullptr, configHosts);
   std::lock_guard l{http_config.hosts_mutex};
   http_config.hosts = std::move(hosts);
}

// Asio's timers are not usable for shutdown because they keep the io_context alive
struct ShutdownTimer
{
   void setDeadline(boost::asio::io_context& ctx, const std::optional<std::int64_t>& newDeadline)
   {
      {
         std::lock_guard l{mutex};
         if (newDeadline)
         {
            auto tp = std::chrono::steady_clock::time_point(MicroSeconds{*newDeadline});
            if (!deadline || tp < *deadline)
               cond.notify_one();
            deadline = tp;
         }
         else
         {
            deadline.reset();
         }
      }
      if (!worker.joinable())
      {
         worker = std::jthread{
             [this, &ctx]
             {
                while (!done && (!deadline || std::chrono::steady_clock::now() < *deadline))
                {
                   std::unique_lock l{mutex};
                   if (deadline)
                      cond.wait_until(l, *deadline);
                   else
                      cond.wait(l);
                }
                ctx.stop();
             }};
      }
   }
   ~ShutdownTimer()
   {
      std::lock_guard l{mutex};
      done = true;
      cond.notify_one();
   }
   std::condition_variable                              cond;
   std::mutex                                           mutex;
   bool                                                 done = false;
   std::optional<std::chrono::steady_clock::time_point> deadline;
   std::jthread                                         worker;
};

// SIGINT and SIGTERM, for as long as this lives: each one is given to
// `stop`, on a thread of this object's own. Without it either signal ends
// the process at once, by the signal, with nothing closed.
struct SignalWatcher
{
   explicit SignalWatcher(std::function<void(int)> stop)
       : signals(context, SIGINT, SIGTERM), stop(std::move(stop))
   {
      wait();
      thread = std::jthread{[this] { context.run(); }};
   }
   ~SignalWatcher()
   {
      // (the wait is the only thing the context has: stopped, its thread
      // ends, and the signals have their default action again when the
      // set is destroyed)
      context.stop();
   }
   void wait()
   {
      signals.async_wait(
          [this](const boost::system::error_code& ec, int signal)
          {
             if (ec)
                return;
             stop(signal);
             wait();
          });
   }
   boost::asio::io_context  context;
   boost::asio::signal_set  signals;
   std::function<void(int)> stop;
   std::jthread             thread;
};

void run(const std::string&                        db_path,
         const std::string&                        db_template,
         const DbConfig&                           db_conf,
         AccountNumber                             producer,
         std::shared_ptr<CompoundProver>           prover,
         std::string_view                          passphrase,
         std::vector<std::string>&                 pkcs11_modules,
         std::vector<listen_spec>                  listen,
         std::vector<MountArg>&                    mountpoints,
         Timeout&                                  http_timeout,
         std::size_t&                              service_threads,
         std::uint64_t                             proof_timeout_ms,
         std::vector<std::string>                  root_ca,
         std::string                               tls_cert,
         std::string                               tls_key,
         const PsinodeServiceConfig&               extra_options,
         const psibase::UsageSettings&             usage_settings,
         bool                                      ui_events,
         bool                                      transaction_traces,
         bool                                      skip_consensus_record_wait,
         bool                                      insecure_test_mode,
         std::shared_ptr<psibase::SharedTestVault> test_vault,
         std::chrono::seconds                      consensus_record_wait_min,
         std::chrono::seconds                      consensus_record_wait_max,
         std::chrono::seconds                      confirm_retention,
         std::uint32_t                             health_span,
         bool&                                     health_recorder,
         const psibase::http::DeltaSync&           delta_sync,
         RestartInfo&                              runResult)
{
   ExecutionContext::registerHostFunctions();

   // A store that is locked is waited for, for a bounded time; one that
   // another process really holds is still refused by the open below.
   if (!waitStoreUnlocked(std::filesystem::path{db_path} / "state", std::chrono::seconds(2)))
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), warning)
          << "The database is still locked after 2 s; another process may be using it";
   }

   // A database that holds a join by deltas that did not finish is not
   // one a node starts on: the open refuses it (state_delta::joinMark),
   // unless the node is started to join, and then the join continues it
   // before anything else of the node uses the database.
   const psibase::storage::database_config storeConfig{
       db_conf.hot_bytes,  db_conf.warm_bytes, db_conf.cool_bytes,    db_conf.cold_bytes,
       db_conf.sync,       db_conf.max_bytes,  db_conf.min_free_bytes};
   // A database that was not written by a node of this version is refused
   // by its status row, the first row a node reads, and before the node
   // writes anything to it: the row is read through a read-only opening of
   // the store, which changes no file of it.
   //
   // Three directories cannot be opened that way, and the same check comes
   // after the opening below instead (which is always made: it is one read):
   // one that holds no database yet, one that was not closed cleanly (the
   // storage engine recovers it when it is opened to write, and nothing can
   // be read through it before), and one that holds a join by deltas that
   // did not finish. What has been written to those by then is the storage
   // engine's opening of the store, and nothing of the node's.
   {
      std::optional<SharedDatabase> unwritten;
      try
      {
         unwritten.emplace(db_path, storeConfig, psibase::storage::open_mode::read_only);
      }
      catch (std::exception&)
      {
      }
      if (unwritten)
         psibase::checkStatusAtOpen(*unwritten);
   }
   // TODO: configurable WasmCache size
   SharedDatabase database =
       delta_sync.from ? SharedDatabase{db_path, storeConfig, psibase::storage::open_mode::resize,
                                        SharedDatabase::ToJoin{}}
                       : SharedDatabase{db_path, storeConfig, psibase::storage::open_mode::resize};
   psibase::checkStatusAtOpen(database);
   // A node that joins by state deltas itself (--delta-sync-from, with
   // --trusted-genesis or --trusted-head; psibase/deltaJoin.hpp): its
   // database is brought to the block before the trusted one (the
   // revealing block of the attested set) before anything else of the node
   // uses it, and the node then starts on it as on any other. No service
   // runs. A failure is the node's: it does not start, and says why.
   psibase::http::deltaJoin(database, delta_sync);
   // Compiled modules are kept under a root of the node's database that is
   // no part of the chain (PsizamPolicy.hpp).
   auto      moduleArtifacts = psibase::nodeNativeAotCache(database.cacheRoot());
   WasmCache wasmCache{128, moduleArtifacts};
   // What this run compiled and what it found compiled. Declared before the
   // node's state, so it is reported after everything that executes has gone.
   auto reportModules = psibase::finally{
       [wasmCache]
       {
          auto stats = wasmCache.stats();
          PSIBASE_LOG(psibase::loggers::generic::get(), info)
              << "Service modules: " << stats.compiled << " compiled, " << stats.loaded
              << " loaded from the cache, " << stats.discarded << " cache entries discarded, "
              << stats.compilesAbandoned << " compiles abandoned, " << stats.compilesNotRetried
              << " speculative runs not compiled for";
       }};
   auto sharedState = std::make_shared<psibase::SharedState>(std::move(database), wasmCache);
   sharedState->setTrace(transaction_traces);
   // A test node's vault: null unless the node was started with
   // --insecure-test-mode and main() did not refuse it
   sharedState->setTestVault(test_vault);
   auto system      = sharedState->getSystemContext();
   // The index requests of a block are run at the block's join
   // (BlockContext::writeRevision), on the chain's thread: what the Rust
   // node does with PSINODE_INDEX_THREADS=inline, which it holds to the
   // same blocks as index threads of their own (its INDEX-THREADS.md).
   // The services that run under gas have a module cache of their own, a
   // metered one, made when a block first has a request for them; the
   // services that cannot fail run the modules every other execution
   // runs. PSINODE_INDEX_THREADS=off, as there: index requests are
   // numbered and none is run, which is a node for a chain that makes
   // none.
   if (const char* how = std::getenv("PSINODE_INDEX_THREADS");
       how && std::string_view{how} == "off")
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Index requests: off";
   }
   else
   {
      system->indexPartition = std::make_shared<psibase::IndexPartition>(
          [sharedState, wasmCache, moduleArtifacts](bool metered)
          {
             return sharedState->makeIndexContext(
                 metered ? WasmCache::metered(128, moduleArtifacts) : wasmCache);
          });
   }
   // History events are stored and indexed by a thread of their own, one
   // transaction behind the chain's (gofractally/psibase#2311).
   system->eventIndexer = std::make_shared<psibase::EventIndexer>(
       [sharedState] { return sharedState->getSystemContext(); });
   // It reads them out of the node's event ring, which is therefore
   // there whether or not the node serves sockets
   if (auto hub = sharedState->uiEvents())
   {
      hub->lagBudgetMs = psibase::eventLimits().lagBudgetMs.load();
      hub->start();
   }
   auto proofSystem = sharedState->getSystemContext();

   // Usage metering: continue from the stored counters and tell the
   // reporting service how the meter is configured.
   auto usageMeter = sharedState->usage();
   usageMeter->configure(usage_settings);
   {
      auto writer = system->sharedDatabase.createWriter();
      usageMeter->load(system->sharedDatabase, *writer);
      usageMeter->publishSettings(system->sharedDatabase, *writer);
   }

   {
      auto usage = system->sharedDatabase.storageUsage();
      PSIBASE_LOG(psibase::loggers::generic::get(), info)
          << "Storage size " << (usage.size_bytes >> 20) << " MiB, may grow to "
          << (usage.limit_bytes >> 20) << " MiB ("
          << (usage.disk_bound ? "the disk's free space less database-min-free-space"
                               : "database-max-size")
          << ")";
      if (!usage.blocks_reserved)
         PSIBASE_LOG(psibase::loggers::generic::get(), warning)
             << "This filesystem does not reserve blocks for the database: a full disk can "
                "end the node abruptly instead of stopping it";
      // The system refused the address space the store asked for and what
      // it gave is less than database-max-size: said once, and the node
      // starts (gofractally/psibase#2400).
      if (auto capped = psibase::storage::capped_store_warning(
              system->sharedDatabase.storageAddressSpace()))
         PSIBASE_LOG(psibase::loggers::generic::get(), warning) << *capped;
   }
   PSIBASE_LOG(psibase::loggers::generic::get(), info)
       << "Storage engine=psitri.big sync=" << db_conf.syncName
       << " read-cache=false pinned-cache-MiB=0 "
          "cache-policy=disabled (performance qualification pending)";

   Secrets secrets{std::filesystem::path(db_path) / "secrets", passphrase};

   const auto storagePressure = system->sharedDatabase.isSlow();
   if (!storagePressure)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), info)
          << "Storage pressure diagnostics are unavailable for the generic psitri engine";
   }
   else if (*storagePressure)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), warning)
          << "unable to lock memory for " << db_path
          << ". Try upgrading your shell's limits using \"sudo prlimit --memlock=-1 --pid "
             "$$\". "
             "If that doesn't work, try running psinode with \"sudo\".";
   }

   {
      for (const auto& [hostpath, mountpath] : mountpoints)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), info)
             << "Mounting " << hostpath << " at " << mountpath;
         system->mountpoints->mount(hostpath, mountpath);
      }
   }

   // If the server's config file doesn't exist yet, create it
   {
      auto config_path = std::filesystem::path(db_path) / "config";
      if (!std::filesystem::exists(config_path))
      {
         auto template_path = config_template_path();
         if (std::filesystem::is_regular_file(template_path))
         {
            std::filesystem::copy_file(template_path, config_path);
         }
      }
   }

   {
      auto writer = system->sharedDatabase.createWriter();
      system->sockets->set(*writer, SocketRow::log, makeLogSocket());

      Database           db{system->sharedDatabase, system->sharedDatabase.emptyRevision()};
      SocketAutoCloseSet autoClose;
      auto               session = db.startWrite(std::move(writer));
      db.checkoutSubjective();
      load_environment(db);
      HostConfigRow hostConfig = toHostConfig(
          PsinodeConfig{
              .producer       = producer,
              .pkcs11_modules = pkcs11_modules,
              .listen         = listen,
#ifdef PSIBASE_ENABLE_SSL
              .tls =
                  {
                      .certificate = tls_cert,
                      .key         = tls_key,
                      .trustfiles  = root_ca,
                  },
#endif
              .http_timeout    = http_timeout,
              .service_threads = service_threads,
              .loggers         = loggers::Config::get(),
          },
          extra_options);
      db.kvPut(hostConfig.db, hostConfig.key(), hostConfig);
      if (!db.commitSubjective(*system->sockets, autoClose))
      {
         throw std::runtime_error("Failed to initialize database");
      }
   }
   // If this is a new database, initialize subjective services
   initialize_database(*system, db_template);

   // Manages the session and and unlinks all keys from prover on destruction
   struct PKCS11SessionManager
   {
      PKCS11SessionManager(const std::shared_ptr<pkcs11::pkcs11_library>& lib,
                           pkcs11::slot_id_t                              slot)
          : session(std::make_shared<pkcs11::session>(lib, slot)),
            sessionProver(std::make_shared<CompoundProver>())
      {
      }
      ~PKCS11SessionManager() { unlink(); }
      void unlink()
      {
         if (baseProver)
         {
            baseProver->remove(sessionProver);
            baseProver.reset();
         }
      }
      void clear()
      {
         sessionProver->provers.clear();
         unlink();
      }
      pkcs11::session*                 operator->() const { return session.get(); }
      std::shared_ptr<pkcs11::session> session;
      std::shared_ptr<CompoundProver>  baseProver;
      std::shared_ptr<CompoundProver>  sessionProver;
   };
   auto loadSessionKeys = [&prover](PKCS11SessionManager& session)
   {
      loadPKCS11Keys(session.session, *session.sessionProver);
      session.unlink();
      prover->add(session.sessionProver);
      session.baseProver = prover;
   };

   using PKCS11LibInfo = std::pair<std::shared_ptr<pkcs11::pkcs11_library>,
                                   std::map<pkcs11::slot_id_t, PKCS11SessionManager>>;

   std::map<std::string, PKCS11LibInfo> pkcs11Libs;
   auto setPKCS11Libs = [&pkcs11Libs](const std::vector<std::string>& new_modules)
   {
      std::map<std::string, PKCS11LibInfo> newLibs;
      std::vector<std::string>             added;
      for (const std::string& path : new_modules)
      {
         if (auto node = pkcs11Libs.extract(path))
         {
            newLibs.insert(std::move(node));
         }
         else
         {
            added.push_back(path);
         }
      }
      // Unload modules first to avoid issues if the old configuration and the
      // new configuration include the same module under different names. Loading
      // the same module more than once is a Bad Idea (TM). Note that deduplicating
      // on the handle before calling C_Initialize is not sufficient, because
      // some modules (p11-kit-proxy) can load others.
      for (auto& [path, module] : pkcs11Libs)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), info)
             << "Unloading PKCS #11 module: " << path;
         module.second.clear();
         module.first.reset();
      }
      pkcs11Libs = std::move(newLibs);
      for (const std::string& path : added)
      {
         PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Loading PKCS #11 module: " << path;
         try
         {
            pkcs11Libs.insert({path, {std::make_shared<pkcs11::pkcs11_library>(path.c_str()), {}}});
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(psibase::loggers::generic::get(), warning) << e.what();
         }
      }
   };
   setPKCS11Libs(pkcs11_modules);

   auto getPKCS11Slot = [&pkcs11Libs](std::string_view uri)
   {
      pkcs11::URI                              token(uri);
      std::optional<pkcs11::slot_id_t>         found;
      std::shared_ptr<pkcs11::pkcs11_library>* foundLib      = nullptr;
      PKCS11LibInfo::second_type*              foundSessions = nullptr;
      for (auto& [k, v] : pkcs11Libs)
      {
         auto& [lib, sessions] = v;
         if (token.matches(lib->GetInfo()))
         {
            for (auto slot : lib->GetSlotList(true))
            {
               if (token.matches(slot, lib->GetSlotInfo(slot)) &&
                   token.matches(lib->GetTokenInfo(slot)))
               {
                  check(!found, "Multiple tokens match URI");
                  found         = slot;
                  foundLib      = &lib;
                  foundSessions = &sessions;
               }
            }
         }
      }
      check(!!found, "No token matches URI");
      return std::tuple{*foundLib, *found, foundSessions};
   };

   // Unlock cryptographic devices that we have known keys for
   for (auto& [k, v] : pkcs11Libs)
   {
      auto& [lib, sessions] = v;
      for (auto slot : lib->GetSlotList(true))
      {
         auto key = pkcs11TokenKey(lib->GetTokenInfo(slot));
         if (auto row = secrets.get(key))
         {
            psibase::check(psio::validate_pssz<UnlockKeyringRow>(*row).ok(),
                           "UnlockKeyringRow has invalid format");
            auto pin = psio::pssz_view<UnlockKeyringRow>(*row).pin();

            auto pos = sessions.try_emplace(slot, lib, slot).first;
            pos->second->Login(std::string_view{pin.data(), pin.size()});
            loadSessionKeys(pos->second);
         }
      }
   }

   // http_config must live until server shutdown which happens when chainContext
   // is destroyed.
   auto http_config = std::make_shared<http::http_config>();

   RunQueue                runQueue{sharedState, std::chrono::milliseconds(proof_timeout_ms)};
   boost::asio::io_context chainContext;

   // A write the store has no room for (gofractally/psibase#2322). The write
   // is refused and whoever made it sees a failed transaction, block or
   // request; none of them can make room, so the node stops: the run loop is
   // left from a handler of its own, everything is destroyed in order and the
   // store is closed. It opens again as it is, and goes on once the limit is
   // raised or the disk has room.
   auto storageFullSeen = std::make_shared<std::atomic<bool>>(false);
   system->sharedDatabase.onStorageFull(
       [&chainContext, storageFullSeen](const psibase::storage::full_info& info)
       {
          if (storageFullSeen->exchange(true))
             return;
          if (info.disk_bound)
             PSIBASE_LOG(psibase::loggers::generic::get(), critical)
                 << "The database cannot grow: the disk has " << (info.disk_free_bytes >> 20)
                 << " MiB free and database-min-free-space keeps "
                 << (info.min_free_bytes >> 20) << " MiB of it (database size "
                 << (info.size_bytes >> 20) << " MiB). Stopping.";
          else
             PSIBASE_LOG(psibase::loggers::generic::get(), critical)
                 << "The database has reached database-max-size: " << (info.size_bytes >> 20)
                 << " MiB of " << (info.limit_bytes >> 20) << " MiB. Stopping.";
          boost::asio::post(chainContext, [] { throw storage_full_stop{}; });
       });
   // Whatever still writes while the node is taken down must not post to a
   // context that is gone.
   auto clearStorageFull = psibase::finally{[&system] { system->sharedDatabase.onStorageFull({}); }};

   // Usage metering: write the counters as the node runs, on this thread.
   // Declared after chainContext so that it stops, and writes once more,
   // before chainContext goes.
   UsageFlusher usageFlusher{chainContext, system->sharedDatabase, usageMeter};

   auto shutdown_sockets = psibase::finally{[&system] { system->sockets->shutdown(); }};

   auto server_work = boost::asio::make_work_guard(chainContext);

#ifdef PSIBASE_ENABLE_SSL
   http_config->tls_context =
       std::make_shared<boost::asio::ssl::context>(boost::asio::ssl::context::tlsv13);
   boost::asio::ssl::context& sslContext(*http_config->tls_context);
   if (root_ca.empty())
   {
      sslContext.set_default_verify_paths();
   }
   else
   {
      for (const auto& ca : root_ca)
      {
         sslContext.load_verify_file(ca);
      }
   }
   if (!tls_cert.empty())
   {
      sslContext.use_certificate_chain_file(tls_cert);
      sslContext.use_private_key_file(tls_key, boost::asio::ssl::context::pem);
   }
#endif

   using node_type = psinode;
   node_type node(chainContext, system.get(), prover);
   // A transaction the producer deferred because its code was being
   // compiled is offered again as soon as the compiles have finished.
   // Cleared before the node goes: compile threads outlive it.
   wasmCache.onCompilesFinished(
       [&chainContext, &node]
       { boost::asio::post(chainContext, [&node] { node.retry_deferred_transactions(); }); });
   auto clearCompilesFinished = psibase::finally{[&wasmCache] { wasmCache.onCompilesFinished({}); }};
   // The node makes each block's state delta, names it in the next header
   // and refuses a block whose header names another
   // (doc/consensus/state-deltas.md)
   node.chain().stateDeltas = true;
   // The merge thread (doc/consensus/state-deltas.md, section 12): it
   // merges block deltas as their blocks become irreversible and writes
   // the delta set of each checkpoint. Nothing of the node waits for it.
   // What it finished last is read by the node after each block: a
   // producer commits to it (doc/consensus/delta-set-attestation.md).
   // PROVISIONAL: the three parameters are the node's (the design has
   // them in chain state), and the rate's default is not approved.
   // PSINODE_STATE_DELTA_MERGE=F,L,R gives others (tests: small ranges).
   // A node started with other parameters than its merged deltas were
   // made with does not start.
   psibase::state_delta::Parameters mergeParameters;
   if (const char* text = std::getenv("PSINODE_STATE_DELTA_MERGE"))
      mergeParameters = psibase::state_delta::parametersOf(text);
   // PROVISIONAL: the slowest supported rate, bits a second, is the
   // node's until the chain has the parameter. A file an attested set has
   // replaced is kept for the size of that set at this rate, so that a
   // joiner that began to fetch it can finish
   // (doc/consensus/delta-set-attestation.md, section 11). 0: no wait.
   std::uint64_t slowestRate = psibase::state_delta::prune::defaultRate;
   if (const char* text = std::getenv("PSINODE_STATE_DELTA_SLOWEST_RATE"))
   {
      std::string_view word{text};
      while (!word.empty() && (word.front() == ' ' || word.front() == '\t'))
         word.remove_prefix(1);
      while (!word.empty() && (word.back() == ' ' || word.back() == '\t' || word.back() == '\n'))
         word.remove_suffix(1);
      if (word.size() > 1 && word.front() == '+')
         word.remove_prefix(1);
      auto [end, ec] = std::from_chars(word.data(), word.data() + word.size(), slowestRate);
      if (word.empty() || ec != std::errc{} || end != word.data() + word.size())
         throw std::runtime_error("PSINODE_STATE_DELTA_SLOWEST_RATE=" + std::string(text) +
                                  ": not bits a second");
   }
   // (Other parameters than the files were made with are refused by the
   // constructor, before there is a thread: the node does not start.) A
   // merge thread that ends by itself later, on an error of a file or of
   // the database, stops the node: without it the node would make no set,
   // commit to none and remove no file. The thread tells this loop, which
   // is left from a handler of its own, as when the store is full. The
   // thread is declared after chainContext and is joined before it goes.
   psibase::state_delta::MergeThread mergeThread{
       system->sharedDatabase,
       psibase::state_delta::deltasDirectory(system->sharedDatabase.directory()), mergeParameters,
       slowestRate, [&chainContext](const std::string& why)
       {
          boost::asio::post(chainContext,
                            [why]
                            {
                               PSIBASE_LOG(psibase::loggers::generic::get(), error)
                                   << "Stopping: the merge thread has stopped, and a node does "
                                      "not run without it: "
                                   << why;
                               throw merge_thread_stop{};
                            });
       }};
   node.delta_set_slot = mergeThread.slot;
   node.chain().setProofWatchdogLimit(std::chrono::milliseconds(proof_timeout_ms));
   // What this node's producers have voted for and signed. It is not chain
   // state (it is not in the state checksum or in a snapshot, and a fork
   // switch does not touch it), so it is a file of its own beside the
   // database: memory-mapped, updated in place before anything it records
   // is sent. That survives the process being killed. It is forced to the
   // disk only where the database is (database-sync), for the same
   // reasons. The Rust node reads and writes the same file.
   node.open_consensus_record(
       std::filesystem::path(db_path) / "consensus-record",
       db_conf.sync == psibase::storage::durability::full    ? psibase::net::ConsensusRecordSync::full
       : db_conf.sync == psibase::storage::durability::flush ? psibase::net::ConsensusRecordSync::flush
                                                             : psibase::net::ConsensusRecordSync::none);
   node._skip_record_wait        = skip_consensus_record_wait;
   node._missing_record_wait_min = consensus_record_wait_min;
   node._missing_record_wait_max = consensus_record_wait_max;
   // How long the node's records keep a BlockConfirm (0: for good)
   node.chain().setConfirmRetention(confirm_retention.count() != 0
                                        ? std::optional{confirm_retention}
                                        : std::nullopt);
   node.set_producer_id(producer);
   node.load_producers();

   // The callback is *not* posted to chainContext. It can run concurrently.
   node.chain().onChangeRunQueue([&] { runQueue.notify(); });

   // This needs to be declared so the host config change handler can reference it,
   // but we can't safely start any threads until after all the node state
   // is initialized.
   WasmThreadPool tpool{runQueue, 0};

   ShutdownTimer shutdownTimer;

   // Used for outgoing connections
   boost::asio::ip::tcp::resolver resolver(chainContext);

   node.chain().onValidateHostConfig(
       [insecure_test_mode, &extra_options](std::span<const char> value)
       {
          psibase::check(psio::validate_pssz<HostConfigRow>(value).ok(),
                         "HostConfigRow has invalid format");
          auto view = psio::pssz_view<HostConfigRow>(value);
          // The document the change handler reads: the write is refused
          // (the exception reaches the writer) when it is not one.
          auto combined = parseCombinedConfig(view.config().unpack());
          // A test node stays one that only this machine reaches: a
          // configuration that gives it a name others resolve, or a
          // listener beyond this machine, is not written. (The names of
          // the command line count too: a configuration written through
          // x-admin does not carry them, and they stay the process's.)
          if (insecure_test_mode)
          {
             for (const auto* argv : {&std::as_const(combined.service.argv), &extra_options.argv})
             {
                if (auto refusal = testModeRefusal(argv->has_value() ? &**argv : nullptr,
                                                   combined.service.config, combined.host.listen))
                   throw std::runtime_error(*refusal);
             }
          }
       });
   node.chain().onChangeHostConfig(
       [&chainContext, &node, &db_path, &runResult, &http_config, &http_timeout, &service_threads,
        &tpool, &tls_cert, &tls_key, &root_ca, &pkcs11_modules, &system, setPKCS11Libs]
       {
          boost::asio::post(
              chainContext,
              [&chainContext, &node, &db_path, &runResult, &http_config, &http_timeout,
               &service_threads, &tpool, &tls_cert, &tls_key, &root_ca, &pkcs11_modules, &system,
               setPKCS11Libs]
              {
                 auto writer = system->sharedDatabase.createWriter();
                 auto row = system->sharedDatabase.kvGetSubjective(*writer, HostConfigRow::db,
                                                                   psio::to_key(hostConfigKey()));
                 auto hostConfig = psio::from_pssz<HostConfigRow>(row.value());
                 auto  combinedConfig = parseCombinedConfig(hostConfig.config);
                 auto& config = combinedConfig.host;

                 setPKCS11Libs(config.pkcs11_modules);
                 node.set_producer_id(config.producer);
                 pkcs11_modules  = config.pkcs11_modules;
                 http_timeout    = config.http_timeout;
                 service_threads = config.service_threads;
#ifdef PSIBASE_ENABLE_SSL
                 tls_cert = config.tls.certificate;
                 tls_key  = config.tls.key;
                 root_ca  = config.tls.trustfiles;
#endif
                 loggers::configure(config.loggers);
                 {
                    std::lock_guard l{http_config->mutex};
                    http_config->listen          = config.listen;
                    http_config->idle_timeout_us = http_timeout.duration.count();
                 }
                 setNodeHostNames(*http_config, combinedConfig.service);
                 tpool.setNumThreads(service_threads);
                 {
                    auto       path = std::filesystem::path(db_path) / "config";
                    ConfigFile file{config_options};
                    {
                       std::ifstream in(path);
                       file.parse(in);
                    }
                    to_config(combinedConfig, file);
                    {
                       std::ofstream out(path);
                       file.write(out);
                    }
                    runResult.configChanged = true;
                 }
              });
       });

   // The node is told to stop: by the admin service (a shutdown row,
   // below) or by a signal (SIGINT, SIGTERM). Runs on the chain's thread.
   // It may be asked more than once: a later request replaces the
   // arguments of the one before.
   auto beginShutdown = [&chainContext, &node, &system, &http_config, &shutdownTimer, &runResult,
                         &server_work](ShutdownArgs args)
   {
      runResult.args = std::move(args);

      shutdownTimer.setDeadline(chainContext, runResult.args->deadline);

      atomic_set_field(http_config->status, [](auto& status) { status.shutdown = true; });
      // Production stops first: a leader finishes its open block
      // here, and the block is with the peers' connections before
      // they are told to close (a close sends what is queued).
      node.consensus().async_shutdown();
      auto close = [&chainContext, &server_work, restart = runResult.args->restart.has_value()]
      {
         auto& ectx = static_cast<boost::asio::execution_context&>(chainContext);
         // (A node without a listener has no server and no connection:
         // a signal stops it all the same.)
         if (!boost::asio::has_service<http::server_service>(ectx))
            return;
         boost::asio::use_service<http::server_service>(ectx).async_close(
             restart, [&chainContext, &server_work]()
             { boost::asio::post(chainContext, [&server_work]() { server_work.reset(); }); });
      };
      // The connections stay until every peer has been sent the
      // head (the block just finished), for at most two seconds.
      struct WaitForPeers : std::enable_shared_from_this<WaitForPeers>
      {
         boost::asio::steady_timer             timer;
         std::chrono::steady_clock::time_point deadline;
         std::function<bool()>                 sent;
         std::function<void()>                 then;
         explicit WaitForPeers(boost::asio::io_context& ctx)
             : timer(ctx), deadline(std::chrono::steady_clock::now() + std::chrono::seconds(2))
         {
         }
         void look()
         {
            if (sent() || std::chrono::steady_clock::now() >= deadline)
               return then();
            timer.expires_after(std::chrono::milliseconds(5));
            timer.async_wait([self = shared_from_this()](const std::error_code&) { self->look(); });
         }
      };
      auto wait  = std::make_shared<WaitForPeers>(chainContext);
      wait->sent = [&node] { return node.consensus().peers_have_head(); };
      wait->then = std::move(close);
      wait->look();
      // No speculative run is worth waiting for any more: the
      // compiles they started are stopped, so that neither a run
      // waiting for one nor its compile thread holds up the exit.
      system->wasmCache.abandonSpeculativeCompiles();
   };

   node.chain().onChangeShutdown(
       [&chainContext, &system, &beginShutdown]
       {
          boost::asio::post(
              chainContext,
              [&system, &beginShutdown]
              {
                 auto writer = system->sharedDatabase.createWriter();
                 auto row    = system->sharedDatabase.kvGetSubjective(
                     *writer, PendingShutdownRow::db, psio::to_key(pendingShutdownKey()));
                 if (!row)
                    return;
                 auto         shutdown = psio::from_pssz<PendingShutdownRow>(row.value());
                 ShutdownArgs args;
                 if (auto status = psio::decode_json_checked(
                         psio::ijson{}, std::span<const char>{shutdown.args}, args);
                     !status.ok())
                 {
                    PSIBASE_LOG(psibase::loggers::generic::get(), error)
                        << "Ignoring shutdown request with invalid arguments: "
                        << status.error().what;
                    return;
                 }
                 beginShutdown(std::move(args));
              });
       });

   auto stop_threads =
       psibase::finally{[&chainContext, &tpool]
                     {
                        tpool.setNumThreads(0);
                        auto& ectx = static_cast<boost::asio::execution_context&>(chainContext);
                        if (boost::asio::has_service<http::server_service>(ectx))
                           boost::asio::use_service<http::server_service>(ectx).stop();
                     }};

   // Database health (gofractally/psibase#2396): a record of the node's
   // figures once a second in <node directory>/health.ring, from a thread
   // of its own. Node-local; the routes are under /native/admin/health/.
   // If the file cannot be opened the node runs as before and the routes
   // are not there. Its length is `health-span`; with a span of 0 or
   // `health-recorder = off` there is no file (gofractally/psibase#2400).
   try
   {
      namespace health = psibase::health;
      auto ringPath = std::filesystem::path(db_path) / std::string(health::Ring::fileName);
      auto sources  = std::make_unique<health::SystemSources>(
          system->sharedDatabase, std::filesystem::weakly_canonical(sharedState->databaseDirectory()),
          // The six kinds of memory, as /native/admin/perf reports them.
          // The sampler keeps a measurement for 100 times what it cost
          // (SystemSources::memory).
          [sharedState]() -> std::optional<std::array<std::uint64_t, 6>>
          {
             auto m = getMemStats(*sharedState, false);
             if (!m)
                return std::nullopt;
             return std::array<std::uint64_t, 6>{m->database.value_or(0), m->code,     m->data,
                                                 m->wasmMemory,           m->wasmCode, m->unclassified};
          });
      health::Ring::OpenResult opened;
      http_config->health = std::make_shared<health::Service>(
          ringPath, health_span, health_recorder, std::move(sources),
          std::make_shared<health::SystemClock>(), &opened);
      // For /native/admin/health/info: the store's own sizes
      http_config->health->setStoreSizes(system->sharedDatabase.storageSizes());
      // The recorder turned on or off through its route: `health-recorder`
      // of the config file, everything else of the file as it was, and
      // what a restart in this process starts with.
      http_config->health->setPersist(
          [&db_path, &health_recorder](bool enabled)
          {
             health_recorder = enabled;
             auto       path = std::filesystem::path(db_path) / "config";
             ConfigFile file{config_options};
             {
                std::ifstream in(path);
                file.parse(in);
             }
             file.set("", "health-recorder", enabled ? "on" : "off",
                      "Whether the node keeps the health record (health.ring). Off: the file is "
                      "removed");
             std::ofstream out(path);
             file.write(out, true);
             out.flush();
             if (!out)
                throw std::runtime_error(path.string() + " could not be written");
          });
      if (!http_config->health->enabled())
         PSIBASE_LOG(psibase::loggers::generic::get(), info)
             << "health: the record is off ("
             << (health_span == 0 ? "health-span = 0" : "health-recorder = off") << "): no "
             << health::Ring::fileName;
      else if (opened.what == health::Ring::Opened::resized)
         PSIBASE_LOG(psibase::loggers::generic::get(), info)
             << "health: " << ringPath.string() << " held " << opened.from
             << " seconds and now holds " << health_span << " (health-span); " << opened.kept
             << " records were kept";
      else if (opened.what == health::Ring::Opened::created)
         PSIBASE_LOG(psibase::loggers::generic::get(), info)
             << "health: made " << ringPath.string();
      else if (opened.what == health::Ring::Opened::replaced)
         PSIBASE_LOG(psibase::loggers::generic::get(), warning)
             << "health: " << ringPath.string() << " was not a health ring (" << opened.why
             << "); it is now " << opened.aside.string() << " and a new file was made";
   }
   catch (std::exception& e)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), warning)
          << "health: not recording: " << e.what();
   }
   // Stops the sampler thread before the HTTP server's threads and before
   // the node's state goes. What it did is said once, in the log.
   auto stopHealth = psibase::finally{
       [&http_config]
       {
          if (auto& health = http_config->health)
          {
             health->stop();
             auto stats = health->stats();
             PSIBASE_LOG(psibase::loggers::generic::get(), info)
                 << "health: sampler stopped after " << stats.records << " records; it worked "
                 << stats.busyNs / 1000 << " us in all ("
                 << (stats.records ? stats.busyNs / stats.records / 1000 : 0)
                 << " us a record), " << stats.worstNs / 1000 << " us at most in one turn";
          }
       }};

   // The activity line of the log (gofractally/psibase#2401): what the
   // node did, once a minute, in place of a line for every block,
   // transaction and request. From a thread of its own that sums the
   // per-thread counters of the health record; stopped before the node's
   // state goes.
   psibase::health::ActivityLog activityLog{
       psibase::health::Counters::global(),
       psibase::health::activityInterval(std::getenv("PSIBASE_ACTIVITY_LOG_INTERVAL"))};
   auto stopActivityLog = psibase::finally{[&activityLog] { activityLog.stop(); }};

   if (!listen.empty())
   {
      // TODO: command-line options
      http_config->num_threads      = 4;
      http_config->max_request_size = 20 * 1024 * 1024;
      http_config->idle_timeout_us  = http_timeout.duration.count();
      http_config->ui_events        = ui_events;
      http_config->listen           = listen;
      setNodeHostNames(*http_config, extra_options);
      http_config->status           = http::http_status{
          .slow = system->sharedDatabase.isSlow(), .startup = 1, .needgenesis = 1};
      // A producer that waits to start its consensus record signs
      // nothing and looks hung: /native/admin/status says so, with the
      // condition "consensus-record-wait" (blocknet.hpp, "The wait is
      // visible"). The node may be waiting already.
      node._on_record_waiting = [&http_config](bool waiting)
      {
         atomic_set_field(http_config->status,
                          [waiting](auto& status) { status.recordwait = waiting; });
      };
      node._record_waiting_told = false;
      node.tell_record_waiting(node.record_waiting());

      http_config->push_boot_async =
          [&chainContext, &node](std::vector<char>               packed_signed_transactions,
                                 http::push_transaction_callback callback)
      {
         boost::asio::post(chainContext,
                           [&node, callback = std::move(callback),
                            transactions = psio::from_pssz<std::vector<SignedTransaction>>(
                                packed_signed_transactions)] mutable
                           {
                              TransactionTrace trace;
                              try
                              {
                                 node.push_boot(std::move(transactions), trace);
                              }
                              RETHROW_BAD_ALLOC
                              catch (std::exception& e)
                              {
                                 callback(e.what());
                                 return;
                              }
                              callback(std::move(trace));
                           });
      };

      http_config->get_perf = [sharedState](auto callback)
      { callback([result = get_perf(*sharedState)]() mutable { return jsonBody(result); }); };

      // State deltas for a node that joins (doc/consensus/state-deltas.md,
      // "The stream"): the stream and the reads beside it, from this
      // node's block log and its delta files. A stream runs on a thread
      // of the streams' own, with a handle of its own on the database;
      // nothing of the node waits for a joiner.
      http_config->delta_stream = http::deltaStreamConfig(
          system->sharedDatabase,
          psibase::state_delta::deltasDirectory(system->sharedDatabase.directory()));

      // What the node says about itself, with the Rust node's names:
      // read on the node's thread, between two events (not while a block
      // executes).
      http_config->get_rs_status = [&chainContext, &node](auto callback)
      {
         boost::asio::post(chainContext,
                           [&node, callback = std::move(callback)]()
                           {
                              callback([text = psibase::net::rsStatus(node)]() mutable
                                       { return std::vector<char>(text.begin(), text.end()); });
                           });
      };

      http_config->get_metrics = [sharedState](auto callback)
      {
         callback(
             [result = get_perf(*sharedState),
              usage  = sharedState->usage()->totals()]() mutable
             {
                std::vector<char> data;
                TextWriter        stream{data};
                write_om_mem(result, stream);
                write_om_tasks(result, stream);
                write_om_events(result, stream);
                write_om_usage(usage, stream);
                stream.write("# EOF\n", 6);
                return data;
             });
      };

      http_config->get_keys = [&chainContext, &prover](auto callback)
      {
         boost::asio::post(chainContext,
                           [&prover, callback = std::move(callback)]()
                           {
                              std::vector<Claim> result;
                              prover->get(result);
                              callback([result = std::move(result)]() mutable
                                       { return jsonBody(result); });
                           });
      };

      // The proof that this node holds the key of a claim, for the
      // account that registers it as a candidate (psibase/proveKey.hpp).
      // Any key the node signs with: one of its configuration, one of an
      // unlocked PKCS #11 token. On the chain's thread, where the node's
      // keys are added and removed and where it signs.
      http_config->prove_key = [&chainContext, &prover](std::vector<char> json, auto callback)
      {
         boost::asio::post(
             chainContext,
             [&prover, callback = std::move(callback), json = std::move(json)]()
             {
                auto answer = answerProveKey(*prover, json);
                callback(psibase::http::status_json_result{answer.status, std::move(answer.body)});
             });
      };

      http_config->new_key = [&chainContext, &node, &prover, &db_path, &runResult, getPKCS11Slot,
                              test_vault](std::vector<char> json, auto callback)
      {
         NewKeyRequest key;
         if (auto status = psio::decode_json_checked(psio::ijson{}, json, key); !status.ok())
            return callback(std::string(status.error().what));
         if (!verifiedKeyType(key.service))
            return callback("Not implemented for native signing: " + key.service.str());
         // A TEST NODE's key is the one in its vault (TestVault.hpp,
         // node.block-signing): asked to make a key, with no key given and
         // no device named, it answers that key's claim. No other key is
         // made and none goes to the config file, as on the Rust node
         // (test_vault.py). (The fault: a test node that answers a key it
         // does not sign its blocks with.)
         if (test_vault && !key.rawData && (!key.device || key.device->empty()))
         {
            return boost::asio::post(
                chainContext,
                [test_vault, callback = std::move(callback), key = std::move(key)]() mutable
                {
                   try
                   {
                      std::vector<Claim> claim;
                      psibase::TestVaultProver{test_vault}.get(claim);
                      check(!claim.empty(), "the node's vault is locked");
                      check(claim[0].service == key.service, "a test node's key is of " +
                                                                 claim[0].service.str() + ", not " +
                                                                 key.service.str());
                      callback([result = std::move(claim)]() mutable { return jsonBody(result); });
                   }
                   catch (std::exception& e)
                   {
                      callback(e.what());
                   }
                });
         }
         boost::asio::post(
             chainContext,
             [&node, &prover, &db_path, &runResult, getPKCS11Slot, callback = std::move(callback),
              key = std::move(key)]() mutable
             {
                try
                {
                   std::shared_ptr<Prover> result;
                   bool                    storeConfig = true;
                   if (key.device && !key.device->empty())
                   {
                      auto [lib, slot, sessions] = getPKCS11Slot(*key.device);
                      auto pos                   = sessions->find(slot);
                      check(pos != sessions->end(), "Device locked");
                      if (key.rawData)
                      {
                         result = std::make_shared<PKCS11Prover>(pos->second.session, key.service,
                                                                 *key.rawData);
                      }
                      else
                      {
                         result = std::make_shared<PKCS11Prover>(pos->second.session, key.service);
                      }
                      pos->second.sessionProver->add(result);
                      node.on_key_update();
                      storeConfig = false;
                   }
                   else if (verifiedKeyType(key.service))
                   {
                      if (key.rawData)
                      {
                         result = std::make_shared<OpenSSLProver>(key.service, *key.rawData);
                      }
                      else
                      {
                         result = std::make_shared<OpenSSLProver>(key.service);
                      }
                   }
                   else
                   {
                      check(false,
                            "should not get here, because service should have been checked "
                            "already");
                   }
                   std::vector<Claim> claim;
                   result->get(claim);
                   // Check for duplicates
                   if (storeConfig)
                   {
                      std::vector<Claim> existing;
                      prover->get(existing);
                      if (claim.empty() || std::ranges::find(existing, claim[0]) != existing.end())
                      {
                         storeConfig = false;
                      }
                   }
                   if (storeConfig)
                   {
                      prover->add(std::move(result));

                      auto       path = std::filesystem::path(db_path) / "config";
                      ConfigFile file{config_options};
                      {
                         std::ifstream in(path);
                         file.parse(in);
                      }
                      std::vector<ClaimKey> allKeys;
                      prover->get(allKeys);
                      std::vector<std::string> stringKeys;
                      for (const auto& k : allKeys)
                      {
                         stringKeys.push_back(psio::to_ijson(k));
                      }
                      file.set(
                          "", "key", stringKeys, [](std::string_view s) { return std::string(s); },
                          "");
                      {
                         std::ofstream out(path);
                         file.write(out, true);
                      }
                      node.on_key_update();
                      runResult.keysChanged = true;
                   }
                   callback([result = std::move(claim)]() mutable { return jsonBody(result); });
                }
                catch (std::exception& e)
                {
                   callback(e.what());
                }
             });
      };

      http_config->unlock_keyring = [&chainContext, &node, loadSessionKeys, getPKCS11Slot,
                                     &secrets](std::vector<char> json, auto callback)
      {
         UnlockKeyringRequest pin;
         if (auto status = psio::decode_json_checked(psio::ijson{}, json, pin); !status.ok())
            return callback(std::string(status.error().what));
         boost::asio::post(chainContext,
                           [&node, getPKCS11Slot, &secrets, loadSessionKeys,
                            callback = std::move(callback), pin = std::move(pin)]() mutable
                           {
                              try
                              {
                                 auto [lib, slot, sessions] = getPKCS11Slot(pin.device);
                                 auto pos = sessions->try_emplace(slot, lib, slot).first;
                                 auto userPin = std::move(pin.pin).value_or(std::string());
                                 pos->second->Login(userPin);
                                 loadSessionKeys(pos->second);
                                 node.on_key_update();
                                 UnlockKeyringRow row{
                                     .device = pkcs11::makeURI(lib->GetTokenInfo(slot)),
                                     .pin    = std::move(userPin)};
                                 secrets.put(pkcs11TokenKey(row.device), psio::to_pssz(row));
                                 callback(std::nullopt);
                              }
                              catch (std::exception& e)
                              {
                                 callback(e.what());
                              }
                           });
      };

      http_config->lock_keyring =
          [&chainContext, getPKCS11Slot, &secrets](std::vector<char> json, auto callback)
      {
         LockKeyringRequest id;
         if (auto status = psio::decode_json_checked(psio::ijson{}, json, id); !status.ok())
            return callback(std::string(status.error().what));
         boost::asio::post(
             chainContext,
             [getPKCS11Slot, &secrets, callback = std::move(callback), id = std::move(id)]() mutable
             {
                try
                {
                   auto [lib, slot, sessions] = getPKCS11Slot(id.device);
                   auto pos                   = sessions->find(slot);
                   check(pos != sessions->end(), "Not logged in");
                   pos->second->Logout();
                   pos->second.clear();
                   secrets.remove(pkcs11TokenKey(lib->GetTokenInfo(slot)));
                   callback(std::nullopt);
                }
                catch (std::exception& e)
                {
                   callback(e.what());
                }
             });
      };

      http_config->get_pkcs11_tokens = [&chainContext, &pkcs11Libs](auto callback)
      {
         boost::asio::post(chainContext,
                           [&pkcs11Libs, callback = std::move(callback)]() mutable
                           {
                              try
                              {
                                 std::vector<PKCS11TokenInfo> result;
                                 for (const auto& [k, v] : pkcs11Libs)
                                 {
                                    const auto& [lib, sessions] = v;
                                    for (const auto& slot : lib->GetSlotList(true))
                                    {
                                       auto tinfo = lib->GetTokenInfo(slot);
                                       // We don't provide initialization, so skip uninitialized
                                       // tokens.
                                       if (!(tinfo.flags & pkcs11::token_initialized))
                                          continue;
                                       std::string_view label = pkcs11::getString(tinfo.label);
                                       std::string      id    = pkcs11::makeURI(tinfo);
                                       auto             session_pos = sessions.find(slot);
                                       bool             unlocked =
                                           session_pos != sessions.end() &&
                                           session_pos->second->GetSessionInfo().state ==
                                               pkcs11::state_t::rw_user_functions;
                                       result.push_back({.name     = std::string(label),
                                                         .id       = std::move(id),
                                                         .unlocked = unlocked});
                                    }
                                 }
                                 callback([result = std::move(result)]() mutable
                                          { return jsonBody(result); });
                              }
                              catch (std::exception& e)
                              {
                                 callback(e.what());
                              }
                           });
      };

      auto& service =
          boost::asio::make_service<http::server_service>(chainContext, http_config, sharedState);
      node.chain().onSocketOpen(service.get_connector());
      node.chain().onSocketP2P(
          [&node, &chainContext](const std::shared_ptr<psibase::net::connection_base>& conn)
          { boost::asio::post(chainContext, [&node, conn] { node.add_connection(conn); }); });

      // startSession should run after all callbacks are set up
      // so that it can safely call anything, but before any other
      // threads are started, so that it is guaranteed to happen
      // before http requests or queued actions.
      {
         Action act{.service = proxyServiceNum,
                    .method  = MethodNumber{"startSession"},
                    .rawData = psio::to_pssz(std::tuple())};

         BlockContext bc{*system, system->sharedDatabase.getHead(),
                         system->sharedDatabase.createWriter(), true};

         // A start that fails ends the node, and its last line says what
         // failed: "startSession failed: <words>", as the Rust node's
         // does. (A service's abort is its bytes alone, and which service
         // below x-http it was is not the node's to say.)
         try
         {
            bc.execAsyncAction(std::move(act));
         }
         catch (std::exception& e)
         {
            throw std::runtime_error("startSession failed: " + std::string(e.what()));
         }
      }

      // This starts threads that can run wasm, so it isn't safe to run
      // until after all the node.chain().onXXX callbacks are set up.
      service.start();
   }
   else
   {
      PSIBASE_LOG(loggers::generic::get(), notice)
          << "The server is not configured to accept connections on any interface. Use --listen "
             "<port> to add a listener.";
      boost::asio::post(chainContext, [&server_work] { server_work.reset(); });
   }

   tpool.setNumThreads(service_threads);

   node.set_producer_id(producer);
   {
      atomic_set_field(http_config->status, [](auto& status) { status.startup = false; });
   }

   // SIGINT and SIGTERM stop the node cleanly, as the admin service's
   // shutdown does without `force`: a leader ends at a block and says that
   // it is leaving (doc/consensus/leaving.md names a signal as a clean
   // stop), and the node is given ten seconds to finish. systemd and docker
   // stop a service with SIGTERM. The Rust node does the same
   // (rust/node/psinode/src/run.rs). As there, a signal changes nothing
   // once a stop is under way, whoever asked for it (an earlier signal, the
   // admin service): the stop goes on as it was asked for, and the signal
   // does not end the process the hard way either.
   //
   // The signals are waited for in a context and a thread of their own: a
   // wait in the chain's context would be something that context waits
   // for, and it ends, and with it the node, when it has nothing left to
   // wait for.
   SignalWatcher signalWatcher{
       [&chainContext, &beginShutdown, &runResult](int signal)
       {
          boost::asio::post(
              chainContext,
              [&beginShutdown, &runResult, signal]
              {
                 if (runResult.args)
                    return;
                 PSIBASE_LOG(psibase::loggers::generic::get(), info)
                     << "Shutdown requested by a signal ("
                     << (signal == SIGINT ? "SIGINT" : "SIGTERM") << ")";
                 auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(10);
                 beginShutdown(ShutdownArgs{.deadline = std::chrono::duration_cast<MicroSeconds>(
                                                            deadline.time_since_epoch())
                                                            .count()});
              });
       }};

   chainContext.run();
}

const char usage[] = "USAGE: psinode database [OPTIONS]";

int main(int argc, char* argv[])
{
   // Under a file size limit the kernel would end the process when the
   // database grows past it; ignored, the growth fails and the node stops
   // itself (gofractally/psibase#2322).
   std::signal(SIGXFSZ, SIG_IGN);
   // Must run before any additional threads are started
   {
      auto prefix = installPrefix();
      ::setenv("PREFIX", prefix.c_str(), 1);
      ::setenv("PSIBASE_DATADIR", (prefix / "share" / "psibase").c_str(), 1);
   }

   std::string              db_template;
   std::string              producer = {};
   auto                     keys     = std::make_shared<CompoundProver>();
   std::string              passphrase;
   std::vector<std::string> pkcs11_modules;
   std::vector<listen_spec> listen;
   std::vector<MountArg>    mountpoints;
   std::vector<std::string> root_ca;
   std::string              tls_cert;
   std::string              tls_key;
   std::string              db_cache_policy;
   std::string              db_sync;
   byte_size                db_size;
   byte_size                db_max_size{0};
   byte_size                db_min_free{std::size_t{1} << 30};
   Timeout                  http_timeout;
   std::size_t              service_threads;
   psibase::UsageSettings   usage_settings;
   bool                     ui_events          = true;
   bool                     transaction_traces = true;
   std::vector<std::string> usage_trusted_proxies;
   std::uint64_t            proof_timeout_ms;
   PsinodeServiceConfig     extra_options;

   namespace po = boost::program_options;

   po::options_description desc("psinode");
   po::options_description common_opts("Options");
   auto                    opt = common_opts.add_options();
   opt("proof-timeout-ms",
       po::value(&proof_timeout_ms)
           ->default_value(200)
           ->notifier(
               [](std::uint64_t value)
               {
                  if (value == 0 || value > 60000)
                     throw std::runtime_error("proof-timeout-ms must be between 1 and 60000");
               }),
       "Maximum proof-admission CPU time in milliseconds (default 200; independent of objective "
       "block CPU)");
   opt("producer,p", po::value<std::string>(&producer)->default_value("")->value_name("name"),
       "Name of this producer");
   opt("key,k", po::value(&keys->provers)->default_value({}, ""),
       "A private key to use for block production");
   opt("passphrase-file",
       po::value<std::string>()->default_value("")->notifier(
           [&](const std::string& filename)
           {
              if (filename != "")
              {
                 auto                       contents = readWholeFile(filename);
                 constexpr std::string_view nl_chars{"\r\n"};
                 while (!contents.empty() && nl_chars.contains(contents.back()))
                    contents.pop_back();
                 passphrase = std::string(contents.data(), contents.size());
              }
              else
              {
                 if (const char* var = std::getenv("PSIBASE_PASSPHRASE"))
                 {
                    passphrase = var;
                 }
                 else
                 {
                    passphrase = "";
                 }
              }
           }),
       "A file containing a passphrase used to encrypt secrets");
   opt("listen,l", po::value(&listen)->default_value({}, "")->value_name("endpoint"),
       "TCP or local socket endpoint on which the server accepts connections");
   opt("mount",
       po::value(&mountpoints)
           ->composing()
           ->default_value({}, "")
           ->value_name("hostpath[:mountpath]"),
       "Makes files available to services");
   opt("database-template", po::value(&db_template)->default_value("XDefault", ""),
       "Template to install when initializing a new database");
   opt("database-cache-policy",
       po::value(&db_cache_policy)
           ->default_value("disabled")
           ->notifier(
               [](const std::string& policy)
               {
                  if (policy != "disabled")
                     throw std::runtime_error(
                         "Unsupported database-cache-policy; this candidate supports only "
                         "disabled");
               }),
       "Generic psitri cache policy. This candidate supports disabled: read promotion off, "
       "pinned-cache budget 0 MiB. Performance qualification is pending.");
   opt("database-sync",
       po::value(&db_sync)->default_value("none")->notifier(
           [](const std::string& sync) { DbConfig::parseSync(sync); }),
       "What a block's state publication waits for. none: never flush; state survives a "
       "process crash but not a power loss or kernel crash, which is recovered from peers. "
       "flush: fsync every publication and rebuild from flushed state after a power loss. "
       "full: also flush the drive cache.");
   opt("database-max-size", po::value(&db_max_size)->default_value(db_max_size, "0"),
       "The most the database file may grow to, in bytes (suffixes as for other sizes). "
       "0: no limit but the disk. A node that reaches it stops; set it at least 128 MiB above "
       "the database's size.");
   opt("database-min-free-space", po::value(&db_min_free)->default_value(db_min_free, "1 GiB"),
       "Space the database leaves free on its filesystem. A node that would need it stops.");
#ifdef PSIBASE_ENABLE_SSL
   opt("tls-trustfile", po::value(&root_ca)->default_value({}, "")->value_name("path"),
       "A list of trusted Certification Authorities in PEM format");
   opt("tls-cert", po::value(&tls_cert)->default_value("")->value_name("path"),
       "The file containing the server's certificate in PEM format");
   opt("tls-key", po::value(&tls_key)->default_value("")->value_name("path"),
       "The file containing the private key corresponding to --tls-cert in PEM format");
#endif
   opt("pkcs11-module",
       po::value(&pkcs11_modules)->composing()->default_value({}, "")->value_name("path"),
       "Path to a PKCS #11 module to load");
   opt("http-timeout", po::value(&http_timeout)->default_value({}, "")->value_name("seconds"),
       "The maximum time for HTTP clients to send or receive a message");
   opt("service-threads", po::value(&service_threads)->default_value(1, "")->value_name("num"),
       "The number of threads that run async actions posted by services");
   // The wait of a producer without a consensus record (libraries/net:
   // blocknet.hpp, "the wait"). Its bounds are options like the others (config file or
   // command line), read when the node starts. They are not in the host
   // configuration that x-admin shows and edits (PsinodeConfig): that
   // document's schema is not changed for them, and a line in the config
   // file is kept when x-admin rewrites the file.
   // (Signed: an unsigned option reads "-5" as a number near 2^32, a wait
   // of 136 years, without a word. A negative value is refused below.)
   std::int64_t consensus_record_wait_min =
       psibase::net::default_missing_record_wait_min.count();
   std::int64_t consensus_record_wait_max =
       psibase::net::default_missing_record_wait_max.count();
   std::int64_t confirm_retention = psibase::ForkDb::defaultConfirmRetention.count();
   opt("confirm-retention",
       po::value(&confirm_retention)
           ->default_value(confirm_retention, std::to_string(confirm_retention))
           ->value_name("seconds"),
       "How long the node keeps the proof that a block is irreversible (a row of the "
       "blockConfirm database, which query services read for light clients), counted in "
       "block time behind the newest irreversible block. 0 keeps every proof for good. The "
       "proofs that a change of the producers rests on are always kept.");
   opt("consensus-record-wait-min",
       po::value(&consensus_record_wait_min)
           ->default_value(consensus_record_wait_min,
                           std::to_string(consensus_record_wait_min))
           ->value_name("seconds"),
       "A producer that finds no consensus record on its chain (and did not boot the chain "
       "itself) signs nothing for a time drawn at random between this and "
       "consensus-record-wait-max, from its start, so that what it signed before is decided "
       "or has timed out");
   opt("consensus-record-wait-max",
       po::value(&consensus_record_wait_max)
           ->default_value(consensus_record_wait_max,
                           std::to_string(consensus_record_wait_max))
           ->value_name("seconds"),
       "The longest wait of a producer without a consensus record; not below "
       "consensus-record-wait-min. A maximum below the default minimum (0: no wait) lets a "
       "producer that lost its record sign before what it signed earlier is decided");
   // The health record (gofractally/psibase#2400;
   // doc/node-files/health-ring.md): its length, and whether the node
   // keeps it. Read when the node starts, like the two above; the node
   // writes `health-recorder` to the config file itself when the recorder
   // is turned on or off through PUT /native/admin/health/recorder.
   // (Text: the span is digits only, and what is refused is said in the
   // node's own words, the same as the Rust node's.)
   std::string health_span_text = std::to_string(psibase::health::Ring::fullCapacity);
   bool        health_recorder  = true;
   opt("health-span",
       po::value(&health_span_text)
           ->default_value(health_span_text, health_span_text)
           ->value_name("seconds"),
       "How many seconds of health records the node keeps in health.ring (384 bytes a second): "
       "60 to 604800 (a week), or 0 to keep none and have no file. A file of another length is "
       "made anew with the records that fit");
   opt("health-recorder", po::value(&health_recorder)->default_value(true, "on"),
       "Whether the node keeps the health record (health.ring). Off: the file is removed");
   // UI events (gofractally/psibase#2311). Read when the node starts.
   opt("max-websockets",
       po::value<std::uint32_t>()->default_value(4096)->value_name("num")->notifier(
           [](std::uint32_t n) { psibase::eventLimits().maxSubscribers = n; }),
       "The most WebSocket connections that are subscribed to events at once. One more is not "
       "subscribed: its queries are answered, and it is closed (1013, \"too many subscribers\") "
       "when it has asked nothing for 2 s, at the latest after 10 s; and no more of those are "
       "held at once than this number either. (When the thread that serves them falls more "
       "than 50 ms behind the chain, the hundredth of them with the most waiting is closed with "
       "the reason \"too slow\")");
   opt("socket-lag-budget",
       po::value<std::uint32_t>()->default_value(50)->value_name("ms")->notifier(
           [](std::uint32_t ms) { psibase::eventLimits().lagBudgetMs = ms; }),
       "How far the thread that serves event subscriptions may be behind the chain. The chain "
       "waits for it at most this long, once; and each transaction it comes to this late closes "
       "the hundredth of the subscribed connections with the most waiting (\"too slow\")");
   opt("ui-events", po::value(&ui_events)->default_value(true, "on"),
       "Keep the UI events that services emit and deliver them to the WebSockets that subscribe. "
       "Off, a node keeps none and nobody can subscribe");
   // Traces (gofractally/psibase#2311). Read when the node starts.
   opt("transaction-traces", po::value(&transaction_traces)->default_value(true, "on"),
       "Keep a trace of every transaction: each action and nested call with its arguments, what "
       "it returned, its console output and how long it took. A developer's tool. Off, a "
       "transaction has its outcome and its result and nothing else, and whoever pushed it is "
       "sent only those");
   // Usage metering (gofractally/psibase#2270). Read when the node starts.
   opt("usage-metering", po::value(&usage_settings.enabled)->default_value(true, "on"),
       "Record how much each connection identity (account, client address, peer) uses of this "
       "node. Node-local; nothing is refused");
   opt("usage-trusted-proxy",
       po::value(&usage_trusted_proxies)->composing()->default_value({}, "")->value_name("prefix"),
       "An address or prefix (10.0.0.0/8) of a reverse proxy whose Forwarded and "
       "X-Forwarded-For headers name the client. Loopback and unix sockets are always trusted; "
       "from anyone else the headers are ignored");
   opt("usage-max-records",
       po::value(&usage_settings.maxRecords)->default_value(4096, "4096")->value_name("num"),
       "The most identities of one kind that have a usage record. When a kind is full the "
       "records that would expire soonest are folded into its overflow record");
   opt("usage-retention-base",
       po::value(&usage_settings.retention.base)->default_value(3600, "3600")->value_name("seconds"),
       "How long a usage record that used nothing is kept after it was last seen");
   opt("usage-retention-per-unit",
       po::value(&usage_settings.retention.perUnit)->default_value(60, "60")->value_name("seconds"),
       "How much longer a usage record is kept for each unit it used (a request, a websocket "
       "message, a pushed transaction, a millisecond of node time, 64 KiB transferred)");
   opt("usage-retention-max",
       po::value(&usage_settings.retention.max)
           ->default_value(30 * 24 * 3600, "2592000")
           ->value_name("seconds"),
       "The longest a usage record is kept after it was last seen");
   opt("usage-window",
       po::value(&usage_settings.windowSeconds)->default_value(3600, "3600")->value_name("seconds"),
       "The length of the window that recent use is reported for");
   opt("usage-flush-interval",
       po::value(&usage_settings.flushSeconds)->default_value(10, "10")->value_name("seconds"),
       "How often the usage counters are written to the node's storage");
   desc.add(common_opts);
   opt = desc.add_options();
   // These should be usable on the command line and shown in help
   // (A producer that finds no record of what it signed on its chain
   // signs nothing for 5 to 10 minutes from the start, unless this node
   // boots the chain itself. This ends that wait, for the producer the
   // node is started as. It is not an option of the config file: it is
   // the operator's word about one start, and left in a file it would
   // skip the wait after a record that is lost later.)
   bool skip_consensus_record_wait = false;
   // (A node that joins by state deltas itself: psibase/deltaJoin.hpp.
   // The operator's word about one start too, and so not in the config
   // file. The Rust node has the same five.)
   std::string   delta_sync_from;
   std::string   trusted_head;
   std::string   trusted_genesis;
   std::string   delta_sync_host;
   std::uint32_t delta_sync_threshold = 256;
   // (A test node: psibase/testMode.hpp. A word about one process, and
   // so not in the config file: a file that says it would make a test node
   // of whatever is started on that database later.)
   bool insecure_test_mode = false;
   auto add_cmdonly        = [&skip_consensus_record_wait, &insecure_test_mode, &delta_sync_from,
                       &trusted_head, &trusted_genesis, &delta_sync_host,
                       &delta_sync_threshold](auto& opts)
   {
      opts.add_options()("help,h", "Show this message")("version,V", "Print version information")(
          "skip-consensus-record-wait", po::bool_switch(&skip_consensus_record_wait),
          "The producer this node is started as signs at once if it has no consensus record on "
          "its chain, instead of waiting 5 to 10 minutes (consensus-record-wait-min, "
          "consensus-record-wait-max). Only if it has signed nothing that is still undecided. "
          "Command line only")(
          "insecure-test-mode", po::bool_switch(&insecure_test_mode),
          "A test node: its vault is unlocked at the start without a passkey, from a value that "
          "is not secret, and no admin's touch is asked for. Its keys protect nothing. Refused "
          "on a node whose host is a name others resolve (anything with a dot but localhost, "
          "names under .localhost and under lvh.me) and on a node that listens on TCP beyond "
          "this machine. Command line only")(
          "delta-sync-from", po::value(&delta_sync_from)->value_name("address"),
          "Before the node starts, bring its database to the block before --trusted-head by "
          "state deltas taken from the node at this address (host:port of its HTTP listener, or "
          "the path of its unix socket; this node must be allowed that node's admin targets): a "
          "database with no state takes that node's delta set and the block deltas after it, one "
          "with a state the block deltas after its head if it is more than "
          "--delta-sync-threshold blocks behind. No service runs. The node then runs blocks from "
          "its peers. Needs --trusted-genesis or --trusted-head. Command line only")(
          "trusted-head", po::value(&trusted_head)->value_name("block id"),
          "With --delta-sync-from: the id of a block of the chain that the operator vouches for, "
          "64 hexadecimal digits. The headers that come with the deltas must lead to it, and no "
          "delta of that block or a later one is applied. Command line only")(
          "trusted-genesis", po::value(&trusted_genesis)->value_name("block id"),
          "With --delta-sync-from: the id of the chain's first block, 64 hexadecimal digits. A "
          "database with no state takes only a delta set the producers attested: that node's "
          "proof of it is checked from this block, and the join is to the block before the one "
          "whose header names the set. A database with a state takes nothing and catches up by "
          "running blocks. With --trusted-head as well, a node that has no proof is joined from "
          "as with --trusted-head alone, unattested. Command line only")(
          "delta-sync-threshold",
          po::value(&delta_sync_threshold)->default_value(256, "256")->value_name("blocks"),
          "With --delta-sync-from: a database that has a state takes deltas only if its head is "
          "more than this many blocks before the block before --trusted-head; otherwise it "
          "catches up by running blocks. Command line only")(
          "delta-sync-host", po::value(&delta_sync_host)->value_name("name"),
          "With --delta-sync-from: the host name of x-admin on that node. Default: "
          "x-admin.<address> for host:port, x-admin.psibase.localhost for a unix socket. Command "
          "line only");
   };
   add_cmdonly(desc);
   po::options_description engine_opts("Execution engine");
   {
      std::string engines;
      for (auto* engine : psibase::vm::engines())
         engines += (engines.empty() ? "" : ", ") + std::string(engine->name);
      // A property of this node, not of the chain: every engine computes the
      // same results, so it is not something a config file should pin.
      engine_opts.add_options()(
          "vm-engine",
          po::value<std::string>()->value_name("name")->notifier(
              [](const std::string& name) { psibase::vm::select(name); }),
          ("Execution engine for services. This build has: " + engines +
           ". Default: the first, or PSIBASE_VM_ENGINE")
              .c_str());
      // Also of this node only: a node that debugs computes what the others
      // compute, so one node of a live network can debug while the rest do not.
      engine_opts.add_options()(
          "debug-services",
          po::bool_switch()->notifier(
              [](bool enabled)
              {
                 // Absent, the option leaves PSIBASE_DEBUG_SERVICES in charge.
                 if (enabled)
                    psibase::vm::setServiceDebugging(true);
              }),
          "Run services with debugging support: log where in a service a failed call was, and "
          "register compiled services with an attached debugger (gdb, lldb). Slower. Needs the "
          "wasmtime engine. Default: off, or PSIBASE_DEBUG_SERVICES");
   }
   desc.add(engine_opts);

   // Options that are only allowed in the config file
   po::options_description cfg_opts("psinode");
   cfg_opts.add(common_opts);
   cfg_opts.add_options()("logger.*", po::value<std::string>(), "Log configuration");
   // Parse removed controls only to give existing configuration files a useful
   // migration error. They are not advertised as functioning psitri settings.
   po::options_description legacy_opts;
   legacy_opts.add_options()("database-cache-size",
                             po::value<std::string>()->notifier(
                                 [](const std::string&)
                                 {
                                    throw std::runtime_error(
                                        "database-cache-size is a removed control; "
                                        "replace it with database-cache-policy=disabled (psitri "
                                        "read promotion off, pinned-cache budget 0 MiB)");
                                 }));
   desc.add(legacy_opts);
   cfg_opts.add(legacy_opts);

   std::optional<std::string_view> database;
   std::vector<std::string>        args;
   if (argc >= 2 && argv[1][0] != '-')
   {
      database = argv[1];
      args     = {argv + 2, argv + argc};
   }
   else
   {
      args = {argv + 1, argv + argc};
   }

   auto parse_args = [&desc, &cfg_opts, &extra_options, &database, &usage_settings,
                      &usage_trusted_proxies](
                         const std::vector<std::string>& args, po::variables_map& vm)
   {
      option_path        = std::filesystem::current_path();
      auto parsed        = po::command_line_parser(args).options(desc).allow_unregistered().run();
      extra_options.argv = po::collect_unrecognized(parsed.options, po::include_positional);
      po::store(parsed, vm);
      if (database)
      {
         auto db_root     = std::filesystem::path(*database);
         option_path      = option_path / db_root;
         auto config_path = db_root / "config";
         if (std::filesystem::is_regular_file(config_path))
         {
            std::ifstream in(config_path);
            auto parsed = psibase::parse_config_file(in, cfg_opts, config_options, config_path);
            extra_options.config = extraConfig(parsed.options);
            po::store(parsed, vm);
         }
         else if (!exists(config_path))
         {
            auto template_path = config_template_path();
            if (std::filesystem::is_regular_file(template_path))
            {
               std::ifstream in(template_path);
               auto parsed = psibase::parse_config_file(in, cfg_opts, config_options, config_path);
               extra_options.config = extraConfig(parsed.options);
               po::store(parsed, vm);
            }
         }
      }
      else
      {
         throw std::runtime_error("database is required");
      }
      po::notify(vm);
      usage_settings.trustedProxies.clear();
      for (const auto& text : usage_trusted_proxies)
      {
         if (auto prefix = psibase::parseIPAddressPrefix(text))
            usage_settings.trustedProxies.push_back(std::move(*prefix));
         else
            throw std::runtime_error("usage-trusted-proxy: not an address prefix: " + text);
      }
   };

   po::variables_map vm;
   try
   {
      parse_args(args, vm);
   }
   catch (std::exception& e)
   {
      if (!vm.count("help") && !vm.count("version"))
      {
         std::cerr << e.what() << "\n";
         return 1;
      }
   }

   if (vm.count("help"))
   {
      add_cmdonly(common_opts);
      std::cerr << usage << "\n\n";
      std::cerr << common_opts << "\n" << engine_opts << "\n";
      return 1;
   }

   if (vm.count("version"))
   {
      std::cerr << "psinode " << PSIBASE_VERSION_MAJOR << "." << PSIBASE_VERSION_MINOR << "."
                << PSIBASE_VERSION_PATCH << "\n";
      return 1;
   }

   std::string db_path{*database};

   try
   {
      psibase::loggers::set_path(db_path);
      psibase::loggers::configure(vm);
      // A node that joins by state deltas itself (psibase/deltaJoin.hpp)
      psibase::http::DeltaSync delta_sync;
      if (!delta_sync_from.empty())
         delta_sync.from = delta_sync_from;
      if (!delta_sync_host.empty())
         delta_sync.host = delta_sync_host;
      delta_sync.threshold = delta_sync_threshold;
      auto block_id        = [](const char* option, const std::string& text)
      {
         auto digit = [](char ch) -> int
         {
            if (ch >= '0' && ch <= '9')
               return ch - '0';
            if (ch >= 'a' && ch <= 'f')
               return ch - 'a' + 10;
            if (ch >= 'A' && ch <= 'F')
               return ch - 'A' + 10;
            return -1;
         };
         Checksum256 id{};
         bool        good = text.size() == 64;
         for (std::size_t i = 0; good && i < 32; ++i)
         {
            const int high = digit(text[2 * i]), low = digit(text[2 * i + 1]);
            good = high >= 0 && low >= 0;
            if (good)
               id[i] = static_cast<Checksum256::value_type>(high * 16 + low);
         }
         if (!good)
            throw std::runtime_error(std::string(option) + " is \"" + text +
                                     "\": a block id is 64 hexadecimal digits. The node does "
                                     "not start");
         return id;
      };
      if (!trusted_head.empty())
         delta_sync.trustedHead = block_id("trusted-head", trusted_head);
      if (!trusted_genesis.empty())
      {
         delta_sync.trustedGenesis = block_id("trusted-genesis", trusted_genesis);
         // (the check of the proof of an attested set, on a fork database
         // of its own: psibase/deltaProofVerify.hpp)
         delta_sync.verifyProof = psibase::net::verifyDeltaProofOn;
      }
      RestartInfo restart;
      // (made below, and only for --insecure-test-mode)
      std::shared_ptr<psibase::SharedTestVault> test_vault;
      while (true)
      {
         restart.args.reset();
         if (confirm_retention < 0 || confirm_retention > 3'153'600'000)
            throw std::runtime_error("confirm-retention (" + std::to_string(confirm_retention) +
                                     " s) must be between 0 and 3153600000 seconds");
         // The wait of a producer without a consensus record
         for (const auto& [name, value] :
              {std::pair{"consensus-record-wait-min", consensus_record_wait_min},
               std::pair{"consensus-record-wait-max", consensus_record_wait_max}})
         {
            // (ten years: more is a mistake, and it keeps the arithmetic
            // on the time far from its limits)
            if (value < 0 || value > 315'360'000)
            {
               throw std::runtime_error(
                   std::string(name) + " is " + std::to_string(value) +
                   ": it is a number of seconds, 0 or more (and at most 315360000). The node "
                   "does not start");
            }
         }
         if (consensus_record_wait_max < consensus_record_wait_min)
         {
            throw std::runtime_error(
                "consensus-record-wait-max (" + std::to_string(consensus_record_wait_max) +
                " s) is less than consensus-record-wait-min (" +
                std::to_string(consensus_record_wait_min) +
                " s): the wait of a producer without a consensus record is drawn between the "
                "two. The node does not start");
         }
         if (consensus_record_wait_max < psibase::net::default_missing_record_wait_min.count())
         {
            PSIBASE_LOG(psibase::loggers::generic::get(), warning)
                << "consensus-record-wait-max is " << consensus_record_wait_max
                << " s, below the default minimum of "
                << psibase::net::default_missing_record_wait_min.count()
                << " s: a producer of this node that has lost its consensus record may then "
                   "sign before what it signed earlier is decided. The default wait (" 
                << psibase::net::default_missing_record_wait_min.count() << " to "
                << psibase::net::default_missing_record_wait_max.count()
                << " s) is there to prevent that";
         }
         // The variable that made a test node before the option: refused
         // by name, so that a script that still sets it is told. (The Rust
         // node: run.rs, attach_vault.)
         if (std::getenv(psibase::http::oldDevSecretVariable))
            throw std::runtime_error(psibase::http::oldDevSecretRefusal());
         // A test node is never one that others can reach: its keys are
         // behind a value every build has. Judged at every start, a soft
         // restart too, from what this start runs with; a change of the
         // configuration while the node runs is judged where it is
         // written (run, onValidateHostConfig).
         //
         // x-admin relies on this: on a test node it starts on a TCP
         // listener with no admin passkey and no enrolment password
         // (AdminLogin.cpp, startRefusal).
         if (insecure_test_mode)
         {
            if (auto refusal = testModeRefusal(extra_options.argv ? &*extra_options.argv : nullptr,
                                               extra_options.config, listen))
               throw std::runtime_error(*refusal);
            // THE ONE PLACE A TEST VAULT IS MADE in psinode: after the
            // refusal above did not throw. Once for the process: a soft
            // restart keeps its secrets and epochs (a new process has
            // neither; TestVault.hpp). Its key node.block-signing is a
            // key of the node from here on, as on the Rust node.
            if (!test_vault)
            {
               test_vault = std::make_shared<psibase::SharedTestVault>();
               keys->add(std::make_shared<psibase::TestVaultProver>(test_vault));
            }
            PSIBASE_LOG(psibase::loggers::generic::get(), warning)
                << psibase::http::insecureTestModeWarning;
         }
         // The length of the health record: out of range, the node does
         // not start
         auto health_span = psibase::health::parseSpan(health_span_text);
         DbConfig dbConfig{db_cache_policy, db_sync};
         dbConfig.max_bytes      = db_max_size.value;
         dbConfig.min_free_bytes = db_min_free.value;
         run(db_path, db_template, dbConfig, AccountNumber{producer}, keys, passphrase,
             pkcs11_modules, listen, mountpoints, http_timeout, service_threads, proof_timeout_ms,
             root_ca, tls_cert, tls_key, extra_options, usage_settings, ui_events,
             transaction_traces, skip_consensus_record_wait, insecure_test_mode, test_vault,
             std::chrono::seconds{consensus_record_wait_min},
             std::chrono::seconds{consensus_record_wait_max},
             std::chrono::seconds{confirm_retention}, health_span, health_recorder, delta_sync,
             restart);
         // (a soft restart, which runs this again in the same process, is
         // another start too)
         skip_consensus_record_wait = false;
         if (!restart.args || !restart.args->restart)
         {
            PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Shutdown";
            break;
         }
         else
         {
            // Forward the command line, but remove any arguments that were
            // written to the config file.
            std::vector<std::string> newArgs;
            auto                     original_args =
                po::command_line_parser(args).options(desc).allow_unregistered().run();
            auto keep_opt = [&restart](const auto& opt)
            {
               if (opt.string_key == "key")
                  return !restart.keysChanged;
               // The operator's word about the start it was given on: a
               // restart the node makes itself is another start.
               else if (opt.string_key == "skip-consensus-record-wait")
                  return false;
               // The word about this process: a restart the node makes
               // itself is the same node, whatever was written to the
               // config file. (Judged again at that start, above.)
               else if (opt.string_key == psibase::http::insecureTestModeOption)
                  return true;
               else
                  return !restart.configChanged && !opt.unregistered;
            };
            for (const auto& opt : original_args.options)
            {
               if (keep_opt(opt))
               {
                  for (const auto& s : opt.original_tokens)
                  {
                     newArgs.push_back(s);
                  }
               }
            }

            if (restart.args && restart.args->restart)
            {
               newArgs.insert(newArgs.end(), restart.args->restart->begin(),
                              restart.args->restart->end());
            }

            if (restart.args && restart.args->soft)
            {
               PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Soft restart";
               po::variables_map tmp;
               // Reload the config file
               parse_args(newArgs, tmp);
            }
            else
            {
               std::vector<const char*> cArgs;
               cArgs.push_back(argv[0]);
               cArgs.push_back(db_path.c_str());
               for (const std::string& s : newArgs)
                  cArgs.push_back(s.c_str());
               cArgs.push_back(nullptr);
               PSIBASE_LOG(psibase::loggers::generic::get(), info) << "Restart";
               // Cleanup that would normally happen in exit()
               boost::log::core::get()->remove_all_sinks();
               std::fflush(stdout);
               std::fflush(stderr);
               ::execvp(argv[0], const_cast<char**>(cArgs.data()));
               break;
            }
         }
      }
      return 0;
   }
   catch (merge_thread_stop&)
   {
      // (said when the loop was left)
   }
   catch (storage_full_stop&)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), critical)
          << "Stopped because the database is full; see database-max-size and "
             "database-min-free-space";
   }
   catch (consensus_failure&)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), critical)
          << "Exiting because of consensus failure";
   }
   catch (std::exception& e)
   {
      PSIBASE_LOG(psibase::loggers::generic::get(), error) << e.what();
   }
   return 1;
}
