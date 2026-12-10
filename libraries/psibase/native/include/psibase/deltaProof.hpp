#pragma once

// What ties an attested delta set to the chain's first block
// (doc/consensus/delta-set-attestation.md, section 5, steps 1 to 3, and
// section 10): the node that serves makes a DeltaSetProof from its
// records and its block log (build). The twin of the same part of
// rust/node/psinode/src/delta_proof.rs. Not consensus: what a node keeps
// and gives; the check a joiner makes of it is in
// psibase/deltaProofVerify.hpp (it needs the producers' consensus).
//
// A failure throws std::runtime_error with the text the Rust node gives.

#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

#include <optional>
#include <string_view>
#include <vector>

namespace psibase
{
   struct SharedDatabase;
}

namespace psibase::delta_proof
{
   // What the check of a proof found (psibase/deltaProofVerify.hpp): the
   // revealing block and the set its header names.
   struct Attested
   {
      BlockNum    reveal = 0;
      Checksum256 revealId{};
      DeltaSetRef set;
      // The block the proof is of (the revealing block or a later one)
      BlockNum proven = 0;
      // How many changes of the producers lead to it
      std::size_t changes                                      = 0;
      friend bool operator==(const Attested&, const Attested&) = default;
   };

   // The key, in DbId::deltaReveal, of the headers a node was given when
   // it joined: the PSSZ of DeltaSetProof::changes. (No block 0 reveals
   // anything.)
   std::vector<char> inheritedKey();

   // The newest revealing block this node holds a proof of and has the
   // blocks after the set's checkpoint of, with the headers of every
   // change of the producers before it. Nothing: the node has no such
   // record (nothing is attested yet, it has no proof, or it joined and
   // no set after its join is proven yet). Throws: it has one and cannot
   // give the headers before it (it joined after a change of the
   // producers and has not that part of the block log).
   //
   // `before`: of the newest such revealing block whose set has its
   // checkpoint before this block, for a joiner that cannot join from a
   // newer set (its checkpoint is within a change of consensus).
   //
   // `shared`: a handle of the calling thread on the node's database.
   std::optional<DeltaSetProof> build(SharedDatabase& shared, std::optional<BlockNum> before = {});

   // A node that joined by `proof` keeps it, after the proof was checked:
   // the record of the revealing block as its own, and the headers of the
   // changes of the producers before it, which it has no block log of. It
   // can then give the next joiner what it was given (build), and later
   // its own newer records on top of these headers.
   void keep(SharedDatabase& shared, const DeltaSetProof& proof);

   // keep for a joiner whose database has no state: the proof is the
   // only one it keeps, whatever it kept before (a join that began with
   // another proof and applied nothing). kept then gives this one.
   void keepAlone(SharedDatabase& shared, const DeltaSetProof& proof);

   // A joiner whose database has no state forgets the proof it kept: the
   // set of that proof could not be joined from, and it takes an older
   // one. A joiner keeps one proof, the one it joins by (kept). (With no
   // state no record here is the node's own.)
   void forgetKept(SharedDatabase& shared);

   // The proof a node that joined keeps (keep), as it was given: for a
   // join that did not finish and is continued, on a database no node has
   // run on since (its newest record is the one it was given). Nothing:
   // it kept none.
   std::optional<DeltaSetProof> kept(SharedDatabase& shared);

   // What the node answers GET /native/admin/rs/delta-set-proof/<rest>
   // with: `newest`, the PSSZ of build(shared); `before/<N>`, N a number
   // as it is written in decimal, of build(shared, N). Nothing (404):
   // another target, the node has none, or it cannot give one (said in
   // its log, at warning level). The twin of the same read in
   // rust/node/psinode/src/http.rs.
   //
   // For tests, PSINODE_TEST_DELTA_PROOF (the Rust node's
   // PSINODE_RS_TEST_DELTA_PROOF): the proof given is `forged` in the way
   // the variable names.
   std::optional<std::vector<char>> adminRead(SharedDatabase& shared, std::string_view rest);

   // For tests: a proof that must be refused. `bad-signature`: one byte
   // of a signature in the proof of finality is changed. `other-set`: the
   // revealing header and the record name another set id (and the
   // headers after it are made to follow it, so that what is wrong with
   // the proof is its signatures alone). Anything else: the proof as it
   // is.
   DeltaSetProof forged(DeltaSetProof proof, std::string_view how);
}  // namespace psibase::delta_proof
