#pragma once
#include <catch2/catch_tostring.hpp>
#include <iostream>
#include <map>
#include <psibase/Actor.hpp>
#include <psibase/Memo.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/claims.hpp>
#include <psibase/crypto.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/printedBytes.hpp>
#include <psibase/trace.hpp>
#include <psio/to_hex.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/BillingInterface.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>
#include "services/system/Transact.hpp"

#include <fcntl.h>

namespace psibase
{
   using KeyPair = std::pair<SystemService::AuthSig::SubjectPublicKeyInfo,
                             SystemService::AuthSig::PrivateKeyInfo>;
   using KeyList = std::vector<KeyPair>;

   std::string show(bool include, TransactionTrace t);

   /// What action `num` of the transaction returned: the transaction
   /// service returns its actions' results, one entry per action, as the
   /// result of the transaction's root call (empty when no action returned
   /// anything). This does not look at the nested traces, so it is the
   /// same whether or not the node keeps them (gofractally/psibase#2311).
   inline std::vector<char> actionResult(const TransactionTrace& t, size_t num)
   {
      check(!t.actionTraces.empty(), "TransactionTrace has no actions");
      const auto& packed = t.actionTraces.back().rawRetval;
      if (packed.empty())
         return {};
      using Results = std::vector<std::vector<char>>;
      check(psio::validate_pssz<Results>(packed).ok(), "malformed transaction result");
      auto results = psio::from_pssz<Results>(psio::trusted{packed});
      check(num < results.size(), "the transaction has no such action");
      return std::move(results[num]);
   }

   /**
    * Validates the status of a transaction.  If expectedExcept is "", then the
    * transaction should succeed.  Otherwise it represents a string which should be
    * part of the error message.
    */
   void expect(TransactionTrace t, const std::string& expected = "", bool always_show = false);

   class TraceResult
   {
     public:
      TraceResult(TransactionTrace&& t);
      bool succeeded();
      bool failed(std::string_view expected);
      //bool diskConsumed(const std::vector<std::pair<AccountNumber, int64_t>>& consumption);

      const TransactionTrace& trace() { return _t; }

     protected:
      TransactionTrace _t;
   };

   /// The trace of an action and the value it returned
   ///
   /// The test is the caller of the action: it reads the result as a caller
   /// does, validated. A service writes its result with the fast write, so
   /// what refuses a result outside the method's `returns(...)` is this
   /// read. A refused result leaves the transaction as it was (it
   /// succeeded): `resultError()` says why the value was refused and
   /// `returnVal()` aborts.
   template <typename ReturnType>
   class Result : public TraceResult
   {
     public:
      /// Validates `bytes` and decodes them into the value
      using Decode = psio::codec_status (*)(std::span<const char> bytes, ReturnType& value);

      /// The result of method `I` of `T`, with everything its `returns(...)`
      /// states (`psio::decode_method_result`)
      template <typename T, std::size_t I>
         requires std::same_as<ReturnType, psio::method_result_t<T, I>>
      static psio::codec_status decodeMethod(std::span<const char> bytes, ReturnType& value)
      {
         return psio::decode_method_result<T, I>(bytes, value);
      }

      Result(TransactionTrace&& t, Decode decode)
          : TraceResult(std::forward<TransactionTrace>(t)), _return(std::nullopt)
      {
         if (!_t.error.has_value())
         {
            // Every value has an encoding, and an empty optional's is no
            // bytes at all: the size says nothing about whether the action
            // returned.
            ReturnType value{};
            if (auto status = decode(actionResult(_t, 0), value); status.ok())
               _return = std::move(value);
            else
               _resultError = std::string("value returned was not serialized as expected: ") +
                              std::string(status.error().what);
         }
      }

      /// Why the returned bytes are not a result of the method; empty if they
      /// are one, or if the action failed
      const std::optional<std::string>& resultError() const { return _resultError; }

      ReturnType returnVal()
      {
         if (_t.error.has_value())
         {
            show(true, _t);
         }

         if (_return.has_value())
         {
            return (*_return);
         }
         else
         {
            check(false, _resultError ? *_resultError
                                      : std::string("Action aborted, no return value"));
            return ReturnType();  // Silence compiler warning
         }
      }

     private:
      std::optional<ReturnType>  _return;
      std::optional<std::string> _resultError;
   };

   template <>
   class Result<void> : public TraceResult
   {
     public:
      Result(TransactionTrace&& t) : TraceResult(std::forward<TransactionTrace>(t)) {}
   };

   struct DatabaseConfig
   {
      std::uint64_t hotBytes  = 1ull << 27;
      std::uint64_t warmBytes = 1ull << 27;
      std::uint64_t coolBytes = 1ull << 27;
      std::uint64_t coldBytes = 1ull << 27;
   };

   template <typename T>
   concept HttpRequestBody = requires(const T& t) {
      { t.contentType() } -> std::convertible_to<std::string>;
      { t.body() } -> std::convertible_to<std::vector<char>>;
   };

   template <typename T>
   concept HttpReplyBody = requires(std::vector<char>&& t) {
      { T::contentType() } -> std::convertible_to<std::string>;
      { T::unpack(std::move(t)) };
   };

   struct GraphQLBody
   {
      std::string       contentType() const { return "application/graphql"; }
      std::vector<char> body() const { return {text.begin(), text.end()}; }
      std::string_view  text;
   };

   template <typename T>
   struct PsszBody
   {
      static std::string  contentType() { return "application/octet-stream"; }
      std::vector<char>   body() const { return psio::to_pssz(value); }
      static PsszBody unpack(std::vector<char> data) { return {psio::from_pssz<T>(data)}; }
      T                   value;
   };

   template <typename T>
   struct JsonBody
   {
      static std::string contentType() { return "application/json"; }
      std::vector<char>  body() const
      {
         std::vector<char> result;
         psio::to_ijson(value, result);
         return result;
      }
      static JsonBody unpack(std::vector<char> data)
      {
         return {psio::from_ijson<T>(std::span<const char>{data})};
      }
      T value;
   };

   struct EmptyBody
   {
      std::string       contentType() const { return {}; }
      std::vector<char> body() const { return {}; }
   };

   template <typename R>
   R unpackReply(HttpReply&& response)
   {
      if constexpr (std::is_convertible_v<HttpReply, R>)
      {
         return std::move(response);
      }
      else
      {
         if (response.status != HttpStatus::ok)
         {
            if (response.contentType == "text/html" || response.contentType == "text/plain")
            {
               abortMessage(std::to_string(static_cast<std::uint16_t>(response.status)) + " " +
                            std::string(response.body.begin(), response.body.end()));
            }
            else
            {
               abortMessage("Request returned " +
                            std::to_string(static_cast<std::uint16_t>(response.status)));
            }
         }
         if constexpr (HttpReplyBody<R>)
         {
            if (response.contentType != R::contentType())
               abortMessage("Wrong Content-Type " + response.contentType);
            return R::unpack(std::move(response.body));
         }
         else
         {
            if (response.contentType == "application/json")
               return JsonBody<R>::unpack(std::move(response.body)).value;
            else
               abortMessage("Wrong Content-Type " + response.contentType);
         }
      }
   }

   struct AsyncHttpReply
   {
      std::int32_t             fd;
      std::optional<HttpReply> poll();
      template <typename R>
      std::optional<R> poll()
      {
         if (auto reply = poll())
         {
            return unpackReply<R>(std::move(*reply));
         }
         else
         {
            return {};
         }
      }
      template <typename R = HttpReply>
      R get()
      {
         auto reply = poll();
         if (!reply)
            abortMessage("HTTP response not available");
         return unpackReply<R>(std::move(*reply));
      }
   };

   class HttpRequestBuilder
   {
     public:
      HttpRequestBuilder(AccountNumber account = {}, std::vector<HttpHeader> headers = {})
          : _account(account), _headers(headers)
      {
      }
      template <typename Self>
      Self&& header(this Self&& self, HttpHeader header)
      {
         self._headers.push_back(std::move(header));
         return std::forward<Self>(self);
      }
      template <typename Self>
      Self&& header(this Self&& self, std::string_view name, std::string_view value)
      {
         self._headers.push_back({std::string{name}, std::string{value}});
         return std::forward<Self>(self);
      }
      template <typename Self>
      Self&& auth_bearer(this Self&& self, std::string_view token)
      {
         self._headers.push_back({"Authorization", std::format("Bearer {}", token)});
         return std::forward<Self>(self);
      }
      template <typename Self>
      Self&& account(this Self&& self, AccountNumber account)
      {
         self._account = account;
         return std::forward<Self>(self);
      }

      struct Default
      {
      };

      template <typename R = Default, typename Self>
      decltype(auto) get(this Self&&             self,
                         std::string_view        target,
                         std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(AccountNumber{}, "GET", target,
                                                             EmptyBody{}, std::move(headers));
      }
      template <typename R = Default, typename Self>
      decltype(auto) get(this Self&&             self,
                         AccountNumber           account,
                         std::string_view        target,
                         std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(account, "GET", target, EmptyBody{},
                                                             std::move(headers));
      }
      template <typename R = Default, typename Self, typename T>
      decltype(auto) post(this Self&&             self,
                          AccountNumber           account,
                          std::string_view        target,
                          const T&                body,
                          std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(account, "POST", target, body,
                                                             std::move(headers));
      }
      template <typename R = Default, typename Self, typename T>
      decltype(auto) post(this Self&&             self,
                          std::string_view        target,
                          const T&                body,
                          std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(AccountNumber{}, "POST", target, body,
                                                             std::move(headers));
      }
      template <typename R = Default, typename Self, typename T>
      decltype(auto) put(this Self&&             self,
                         AccountNumber           account,
                         std::string_view        target,
                         const T&                body,
                         std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(account, "PUT", target, body,
                                                             std::move(headers));
      }
      template <typename R = Default, typename Self, typename T>
      decltype(auto) put(this Self&&             self,
                         std::string_view        target,
                         const T&                body,
                         std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(AccountNumber{}, "PUT", target, body,
                                                             std::move(headers));
      }

      template <typename R = Default, typename Self>
      decltype(auto) request(this Self&&             self,
                             std::string_view        method,
                             std::string_view        target,
                             std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(AccountNumber{}, method, target,
                                                             EmptyBody{}, std::move(headers));
      }

      template <typename R = Default, typename Self>
      decltype(auto) request(this Self&&             self,
                             AccountNumber           account,
                             std::string_view        method,
                             std::string_view        target,
                             std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(account, method, target, EmptyBody{},
                                                             std::move(headers));
      }

      template <typename R = Default, typename Self, typename T>
      decltype(auto) request(this Self&&             self,
                             std::string_view        method,
                             std::string_view        target,
                             const T&                body,
                             std::vector<HttpHeader> headers = {})
      {
         return std::forward<Self>(self).template request<R>(AccountNumber{}, method, target, body,
                                                             std::move(headers));
      }

      template <typename R = Default, typename T>
      auto request(AccountNumber           account,
                   std::string_view        method,
                   std::string_view        target,
                   const T&                body,
                   std::vector<HttpHeader> headers = {})
      {
         decltype(auto) wrapped = wrapBody(body);
         return HttpRequest{.host = buildHost(account),
                            .method{method},
                            .target{target},
                            .contentType = wrapped.contentType(),
                            .headers     = buildHeaders(std::move(headers)),
                            .body        = wrapped.body()};
      }

     private:
      template <typename T>
      decltype(auto) wrapBody(const T& body)
      {
         return JsonBody<const T&>(body);
      }
      template <HttpRequestBody T>
      decltype(auto) wrapBody(const T& body)
      {
         return body;
      }
      std::string buildHost(AccountNumber account)
      {
         if (account == AccountNumber{})
            account = _account;
         if (account == AccountNumber{})
            return "psibase.io";
         else
            return account.str() + ".psibase.io";
      }
      std::vector<HttpHeader> buildHeaders(std::vector<HttpHeader>&& extra)
      {
         if (_headers.empty())
            return std::move(extra);
         else
         {
            auto result = _headers;
            result.insert(result.begin(), std::move_iterator{extra.begin()},
                          std::move_iterator{extra.end()});
            return result;
         }
      }
      AccountNumber           _account;
      std::vector<HttpHeader> _headers;
   };
   class HttpClient;
   struct PackagedService;

   /**
    * Manages a chain.
    * The test chain uses simulated time.
    */
   class TestChain
   {
     private:
      uint32_t                          id;
      std::optional<psibase::StatusRow> status;
      bool                              producing        = false;
      std::map<AccountNumber, uint32_t> sequences;  // nextSequence: the last given
      bool                              isAutoBlockStart = true;
      bool                              isAutoRun        = true;
      bool                              isPublicChain;

      explicit TestChain(uint32_t chain_id,
                         bool     clone,
                         bool     pub       = true,
                         bool     init      = true,
                         bool     writeable = true);
      void setSignature(BlockNum blockNum, std::vector<char> sig);

     public:
      // Clones the chain
      TestChain(const TestChain&, bool pub);
      /**
       * Creates a new temporary chain.
       *
       * @param pub If this is the only public chain, it will be automatically
       * selected.
       */
      explicit TestChain(const DatabaseConfig&, bool pub = true);
      /**
       * Opens a chain.
       *
       * @param flags must include at least either O_RDONLY or O_RDWR, and
       * can also contain O_CREAT, O_EXCL, and O_TRUNC.
       */
      TestChain(std::string_view      path,
                int                   flags = O_CREAT | O_RDWR,
                const DatabaseConfig& cfg   = {},
                bool                  pub   = true);
      TestChain(uint64_t hot_bytes  = 1ull << 27,
                uint64_t warm_bytes = 1ull << 27,
                uint64_t cool_bytes = 1ull << 27,
                uint64_t cold_bytes = 1ull << 27);
      virtual ~TestChain();

      TestChain& operator=(const TestChain&) = delete;

      static std::string defaultPackageDir();

      /**
       * Boots the chain.
       */
      void boot(const std::vector<std::string>& names, bool installUI);

      /**
       * Installs a package on a booted chain. The chain must be the selected
       * chain: the package's postinstall actions are packed with the schemas
       * installed on the selected chain.
       */
      void install(const PackagedService& package, bool installUI = true);

      /**
       * By default, the TestChain will automatically advance blocks.
       * When autoBlockStart is disabled, the the chain will only advance blocks manually.
       * To manually advance a block, you must call startBlock.
       *
       * @param enable Whether the chain should automatically advance blocks.
       */
      void setAutoBlockStart(bool enable);

      /**
       * By default the TestChain will automatically process
       * the run table and transactions provided by services.
       * When autoRun is disabled, the chain will only run
       * them manually.
       */
      void setAutoRun(bool enable);

      /**
       * Start a new pending block.  If a block is currently pending, finishes it first.
       * May push additional blocks if any time is skipped.
       *
       * @param skip_milliseconds The amount of time to skip in addition to the 1s block time,
       * in milliseconds. It must be a multiple of 1000: a block's time is a whole number of
       * seconds, and a part of a second is refused ("a block's time must be a whole number of
       * seconds"), not rounded.
       */
      void startBlock(int64_t skip_miliseconds = 0);

      /// The time as RFC 3339 text. A fraction of zeros is taken; a part of a second of up
      /// to six digits is refused with the same text; a text that is no time, or one with a
      /// non-zero digit after the sixth, with "bad time".
      void startBlock(std::string_view time);

      void startBlock(BlockTime tp);

      /// A time that counts seconds in 64 bits (a transaction's expiration, or a block time
      /// plus some seconds). Outside what a block's time can hold it is refused ("a block's
      /// time must be within 1970 to 2106"); it is never wrapped into the range.
      void startBlock(TimePointSec tp);

      /**
       * Finish the current pending block.  If no block is pending, creates an empty block.
       */
      void finishBlock();

      /**
       * Pushes a block given as the row a block log stores it in (what
       * kvGetRaw(DbId::blockLog, key of the block number) returns on a
       * chain that has the block). The row is taken as a node takes a row
       * of a block log: refused unless its header and every part are
       * exactly their packing, the block's id is the hash of the header's
       * bytes as they lie in the row, and the block is run on this
       * chain's head: it must follow the head and running it must give
       * that id. A block being built is finished first. A row has no
       * producer's signature and none is checked. A row that is refused
       * ends the test, as any call a chain cannot do. Returns the id.
       */
      Checksum256 pushStoredBlock(std::span<const char> row);

      /// The UI and history events (gofractally/psibase#2311) of the blocks
      /// finished since this was last called, in the order they were
      /// emitted, each with its block: what a node would deliver, to
      /// whoever the audience of each allows. Group them by blockNum to
      /// get what a subscriber receives per block. The block being built
      /// is not included until it is finished.
      std::vector<EmittedEvent> takeEvents();

      template <typename F>
      void finishBlock(F&& sign)
      {
         finishBlock();
         auto               status = kvGet<StatusRow>(StatusRow::db, statusKey()).value();
         const auto&        head   = status.head.value();
         BlockSignatureInfo preimage{head};
         setSignature(head.header.blockNum, sign(static_cast<std::span<const char>>(preimage)));
      }

      /*
       * Set the reference block of the transaction to the head block.
       */
      void fillTapos(Transaction& t, uint32_t expire_sec = 2) const;

      /// Makes `t` a sequenced transaction (gofractally/psibase#2512): its
      /// `expiration` carries `sequence`, a number of the account that
      /// sends its first action, and it names the head as its reference
      /// block.
      void fillTaposSequenced(Transaction& t, uint32_t sequence) const;

      /// The next sequence to sign for `account` on this chain: the time of
      /// the block being built in seconds, or one above the last this
      /// function gave for the account, whichever is higher
      /// (`Chain::next_sequence` of the Rust tester). Nothing is asked of
      /// the chain: a burst for one account runs ahead of the block's time.
      uint32_t nextSequence(AccountNumber account);

      /*
       * Creates a transaction.
       */
      Transaction makeTransaction(std::vector<Action>&& actions    = {},
                                  uint32_t              expire_sec = 2) const;

      /// The hash of the code `account` holds on this chain now: all 32
      /// bytes of the hash its code row names, the hash of the code as it
      /// is stored. Nothing where the account holds no code. It is read
      /// from the chain, and never worked out from a module (the same
      /// module compressed another way is other code with another hash).
      /// The twin of the Rust tester's `Chain::code_hash_of`.
      std::optional<Checksum256> codeHashOf(AccountNumber account);

      /// THE CLAIM A TRANSACTION CARRIES FOR A PUBLIC KEY, as whoever signs
      /// reads it from this chain: the hash of the code that the default
      /// checker account of the key's type holds now (psibase/verifier.hpp,
      /// `requireVerifierFor`), and the key, the DER bytes of its
      /// SubjectPublicKeyInfo.
      ///
      /// NEVER THE CHECKER ACCOUNT'S NUMBER: a claim that names the account
      /// counts for no key (doc/consensus/claims-build.md, 3.3 and 3.4).
      /// `signTransaction` and `signLogin` form their claims here, and a
      /// test that builds a transaction by hand takes its claims from here.
      ///
      /// IT IS THE HASH OF THE DEFAULT CHECKER'S CODE AS IT IS NOW, not the
      /// hash a key was stored with. For a key stored before the checker's
      /// account was given other code, or stored with another checker
      /// (`verify-br1`), the account's record holds another hash than this
      /// claim names: the auth service does not take the claim, and the
      /// transaction is refused with `Authorization for ... failed` (a
      /// sign-in with `Login failed`), which names no hash. A test that
      /// means such a key forms its claim from the hash in the record.
      ///
      /// Aborts where no verify service takes the key, or the checker's
      /// account holds no code on this chain. The twin of the Rust tester's
      /// `Chain::key_claim`.
      Claim keyClaim(std::span<const unsigned char> key);
      Claim keyClaim(std::span<const char> key);

      /**
       * Signs a transaction with the provided keys. Each key's claim is
       * `keyClaim` of it.
       */
      SignedTransaction signTransaction(Transaction trx, const KeyList& keys = {});

      /// What a key signs for `trx` on this chain (psibase/claims.hpp,
      /// signedHash): the hash over the transaction's id and the whole id
      /// of the block it names, read from the chain's record of recent
      /// blocks at the transaction's slot. A slot never written names no
      /// block: the hash is the one with 32 zero bytes, and the chain
      /// refuses the transaction whatever was signed.
      Checksum256 hashToSign(const SignedTransaction& trx);

      /// A sign-in (`/login`), signed by `keys`: it names no block and is
      /// never put in one, so its keys sign the hash with 32 zero bytes
      /// in the block's place.
      SignedTransaction signLogin(Transaction trx, const KeyList& keys = {});

      /**
       * Pushes a transaction onto the chain.  If no block is currently pending, starts one.
       */
      [[nodiscard]] TransactionTrace pushTransaction(const SignedTransaction& signedTrx);

      /**
       * Pushes a transaction onto the chain.  If no block is currently pending, starts one.
       */
      [[nodiscard]] TransactionTrace pushTransaction(Transaction trx, const KeyList& keys = {});

      /**
       * Switches to the block before the new block, and then applies it.
       */
      void pushBlock(const SignedBlock& block);

      /**
       * Runs the nextTransaction callback to find the
       * next transaction and pushes it. If there was
       * a transaction, returns its trace.
       */
      std::optional<TransactionTrace> pushNextTransaction();
      /**
       * Reads the first RunRow and executes it. Returns true
       * if there was anything to do.
       */
      bool runQueueItem();
      /**
       * Runs pending work to completion.
       * - pushNextTransaction
       * - runQueueItem
       */
      void runAll();

      HttpClient http(AccountNumber account = {}, std::vector<HttpHeader> headers = {});
      HttpClient http(std::vector<HttpHeader> headers);

      /**
       * Runs a query and returns the response
       */
      HttpReply http(const HttpRequest& request);
      /**
       * Runs a query and deserializes the body of the response
       */
      template <typename R>
      R http(const HttpRequest& request)
      {
         return unpackReply<R>(http(request));
      }

      template <typename R = HttpReply, typename T>
      R post(AccountNumber                   account,
             std::string_view                target,
             const T&                        data,
             std::optional<std::string_view> token = std::nullopt)
      {
         auto builder = HttpRequestBuilder{};
         if (token)
            builder.auth_bearer(*token);
         return http<R>(builder.post(account, target, data));
      }

      template <typename R = HttpReply>
      R get(AccountNumber                   account,
            std::string_view                target,
            std::optional<std::string_view> token = std::nullopt)
      {
         auto builder = HttpRequestBuilder{};
         if (token)
            builder.auth_bearer(*token);
         return http<R>(builder.get(account, target));
      }

      template <typename R = HttpReply, typename T>
      R put(AccountNumber account, std::string_view target, const T& data)
      {
         return http<R>(HttpRequestBuilder{}.put(account, target, data));
      }

      /**
       * Login to a service with an account that uses auth-any (no proofs needed to login)
       */
      std::string login(AccountNumber user, AccountNumber service);

      AsyncHttpReply asyncHttp(const HttpRequest& request);
      template <typename T>
      AsyncHttpReply asyncPost(AccountNumber account, std::string_view target, const T& data)
      {
         return asyncHttp(HttpRequestBuilder{}.post(account, target, data));
      }
      AsyncHttpReply asyncGet(AccountNumber account, std::string_view target)
      {
         return asyncHttp(HttpRequestBuilder{}.get(account, target));
      }

      template <typename Action>
      auto trace(Action&& a, const KeyList& keyList = {})
      {
         return pushTransaction(makeTransaction({a}), keyList);
      }

      /**
       *  This will push a transaction and return the trace and return value
       */
      struct PushTransactionProxy
      {
         PushTransactionProxy(TestChain& t, AccountNumber s, AccountNumber r, const KeyList& keys)
             : chain(t), sender(s), receiver(r), keys(keys)
         {
         }

         TestChain&    chain;
         AccountNumber sender;
         AccountNumber receiver;
         KeyList       keys;

         template <std::size_t I, auto MemberPtr, typename... Args>
         auto call(Args&&... args) const
         {
            using result_type = typename psio::method_traits<decltype(MemberPtr)>::result;

            auto act = action_builder_proxy(sender, receiver)
                           .call<I, MemberPtr, Args...>(std::forward<Args>(args)...);

            if (chain.isAutoBlockStart)
            {
               chain.startBlock(0);
            }

            using Class = MethodClass<MemberPtr>;
            if constexpr (std::is_void_v<result_type>)
               return Result<result_type>(chain.trace(act, keys));
            else
            {
               // The result is read as the method declares it. A method whose
               // C++ return type is not the type of its result on the wire (a
               // view, a table handle) has no value a test can hold: read its
               // trace with TestChain::trace and decode it explicitly.
               static_assert(std::same_as<result_type, psio::method_result_t<Class, I>>,
                             "the tester cannot hold the result of this method: its return "
                             "type is not the type of its packed result");
               return Result<result_type>(
                   chain.trace(act, keys),
                   &Result<result_type>::template decodeMethod<Class, I>);
            }
         }
      };

      template <typename Service>
      struct ServiceUser : public psio::reflect<Service>::template proxy<PushTransactionProxy>
      {
         using base = typename psio::reflect<Service>::template proxy<PushTransactionProxy>;
         using base::base;
      };

      struct UserContext
      {
         TestChain&    t;
         AccountNumber id;
         KeyList       signingKeys;

         template <typename Other>
         auto to() const
         {
            return ServiceUser<Other>(t, id, Other::service, signingKeys);
         }

         auto with(const KeyList& signingKeys)
         {  //
            return UserContext{t, id, signingKeys};
         }

         operator AccountNumber() { return id; }
      };

      auto from(AccountNumber id) { return UserContext{*this, id, {}}; }

      template <typename Other>
      auto to()
      {
         return ServiceUser<Other>(*this, Other::service, Other::service, KeyList{});
      }

      std::uint32_t nativeHandle() const { return id; }

      /// The chain's vault (rust/node/psinode/VAULT.md, section 9). A new
      /// chain has none, as a node nobody signed in to. `unlockVault` makes
      /// it the first time and unlocks it as a test node's is
      /// (--insecure-test-mode: its state says `development`, and the
      /// tester's connection, which is the node's socket, is an admin's);
      /// `lockVault` locks it. `setVaultSecret` sets what an admin types
      /// in, by its whole label (`<service>.<name>`), in a vault that
      /// `unlockVault` unlocked; an empty value takes it away.
      void unlockVault();
      void lockVault();
      void setVaultSecret(std::string_view label, std::string_view value);

      /// Get a key-value pair, if any
      std::optional<std::vector<char>> kvGetRaw(psibase::DbId db, std::span<const char> key);

      /// Get a key-value pair, if any
      template <typename V, typename K>
      std::optional<V> kvGet(psibase::DbId db, const K& key)
      {
         auto v = kvGetRaw(db, psio::encode(psio::key{}, key));
         if (!v)
            return std::nullopt;
         // The reader is a test or a tool (load-snapshot reads rows that came
         // from a file), not the service that wrote the row: validate.
         return psio::from_pssz<V>(*v);
      }

      /// Get a key-value pair, if any
      template <typename V, typename K>
      std::optional<V> kvGet(const K& key)
      {
         return kvGet<V>(psibase::DbId::service, key);
      }

      std::optional<std::vector<char>> kvGreaterEqualRaw(DbId               db,
                                                         std::span<const char> key,
                                                         uint32_t           matchKeySize);

      template <typename V, typename K>
      inline std::optional<V> kvGreaterEqual(DbId db, const K& key, uint32_t matchKeySize)
      {
         auto v = kvGreaterEqualRaw(db, psio::encode(psio::key{}, key), matchKeySize);
         if (!v)
            return std::nullopt;
         return psio::from_pssz<V>(*v);
      }

      void kvPutRaw(DbId db, std::span<const char> key, std::span<const char> value);

      template <typename K, typename V>
      void kvPut(DbId db, const K& key, const V& value)
      {
         kvPutRaw(db, psio::encode(psio::key{}, key), psio::to_pssz(value));
      }
   };  // TestChain

   class HttpClient : public HttpRequestBuilder
   {
     public:
      HttpClient(TestChain& chain, AccountNumber account = {}, std::vector<HttpHeader> headers = {})
          : HttpRequestBuilder{account, std::move(headers)}, _chain(&chain)
      {
      }
      template <typename R = HttpReply, typename T>
      auto request(AccountNumber           account,
                   std::string_view        method,
                   std::string_view        target,
                   const T&                body,
                   std::vector<HttpHeader> headers = {})
      {
         auto req = HttpRequestBuilder::request(account, method, target, body, std::move(headers));
         if constexpr (std::is_same_v<R, Default>)
         {
            return _chain->http(req);
         }
         else
         {
            return _chain->http<R>(req);
         }
      }

     private:
      TestChain* _chain;
   };
}  // namespace psibase

template <>
struct Catch::StringMaker<psibase::Checksum256>
{
   static std::string convert(const psibase::Checksum256& obj)
   {
      return psio::to_hex(obj.begin(), obj.end());
   }
};
