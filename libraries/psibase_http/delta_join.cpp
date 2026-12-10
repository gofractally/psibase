#include <psibase/deltaJoin.hpp>

#include <psibase/deltaAttest.hpp>
#include <psibase/deltaProof.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/http_types.hpp>
#include <psibase/log.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaMerger.hpp>

#include <boost/asio/connect.hpp>
#include <boost/asio/io_context.hpp>
#include <boost/asio/ip/tcp.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/http.hpp>
#include <boost/beast/http/vector_body.hpp>
#include <boost/beast/websocket.hpp>
#include <psio/to_hex.hpp>

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <stdexcept>
#include <thread>
#include <variant>

namespace psibase::http
{
   namespace
   {
      namespace net   = boost::asio;
      namespace beast = boost::beast;
      namespace bhttp = beast::http;
      namespace ws    = beast::websocket;
      using error_code = boost::system::error_code;
      using Failed     = std::runtime_error;

      bool isLocal(std::string_view address)
      {
         return address.find('/') != std::string_view::npos;
      }

      // One operation on a context that runs nothing else: started, and
      // run to its end
      template <typename Start>
      error_code await(net::io_context& ioc, Start&& start)
      {
         std::optional<error_code> result;
         start([&](error_code ec, auto&&...) { result = ec; });
         ioc.restart();
         ioc.run();
         return result.value_or(error_code{net::error::operation_aborted});
      }

      template <typename Stream>
      void expire(Stream& stream, std::optional<std::chrono::milliseconds> timeout)
      {
         if (timeout)
            stream.expires_after(*timeout);
         else
            stream.expires_never();
      }

      void connect(net::io_context&                         ioc,
                   tcp_stream&                              stream,
                   const std::string&                       address,
                   std::optional<std::chrono::milliseconds> timeout)
      {
         const auto colon = address.rfind(':');
         if (colon == std::string::npos)
            throw Failed(address + ": not host:port, and not the path of a unix socket");
         auto host = address.substr(0, colon);
         if (host.size() >= 2 && host.front() == '[' && host.back() == ']')
            host = host.substr(1, host.size() - 2);
         error_code                ec;
         net::ip::tcp::resolver    resolver{ioc};
         const auto                endpoints = resolver.resolve(host, address.substr(colon + 1), ec);
         if (ec)
            throw Failed(address + ": " + ec.message());
         expire(stream, timeout);
         ec = await(ioc, [&](auto&& done) { stream.async_connect(endpoints, std::move(done)); });
         if (ec)
            throw Failed(address + ": " + ec.message());
         error_code ignored;
         stream.socket().set_option(net::ip::tcp::no_delay(true), ignored);
      }

      void connect(net::io_context&                         ioc,
                   local_stream&                            stream,
                   const std::string&                       address,
                   std::optional<std::chrono::milliseconds> timeout)
      {
         expire(stream, timeout);
         const auto ec = await(ioc, [&](auto&& done)
                               {
                                  stream.async_connect(
                                      net::local::stream_protocol::endpoint{address},
                                      std::move(done));
                               });
         if (ec)
            throw Failed(address + ": " + ec.message());
      }

      template <typename Stream>
      std::optional<std::vector<char>> get(const std::string&        address,
                                           const std::string&        host,
                                           const std::string&        target,
                                           std::chrono::milliseconds timeout)
      {
         net::io_context ioc;
         Stream          stream{ioc};
         connect(ioc, stream, address, timeout);
         bhttp::request<bhttp::empty_body> request{bhttp::verb::get, target, 11};
         request.set(bhttp::field::host, host);
         request.set(bhttp::field::connection, "close");
         stream.expires_after(timeout);
         auto ec =
             await(ioc, [&](auto&& done) { bhttp::async_write(stream, request, std::move(done)); });
         if (ec)
            throw Failed(address + ": " + ec.message());
         beast::flat_buffer                               buffer;
         bhttp::response_parser<bhttp::vector_body<char>> parser;
         // (a delta is as large as the largest block's writes)
         parser.body_limit(boost::none);
         stream.expires_after(timeout);
         ec = await(ioc, [&](auto&& done)
                    { bhttp::async_read(stream, buffer, parser, std::move(done)); });
         if (ec)
            throw Failed(address + target + ": " + ec.message());
         const auto status = parser.get().result_int();
         if (status == 200)
            return std::move(parser.get().body());
         if (status == 404)
            return std::nullopt;
         throw Failed(address + target + ": HTTP status " + std::to_string(status));
      }

      template <typename Stream>
      void runStream(state_delta::Join&                       join,
                     const std::string&                       address,
                     const std::string&                       host,
                     std::optional<std::chrono::milliseconds> readTimeout,
                     const state_delta::OnProgress&           progress)
      {
         net::io_context    ioc;
         ws::stream<Stream> socket{ioc};
         auto&              lowest = beast::get_lowest_layer(socket);
         connect(ioc, lowest, address, readTimeout);
         // (a delta is one message; the largest is as large as the
         // largest block's writes)
         socket.read_message_max(std::size_t{1} << 30);
         expire(lowest, readTimeout);
         auto ec = await(ioc, [&](auto&& done)
                         {
                            socket.async_handshake(host, std::string(stateDeltaStreamTarget),
                                                   std::move(done));
                         });
         if (ec)
            throw Failed(address + ": " + ec.message());
         const auto text = join.request().toText();
         socket.text(true);
         expire(lowest, readTimeout);
         ec = await(ioc, [&](auto&& done)
                    { socket.async_write(net::buffer(text), std::move(done)); });
         if (ec)
            throw Failed(address + ": " + ec.message());
         beast::flat_buffer buffer;
         for (;;)
         {
            buffer.clear();
            expire(lowest, readTimeout);
            ec = await(ioc, [&](auto&& done) { socket.async_read(buffer, std::move(done)); });
            if (ec == ws::error::closed)
            {
               const std::string reason{socket.reason().reason.c_str()};
               throw Failed(address + ": the node closed the stream" +
                            (reason.empty() ? std::string{} : ": " + reason));
            }
            if (ec)
               throw Failed(address + ": the stream ended before its end: " + ec.message());
            if (!socket.got_binary())
               continue;
            const auto bytes = buffer.cdata();
            bool       done  = false;
            try
            {
               done = join.frame({static_cast<const unsigned char*>(bytes.data()), bytes.size()},
                                 progress);
            }
            catch (std::exception& e)
            {
               throw Failed(address + ": " + e.what());
            }
            if (done)
               break;
         }
         // The joiner closes. (A node that does not answer the close is
         // not waited for.)
         lowest.expires_after(std::chrono::seconds(1));
         await(ioc, [&](auto&& done)
               { socket.async_close(ws::close_code::normal, std::move(done)); });
      }

      // The number of a block is the first four bytes of its id
      BlockNum blockNumOf(const Checksum256& id)
      {
         return (static_cast<BlockNum>(id[0]) << 24) | (static_cast<BlockNum>(id[1]) << 16) |
                (static_cast<BlockNum>(id[2]) << 8) | static_cast<BlockNum>(id[3]);
      }

      std::string upperHex(const Checksum256& id)
      {
         return psio::to_hex(id.begin(), id.end());
      }

      auto& logger()
      {
         return psibase::loggers::generic::get();
      }

      // (the test stages of a join: state_delta::pauseFor)
      using state_delta::pauseFor;
   }  // namespace

   std::shared_ptr<delta_stream_config> deltaStreamConfig(SharedDatabase               shared,
                                                          const std::filesystem::path& deltas,
                                                          std::chrono::milliseconds    headWait)
   {
      auto config    = std::make_shared<delta_stream_config>();
      config->outbox = state_delta::streamQueue + state_delta::streamOutbox;
      config->open   = [shared, deltas, headWait](std::string_view text)
      {
         // (what it throws is what the joiner is told)
         auto request = state_delta::Request::fromText(text);
         return delta_stream_config::run_type{
             [shared, deltas, headWait, request](const delta_stream_config::put_type&   put,
                                                 const delta_stream_config::alive_type& alive) mutable
             { state_delta::serve(shared, deltas, request, put, headWait, alive); }};
      };
      config->get = [shared, deltas](std::string_view rest)
      {
         // (a handle of the calling thread)
         auto handle = shared;
         return state_delta::adminRead(handle, deltas, rest);
      };
      config->proof = [shared](std::string_view rest)
      {
         // (a handle of the calling thread)
         auto handle = shared;
         return delta_proof::adminRead(handle, rest);
      };
      config->read = [] { return state_delta::streamMessagesRead(); };
      config->set      = [deltas] { return state_delta::setStatus(deltas); };
      config->attested = [shared, deltas]
      {
         // (a handle of the calling thread)
         auto handle = shared;
         return deltaAttest::status(handle, deltas);
      };
      return config;
   }

   std::string deltaAdminHost(std::string_view address, const std::optional<std::string>& given)
   {
      if (given)
         return *given;
      if (isLocal(address))
         return "x-admin.psibase.localhost";
      return "x-admin." + std::string(address);
   }

   std::optional<std::vector<char>> deltaHttpGet(const std::string&        address,
                                                 const std::string&        host,
                                                 const std::string&        target,
                                                 std::chrono::milliseconds timeout)
   {
      if (isLocal(address))
         return get<local_stream>(address, host, target, timeout);
      return get<tcp_stream>(address, host, target, timeout);
   }

   void deltaRunStream(state_delta::Join&                       join,
                       const std::string&                       address,
                       const std::string&                       host,
                       std::optional<std::chrono::milliseconds> readTimeout,
                       const state_delta::OnProgress&           progress)
   {
      if (isLocal(address))
         runStream<local_stream>(join, address, host, readTimeout, progress);
      else
         runStream<tcp_stream>(join, address, host, readTimeout, progress);
   }

   namespace
   {
      // The set a join was given has its checkpoint within a change of
      // consensus and cannot be joined from (state_delta::setWithinChange);
      // nothing was applied.
      struct WithinChange
      {
         BlockNum checkpoint = 0;
      };
   }  // namespace

   // One join to the block before `trusted`. `attested`: the only set
   // that is taken, the one of this checkpoint with this id, which the
   // header of `trusted` names. `setBefore`: a database with no state
   // takes the newest set from before this block (the set at it was
   // refused).
   using AttestedSet = std::optional<std::pair<BlockNum, Checksum256>>;
   static std::variant<DeltaJoined, WithinChange> joinFrom(SharedDatabase          shared,
                                                           const DeltaSync&        options,
                                                           const std::string&      address,
                                                           const std::string&      host,
                                                           const Checksum256&      trusted,
                                                           const AttestedSet&      attested,
                                                           std::optional<BlockNum> setBefore);

   namespace
   {
      // What `attested` found, when it is no attested set
      enum class NotFound
      {
         // The database has a state: the attested path is for an empty
         // one
         hasState,
         // The node has no attested set it can prove
         nothing,
         // The database holds an unfinished join and a state, and no
         // proof of an attested set: the join was begun with
         // `trusted-head`
         noProofKept,
      };
      using Found = std::variant<delta_proof::Attested, NotFound>;

      bool hasState(SharedDatabase& shared)
      {
         Database   database{shared, shared.getHead()};
         auto       reading = database.startRead();
         const auto status  = database.kvGet<StatusRow>(StatusRow::db, statusKey());
         return status && status->head;
      }

      delta_proof::Attested verified(const DeltaSync&     options,
                                     SharedDatabase       empty,
                                     const Checksum256&   genesis,
                                     const DeltaSetProof& proof)
      {
         if (!options.verifyProof)
            throw Failed("trusted-genesis is given and nothing to check a proof with");
         return options.verifyProof(std::move(empty), genesis, proof);
      }

      // A database that holds a join from an attested set that did not
      // finish, and has a state: the join is continued to the block the
      // set was proven by. The proof is the one the database kept when
      // the join began (delta_proof::keep); it is checked again from the
      // chain's first block as `trusted-genesis` names it now, so that a
      // database whose join was of another chain is refused and nothing
      // more is applied to it. (The check needs a database with no
      // state: an empty one beside the mark,
      // `join-unfinished.proof-check`, removed again.)
      Found unfinished(SharedDatabase& shared, const DeltaSync& options, const Checksum256& genesis)
      {
         std::optional<DeltaSetProof> proof;
         try
         {
            proof = delta_proof::kept(shared);
         }
         catch (std::exception& e)
         {
            throw Failed(std::string(joinUnfinishedOther) + ": " + e.what());
         }
         if (!proof)
            return NotFound::noProofKept;
         const auto      scratch = shared.root() / "join-unfinished.proof-check";
         std::error_code ignored;
         std::filesystem::remove_all(scratch, ignored);
         std::error_code ec;
         std::filesystem::create_directories(scratch, ec);
         if (ec)
            throw Failed(scratch.string() + ": " + ec.message());
         delta_proof::Attested      found;
         std::optional<std::string> refused;
         try
         {
            const std::uint64_t size = 32 * 1024 * 1024;
            SharedDatabase      empty{scratch, storage::database_config{size, size, size, size},
                                 storage::open_mode::resize};
            found = verified(options, std::move(empty), genesis, *proof);
         }
         catch (std::exception& e)
         {
            refused = e.what();
         }
         std::filesystem::remove_all(scratch, ignored);
         if (refused)
            throw Failed(std::string(joinUnfinishedOther) + ": " + *refused +
                         ". Nothing was applied");
         PSIBASE_LOG(logger(), info)
             << "Delta join: this database holds a join that did not finish: it is continued. "
                "ATTESTED: the delta set at block "
             << found.set.through << " is " << state_delta::hexOf(found.set.id) << "; block "
             << found.reveal << " " << state_delta::hexOf(found.revealId)
             << " names it (the proof the join began with, checked again from the chain's first "
                "block "
             << state_delta::hexOf(genesis) << ")";
         return found;
      }

      // Steps 1 and 2 of doc/consensus/delta-set-attestation.md, section
      // 5: asks the node for its proof of an attested delta set and
      // checks it from the chain's first block, on the joiner's own
      // database, which has no state then (the verify services of the
      // producers run in it; no state is written).
      //
      // `olderThan`: the newest the node can prove whose checkpoint is
      // before this block, not the newest of all.
      Found attested(SharedDatabase&         shared,
                     const DeltaSync&        options,
                     const std::string&      address,
                     const std::string&      host,
                     const Checksum256&      genesis,
                     std::optional<BlockNum> olderThan)
      {
         const bool state = hasState(shared);
         if (state && state_delta::joinIsUnfinished(shared.root()))
            return unfinished(shared, options, genesis);
         if (state)
            return NotFound::hasState;
         const auto which =
             olderThan ? "before/" + std::to_string(*olderThan) : std::string("newest");
         const auto bytes = deltaHttpGet(address, host, std::string(deltaSetProofTarget) + which);
         if (!bytes)
            return NotFound::nothing;
         DeltaSetProof proof;
         try
         {
            proof = exactPssz<DeltaSetProof>(std::span<const char>{*bytes});
         }
         catch (std::exception& e)
         {
            throw Failed(address + ": the proof of the attested delta set: " + e.what());
         }
         delta_proof::Attested found;
         try
         {
            found = verified(options, shared, genesis, proof);
         }
         catch (std::exception& e)
         {
            throw Failed(address + ": the proof of the attested delta set is refused: " + e.what() +
                         ". Nothing was applied");
         }
         // Kept, for the node that joins from this one: the one proof this
         // database, which has no state, keeps.
         delta_proof::keepAlone(shared, proof);
         // (for tests: the node this joins from goes on meanwhile)
         pauseFor("proof");
         PSIBASE_LOG(logger(), info)
             << "Delta join: ATTESTED: the delta set at block " << found.set.through << " is "
             << state_delta::hexOf(found.set.id) << "; block " << found.reveal << " "
             << state_delta::hexOf(found.revealId)
             << " names it and is irreversible (proven at block " << found.proven << ", "
             << found.changes << " changes of the producers from the chain's first block "
             << state_delta::hexOf(genesis) << ")";
         return found;
      }
   }  // namespace

   DeltaJoined deltaJoin(SharedDatabase shared, const DeltaSync& options)
   {
      if (!options.from)
      {
         if (options.trustedHead || options.trustedGenesis)
            throw Failed(
                "trusted-head or trusted-genesis is given without delta-sync-from: "
                "there is nothing to hold to it");
         return {};
      }
      const auto& address = *options.from;
      const auto  host    = deltaAdminHost(address, options.host);
      // A set whose checkpoint is within a change of consensus cannot be
      // joined from. The join falls back by itself to the newest set
      // before it (on the attested path: the newest before it the node
      // can prove), and fails only when the node has none (or not the
      // deltas after it). Each set that is taken is below the one that
      // was refused (state_delta::Join holds it to that), and there are
      // at most deltaMaxFallbacks of them in turn: this ends.
      std::optional<BlockNum> olderThan;
      std::uint32_t           fallbacks = 0;
      while (options.trustedGenesis)
      {
         const auto& genesis = *options.trustedGenesis;
         auto        found   = attested(shared, options, address, host, genesis, olderThan);
         if (const auto* set = std::get_if<delta_proof::Attested>(&found))
         {
            // The revealing block is the trusted block: the set is the
            // one its header names, and the headers after the set must
            // lead to it.
            auto result = joinFrom(shared, options, address, host, set->revealId,
                                   std::pair{set->set.through, set->set.id}, std::nullopt);
            if (auto* joined = std::get_if<DeltaJoined>(&result))
               return *joined;
            const auto checkpoint = std::get<WithinChange>(result).checkpoint;
            PSIBASE_LOG(logger(), warning)
                << "Delta join: the attested delta set at block " << checkpoint
                << " is within a change of the producers and cannot be joined from: nothing of "
                   "it was applied. The newest attested set before it is asked for";
            deltaFallBack(address, fallbacks, olderThan, checkpoint);
            olderThan = checkpoint;
            continue;
         }
         switch (std::get<NotFound>(found))
         {
            case NotFound::nothing:
               if (olderThan && !options.trustedHead)
                  throw Failed(
                      address + ": the attested delta set at block " + std::to_string(*olderThan) +
                      " is within a change of the producers and cannot be joined from, and the "
                      "node has no older attested set it can prove and give the blocks after. "
                      "Nothing was applied. A set attested after the change will do; with "
                      "--trusted-head the node's newest set that can be joined from is taken, "
                      "unattested");
               if (!options.trustedHead)
                  throw Failed(
                      address +
                      ": the node has no attested delta set it can prove from the chain's first "
                      "block (none is attested yet; or it joined by --trusted-head; or it joined "
                      "by an attested set and no later set is proven yet). Nothing was applied. "
                      "With --trusted-head the node's newest set before that block is taken, "
                      "unattested");
               PSIBASE_LOG(logger(), warning)
                   << "Delta join: " << address
                   << " has no attested delta set it can prove: trusted-head is used";
               break;
            case NotFound::hasState:
               if (!options.trustedHead)
               {
                  PSIBASE_LOG(logger(), info)
                      << "Delta join: the database has a state: an attested delta set is for an "
                         "empty database. It catches up by running blocks";
                  return DeltaJoined{.kind = DeltaJoined::hasState};
               }
               break;
            case NotFound::noProofKept:
               if (!options.trustedHead)
                  throw Failed(
                      "this database holds a join by deltas that did not finish, begun with "
                      "--trusted-head and not from an attested set: give the --trusted-head again "
                      "to continue it");
               break;
         }
         break;
      }
      if (!options.trustedHead)
         throw Failed(
             "delta-sync-from needs trusted-genesis or trusted-head: the id of the chain's first "
             "block, or of a block of the chain that the operator vouches for. Without one the "
             "chain would be the word of the node the deltas come from");
      const auto&             trusted = *options.trustedHead;
      std::optional<BlockNum> setBefore;
      for (;;)
      {
         auto result = joinFrom(shared, options, address, host, trusted, std::nullopt, setBefore);
         if (auto* joined = std::get_if<DeltaJoined>(&result))
            return *joined;
         const auto checkpoint = std::get<WithinChange>(result).checkpoint;
         PSIBASE_LOG(logger(), warning)
             << "Delta join: the delta set at block " << checkpoint
             << " is within a change of the producers and cannot be joined from: nothing of it "
                "was applied. The newest set before it is asked for";
         deltaFallBack(address, fallbacks, setBefore, checkpoint);
         setBefore = checkpoint;
      }
   }

   void deltaFallBack(const std::string&      address,
                      std::uint32_t&          fallbacks,
                      std::optional<BlockNum> before,
                      BlockNum                checkpoint)
   {
      ++fallbacks;
      if (before && checkpoint >= *before)
         throw Failed(address + ": the delta set is at block " + std::to_string(checkpoint) +
                      ", which is not below block " + std::to_string(*before) +
                      ", where a set was asked for from before: nothing of it is applied");
      if (fallbacks > deltaMaxFallbacks)
         throw Failed(address + ": " + std::to_string(deltaMaxFallbacks) +
                      " delta sets in turn, down to the one at block " +
                      std::to_string(checkpoint) +
                      ", are within a change of the producers and cannot be joined from: the "
                      "join is given up. Nothing was applied");
   }

   static std::variant<DeltaJoined, WithinChange> joinFrom(SharedDatabase          shared,
                                                           const DeltaSync&        options,
                                                           const std::string&      address,
                                                           const std::string&      host,
                                                           const Checksum256&      trusted,
                                                           const AttestedSet&      attested,
                                                           std::optional<BlockNum> setBefore)
   {
      using state_delta::Progress;
      const auto number = blockNumOf(trusted);
      if (number < 3)
         throw Failed("trusted-head " + upperHex(trusted) + " is block " + std::to_string(number) +
                      ": a block after the chain's first is needed");
      const auto         target  = number - 1;
      const auto         started = std::chrono::steady_clock::now();
      state_delta::Batch batch;
      if (const char* text = std::getenv("PSINODE_TEST_DELTA_JOIN_BATCH"))
         if (const auto deltas = std::strtoull(text, nullptr, 10); deltas > 0)
            batch.deltas = deltas;
      state_delta::Join join{std::move(shared),
                             {.fromSet     = true,
                              .trustedHead = trusted,
                              .batch       = batch,
                              .attested    = attested,
                              .setBefore   = setBefore}};
      const auto        from   = join.head();
      const bool        marked = join.isMarked();
      if (marked && from)
      {
         // The state of an unfinished join is of the chain the options
         // name, as far as the node the deltas come from can say: its
         // block of the head's number is the head. (Past the trusted
         // block the database's own block is held to it below.)
         const auto& [head, own] = *from;
         if (head >= 3 && head < number)
         {
            const auto bytes = deltaHttpGet(
                address, host,
                std::string(stateDeltaTarget) + std::to_string(head - 1) + "/next-header");
            std::optional<Checksum256> theirs;
            if (bytes)
            {
               try
               {
                  theirs = packedHeaderBlockId(*bytes);
               }
               catch (std::exception& e)
               {
                  throw Failed(address + ": the header of block " + std::to_string(head) + ": " +
                               e.what());
               }
            }
            if (theirs != std::optional{own})
               throw Failed(std::string(joinUnfinishedOther) + ": block " + std::to_string(head) +
                            " of it is " + upperHex(own) + ", and " + address + " has " +
                            (theirs ? upperHex(*theirs) : std::string("no such block")) +
                            ". Nothing was applied");
         }
         PSIBASE_LOG(logger(), info)
             << "Delta join: this database holds a join that did not finish, at block " << head
             << ": it is continued";
      }
      if (from)
      {
         const auto head = from->first;
         if (head >= number)
         {
            // The database is past the trusted block: it must have it.
            if (const auto own = join.blockIdOf(number); own && *own != trusted)
               throw Failed("block " + std::to_string(number) + " of this database is " +
                            upperHex(*own) + ", not the trusted block " + upperHex(trusted) +
                            ": this database is of another chain or another fork");
         }
         if (head >= target)
         {
            PSIBASE_LOG(logger(), info)
                << "Delta join: the database is at block " << head
                << ", at or past the block before the trusted block " << number
                << ": nothing to take";
            if (marked)
            {
               // (a join that ended and was stopped before its mark went)
               join.unmark();
               PSIBASE_LOG(logger(), info)
                   << "Delta join: the mark of a join that did not finish is removed: the "
                      "database is at the block the join was for";
            }
            return DeltaJoined{.kind = DeltaJoined::atTrusted, .head = head};
         }
         const auto behind = target - head;
         // (an unfinished join is continued by deltas however near it is:
         // what it applied is not yet tied to the trusted block)
         if (behind <= options.threshold && !marked)
         {
            PSIBASE_LOG(logger(), info)
                << "Delta join: the database is at block " << head << ", " << behind
                << " blocks before block " << target << ": within delta-sync-threshold ("
                << options.threshold << "), it catches up by blocks";
            return DeltaJoined{.kind = DeltaJoined::near, .behind = behind, .head = head};
         }
      }
      // The peer's block of the trusted block's number, before anything
      // is written here.
      const auto header =
          deltaHttpGet(address, host,
                       std::string(stateDeltaTarget) + std::to_string(target) + "/next-header");
      if (!header)
         throw Failed(address + ": the node does not have block " + std::to_string(number) +
                      ": its chain does not reach the trusted block " + upperHex(trusted) +
                      " (or it joined by deltas after that block). Nothing was applied");
      Checksum256 theirs;
      try
      {
         // (the id of the bytes the peer gave, and bytes that are exactly
         // a header)
         theirs = packedHeaderBlockId(*header);
         exactPssz<BlockHeader>(*header);
      }
      catch (std::exception& e)
      {
         throw Failed(address + ": the header of block " + std::to_string(number) + ": " +
                      e.what());
      }
      if (theirs != trusted)
         throw Failed(address + ": block " + std::to_string(number) + " of the node's chain is " +
                      upperHex(theirs) + ", not the trusted block " + upperHex(trusted) +
                      ": the node is on another chain or another fork. Nothing was applied");
      if (from)
         PSIBASE_LOG(logger(), info) << "Delta join: from block " << from->first << " to block "
                                     << target << " by the block deltas of " << address;
      else if (attested)
         PSIBASE_LOG(logger(), info)
             << "Delta join: an empty database; to block " << target
             << " by the attested delta set and the block deltas after it, from " << address;
      else
         PSIBASE_LOG(logger(), info)
             << "Delta join: an empty database; to block " << target << " by a delta set"
             << (setBefore ? " from before block " + std::to_string(*setBefore) : std::string{})
             << " and block deltas of " << address << ". UNATTESTED: the set is that node's word";
      auto lastLogged = std::chrono::steady_clock::now();
      auto due        = [&]
      {
         const auto now = std::chrono::steady_clock::now();
         if (now - lastLogged < std::chrono::seconds(10))
            return false;
         lastLogged = now;
         return true;
      };
      const state_delta::OnProgress progress = [&](const Progress& event)
      {
         switch (event.kind)
         {
            case Progress::set:
               PSIBASE_LOG(logger(), info)
                   << "Delta join: the delta set at block " << event.checkpoint << ", "
                   << state_delta::hexOf(event.id) << " (" << event.deltas << " deltas)";
               break;
            case Progress::chunk:
               if (due())
                  PSIBASE_LOG(logger(), info)
                      << "Delta join: delta " << event.entry + 1 << " of " << event.of
                      << " of the set, " << event.bytes << " bytes so far";
               pauseFor(event.entry == 0 ? "base" : "merged");
               break;
            case Progress::setWhole:
               pauseFor("set");
               break;
            case Progress::setApplied:
               PSIBASE_LOG(logger(), info)
                   << "Delta join: the delta set is applied: at block " << event.checkpoint;
               pauseFor("applied");
               break;
            case Progress::group:
               if (due())
                  PSIBASE_LOG(logger(), info)
                      << "Delta join: at block " << event.checkpoint << ", " << event.deltas
                      << " block deltas applied";
               pauseFor("tail");
               break;
         }
      };
      try
      {
         deltaRunStream(join, address, host, deltaReadTimeout, progress);
      }
      catch (std::exception&)
      {
         // Nothing of that set was applied: the caller takes an older one.
         if (const auto checkpoint = join.withinChange(); checkpoint && !join.head())
            return WithinChange{*checkpoint};
         throw;
      }
      std::vector<std::string> notes;
      state_delta::Synced      synced;
      try
      {
         synced = join.finish(notes);
      }
      catch (std::exception& e)
      {
         throw Failed(address + ": " + e.what());
      }
      const auto head = synced.head ? synced.head->first : 0;
      if (head != target)
         throw Failed(address + ": the stream ended at block " + std::to_string(head) +
                      ", before block " + std::to_string(target) +
                      ", the block before the trusted block");
      // The join is at the block it was for, and every header after what
      // it applied led to the trusted block: the state is one a node
      // starts on, and Join::finish has removed the mark.
      {
         char seconds[32];
         std::snprintf(seconds, sizeof(seconds), "%.1f",
                       std::chrono::duration<double>(std::chrono::steady_clock::now() - started)
                           .count());
         std::string set;
         if (synced.set)
            set = "; the delta set at block " + std::to_string(synced.set->checkpoint) + " (" +
                  std::to_string(synced.set->deltas) + " deltas, " +
                  std::to_string(synced.set->bytes) + " bytes)";
         PSIBASE_LOG(logger(), info)
             << "Delta join: at block " << head << " in " << seconds << " s" << set << "; "
             << synced.deltas << " block deltas, " << synced.deltaBytes
             << " bytes. The trusted block " << upperHex(trusted) << " is run next, from a peer";
      }
      DeltaJoined result{.kind = DeltaJoined::joined, .head = head, .deltas = synced.deltas};
      if (synced.set)
         result.fromSet = synced.set->checkpoint;
      return result;
   }
}  // namespace psibase::http
