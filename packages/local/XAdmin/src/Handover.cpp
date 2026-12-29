#include "Handover.hpp"

#include <psibase/HttpHeaders.hpp>
#include <psibase/api.hpp>
#include <psibase/base64.hpp>
#include <psibase/checker.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/local/NodeVault.hpp>
#include <services/local/VaultSign.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Transact.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include "AdminLogin.hpp"
#include "HandoverProof.hpp"

// THE HAND-OVER OF THE PRODUCER'S ACCOUNT TO A PERSON'S KEYS.
//
// After a chain is booted the producer's account is held by a key of the
// node's vault (`node.account.producer`), which signs only after a touch
// of an admin's passkey. The admin presses "Take <producer> with your
// passkey" on the admin page; the browser goes to the network's sign-in
// page, where the person makes a passkey, and comes back with that
// passkey's two public keys for the account and a proof that it holds
// them. One transaction then puts the account under those keys.
//
// The browser leaves the admin page between the press and the return, and
// the admin is asked for nothing at the return. So the admin's consent is
// taken at the press and SPENT at the press, here, on the one thing it
// was given for:
//
//   POST /handover/begin     {account, state, touch}: the touch is given to
//                            the vault for a grant of ONE signature by
//                            the producer account's key, for the purpose
//                            `hand-over`, bound to SHA-256(state)
//                            (VAULT.md, `grant-signature`). The row is
//                            kept: {state, account, admin session, time}.
//                            The browser keeps nothing it could use for
//                            anything: a touch that was used is nothing.
//   GET  /handover/pending   open to anybody: whether a pair is the
//                            request that is out (the sign-in page asks,
//                            before it offers anything on a link's word)
//   POST /handover/complete  {state, block}: the same admin session's.
//                            The row is found, the proof of both keys is
//                            checked (HandoverProof.hpp), the transaction
//                            is BUILT HERE and signed under the grant
//                            (`sign-granted`), and the signed transaction
//                            is the answer, for the page to push. What
//                            the vault signs is therefore what this
//                            service wrote, for keys somebody proved to
//                            hold, for the account and request the admin
//                            touched for; never a value a page gave.
//   POST /handover/finish    {state}: ends that request
//
// A grant lasts ten minutes and signs once; so does the row. A request
// that ran out, or whose signature was asked for (the push may still have
// failed), is begun again by the same admin session with the same state
// and account and a fresh touch: the proof that came back names that
// state, so the keys need not be made again. Nobody else can begin a
// state that is held.
//
// The transaction is not sequenced: it names the head block and expires
// `hashSignAhead` after the head block's time, as the node's other
// transactions do (VaultSign.hpp). The chain applies one such transaction
// once, and not at all after that time. So nothing is signed on a head
// that is old by the node's clock: the request is told so and is left as
// it was (`complete`).

using namespace psibase;
using namespace SystemService;

namespace LocalService::Handover
{
   namespace
   {
      // The vault's key for the producer's account (VAULT.md, section 4)
      constexpr std::string_view producerKey = "node.account.producer";
      // What a grant of that key's signature is for
      constexpr std::string_view purpose = "hand-over";
      // The account the boot leaves holding the node's key for the
      // producer's account: it owns nothing that is read once the
      // producer's account is on auth-sig, and is left able to do nothing.
      constexpr AccountNumber founderKeyAccount{"fndrkey"};

      constexpr std::int64_t lastsUs = std::int64_t{10} * 60 * 1'000'000;
      constexpr std::size_t  maxBody = 4096;

      std::int64_t nowUs()
      {
         return std::chrono::duration_cast<std::chrono::microseconds>(
                    std::chrono::system_clock::now().time_since_epoch())
             .count();
      }

      // 16 to 64 characters of A-Z a-z 0-9 _ -
      bool isState(std::string_view state)
      {
         if (state.size() < 16 || state.size() > 64)
            return false;
         return std::ranges::all_of(state,
                                    [](char c)
                                    {
                                       return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
                                              (c >= '0' && c <= '9') || c == '_' || c == '-';
                                    });
      }

      bool isAccount(std::string_view account)
      {
         return AccountNumber{account} != AccountNumber{} &&
                AccountNumber{account}.str() == account;
      }

      // Whether two values are the same, in a time that does not depend
      // on where they differ (their lengths are not secret).
      bool same(std::string_view a, std::string_view b)
      {
         if (a.size() != b.size())
            return false;
         volatile unsigned char differ = 0;
         for (std::size_t i = 0; i < a.size(); ++i)
            differ = differ | static_cast<unsigned char>(a[i] ^ b[i]);
         return differ == 0;
      }

      // Readable by a page of the supervisor's origin of this network (the
      // sign-in page) and by no other: its origin by name, never `*`, and
      // nothing said of credentials.
      std::vector<HttpHeader> pendingCors(const HttpRequest& req)
      {
         std::vector<HttpHeader> headers;
         for (auto& h : allowCors(req, AccountNumber{"supervisor"}))
         {
            if (h.matches("Access-Control-Allow-Origin"))
               headers.push_back(std::move(h));
         }
         if (!headers.empty())
         {
            headers.push_back({"Access-Control-Allow-Methods", "GET"});
            headers.push_back({"Vary", "Origin"});
         }
         return headers;
      }

      struct PendingQuery
      {
         std::string account;
         std::string state;
         PSIO_REFLECT(PendingQuery, account, state)
      };

      using AdminLogin::refusal;

      bool parse(const std::vector<char>& body, psio::json_value& out)
      {
         return body.size() <= maxBody &&
                psio::decode_json_checked(psio::ijson{},
                                          std::span<const char>{body.data(), body.size()}, out)
                    .ok();
      }

      // The member `name` of an object, if it is a string
      const std::string* text(const psio::json_value& object, std::string_view name)
      {
         const auto* member = object.find(name);
         return member ? member->as_string() : nullptr;
      }

      std::optional<HandoverRequestRow> row()
      {
         std::optional<HandoverRequestRow> result;
         PSIBASE_SUBJECTIVE_TX
         {
            result = XAdmin{}.open<HandoverRequestTable>().get({});
         }
         return result;
      }

      // What a request that is not there, ran out or was used is told.
      // (One answer for the three: the page offers the same one press.)
      HttpReply lapsed()
      {
         return refusal(HttpStatus::gone,
                        "The time to finish this hand-over ran out, or it was finished already.");
      }

      // ------------------------------------------------------------ pending

      HttpReply pending(const HttpRequest& req)
      {
         // OPEN TO ANYBODY, and it says one thing: whether this exact pair
         // is the request the admin page has out now. No body, and the
         // same answer for a pair that never was, one that was replaced,
         // one that is finished or used and one that ran out. Readable by
         // a page of the supervisor's origin and of no other; no
         // credentials are taken or wanted.
         if (req.method == "OPTIONS")
            return HttpReply{.headers = pendingCors(req)};
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto asked = req.query<PendingQuery>();
         auto held  = row();
         bool is    = false;
         if (held && !asked.account.empty() && !asked.state.empty())
         {
            // (Both are compared, whatever the first says.)
            bool account = same(held->account, asked.account);
            bool state   = same(held->state, asked.state);
            is           = account & state & !held->used & (held->expires > nowUs());
         }
         auto headers = pendingCors(req);
         headers.push_back({"Cache-Control", "no-store"});
         return HttpReply{.status  = is ? HttpStatus::noContent : HttpStatus::notFound,
                          .headers = std::move(headers)};
      }

      // THE ACCOUNT THIS NODE PRODUCES AS: the producer's name of the node's
      // own configuration (what GET /config says as `producer`). Empty
      // where none is set.
      std::string producerOfNode()
      {
         std::optional<HostConfigRow> config;
         PSIBASE_SUBJECTIVE_TX
         {
            config = Native::session().open<HostConfigTable>().get({});
         }
         psio::json_value value;
         if (!config ||
             !psio::decode_json_checked(
                  psio::ijson{},
                  std::span<const char>{config->config.data(), config->config.size()}, value)
                  .ok())
            return {};
         const auto* host = value.find("host");
         const auto* name = host && host->as_object() ? host->find("producer") : nullptr;
         return name && name->as_string() ? *name->as_string() : std::string{};
      }

      // -------------------------------------------------------------- begin

      HttpReply begin(const HttpRequest& req, const AdminLogin::VaultActor& actor)
      {
         const auto       shape = std::string{"Expected {\"account\", \"state\""} +
                                  (actor.credential ? ", \"touch\": {\"nonce\", \"box\"}" : "") +
                                  "} and nothing else";
         psio::json_value body;
         if (!parse(req.body, body) || !body.as_object())
            return refusal(HttpStatus::badRequest, shape);
         const auto* account = text(body, "account");
         const auto* state   = text(body, "state");
         const auto* touch   = body.find("touch");
         if (!account || !state || body.as_object()->size() != 2u + (touch ? 1 : 0))
            return refusal(HttpStatus::badRequest, shape);
         if (!isAccount(*account) || !isState(*state))
            return refusal(HttpStatus::badRequest,
                           "a request names an account and a value of 16 to 64 characters of A-Z "
                           "a-z 0-9 _ -");
         // ONLY THIS NODE'S PRODUCER ACCOUNT is handed over: the key the
         // grant is for signs for that account and no other, so a request
         // for another name could never be finished. Said before the
         // touch is spent.
         if (auto producer = producerOfNode(); producer.empty() || !same(producer, *account))
            return refusal(HttpStatus::forbidden,
                           producer.empty()
                               ? "This node has no producer account set."
                               : *account + " is not this node's producer account, which is " +
                                     producer + ".");
         // A VALUE THAT IS HELD is begun again only by the admin session
         // that holds it, for the account it holds it for: the proof that
         // comes back names the value, and whoever could begin it again
         // could have the grant made for themselves.
         auto mine = [&](const HandoverRequestRow& held)
         { return same(held.account, *account) && same(held.session, actor.session); };
         auto inUse = [&]
         {
            return refusal(HttpStatus::conflict,
                           "This request's value is in use: make a new request");
         };
         if (auto held = row(); held && same(held->state, *state) && !mine(*held))
            return inUse();

         // THE TOUCH IS SPENT HERE, on one signature by the producer
         // account's key, for this purpose and this request.
         auto binding = sha256(state->data(), state->size());
         if (auto refused = AdminLogin::grantSignature(
                 actor, touch, producerKey, purpose,
                 std::span<const char>{reinterpret_cast<const char*>(binding.data()),
                                       binding.size()}))
            return std::move(*refused);

         bool taken = false;
         PSIBASE_SUBJECTIVE_TX
         {
            taken      = false;
            auto table = XAdmin{}.open<HandoverRequestTable>();
            auto held  = table.get({});
            if (held && same(held->state, *state) && !mine(*held))
            {
               taken = true;
               continue;
            }
            // (The newest takes the place of the one before: one row.)
            table.put({.account = *account,
                       .state   = *state,
                       .expires = nowUs() + lastsUs,
                       .session = actor.session,
                       .used    = false});
         }
         if (taken)
            return inUse();
         return HttpReply{.status = HttpStatus::noContent};
      }

      // ----------------------------------------------------------- complete

      struct Key
      {
         std::vector<unsigned char> spki;
         std::string                proof;
      };

      // One key of the block, {"key", "seq"}, with its proof: nothing and
      // why, in words, unless it is a key this path takes.
      std::optional<Key> keyOf(const psio::json_value& block,
                               std::string_view        which,
                               std::string&            why)
      {
         const auto* key   = block.find(which);
         const auto* proof = block.find("proof");
         if (!key || !key->as_object() || key->as_object()->size() != 2 || !proof)
         {
            why = "The keys that came back are not in the form this node takes.";
            return {};
         }
         const auto* hex     = text(*key, "key");
         const auto* seq     = text(*key, "seq");
         const auto* signed_ = text(*proof, which);
         if (!hex || !seq || !signed_)
         {
            why = "The keys that came back are not in the form this node takes.";
            return {};
         }
         // (A key made for a hand-over is the first of its passkey.)
         if (*seq != "0")
         {
            why = std::string{"The "} + std::string{which} +
                  " key is not the first key of its passkey.";
            return {};
         }
         auto spki = HandoverProof::fromLowerHex(*hex);
         if (!spki || HandoverProof::compressedPoint(*spki).empty())
         {
            why = std::string{"The "} + std::string{which} +
                  " key is not of the kind a hand-over takes.";
            return {};
         }
         return Key{std::move(*spki), *signed_};
      }

      // The answer of POST /handover/complete: the transaction, signed,
      // for the page to push, and its id. Nothing else.
      struct SignedReply
      {
         // 64 lower-case hex digits
         std::string id;
         // A packed SignedTransaction, base64url
         std::string transaction;
         PSIO_REFLECT(SignedReply, id, transaction)
      };

      std::string hexOf(const Checksum256& hash)
      {
         static constexpr char digits[] = "0123456789abcdef";
         std::string           out;
         for (auto byte : hash)
         {
            out.push_back(digits[byte >> 4]);
            out.push_back(digits[byte & 15]);
         }
         return out;
      }

      Action actionAs(AccountNumber     sender,
                      AccountNumber     service,
                      std::string_view  method,
                      std::vector<char> data)
      {
         return Action{.sender  = sender,
                       .service = service,
                       .method  = MethodNumber{method},
                       .rawData = std::move(data)};
      }

      HttpReply complete(const HttpRequest& req, const AdminLogin::VaultActor& actor)
      {
         const std::string_view shape =
             "Expected {\"state\", \"block\": {\"account\", \"owner\": {\"key\", \"seq\"}, "
             "\"active\": {\"key\", \"seq\"}, \"proof\": {\"owner\", \"active\"}}} and nothing "
             "else";
         psio::json_value body;
         if (!parse(req.body, body) || !body.as_object() || body.as_object()->size() != 2)
            return refusal(HttpStatus::badRequest, shape);
         const auto* state = text(body, "state");
         const auto* block = body.find("block");
         if (!state || !block || !block->as_object() || block->as_object()->size() != 4)
            return refusal(HttpStatus::badRequest, shape);
         const auto* account = text(*block, "account");
         const auto* proof   = block->find("proof");
         if (!account || !proof || !proof->as_object() || proof->as_object()->size() != 2)
            return refusal(HttpStatus::badRequest, shape);

         // THE ROW: exactly this value, not run out, not used, begun by
         // this admin session, for this account.
         auto usable = [&](const std::optional<HandoverRequestRow>& held)
         { return held && same(held->state, *state) && !held->used && held->expires > nowUs(); };
         auto held = row();
         if (!usable(held))
            return lapsed();
         if (!same(held->session, actor.session))
            return refusal(HttpStatus::forbidden,
                           "This hand-over was begun by another admin's sign-in.");
         if (!same(held->account, *account))
            return refusal(HttpStatus::forbidden,
                           "These keys are for another account than the one that was asked for.");

         std::string why;
         auto        owner = keyOf(*block, "owner", why);
         if (!owner)
            return refusal(HttpStatus::badRequest, why);
         auto active = keyOf(*block, "active", why);
         if (!active)
            return refusal(HttpStatus::badRequest, why);
         // TWO KEYS: one key shown twice is not an owner key and an active
         // key. (An account whose two keys are one has no key to fall
         // back on when the one it uses every day is lost.)
         if (owner->spki == active->spki)
            return refusal(HttpStatus::badRequest,
                           "The owner key and the active key are one key: an account needs two.");

         auto mode   = KvMode::read;
         auto prefix = std::span<const char>();
         auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
         auto status = native.open<StatusTable>().get({});
         if (!status || !status->head)
            return refusal(HttpStatus::serviceUnavailable, "This node has no chain yet.");

         // THE PROOF, of both keys, over this chain, the ROW's account and
         // the ROW's value: before anything is signed for the producer.
         auto digest = HandoverProof::digest(status->chainId, held->account, held->state);
         if (auto bad = HandoverProof::refusal(owner->spki, digest, owner->proof))
            return refusal(HttpStatus::forbidden, "The owner key was not taken: " + *bad + ".");
         if (auto bad = HandoverProof::refusal(active->spki, digest, active->proof))
            return refusal(HttpStatus::forbidden, "The active key was not taken: " + *bad + ".");

         // THE TRANSACTION, written here: the account's keys are set, the
         // account is put on them, and the account that held the node's
         // key for it is left able to do nothing.
         auto claimKey =
             NodeVault::vaultCall({.method = "account-key", .name = std::string{producerKey}});
         if (claimKey.error)
            return refusal(HttpStatus::serviceUnavailable, *claimKey.error);
         const AccountNumber producer{held->account};
         auto                spec = [](Key& key)
         { return AuthSig::KeySpec{AuthSig::SubjectPublicKeyInfo{std::move(key.spki)}, 0, {}}; };
         std::vector<Action> actions;
         actions.push_back(actionAs(producer, AuthSig::AuthSig::service, "setKeys",
                                    psio::to_pssz(std::tuple{spec(*owner), spec(*active)})));
         actions.push_back(actionAs(producer, Accounts::service, "setAuthServ",
                                    psio::to_pssz(std::tuple{AuthSig::AuthSig::service})));
         actions.push_back(actionAs(founderKeyAccount, Accounts::service, "setAuthServ",
                                    psio::to_pssz(std::tuple{AuthNone::service})));
         // The head, read once: the block the transaction names, the
         // time its expiration is counted from, and the pair its budget
         // (one check of a signature) is counted in.
         auto       head   = to<Transact>().headBlock();
         // A HEAD THAT IS OLD BY THIS NODE'S CLOCK IS NOT SIGNED ON
         // (VaultSign.hpp, `tooOldToSignOn`): the transaction would
         // expire `hashSignAhead` after that head's time, the chain would
         // refuse it, and the row and the admin's consent would be used
         // up for nothing. Said here, BEFORE the row is used and before
         // the vault is asked for the signature: the row and the grant
         // are as they were, and the page shows these words with its one
         // press. (The fault: a hand-over pressed in the seconds after a
         // node was unlocked, which had made no block since its start;
         // gofractally/psibase#3474.)
         if (auto old = VaultSign::tooOldToSignOn(head.time))
            return refusal(HttpStatus::serviceUnavailable,
                           "Nothing was signed: " + *old +
                               ". Press \"Hand over\" again in a few seconds: a node that was "
                               "just unlocked has made its next block by then.");
         const auto naming = to<Transact>().signingHead();
         const std::uint64_t need[] = {claim_gas::signatureCheck};
         const auto          budget = claim_gas::budget(naming.pair(), need);
         if (!budget)
            return refusal(HttpStatus::serviceUnavailable,
                           "the chain's limit for proofs does not cover one signature");
         // The claim names the checker's CODE by its whole hash, read from
         // the chain's state now (psibase/checker.hpp): a transaction's
         // claim that names the checker's account counts for no key, and
         // the node refuses it. Where that account holds no code the chain
         // runs as a checker, no transaction is made: never a claim of 32
         // zero bytes.
         const AccountNumber checker = requireVerifierFor(claimKey.bytes);
         const auto          codeNow = checkerHash(checker);
         if (!codeNow)
            return refusal(HttpStatus::serviceUnavailable,
                           "`" + checker.str() +
                               "` holds no code on this chain: no claim is formed for its keys");
         Transaction       trx{.tapos   = {.expiration    = hashExpiration(head.time),
                                           .refBlockIndex = naming.refBlockIndex,
                                           .claimBudget   = *budget},
                               .actions = std::move(actions),
                               .claims  = {keyClaim(*codeNow, claimKey.bytes)}};
         SignedTransaction signedTrx{.transaction{trx}};
         auto              id = sha256(signedTrx.transaction.data(), signedTrx.transaction.size());
         // What the key signs: not the id alone but the hash over it and
         // the whole id of the block the transaction names
         const auto toSign = naming.signedHash(id);

         // THE ROW IS USED UP before its signature is asked for: once.
         bool mine = false;
         PSIBASE_SUBJECTIVE_TX
         {
            mine       = false;
            auto table = XAdmin{}.open<HandoverRequestTable>();
            auto now   = table.get({});
            if (usable(now) && same(now->session, actor.session) && same(now->account, *account))
            {
               now->used = true;
               table.put(*now);
               mine = true;
            }
         }
         if (!mine)
            return lapsed();

         auto binding = sha256(held->state.data(), held->state.size());
         auto signed_ =
             NodeVault::vaultCall({.method  = "sign-granted",
                                   .name    = std::string{producerKey},
                                   .text    = std::string{purpose},
                                   .bytes   = std::vector<char>(toSign.begin(), toSign.end()),
                                   .entropy = std::vector<char>(binding.begin(), binding.end())});
         // (No grant, a grant that was used or ran out, a vault that was
         // locked since: the admin's touch is wanted again.)
         if (signed_.error || signed_.bytes.size() != 64)
            return lapsed();
         signedTrx.proofs.push_back(std::move(signed_.bytes));

         auto        packed = psio::to_pssz(signedTrx);
         SignedReply reply{hexOf(id), toBase64Url(std::string_view{packed.data(), packed.size()})};
         HttpReply   result{.status      = HttpStatus::ok,
                            .contentType = "application/json",
                            .headers     = {{"Cache-Control", "no-store"}}};
         psio::to_ijson(reply, result.body);
         return result;
      }

      // ------------------------------------------------------------- finish

      HttpReply finish(const HttpRequest& req, const AdminLogin::VaultActor& actor)
      {
         // ONLY THE REQUEST IT NAMES, AND ONLY ITS OWN: a page that
         // finishes an old request does not end the one that is out now,
         // and one admin session does not end another's.
         psio::json_value   body;
         const std::string* state = nullptr;
         if (!parse(req.body, body) || !body.as_object() || body.as_object()->size() != 1 ||
             !(state = text(body, "state")))
            return refusal(HttpStatus::badRequest, "Expected {\"state\"} and nothing else");
         PSIBASE_SUBJECTIVE_TX
         {
            auto table = XAdmin{}.open<HandoverRequestTable>();
            if (auto held = table.get({});
                held && same(held->state, *state) && same(held->session, actor.session))
               table.remove(*held);
         }
         return HttpReply{.status = HttpStatus::noContent};
      }
   }  // namespace

   std::optional<HttpReply> serve(const HttpRequest& req, const std::function<bool()>& authorized)
   {
      auto target = req.path();
      if (target == "/handover/pending")
         return pending(req);
      if (target != "/handover/begin" && target != "/handover/complete" &&
          target != "/handover/finish")
         return refusal(HttpStatus::notFound, "No such route");
      // Not an admin at all: x-admin answers with its check's refusal
      if (!authorized())
         return {};
      if (req.method != "POST")
         return HttpReply::methodNotAllowed(req);
      if (req.contentType != "application/json")
      {
         constexpr std::string_view said = "Content-Type must be application/json\n";
         return HttpReply{.status      = HttpStatus::unsupportedMediaType,
                          .contentType = "text/html",
                          .body        = std::vector<char>(said.begin(), said.end())};
      }
      // THE VAULT ACTS FOR AN ADMIN'S PASSKEY SESSION, from the admin
      // host's own pages, and for nobody else: not a chain account that
      // was appointed admin, not a token, not a socket (but a test node's,
      // whose vault asks for no touch). The same for all three: a request
      // is begun, completed and ended by the session that began it.
      auto actor = AdminLogin::vaultActor(req);
      if (!actor)
         return refusal(HttpStatus::forbidden,
                        "Only an admin signed in with a passkey hands the producer's account over");
      if (target == "/handover/finish")
         return finish(req, *actor);
      return target == "/handover/begin" ? begin(req, *actor) : complete(req, *actor);
   }
}  // namespace LocalService::Handover
