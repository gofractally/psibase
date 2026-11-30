#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/UiEvent.hpp>
#include <vector>

namespace LocalService
{
   // The history index of a node (gofractally/psibase#2311, section 4).
   //
   // The node gives this service the history events of each block that
   // becomes the head, on a thread of its own, off the chain's: the chain
   // thread only hands the block's buffer over. What is kept is the node's
   // own (the subjective database): it is outside consensus and a node that
   // serves no history does not run this.

   /// One history event: the event's body as a subscriber is sent it, and
   /// who may read it, which is stored with it so that a query applies the
   /// rule the live stream applied.
   struct HistoryEvent
   {
      std::uint32_t          blockNum = 0;
      /// Its position among the history events of its block
      std::uint32_t          index = 0;
      psibase::AccountNumber service;
      /// The kind bits and the event bit
      std::uint64_t type = 0;
      /// Anybody the node serves may read it
      bool isPublic = false;
      /// Otherwise: these accounts, and nobody else
      std::vector<psibase::AccountNumber> readers;
      std::vector<char>                   data;
      using Key = psibase::CompositeKey<&HistoryEvent::blockNum, &HistoryEvent::index>;
      PSIO_REFLECT(HistoryEvent, blockNum, index, service, type, isPublic, readers, data)
   };
   using HistoryEventTable = psibase::Table<HistoryEvent, HistoryEvent::Key{}>;
   PSIO_REFLECT_TYPENAME(HistoryEventTable)

   /// What an account may read, by service, in order: one row for each
   /// reader of each event. (The empty account: the public events.)
   struct HistoryOfReader
   {
      psibase::AccountNumber reader;
      psibase::AccountNumber service;
      std::uint32_t          blockNum = 0;
      std::uint32_t          index    = 0;
      using Key = psibase::CompositeKey<&HistoryOfReader::reader,
                                        &HistoryOfReader::service,
                                        &HistoryOfReader::blockNum,
                                        &HistoryOfReader::index>;
      PSIO_REFLECT(HistoryOfReader, reader, service, blockNum, index)
   };
   using HistoryOfReaderTable = psibase::Table<HistoryOfReader, HistoryOfReader::Key{}>;
   PSIO_REFLECT_TYPENAME(HistoryOfReaderTable)

   /// How far the index is, and what it was not given.
   struct HistoryStatus
   {
      std::uint32_t        blockNum = 0;
      psibase::Checksum256 blockId  = {};
      std::uint64_t        events   = 0;
      /// The node went on without the index at least once: after this
      /// block some events are not in it. 0: never.
      std::uint32_t missedAfter = 0;
      PSIO_REFLECT(HistoryStatus, blockNum, blockId, events, missedAfter)
   };
   using HistoryStatusTable = psibase::Table<HistoryStatus, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(HistoryStatusTable)

   /// - `onEvents`: called by the node and by nobody else, once for each
   ///   block that became the head, each change of head and each gap, in
   ///   order. One database transaction each.
   /// - `GET /status`, `GET /events?after=<block>&limit=<n>`: node
   ///   administrators only. (Queries for accounts are not built: they
   ///   have to decide, as the socket does, whose token reads which
   ///   service.)
   struct XHistory : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-history"};
      using Subjective =
          psibase::SubjectiveTables<HistoryEventTable, HistoryOfReaderTable, HistoryStatusTable>;

      void onEvents(psibase::EventConsumerMessage message);
      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;
   };
   PSIO_REFLECT(XHistory,
                method(onEvents, message, maxDynamicData(0xffffffff)),
                method(serveSys, request, socket))
   PSIBASE_REFLECT_TABLES(XHistory, XHistory::Subjective)
}  // namespace LocalService
