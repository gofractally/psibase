#pragma once

#include <boost/dynamic_bitset.hpp>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <psibase/SocketInfo.hpp>
#include <psibase/check.hpp>
#include <psibase/db.hpp>
#include <span>
#include <vector>

namespace psibase
{
   struct Sockets;
   struct AutoCloseSocket;
   struct UsageRecord;
   struct UiEventSink;

   struct CloseLock
   {
     public:
      CloseLock(CloseLock&&);
      CloseLock(const CloseLock&);
      ~CloseLock();
      explicit operator bool() const;

     private:
      friend class Sockets;
      CloseLock(Sockets* self, AutoCloseSocket* socket);
      Sockets*     self;
      std::int32_t socket;
   };

   // The head block of a run: the block whose state the run reads
   // (gofractally/psibase#2357).
   struct BlockStamp
   {
      BlockNum    blockNum = 0;
      Checksum256 blockId  = {};
      // Not 0 when the run is the callback of a transaction that was
      // applied in a block being executed: the number of that block. It
      // has no id yet. The transaction is in this block, not in
      // `blockNum`, and its effect is in the state from this block on.
      BlockNum inBlock = 0;
   };
   // Looks the head of the sending run up. Only a socket that reports it
   // calls this, and only while it is being sent to; the others (peers,
   // the log) cost the run nothing. Empty before the chain has a block.
   using HeadBlock = std::function<std::optional<BlockStamp>()>;

   struct Socket
   {
      ~Socket();
      virtual void       send(Writer&, std::span<const char>, std::uint32_t flags) = 0;
      /// What a service's socketSend calls: `send`, with the means to ask
      /// for the head block of the run that is sending (null if the sender
      /// is not a run). A socket that says which block its answers were
      /// read at (an HTTP request's) overrides this; the others have no
      /// use for the block. `head` is valid only during the call.
      virtual void sendAt(Writer&               writer,
                          std::span<const char> data,
                          std::uint32_t         flags,
                          const HeadBlock*      head);
      virtual bool       canAutoClose() const;
      virtual bool       supportsP2P() const;
      virtual SocketInfo info() const = 0;
      /// What UI events for this socket are given to, if it can be sent
      /// any (gofractally/psibase#2311).
      virtual std::shared_ptr<UiEventSink> uiEventSink();

      /// Called on shutdown after the io_context is stopped, but
      /// before it is destroyed. This should destroy all callbacks
      /// held by the socket.
      virtual void abandon() noexcept;

      void remove(Writer& writer);
      void writeInfo(Writer& writer);

      // Usage metering (gofractally/psibase#2270): the record that what
      // this socket carries is charged to; null if nothing is. It can be
      // replaced while the socket is in use (a request that turns out to be
      // authenticated, a websocket that becomes a peer connection), from
      // another thread than the one that sends, hence the lock.
      std::shared_ptr<UsageRecord> usage() const;
      void                         setUsage(std::shared_ptr<UsageRecord> record);
      // The record, unless it is `same` (then null, and nothing is copied)
      std::shared_ptr<UsageRecord> usageUnless(const UsageRecord* same) const;

      std::int32_t           id;
      bool                   closed = false;
      std::weak_ptr<Sockets> weak_sockets;

     private:
      mutable std::mutex           usageMutex;
      std::shared_ptr<UsageRecord> usageRecord;
   };

   struct SocketAutoCloseSet;

   struct AutoCloseSocket : Socket
   {
      virtual bool canAutoClose() const override;
      /// \pre closed is true
      /// \pre closeLocks == 0
      /// \pre either forceClose or autoClosing is true
      ///
      /// Once this starts, any attempt to acquire a close lock or change
      /// notifyClose or autoClose will fail
      ///
      /// This MUST NOT run wasm directly. It should post its work to
      /// the execution context associated with the socket:
      /// - If notifyClose is set, call x-http::recv(id),
      /// - call this->remove
      /// - If required by the socket, send an error
      /// - Shutdown and close the socket
      /// - Clean up all remaining shared_ptrs
      virtual void onClose(const std::optional<std::string>& message) noexcept = 0;
      virtual void enableP2P(std::function<void(const std::shared_ptr<net::connection_base>&)>);
      /// Called when the recv lock is acquired asynchronously. This
      /// should post to an appropriate executor. It MUST NOT run
      /// wasm directly.
      virtual void onLock(CloseLock&&);
      /// Replaces this socket with another socket, preserving socket flags.
      /// - Pending asyncClose and lockRecv are not preserved, because
      ///   they depend on the underlying socket.
      void          replace(Writer& writer, std::shared_ptr<AutoCloseSocket>&& other);
      bool          forceClose  = false;
      bool          notifyClose = false;
      bool          autoClosing = false;
      bool          receiving   = false;
      std::uint16_t closeLocks  = 0;
      bool          pendingRecv = false;
   };

   struct SocketChange
   {
      std::shared_ptr<AutoCloseSocket> socket;
      static const std::uint32_t       setP2PFlag = 16;

      std::uint32_t mask;
      std::uint32_t value;
   };

   struct SocketAutoCloseSet
   {
      std::set<std::int32_t> sockets;
      void close(Writer& writer, Sockets& sockets, const std::optional<std::string>& message = {});
      bool owns(Sockets& sockets, const std::shared_ptr<AutoCloseSocket>& sock);
      ~SocketAutoCloseSet();
   };

   struct Sockets : std::enable_shared_from_this<Sockets>
   {
      SharedDatabase                       sharedDb;
      std::vector<std::shared_ptr<Socket>> sockets;
      boost::dynamic_bitset<>              available;
      bool                                 stopped = false;
      std::mutex                           mutex;
      explicit Sockets(SharedDatabase sharedDb);
      void         shutdown();
      // `head`: gives the head block of the run that sends, if it is a run
      std::int32_t send(Writer&               writer,
                        std::int32_t          fd,
                        std::span<const char> buf,
                        std::uint32_t         flags,
                        const HeadBlock*      head = nullptr);
      void         add(Writer&                        writer,
                       const std::shared_ptr<Socket>& socket,
                       SocketAutoCloseSet*            owner = nullptr,
                       Database*                      db    = nullptr);
      void         set(Writer& writer, std::int32_t fd, const std::shared_ptr<Socket>& socket);
      void         remove(Writer& writer, const std::shared_ptr<Socket>& socket, Database* db);
      std::int32_t setFlags(std::int32_t               socket,
                            std::uint32_t              mask,
                            std::uint32_t              value,
                            SocketAutoCloseSet*        owner,
                            std::vector<SocketChange>* diff);

      std::int32_t enableP2P(std::int32_t               socket,
                             SocketAutoCloseSet*        owner,
                             std::vector<SocketChange>* diff,
                             std::function<void(const std::shared_ptr<net::connection_base>&)>);
      /// The socket with this id, if there is one (usage metering).
      std::shared_ptr<Socket> get(std::int32_t fd);
      /// Marks a socket for closing. This is irreversible and cannot
      /// be affected directly by WASM. This should be called when
      /// the socket is closed at the remote end, when there is an
      /// error, or when other conditions on the host cause the
      /// connection to be closed.
      void asyncClose(AutoCloseSocket& socket);

      /// Prevents the socket from being closed
      CloseLock lockClose(const std::shared_ptr<AutoCloseSocket>& socket);
      /// This will either return an acquired lock or cause onLock to be
      /// called as soon as the lock can be acquired. If the socket is
      /// closed, onLock might never be called.
      CloseLock lockRecv(const std::shared_ptr<AutoCloseSocket>& socket);
      void      setOwner(CloseLock&& l, SocketAutoCloseSet* owner);
      bool      applyChanges(std::vector<SocketChange>&& diff,
                             SocketAutoCloseSet*         owner,
                             const DatabaseCallbacks*    callbacks);
   };

}  // namespace psibase
