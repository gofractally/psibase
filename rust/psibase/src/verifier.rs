//! Which services verify signatures made with which kind of key.
//!
//! Each verifier service handles one kind of key. A kind of key has a
//! default verifier and may have others that an account can choose instead;
//! a claim for a key names the code of one of them. Everything that builds
//! or checks a claim asks here instead of naming a service. The table
//! mirrors `psibase/verifier.hpp`; the two must agree.
//!
//! A claim does not name a verifier's account. It names CODE, by the
//! whole hash of the code as it is stored (32 bytes;
//! doc/consensus/claims-build.md, H.2, 3.2 and 3.3), and the node has that
//! code check the proof whichever account holds it. The table here says
//! which ACCOUNTS hold the standard verifiers; the functions at the end of
//! this file read which code they hold now.
//!
//! - A claim for a key that no service stored with a checker (a key under
//!   `auth-recover`) must name the code that a verifier allowed for its
//!   key holds now (`is_current_checker`); a claim for a credential's key,
//!   the code that the verifier its issuer named holds now (`checker_hash`).
//! - A claim for an account must name the hash the account's auth service
//!   stored with its key (auth-sig): the hash of the code the key's
//!   verifier held when the key was stored. The default verifier is
//!   `verifier_for`.

use crate::claim_gas::{self, Pair, Run};
use crate::{account_raw, AccountNumber, Checksum256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyType {
    /// "K1"
    Secp256k1,
    /// "R1", P-256
    Secp256r1,
    /// P-384. ECDSA with SHA-384; keys and signatures are half as large
    /// again as the 256-bit curves'.
    Secp384r1,
}

/// Verifies secp256k1 signatures
pub const VERIFY_K1: AccountNumber = AccountNumber::new(account_raw!("verify-k1"));
/// Verifies secp256r1 (P-256) signatures. The default for that curve.
pub const VERIFY_R1: AccountNumber = AccountNumber::new(account_raw!("verify-r1"));
/// Verifies secp256r1 (P-256) signatures with a second, independent
/// implementation. An account may choose it in place of the default.
pub const VERIFY_BR1: AccountNumber = AccountNumber::new(account_raw!("verify-br1"));
/// Verifies BLS signatures on BLS12-381, of one key or of several keys'
/// sum. Its keys are not SubjectPublicKeyInfo and are not account keys: the
/// functions below, which go by a key's type, do not name it.
pub const VERIFY_BLS: AccountNumber = AccountNumber::new(account_raw!("verify-bls"));

/// Verifies secp384r1 (P-384) signatures: ECDSA with SHA-384 over the
/// 32 bytes a checker is handed (`signedHash`, doc/consensus/claims.md),
/// r || s in 96 bytes, low-S (gofractally/psibase#2554).
pub const VERIFY_384: AccountNumber = AccountNumber::new(account_raw!("verify-384"));

// The verifiers allowed for each key type, the default first.
const K1_VERIFIERS: [AccountNumber; 1] = [VERIFY_K1];
const R1_VERIFIERS: [AccountNumber; 2] = [VERIFY_R1, VERIFY_BR1];
const P384_VERIFIERS: [AccountNumber; 1] = [VERIFY_384];

// AlgorithmIdentifier { id-ecPublicKey, namedCurve }
const K1_ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x0a,
];
const R1_ALGORITHM: [u8; 21] = [
    0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x03, 0x01, 0x07,
];

// secp384r1 is 1.3.132.0.34
const P384_ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

/// Every key type, in the order they are tried
pub const KEY_TYPES: [KeyType; 3] = [KeyType::Secp256k1, KeyType::Secp256r1, KeyType::Secp384r1];

impl KeyType {
    fn algorithm(self) -> &'static [u8] {
        match self {
            KeyType::Secp256k1 => &K1_ALGORITHM,
            KeyType::Secp256r1 => &R1_ALGORITHM,
            KeyType::Secp384r1 => &P384_ALGORITHM,
        }
    }

    /// The size in bytes of a coordinate of a point on the type's curve
    pub const fn coordinate_size(self) -> usize {
        match self {
            KeyType::Secp256k1 | KeyType::Secp256r1 => 32,
            KeyType::Secp384r1 => 48,
        }
    }

    /// The verifiers allowed for keys of this type, the default first
    pub const fn allowed_verifiers(self) -> &'static [AccountNumber] {
        match self {
            KeyType::Secp256k1 => &K1_VERIFIERS,
            KeyType::Secp256r1 => &R1_VERIFIERS,
            KeyType::Secp384r1 => &P384_VERIFIERS,
        }
    }

    /// The default verifier for keys of this type
    pub const fn verifier(self) -> AccountNumber {
        self.allowed_verifiers()[0]
    }

    /// What the type is called where a person is told of it: in a
    /// refusal, in a list of what a signer can sign with.
    pub const fn name(self) -> &'static str {
        match self {
            KeyType::Secp256k1 => "K1",
            KeyType::Secp256r1 => "R1",
            KeyType::Secp384r1 => "P-384",
        }
    }

    /// What a signer states for ONE check of a signature of a key of this
    /// type, beyond the chain's `setup`, IN ITS PARTS: the need of the
    /// type's default verifier ([`check_need_parts`]). Under a pair it is
    /// [`CheckNeed::under`]. A type whose default verifier has no need is
    /// refused in words that name the TYPE
    /// ([`NoCheckNeed::TypeNotMeasured`]): whoever signs holds a key and
    /// knows its type, not the account of a verifier. All three types
    /// have a need today.
    pub fn check_need_parts(self) -> Result<CheckNeed, NoCheckNeed> {
        need_of_type(self, self.verifier())
    }

    /// [`check_need_parts`](Self::check_need_parts) UNDER THE DEFAULT
    /// PAIR: one number, with the pages at the default `setup`. For a
    /// chain with the default pair; under any other, a signer asks the
    /// parts under the pair it read.
    pub fn check_need(self) -> Result<u64, NoCheckNeed> {
        Ok(self
            .check_need_parts()?
            .under(crate::claim_gas::DEFAULT_PAIR))
    }
}

/// The need of a key of `key_type` whose check is `verifier`'s
/// ([`check_need_parts`]), and where that has none the refusal said of
/// the type. [`KeyType::check_need_parts`] is its one use, with the type's
/// default verifier; it takes the verifier so that the refusal can be
/// shown with a verifier that is not measured while every default is.
fn need_of_type(key_type: KeyType, verifier: AccountNumber) -> Result<CheckNeed, NoCheckNeed> {
    check_need_parts(verifier).map_err(|_| NoCheckNeed::TypeNotMeasured(key_type))
}

/// If `spki` is exactly the DER SubjectPublicKeyInfo of a key of the given
/// type, returns the encoded point.
///
/// The encoding is SEQUENCE { algorithm, BIT STRING point } with the fixed
/// AlgorithmIdentifier of the curve and a point of 65 bytes (uncompressed,
/// or the hybrid form that the verifiers go on to reject) or 33 bytes
/// (compressed); 97 or 49 bytes on P-384. Every length fits one byte (the
/// largest key is 120 bytes). Nothing else that a general DER parser would tolerate
/// matches: no trailing bytes, no unused bits, no alternative identifier
/// encodings. Whether the point is on the curve is not examined.
pub fn ec_point(spki: &[u8], key_type: KeyType) -> Option<&[u8]> {
    let algorithm = key_type.algorithm();
    // outer SEQUENCE header, algorithm, BIT STRING header with zero unused bits
    let header = 2 + algorithm.len() + 3;
    let coordinate = key_type.coordinate_size();
    if spki.len() != header + 1 + 2 * coordinate && spki.len() != header + 1 + coordinate {
        return None;
    }
    let point_size = spki.len() - header;
    if spki[0] != 0x30 || spki[1] as usize != spki.len() - 2 {
        return None;
    }
    if &spki[2..2 + algorithm.len()] != algorithm {
        return None;
    }
    let bits = &spki[2 + algorithm.len()..];
    if bits[0] != 0x03 || bits[1] as usize != point_size + 1 || bits[2] != 0x00 {
        return None;
    }
    Some(&spki[header..])
}

/// The type of the key whose DER SubjectPublicKeyInfo is `spki`, if a
/// verifier exists for it and it is encoded as that verifier requires.
pub fn key_type(spki: &[u8]) -> Option<KeyType> {
    KEY_TYPES.into_iter().find(|t| ec_point(spki, *t).is_some())
}

/// The default verifier for the key whose DER SubjectPublicKeyInfo is
/// `spki`: the account whose code a claim for this key names unless another
/// allowed verifier was chosen for it. `None` if no verifier accepts the
/// key.
pub fn verifier_for(spki: &[u8]) -> Option<AccountNumber> {
    key_type(spki).map(KeyType::verifier)
}

/// The verifiers allowed for the key whose DER SubjectPublicKeyInfo is
/// `spki`, the default first. Empty if no verifier accepts the key.
pub fn allowed_verifiers(spki: &[u8]) -> &'static [AccountNumber] {
    key_type(spki).map_or(&[], KeyType::allowed_verifiers)
}

/// The type of key that `service` verifies, if it is one of the verifiers
pub fn verified_key_type(service: AccountNumber) -> Option<KeyType> {
    KEY_TYPES
        .into_iter()
        .find(|t| t.allowed_verifiers().contains(&service))
}

/// Whether `service` is one of the verifiers allowed for the key whose DER
/// SubjectPublicKeyInfo is `spki`: whether this key may be checked by the
/// code that account holds.
pub fn is_allowed_verifier(service: AccountNumber, spki: &[u8]) -> bool {
    allowed_verifiers(spki).contains(&service)
}

/// The code `account` holds, if the account is a verifier of this chain:
/// its code row is there, carries the flag `isVerify`, names code and has
/// `vmType` 0. The flag is what ties a NAME of the table above to the
/// chain's own authority, which alone sets it (through `setcode`): any
/// sender can make an account this chain does not have and give it any
/// code. For a service: it reads the chain's state (`native`, which every
/// service may read).
pub fn checker_code(account: AccountNumber) -> Option<crate::CodeRow> {
    let native = crate::KvHandle::new(crate::DbId::Native, &[], crate::KvMode::Read);
    let code = crate::kv_get::<crate::CodeRow, _>(&native, &crate::code_key(account)).unwrap()?;
    (code.flags & crate::CodeRow::IS_VERIFY != 0
        && code.codeHash != crate::Checksum256::default()
        && code.vmType == 0)
        .then_some(code)
}

/// The hash of the code `account` holds, if the account is a verifier of
/// this chain (`checker_code`). This is what a claim names to be checked
/// by that code. For a service.
pub fn checker_hash(account: AccountNumber) -> Option<Checksum256> {
    checker_code(account).map(|code| code.codeHash)
}

/// Whether `hash` is the hash of the code that one of the verifiers
/// allowed for the key holds now: whether a claim of this hash and this
/// key, for a key that no service stored with a hash of its own, is one to
/// take. All 32 bytes are compared. For a service.
pub fn is_current_checker(hash: &Checksum256, spki: &[u8]) -> bool {
    allowed_verifiers(spki)
        .iter()
        .any(|verifier| checker_hash(*verifier).as_ref() == Some(hash))
}

/// `call`'s flag value for the run mode `verify`
/// (doc/consensus/claims-build.md, 3.5): the node runs the code a hash
/// names as it runs the code a transaction's claim names. [checker_accepts]
/// and [checker_accepts_possession] are the library's two uses of it;
/// [crate::call] and [crate::call_into] refuse it.
pub(crate) const RUN_MODE_VERIFY: u64 = 3;

/// The node is asked to run the code `hash` names on one proof, through
/// `call`: the claim the code is shown and the action by hash are formed
/// from that one hash, so the claim names the code that is asked. The
/// action is the library's one (`make_verify`); `sender` is what the rule
/// of every call asks of this caller. `true` only where the code returned
/// exactly the one byte 01.
fn asks_code(
    sender: AccountNumber,
    flags: u64,
    hash: &Checksum256,
    signed_hash: &Checksum256,
    key: &[u8],
    proof: &[u8],
) -> bool {
    let action = crate::make_verify(signed_hash, &crate::key_claim(hash, key), proof);
    asks(sender, flags, &action)
}

/// THE ONE PLACE THAT TAKES A CHECKER'S ANSWER: the node is asked to run
/// `action`, an action by hash, through `call`, and `true` is answered
/// only where the code returned exactly the one byte 01. Every question
/// of this file ends here, so no question reads an answer its own way.
fn asks(sender: AccountNumber, flags: u64, action: &crate::Action) -> bool {
    // A buffer of this question's own, zeroed. The node states the full
    // size of what the code returned, whatever fits here, and a negative
    // number for an abort, whose bytes it writes here in place of a value.
    let mut answer = [0u8; 1];
    let size = unsafe {
        crate::native_raw::call(
            sender.value,
            action.service.value,
            action.method.value,
            action.rawData.as_ptr(),
            action.rawData.len() as u32,
            flags,
            answer.as_mut_ptr(),
            answer.len() as i32,
        )
    };
    size == 1 && answer[0] == 1
}

/// HAS A KEY'S CHECKER ASKED ABOUT A PROOF, for a service that checks a
/// signature for itself (a sign-in; not a transaction's claim, which the
/// node checks). The node runs the code `hash` names, whichever account
/// holds it or none, as it runs the code a transaction's claim names, and
/// this answers whether that code ACCEPTED: `true` only where it returned
/// exactly the one byte 01. `false` where the code aborted (this service
/// runs on), returned nothing, or returned any other value of any size.
/// Where the node itself refuses the question (the chain does not hold
/// the code, a limit, a trap), this service's run ends, as after a call
/// to an account with no code.
///
/// The code is named by an action by hash (doc/consensus/claims-build.md,
/// H.5): `service` 0 and the 32 bytes before the arguments, with this
/// service's own account as the sender, which the rule of every call asks.
/// The node hands on none of it: the code is entered by nobody and is told
/// no name.
///
/// WHAT A `true` PROVES. The node runs whatever stored code `hash` names,
/// and code that accepts everything is one upload away: `true` says that
/// THAT code accepted, and by itself nothing about anybody.
///
/// A caller that takes `true` as proof of an ACCOUNT's key must first
/// have had this hash and this key matched against the chain's record of
/// the account, read at the time of asking: the answer of the account's
/// auth service for the claim (`auth-sig` takes a claim only where it
/// stored the key beside this same hash). A caller that takes it as proof
/// of a key no service stored must have the hash from the chain's state
/// itself: the hash of a checker this chain has for the key's type now
/// ([checker_hash] of an allowed verifier; a hash [is_current_checker]
/// accepts).
///
/// A `true` from code that only the request names proves nothing about
/// anybody: a claim the account's auth service did not need, any claim of
/// an account whose auth service takes every claim, a hash handed in by
/// whoever asks to be let in. A caller may ask such code (a sign-in asks
/// the code of every claim it carries, and is refused where one says no)
/// and must let nobody in on its yes. A node-local service reads a hash
/// from the chain's state each time; it does not keep one in its own
/// data.
///
/// `signed_hash`: the 32 bytes that were signed. `key`: the key as a
/// claim holds it. An answer here is this run's: it does not say what the
/// node will answer for a transaction's claim of the same hash (the state,
/// the stack and the count differ: 3.5). For a service.
pub fn checker_accepts(
    hash: &Checksum256,
    signed_hash: &Checksum256,
    key: &[u8],
    proof: &[u8],
) -> bool {
    asks_code(
        crate::get_service(),
        RUN_MODE_VERIFY,
        hash,
        signed_hash,
        key,
        proof,
    )
}

/// HAS THE CODE `hash` NAMES ACCEPTED A PROOF OF POSSESSION
/// (doc/consensus/claims-build.md, 5.5): the proof that whoever registers
/// `key` for `account` holds it, checked by the action `verifyPop` of the
/// code, as `verify-bls` has it (the account, the key, the proof). Asked
/// as [checker_accepts] asks, by hash in the run mode `verify`, with this
/// service's own account as the sender, and answered as it answers:
/// `true` only where the code returned exactly the one byte 01, `false`
/// where it aborted, returned nothing or returned anything else. Where
/// the node itself refuses the question, this service's run ends.
///
/// WHAT A `true` PROVES is what it proves there: that THAT code accepted.
/// A caller that takes it for a producer's key must have had the hash
/// from the chain's record first ([`crate::Consensus::listed`]). For a
/// service.
pub fn checker_accepts_possession(
    hash: &Checksum256,
    account: AccountNumber,
    key: &[u8],
    proof: &[u8],
) -> bool {
    let action = crate::action_by_hash(
        hash,
        crate::MethodNumber::from("verifyPop"),
        &psio::to_pssz(&(account, key.to_vec(), proof.to_vec())),
    );
    asks(crate::get_service(), RUN_MODE_VERIFY, &action)
}

/// A CALL BY VERIFY CODE (doc/consensus/claims-build.md, H.5, place 2; 3.2,
/// "What it may call"): code that checks a claim has the code `hash` names
/// check a proof, and takes its `true` and nothing else: `true` only where
/// the callee returned exactly the one byte 01. The callee is named by an
/// action by hash with `sender` 0, since verify code has no account of its
/// own to name. A callee that aborts ends this run too, and so does a hash
/// the chain does not hold (in the listed mode: one the list lacks). For
/// verify code.
pub fn verify_code_asks(
    hash: &Checksum256,
    signed_hash: &Checksum256,
    key: &[u8],
    proof: &[u8],
) -> bool {
    asks_code(AccountNumber::default(), 0, hash, signed_hash, key, proof)
}

/// KEEPS THE CODE A STORED KEY IS CHECKED BY. A service that stores a key
/// with the hash of its checker's code calls this when it settles the hash:
/// `setcode` then counts the service as one more holder of that code, and
/// the code stays stored whoever else lets go of it (the checker's account
/// is given a newer version; a package is installed again and compresses
/// the same module to other bytes). Without it the key could not be used
/// from the moment the last account that runs the code is given other
/// code (doc/consensus/claims-build.md, 3.3). For a service; calling it
/// again for code the service already holds changes nothing.
pub fn hold_checker_code(code: &crate::CodeRow) {
    use crate::service::ServiceWrapper;
    crate::services::setcode::Wrapper::call().holdCode(
        code.codeHash.clone(),
        code.vmType,
        code.vmVersion,
    );
}

/// THE ONE FORM OF A KEY, for telling whether two keys are the same key.
///
/// A key of a type the table knows has two forms that its verifiers take:
/// its point uncompressed (04 || X || Y) or compressed (02 or 03, by whether
/// Y is even or odd, then X). They are other bytes and the same key. This
/// answers the DER SubjectPublicKeyInfo with the point compressed: `spki`
/// itself where its point is compressed already, and the same key rebuilt
/// around 02 or 03 || X where its point is uncompressed.
///
/// Anything else is answered as it is: bytes that are no key of a known
/// type, and a point in a form the verifiers refuse (the hybrid form).
/// There is no curve arithmetic here, and whether the point is on the curve
/// is not examined: 04 || X || Y that is no point is given the form of the
/// key with that X and a Y of that parity. No proof can be made for such
/// bytes, so the only effect is that they are taken for that key.
///
/// Whoever stores a key keeps the bytes it was given; this is for
/// comparing.
pub fn compressed_key(spki: &[u8]) -> Vec<u8> {
    let Some((key_type, point)) = KEY_TYPES
        .into_iter()
        .find_map(|t| ec_point(spki, t).map(|point| (t, point)))
    else {
        return spki.to_vec();
    };
    let coordinate = key_type.coordinate_size();
    if point.len() != 1 + 2 * coordinate || point[0] != 0x04 {
        return spki.to_vec();
    }
    let algorithm = key_type.algorithm();
    let mut key = Vec::with_capacity(2 + algorithm.len() + 3 + 1 + coordinate);
    key.extend_from_slice(&[0x30, (algorithm.len() + 3 + 1 + coordinate) as u8]);
    key.extend_from_slice(algorithm);
    key.extend_from_slice(&[0x03, (1 + coordinate + 1) as u8, 0x00]);
    key.push(0x02 | (point[2 * coordinate] & 1));
    key.extend_from_slice(&point[1..1 + coordinate]);
    key
}

// ---------------------------------------------------------------------
// What a signer states for one check
// ---------------------------------------------------------------------

/// WHAT ONE CHECK BY A VERIFIER NEEDS, in the gas of a claim
/// (doc/consensus/claims.md, section 7): what a signer states for a claim
/// that the verifier's code checks, beyond the chain's `setup`. One need
/// for each verifier, and this is the one place they are: a signer asks
/// here for the verifier of the key it signs with, and a verifier with no
/// need here gets no guess.
///
/// THEY ARE A SIGNER'S STATEMENT, NOT CONSENSUS: a node holds a
/// transaction to the budget its header states, whatever its signer went
/// by. EACH IS MADE BY ONE RULE ([`need_by_the_rule`]) from one run,
/// recorded beside it: the costliest the node made for a check by the
/// Rust build of the verifier that the Rust node's tests store, over
/// accepted and refused inputs (32 keys and hashes, each key in both its
/// forms, each refused for another hash and for another key, and what is
/// refused before the arithmetic; 8 keys for verify-bls and for
/// verify-384). The run is recorded as a node keeps one ([`Run`]): the
/// engine's count with the one call to the node an accepted check makes,
/// no code called, and the 64 KiB pages of memory the checker's instance
/// holds (doc/consensus/claims-build.md, 4.1, "Measured" and "Memory";
/// the Rust node's test `what_the_stored_checkers_use` pins the counts
/// and holds each figure here to its measurement).
///
/// A NEED HAS THREE PARTS ([`CheckNeed`]), because a node charges the
/// three by three rules: the count is the same under every pair, a code
/// the check calls costs the chain's `setup`, and a page costs that
/// `setup` divided by [`claim_gas::PAGES_A_SETUP`]. The need UNDER A PAIR
/// is the units, each called code at that pair's `setup` and each page
/// at that pair's price ([`CheckNeed::under`]). None of the four calls
/// code, so the second part is 0 for each of them. Who states a budget
/// under a pair states the needs under it: [`signature_budget`],
/// [`key_signature_budget`], a head
/// ([`crate::SigningHead::key_signature_budget`]), and the two that give
/// the needs themselves ([`check_needs_under`], [`key_check_needs_under`]).
///
/// THE FUNCTIONS THAT TAKE NO PAIR STATE THE NEED UNDER THE DEFAULT PAIR
/// ([`check_need`], [`key_check_need`], their plurals, and the four
/// `VERIFY_*_NEED`): its pages at 250,000 each. On a chain whose `setup`
/// is larger a check is charged more for its pages than that holds, and
/// on one whose `setup` is smaller, less (the test
/// `a_head_states_the_pages_of_a_check_at_its_own_setup` has the first
/// setups at which the default page falls short). They are for a chain
/// with the default pair and for the numbers the text gives. NO SIGNER OF
/// THIS LIBRARY ASKS THEM: its own signer (`sign_transaction`,
/// `sign_login`) takes each key's need under the pair it is given
/// ([`key_check_need_parts`], [`CheckNeed::under`]), which is what a head
/// states (the test
/// `the_librarys_signer_states_the_pages_of_a_check_at_the_heads_setup`).
///
/// OPEN: a need is of the code a verifier holds today. A verifier whose
/// code is replaced by costlier code makes transactions that state the old
/// need fail until the need here follows.
///
/// THE COSTLIEST RUN MEASURED for a check by each verifier: its count
/// with its call, by the weights a claim's code is counted with
/// (doc/consensus/claims-build.md, 4.1, "The weights"), and the pages of
/// its instance (1 for each of the four). None of the four calls other
/// code.
pub const VERIFY_K1_RUN: Run = Run {
    counted: 13_221_945,
    called: 0,
    pages: 1,
};
pub const VERIFY_R1_RUN: Run = Run {
    counted: 27_741_324,
    called: 0,
    pages: 1,
};
/// (`verifySys`, one key)
pub const VERIFY_BLS_RUN: Run = Run {
    counted: 866_957_006,
    called: 0,
    pages: 1,
};
pub const VERIFY_384_RUN: Run = Run {
    counted: 127_950_060,
    called: 0,
    pages: 1,
};

/// What a node draws from the budget for `run` under the default pair
/// ([`Run::used`]): the figure the rule is applied to.
const fn drawn_under_the_default_pair(run: Run) -> u64 {
    let drawn = run.used(claim_gas::DEFAULT_PAIR);
    assert!(drawn <= u64::MAX as u128, "no check uses this much");
    drawn as u64
}

/// THE MOST THE NODE DREW from the budget for a check by each verifier,
/// UNDER THE DEFAULT PAIR: what its costliest run is charged there, the
/// figure its need is made from ([`need_by_the_rule`]). The Rust node's
/// test `what_the_stored_checkers_use` holds each to its measurement, to
/// the unit. They are 13,471,945; 27,991,324; 867,207,006; 128,200,060:
/// each count with its call, and 250,000 for the one page of the
/// instance.
pub const VERIFY_K1_MEASURED: u64 = drawn_under_the_default_pair(VERIFY_K1_RUN);
pub const VERIFY_R1_MEASURED: u64 = drawn_under_the_default_pair(VERIFY_R1_RUN);
/// (`verifySys`, one key)
pub const VERIFY_BLS_MEASURED: u64 = drawn_under_the_default_pair(VERIFY_BLS_RUN);
pub const VERIFY_384_MEASURED: u64 = drawn_under_the_default_pair(VERIFY_384_RUN);

/// THE ONE RULE EVERY NEED IS MADE BY: the most the node drew from the
/// budget for a check by the checker, over accepted and refused inputs
/// (its count, its call to the node and the pages of its instance), and
/// 30% more, up to a multiple of 500,000. The 30% is room for
/// the keys and hashes not tried and for a compiler that builds the same
/// source otherwise: a judgement, not a bound on what a check can use.
pub const fn need_by_the_rule(measured: u64) -> u64 {
    // (in more than 64 bits on the way)
    let need = (measured as u128 * 13).div_ceil(10).div_ceil(500_000) * 500_000;
    assert!(need <= u64::MAX as u128, "no check uses this much");
    need as u64
}

/// WHAT ONE CHECK NEEDS, IN ITS THREE PARTS: what a signer states for it
/// beyond the chain's `setup`. They are the three things a node charges
/// a run ([`Run::used`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckNeed {
    /// Counted units, which are the same under every pair: with the
    /// rule's room.
    pub units: u64,
    /// The codes the check calls, each counted once however often it is
    /// called (doc/consensus/claims-build.md, 5.7). A COUNT and no price:
    /// a called code costs the chain's `setup`, which is asked where a
    /// pair is known. 0 for a checker that calls no code, as each of the
    /// four standard ones is.
    pub called: u64,
    /// The 64 KiB pages of memory the checker's instances hold: its own
    /// and those of the codes it calls. A COUNT and no price: what a page
    /// costs is asked where a pair is known ([`claim_gas::page`]).
    pub pages: u64,
}

impl CheckNeed {
    /// THE PARTS THE ONE RULE MAKES of the costliest run measured. The
    /// rule ([`need_by_the_rule`]) is applied to what the run is charged
    /// under the default pair, called codes and pages and all. The called
    /// codes and the pages are the run's; the units are what is left of
    /// the rule's number after those at the default prices. So under the
    /// default pair the need is the rule's number to the unit, and all
    /// the rule's room is in the units.
    ///
    /// FOR A RUN THAT CALLED NO CODE, as each of the four is, the second
    /// part is 0 and the other two are what they were before a need had
    /// it.
    pub const fn by_the_rule(measured: Run) -> CheckNeed {
        let whole = need_by_the_rule(drawn_under_the_default_pair(measured));
        // (The called codes and the pages at the default prices are part
        // of what the run is charged there, which fits 64 bits, and the
        // rule's number is not under that: neither product is too large
        // and the difference is not under 0.)
        let called = measured.called * claim_gas::DEFAULT_SETUP;
        let pages = measured.pages * claim_gas::page(claim_gas::DEFAULT_SETUP);
        CheckNeed {
            units: whole - called - pages,
            called: measured.called,
            pages: measured.pages,
        }
    }

    /// THE NEED UNDER `pair`: the units, each called code at that pair's
    /// `setup`, and each page at that pair's price ([`claim_gas::page`]
    /// of its `setup`): what a node charges a run, part for part
    /// ([`Run::used`]). Past 64 bits it is held at the largest number: a
    /// called code or a page has a price there, so `setup` is not 0, and
    /// no limit covers that need and a `setup`.
    pub const fn under(self, pair: Pair) -> u64 {
        let called = self.called as u128 * pair.setup as u128;
        let pages = self.pages as u128 * claim_gas::page(pair.setup) as u128;
        let need = called
            .saturating_add(pages)
            .saturating_add(self.units as u128);
        if need > u64::MAX as u128 {
            u64::MAX
        } else {
            need as u64
        }
    }
}

/// verify-k1: 18,000,000 under the default pair.
pub const VERIFY_K1_NEED: u64 = need_by_the_rule(VERIFY_K1_MEASURED);
/// verify-r1: 36,500,000 under the default pair.
pub const VERIFY_R1_NEED: u64 = need_by_the_rule(VERIFY_R1_MEASURED);
/// verify-bls (`verifySys`, one key): 1,127,500,000 under the default
/// pair.
pub const VERIFY_BLS_NEED: u64 = need_by_the_rule(VERIFY_BLS_MEASURED);
/// verify-384: 167,000,000 under the default pair.
pub const VERIFY_384_NEED: u64 = need_by_the_rule(VERIFY_384_MEASURED);

/// Verifiers WITH NO NEED HERE: no build of them is among the modules the
/// Rust node's tests store, so their check is not measured, and no number
/// is made up for them. verify-br1 has a C++ build only. The two that the
/// table of key types above does not name, verify-fn5 (Falcon-512) and
/// verify-mld (ML-DSA), have a Rust build that is not stored there. None
/// of the three is the default verifier of a type of key.
const NEED_NOT_MEASURED: [AccountNumber; 3] = [
    VERIFY_BR1,
    AccountNumber::new(account_raw!("verify-fn5")),
    AccountNumber::new(account_raw!("verify-mld")),
];

/// Why a signer has nothing to state for a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCheckNeed {
    /// A verifier whose check has not been measured.
    NotMeasured(AccountNumber),
    /// A key of a type whose check has not been measured: the type's
    /// default verifier has no need ([`KeyType::check_need`]).
    TypeNotMeasured(KeyType),
    /// An account that is no verifier with a need here.
    NotAVerifier(AccountNumber),
    /// Bytes that are no public key of a type the table above names.
    NoKeyType,
}

impl core::fmt::Display for NoCheckNeed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NoCheckNeed::NotMeasured(verifier) => {
                write!(f, "what a check by {verifier} needs is not measured yet")
            }
            NoCheckNeed::TypeNotMeasured(key_type) => write!(
                f,
                "what the check of a key of type {} needs is not measured yet",
                key_type.name()
            ),
            NoCheckNeed::NotAVerifier(account) => {
                write!(f, "{account} is no verifier whose check has a need stated")
            }
            NoCheckNeed::NoKeyType => f.write_str("no verify service takes this kind of key"),
        }
    }
}

impl std::error::Error for NoCheckNeed {}

/// THE ONE TABLE: the costliest run measured for ONE check by
/// `verifier`'s code, as a node keeps a run. The figure
/// ([`check_measured`]) and the need ([`check_need_parts`]) are made from
/// it. An account with no run here is refused: nothing is guessed for it.
pub fn check_measured_run(verifier: AccountNumber) -> Result<Run, NoCheckNeed> {
    match verifier {
        VERIFY_K1 => Ok(VERIFY_K1_RUN),
        VERIFY_R1 => Ok(VERIFY_R1_RUN),
        VERIFY_BLS => Ok(VERIFY_BLS_RUN),
        VERIFY_384 => Ok(VERIFY_384_RUN),
        other if NEED_NOT_MEASURED.contains(&other) => Err(NoCheckNeed::NotMeasured(other)),
        other => Err(NoCheckNeed::NotAVerifier(other)),
    }
}

/// The most the node drew from the budget for ONE check by `verifier`'s
/// code under the default pair (its count, its call to the node and the
/// pages of its instance): what its need is made from. An account with no
/// run above is refused, as [`check_need`] refuses it.
pub fn check_measured(verifier: AccountNumber) -> Result<u64, NoCheckNeed> {
    check_measured_run(verifier).map(drawn_under_the_default_pair)
}

/// What a signer states for ONE check by `verifier`'s code, beyond the
/// chain's `setup`, IN ITS PARTS ([`CheckNeed::by_the_rule`] of the
/// costliest run measured). Under a pair it is [`CheckNeed::under`]. An
/// account with no run above is refused: nothing is guessed for it.
pub fn check_need_parts(verifier: AccountNumber) -> Result<CheckNeed, NoCheckNeed> {
    check_measured_run(verifier).map(CheckNeed::by_the_rule)
}

/// [`check_need_parts`] UNDER THE DEFAULT PAIR: one number, with the pages
/// at the default `setup`. For a chain with the default pair.
pub fn check_need(verifier: AccountNumber) -> Result<u64, NoCheckNeed> {
    Ok(check_need_parts(verifier)?.under(claim_gas::DEFAULT_PAIR))
}

/// [`check_needs_under`] the default pair.
pub fn check_needs(verifiers: &[AccountNumber]) -> Result<Vec<u64>, NoCheckNeed> {
    check_needs_under(claim_gas::DEFAULT_PAIR, verifiers)
}

/// What a check by each of `verifiers` needs under `pair`
/// ([`check_need_parts`], [`CheckNeed::under`]), in their order: the needs
/// of a transaction whose claims those verifiers check, one for each
/// claim ([`claim_gas::budget`]). One verifier without a need, and there
/// are none.
pub fn check_needs_under(pair: Pair, verifiers: &[AccountNumber]) -> Result<Vec<u64>, NoCheckNeed> {
    verifiers
        .iter()
        .map(|verifier| Ok(check_need_parts(*verifier)?.under(pair)))
        .collect()
}

/// What a signer states for ONE check of a signature of the key whose DER
/// SubjectPublicKeyInfo is `spki`, beyond the chain's `setup`, IN ITS TWO
/// PARTS: the need of the default verifier of the key's type
/// ([`KeyType::check_need_parts`]). Under a pair it is
/// [`CheckNeed::under`].
///
/// BY THE KEY'S TYPE, NOT BY THE CODE ITS CLAIM NAMES. A transaction's
/// claim names code by its hash, and the runs above are of the code that
/// was measured, kept under its verifier's account: nothing here has a
/// need for a hash. The hash a signer is handed is that of the code the
/// type's default verifier holds now, or the one stored with the key: the
/// code a verifier allowed for the type held when the key was stored. So
/// this is the need of the code the claim names where that is the measured
/// code, and a statement the node holds the transaction to where it is not
/// (code the default verifier held before or was given since; on a chain
/// that has verify-br1, its code stored with a P-256 key, which the hash
/// alone does not tell from verify-r1's). A caller that knows better
/// states the need itself.
pub fn key_check_need_parts(spki: &[u8]) -> Result<CheckNeed, NoCheckNeed> {
    key_type(spki)
        .ok_or(NoCheckNeed::NoKeyType)?
        .check_need_parts()
}

/// [`key_check_need_parts`] UNDER THE DEFAULT PAIR: one number, with the
/// pages at the default `setup`. For a chain with the default pair.
pub fn key_check_need(spki: &[u8]) -> Result<u64, NoCheckNeed> {
    Ok(key_check_need_parts(spki)?.under(claim_gas::DEFAULT_PAIR))
}

/// [`key_check_needs_under`] the default pair.
pub fn key_check_needs<K: AsRef<[u8]>>(
    keys: impl IntoIterator<Item = K>,
) -> Result<Vec<u64>, NoCheckNeed> {
    key_check_needs_under(claim_gas::DEFAULT_PAIR, keys)
}

/// What the check of a signature of each of `keys` needs under `pair`
/// ([`key_check_need_parts`], [`CheckNeed::under`]), in their order: the
/// needs of a transaction whose claims are for those keys, one for each
/// claim ([`claim_gas::budget`]). One key without a need, and there are
/// none. A signer whose transaction has other claims too adds a need for
/// each of those, in the claims' order, and states the budget itself.
pub fn key_check_needs_under<K: AsRef<[u8]>>(
    pair: Pair,
    keys: impl IntoIterator<Item = K>,
) -> Result<Vec<u64>, NoCheckNeed> {
    keys.into_iter()
        .map(|key| Ok(key_check_need_parts(key.as_ref())?.under(pair)))
        .collect()
}

/// Why a signer states no budget for its claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSignatureBudget {
    /// One of the verifiers has no need here.
    Need(NoCheckNeed),
    /// The chain's whole limit does not cover the checks of this many
    /// claims.
    OverTheLimit(usize),
}

impl core::fmt::Display for NoSignatureBudget {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            NoSignatureBudget::Need(why) => why.fmt(f),
            NoSignatureBudget::OverTheLimit(claims) => write!(
                f,
                "{claims} signatures need more than the chain allows one transaction's proofs"
            ),
        }
    }
}

impl std::error::Error for NoSignatureBudget {}

/// The budget a signer states under `pair` for a transaction whose claims
/// `verifiers` check, one for each claim in the claims' order: the
/// smallest pattern that covers every `setup` and what every check needs
/// UNDER THAT PAIR ([`check_needs_under`]). No claim: 0.
pub fn signature_budget(pair: Pair, verifiers: &[AccountNumber]) -> Result<u16, NoSignatureBudget> {
    let needs = check_needs_under(pair, verifiers).map_err(NoSignatureBudget::Need)?;
    claim_gas::budget(pair, &needs).ok_or(NoSignatureBudget::OverTheLimit(verifiers.len()))
}

/// THE BUDGET BY THE TYPES OF THE KEYS: what a signer states under `pair`
/// for a transaction whose claims are for `keys` (each the DER
/// SubjectPublicKeyInfo of a key, as a claim holds it), one for each
/// claim in the claims' order. It is the smallest pattern that covers,
/// for each key, one `setup` and what the check of a key of its type
/// needs UNDER THAT PAIR ([`key_check_needs_under`]): its units, and the
/// pages of its checker's instance at that pair's price. No key: 0.
///
/// A key is refused, and nothing is stated for any of them, where its
/// bytes are no key of a type the table names
/// ([`NoCheckNeed::NoKeyType`]) or its type's check is not measured
/// ([`NoCheckNeed::TypeNotMeasured`], which names the type). A claim that
/// is for no such key has no need here: a BLS key (it is no
/// SubjectPublicKeyInfo; its verifier has a need, [`check_need_parts`] of
/// [`VERIFY_BLS`]), an app's evidence, a carried proof. Whoever signs
/// with one states the needs of its claims itself
/// ([`claim_gas::budget`]).
///
/// MORE CHECKS THAN THE CHAIN'S WHOLE LIMIT HOLDS are refused
/// ([`NoSignatureBudget::OverTheLimit`]), counted BY THE NEED, which has
/// the rule's room, and not by the use measured: under the default pair
/// the 33rd P-384 key is refused, where the limit would hold 42 checks by
/// the largest use measured. By design: a signer states what it holds its
/// checks to need.
///
/// A signer that holds the node's answer asks its head
/// ([`crate::SigningHead::key_signature_budget`],
/// [`crate::SigningHead::hash_tapos_for_keys`]).
pub fn key_signature_budget<K: AsRef<[u8]>>(
    pair: Pair,
    keys: impl IntoIterator<Item = K>,
) -> Result<u16, NoSignatureBudget> {
    let needs = key_check_needs_under(pair, keys).map_err(NoSignatureBudget::Need)?;
    claim_gas::budget(pair, &needs).ok_or(NoSignatureBudget::OverTheLimit(needs.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spki(key_type: KeyType, point: &[u8]) -> Vec<u8> {
        let algorithm = key_type.algorithm();
        let mut result = vec![0x30, (algorithm.len() + 3 + point.len()) as u8];
        result.extend_from_slice(algorithm);
        result.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
        result.extend_from_slice(point);
        result
    }

    #[test]
    fn account_names_round_trip() {
        assert_eq!(VERIFY_K1.to_string(), "verify-k1");
        assert_eq!(VERIFY_R1.to_string(), "verify-r1");
        assert_eq!("verify-k1".parse::<AccountNumber>().unwrap(), VERIFY_K1);
        assert_eq!("verify-r1".parse::<AccountNumber>().unwrap(), VERIFY_R1);
        assert_eq!(VERIFY_BR1.to_string(), "verify-br1");
        assert_eq!(VERIFY_BLS.to_string(), "verify-bls");
        assert_eq!("verify-br1".parse::<AccountNumber>().unwrap(), VERIFY_BR1);
        assert_ne!(VERIFY_K1, VERIFY_R1);
        assert_ne!(VERIFY_R1, VERIFY_BR1);
        assert_ne!(VERIFY_K1, VERIFY_BR1);
    }

    /// What a signer states for a check is the number of the verifier
    /// that checks it, and a verifier without a number is refused. (The
    /// faults: one figure for every verifier; a figure for a verifier that
    /// was not measured, or for an account that is no verifier.)
    #[test]
    fn a_signer_states_what_the_verifier_of_each_claim_needs() {
        use crate::claim_gas::{self, Pair};
        assert_eq!(check_need(VERIFY_K1), Ok(18_000_000));
        assert_eq!(check_need(VERIFY_R1), Ok(36_500_000));
        assert_eq!(check_need(VERIFY_BLS), Ok(1_127_500_000));
        assert_eq!(check_need(VERIFY_384), Ok(167_000_000));
        for name in ["verify-br1", "verify-fn5", "verify-mld"] {
            let verifier: AccountNumber = name.parse().unwrap();
            assert_eq!(
                check_need(verifier),
                Err(NoCheckNeed::NotMeasured(verifier))
            );
            assert_eq!(
                check_need(verifier).unwrap_err().to_string(),
                format!("what a check by {name} needs is not measured yet")
            );
        }
        let other = AccountNumber::new(account_raw!("auth-sig"));
        assert_eq!(check_need(other), Err(NoCheckNeed::NotAVerifier(other)));
        assert_eq!(
            check_need(other).unwrap_err().to_string(),
            "auth-sig is no verifier whose check has a need stated"
        );
        assert_eq!(
            check_need(AccountNumber::new(0)),
            Err(NoCheckNeed::NotAVerifier(AccountNumber::new(0)))
        );
        // Every verifier the table allows for a type of key has a number
        // or is named as not measured: none is unknown here.
        for key_type in KEY_TYPES {
            for verifier in key_type.allowed_verifiers() {
                assert_ne!(
                    check_need(*verifier),
                    Err(NoCheckNeed::NotAVerifier(*verifier)),
                    "{verifier}"
                );
            }
        }

        // The default verifier of every type of key has a number: the
        // library's signer signs with every key it can hold.
        for key_type in KEY_TYPES {
            assert!(check_need(key_type.verifier()).is_ok(), "{key_type:?}");
        }

        // By a key: the need of the default verifier of its type, whatever
        // id its claim names. (The fault: one figure for every type.)
        let k1 = spki(KeyType::Secp256k1, &[2; 33]);
        let r1 = spki(KeyType::Secp256r1, &[2; 33]);
        let p384 = spki(KeyType::Secp384r1, &[2; 49]);
        assert_eq!(key_check_need(&k1), Ok(VERIFY_K1_NEED));
        assert_eq!(key_check_need(&r1), Ok(VERIFY_R1_NEED));
        assert_eq!(key_check_need(&p384), Ok(167_000_000));
        for no_key in [&[][..], &k1[..k1.len() - 1], b"verify-k1"] {
            assert_eq!(key_check_need(no_key), Err(NoCheckNeed::NoKeyType));
        }
        assert_eq!(
            NoCheckNeed::NoKeyType.to_string(),
            "no verify service takes this kind of key"
        );
        for key_type in KEY_TYPES {
            let point = vec![2; key_type.coordinate_size() + 1];
            assert_eq!(
                key_check_need(&spki(key_type, &point)),
                check_need(key_type.verifier())
            );
        }

        // The needs of a transaction's claims, in the claims' order; one
        // verifier without a need, and nothing is stated.
        assert_eq!(
            check_needs(&[VERIFY_R1, VERIFY_K1, VERIFY_R1]),
            Ok(vec![36_500_000, 18_000_000, 36_500_000])
        );
        assert_eq!(check_needs(&[]), Ok(vec![]));
        assert_eq!(
            check_needs(&[VERIFY_K1, VERIFY_384]),
            Ok(vec![18_000_000, 167_000_000])
        );
        assert_eq!(
            check_needs(&[VERIFY_K1, VERIFY_BR1, other]),
            Err(NoCheckNeed::NotMeasured(VERIFY_BR1))
        );

        // The budget: the smallest pattern that covers a setup and the
        // need for each claim.
        let pair = Pair {
            limit: 1 << 32,
            setup: 1_000_000,
        };
        assert_eq!(signature_budget(pair, &[]), Ok(0));
        for verifiers in [
            &[VERIFY_K1][..],
            &[VERIFY_R1],
            &[VERIFY_BLS],
            &[VERIFY_K1, VERIFY_R1, VERIFY_BLS, VERIFY_K1],
        ] {
            let pattern = signature_budget(pair, verifiers).unwrap();
            let needs = check_needs(verifiers).unwrap();
            assert!(
                claim_gas::settle(pair, pattern, &needs).is_ok(),
                "{verifiers:?}"
            );
            assert!(
                claim_gas::settle(pair, pattern - 1, &needs).is_err(),
                "{verifiers:?}"
            );
        }
        // A check by verify-k1 is not stated as one by verify-bls is.
        assert!(
            signature_budget(pair, &[VERIFY_K1]).unwrap()
                < signature_budget(pair, &[VERIFY_R1]).unwrap()
        );
        assert!(
            signature_budget(pair, &[VERIFY_R1]).unwrap()
                < signature_budget(pair, &[VERIFY_BLS]).unwrap()
        );
        // Three checks of a BLS signature are within this limit, four are
        // not.
        assert!(signature_budget(pair, &[VERIFY_BLS; 3]).is_ok());
        let over = signature_budget(pair, &[VERIFY_BLS; 4]).unwrap_err();
        assert_eq!(over, NoSignatureBudget::OverTheLimit(4));
        assert_eq!(
            over.to_string(),
            "4 signatures need more than the chain allows one transaction's proofs"
        );
        // No budget is stated for a claim whose verifier has no need.
        let unmeasured = signature_budget(pair, &[VERIFY_K1, VERIFY_BR1]).unwrap_err();
        assert_eq!(
            unmeasured,
            NoSignatureBudget::Need(NoCheckNeed::NotMeasured(VERIFY_BR1))
        );
        assert_eq!(
            unmeasured.to_string(),
            "what a check by verify-br1 needs is not measured yet"
        );
    }

    /// BY THE TYPES OF ITS KEYS a signer states what the verifiers of
    /// those types need. Through the entry points that take the keys, a
    /// K1 key and a P-384 key state what [`signature_budget`] states for
    /// verify-k1 and verify-384, under the pair that is given or that the
    /// head carries: the needs under THAT pair ([`check_needs_under`]),
    /// in the smallest pattern that covers them. (The fault: one figure
    /// for every claim whatever key signs; the needs of another pair.)
    #[test]
    fn a_signer_states_by_the_types_of_its_keys_what_their_checks_need() {
        use crate::claim_gas::{self, Pair};
        let k1 = spki(KeyType::Secp256k1, &[2; 33]);
        let r1 = spki(KeyType::Secp256r1, &[2; 33]);
        let p384 = spki(KeyType::Secp384r1, &[2; 49]);
        let head_under = |pair: Pair| {
            crate::SigningHead::of_block(
                77,
                &[7; 32],
                crate::TimePointSec::from_ticks(1_700_000_000),
                pair,
            )
        };
        // (not the default pair alone: the budget is counted in the pair
        // that is given, and a head's in the pair it carries)
        let another = Pair {
            limit: 1 << 34,
            setup: 2_500_000,
        };
        for pair in [claim_gas::DEFAULT_PAIR, another] {
            let head = head_under(pair);
            for (keys, verifiers) in [
                (vec![&k1], vec![VERIFY_K1]),
                (vec![&p384], vec![VERIFY_384]),
                (vec![&r1], vec![VERIFY_R1]),
                (
                    vec![&k1, &p384, &r1, &p384],
                    vec![VERIFY_K1, VERIFY_384, VERIFY_R1, VERIFY_384],
                ),
                (vec![], vec![]),
            ] {
                let stated = signature_budget(pair, &verifiers);
                assert!(stated.is_ok(), "{verifiers:?}");
                // (by default, and under the pair)
                assert_eq!(key_check_needs(&keys), check_needs(&verifiers));
                let needs = check_needs_under(pair, &verifiers).unwrap();
                assert_eq!(key_check_needs_under(pair, &keys), Ok(needs.clone()));
                assert_eq!(stated.ok(), claim_gas::budget(pair, &needs));
                assert_eq!(key_signature_budget(pair, &keys), stated, "{verifiers:?}");
                assert_eq!(head.key_signature_budget(&keys), stated, "{verifiers:?}");
                // The header: the head's own, with that budget.
                assert_eq!(
                    head.hash_tapos_for_keys(&keys),
                    Ok(crate::Tapos {
                        claimBudget: stated.unwrap(),
                        ..head.hash_tapos()
                    }),
                    "{verifiers:?}"
                );
            }
        }
        // (the two pairs do not state the same pattern for the same keys)
        assert_ne!(
            head_under(claim_gas::DEFAULT_PAIR).key_signature_budget([&p384]),
            head_under(another).key_signature_budget([&p384])
        );

        // The pattern is the smallest that holds the need of the key's
        // type under the head's pair: the need is within it, and within
        // no pattern less.
        for pair in [claim_gas::DEFAULT_PAIR, another] {
            for (key, key_type) in [
                (&k1, KeyType::Secp256k1),
                (&r1, KeyType::Secp256r1),
                (&p384, KeyType::Secp384r1),
            ] {
                let by_type = head_under(pair).key_signature_budget([key]).unwrap();
                let need = [key_type.check_need_parts().unwrap().under(pair)];
                assert!(claim_gas::settle(pair, by_type, &need).is_ok());
                assert!(claim_gas::settle(pair, by_type - 1, &need).is_err());
            }
        }
        let pair = claim_gas::DEFAULT_PAIR;
        let head = head_under(pair);

        // REFUSED, AND NO HEADER IS MADE TO SIGN: bytes that are no key
        // of a type the table names, wherever among the keys they are
        // (the last is a BLS key's size: it is no SubjectPublicKeyInfo);
        for no_key in [&b""[..], &k1[..k1.len() - 1], b"verify-k1", &[0x80; 48]] {
            let refusal = NoSignatureBudget::Need(NoCheckNeed::NoKeyType);
            for keys in [vec![no_key], vec![&k1[..], no_key], vec![no_key, &p384[..]]] {
                assert_eq!(key_check_needs(&keys), Err(NoCheckNeed::NoKeyType));
                assert_eq!(key_signature_budget(pair, &keys), Err(refusal));
                assert_eq!(head.key_signature_budget(&keys), Err(refusal));
                assert_eq!(head.hash_tapos_for_keys(&keys), Err(refusal));
            }
        }
        // and more checks than the chain's whole limit holds: 25 of a
        // P-384 signature are within the default limit, 26 are not.
        assert!(head.hash_tapos_for_keys(vec![&p384; 25]).is_ok());
        let over = head.hash_tapos_for_keys(vec![&p384; 26]).unwrap_err();
        assert_eq!(over, NoSignatureBudget::OverTheLimit(26));
        assert_eq!(
            head.key_signature_budget(vec![&p384; 26]),
            Err(NoSignatureBudget::OverTheLimit(26))
        );
        // (BY DESIGN the 26th is refused although the limit would hold
        // more checks than 25 by the largest use measured, 33 of them: a
        // signer states the need, which has the rule's room, and not the
        // use)
        let measured = |claims: usize| vec![VERIFY_384_MEASURED; claims];
        assert!(claim_gas::budget(pair, &measured(33)).is_some());
        assert_eq!(claim_gas::budget(pair, &measured(34)), None);
    }

    /// THE ONE FIGURE BY COUNT (GOING; `claim_gas::SIGNATURE_CHECK`) AND
    /// WHAT ITS COMMENT SAYS OF IT, held to the costliest runs measured
    /// as a node charges them under the default pair: one claim stated by
    /// count holds the check of a K1 and of an R1 signature, and the check
    /// of a P-384 and of a BLS signature is over it. By its type a K1 key
    /// states less than the figure and a P-384 key more. (Nothing here is
    /// of the entry points by the types of the keys but the last two
    /// lines: this holds the words of the comment while the figure
    /// stays.)
    #[test]
    fn the_one_figure_by_count_holds_a_k1_and_an_r1_check_and_no_p384_or_bls_one() {
        use crate::claim_gas::{self, Refusal, DEFAULT_PAIR};
        let head = crate::SigningHead::of_block(
            77,
            &[7; 32],
            crate::TimePointSec::from_ticks(1_700_000_000),
            DEFAULT_PAIR,
        );
        let by_count = head.signature_budget(1).unwrap();
        assert_eq!(
            Some(by_count),
            claim_gas::budget(DEFAULT_PAIR, &[claim_gas::SIGNATURE_CHECK])
        );
        for (run, within) in [
            (VERIFY_K1_RUN, true),
            (VERIFY_R1_RUN, true),
            (VERIFY_384_RUN, false),
            (VERIFY_BLS_RUN, false),
        ] {
            let used = u64::try_from(run.used(DEFAULT_PAIR)).unwrap();
            assert_eq!(
                claim_gas::settle(DEFAULT_PAIR, by_count, &[used]).err(),
                (!within).then_some(Refusal::RunOver),
                "{run:?}"
            );
        }
        let k1 = spki(KeyType::Secp256k1, &[2; 33]);
        let p384 = spki(KeyType::Secp384r1, &[2; 49]);
        assert!(head.key_signature_budget([&k1]).unwrap() < by_count);
        assert!(head.key_signature_budget([&p384]).unwrap() > by_count);
    }

    /// A KEY OF A TYPE WHOSE CHECK IS NOT MEASURED IS REFUSED IN WORDS
    /// THAT NAME THE TYPE: whoever signs holds a key and knows its type,
    /// not the account of a verifier. (The fault: the refusal names the
    /// verifier, or names nothing.)
    ///
    /// NO TYPE THE TABLE HAS IS WITHOUT A NEED TODAY: the default verifier
    /// of each of the three is measured, so no key meets this refusal
    /// yet. It is shown with every verifier the table allows a type in
    /// the place of the type's own: one of them, verify-br1 for R1, is
    /// not measured.
    ///
    /// WHAT THIS HOLDS AND WHAT IT DOES NOT. The path from a key to its
    /// NUMBERS is held: under a pair whose page is not the default's, a
    /// hop to another type's verifier, or to a need that lost its pages
    /// on the way, gives another number (each type has its own units,
    /// and each holds 1 page).
    /// The path from a key to the REFUSAL IS NOT HELD: that
    /// [`KeyType::check_need_parts`] hands its verifier through
    /// `need_of_type`, and does not ask [`check_need_parts`] itself,
    /// shows only for a type whose default verifier has no need, and
    /// there is none. A test of that hop comes with the first such type.
    #[test]
    fn a_type_of_key_whose_check_is_not_measured_is_refused_by_its_name() {
        use crate::claim_gas::{self, Pair};
        assert_eq!(KeyType::Secp256k1.name(), "K1");
        assert_eq!(KeyType::Secp256r1.name(), "R1");
        assert_eq!(KeyType::Secp384r1.name(), "P-384");
        // The need of a type is the need of its default verifier, in its
        // parts and under the default pair.
        for key_type in KEY_TYPES {
            let parts = key_type.check_need_parts();
            assert_eq!(parts, check_need_parts(key_type.verifier()));
            assert_eq!(key_type.check_need(), check_need(key_type.verifier()));
            assert_eq!(
                key_type.check_need(),
                Ok(parts.unwrap().under(claim_gas::DEFAULT_PAIR)),
                "{key_type:?}"
            );
        }
        assert_eq!(KeyType::Secp256k1.check_need(), Ok(18_000_000));
        assert_eq!(KeyType::Secp256r1.check_need(), Ok(36_500_000));
        assert_eq!(KeyType::Secp384r1.check_need(), Ok(167_000_000));

        // FROM A KEY, under a pair whose page is 2,000,000: each type's
        // own units and its own page at that price. (Under the default
        // pair's page the same hops give 18,000,000, 36,500,000 and
        // 167,000,000; here a need without its page, or with the
        // default's, is another number.)
        let pair = Pair {
            limit: 1 << 34,
            setup: 8_000_000,
        };
        for (key_type, need) in [
            (KeyType::Secp256k1, 17_750_000 + 2_000_000),
            (KeyType::Secp256r1, 36_250_000 + 2_000_000),
            (KeyType::Secp384r1, 166_750_000 + 2_000_000),
        ] {
            let key = spki(key_type, &vec![2; key_type.coordinate_size() + 1]);
            assert_eq!(key_check_need_parts(&key), key_type.check_need_parts());
            assert_eq!(key_check_need_parts(&key).unwrap().under(pair), need);
            assert_eq!(key_check_needs_under(pair, [&key]), Ok(vec![need]));
            assert_eq!(
                key_signature_budget(pair, [&key]).ok(),
                claim_gas::budget(pair, &[need]),
                "{key_type:?}"
            );
        }
        assert_eq!(
            key_check_need_parts(b"verify-k1"),
            Err(NoCheckNeed::NoKeyType)
        );
        assert_eq!(
            key_check_needs_under(pair, [&b"verify-k1"[..]]),
            Err(NoCheckNeed::NoKeyType)
        );

        let mut refused = vec![];
        for key_type in KEY_TYPES {
            for verifier in key_type.allowed_verifiers() {
                let by_type = need_of_type(key_type, *verifier);
                match check_need_parts(*verifier) {
                    Ok(need) => assert_eq!(by_type, Ok(need), "{verifier}"),
                    Err(_) => {
                        assert_eq!(
                            by_type,
                            Err(NoCheckNeed::TypeNotMeasured(key_type)),
                            "{verifier}"
                        );
                        let words = by_type.unwrap_err().to_string();
                        assert_eq!(
                            words,
                            format!(
                                "what the check of a key of type {} needs is not measured yet",
                                key_type.name()
                            )
                        );
                        // (the type, and not the verifier's account)
                        assert!(!words.contains(&verifier.to_string()), "{words}");
                        refused.push((key_type, *verifier));
                    }
                }
            }
        }
        assert_eq!(refused, [(KeyType::Secp256r1, VERIFY_BR1)]);
        assert_eq!(
            need_of_type(KeyType::Secp256r1, VERIFY_BR1)
                .unwrap_err()
                .to_string(),
            "what the check of a key of type R1 needs is not measured yet"
        );
        // A signer that asks for a budget is told the same words.
        assert_eq!(
            NoSignatureBudget::Need(NoCheckNeed::TypeNotMeasured(KeyType::Secp384r1)).to_string(),
            "what the check of a key of type P-384 needs is not measured yet"
        );
    }

    /// A NEED IS HELD IN PARTS. For a checker that calls no code, as each
    /// of the four is, they are two (the third, the codes a check calls,
    /// is the next test's): its counted units with the rule's
    /// room and the pages of the checker's instance, and under a pair it
    /// is the units and each page at that pair's price
    /// ([`CheckNeed::under`]). The parts are made from the costliest run
    /// measured ([`CheckNeed::by_the_rule`]) so that under the default
    /// pair the whole is what the one rule makes of the figure, and the
    /// PAGES STAY A COUNT: what a page costs is asked where a pair is
    /// known ([`claim_gas::page`]), so the needs follow the divisor of a
    /// page from its one constant. (The faults: the pages folded into
    /// one number at the default price; a need under a pair that does not
    /// cover what the run is charged there.)
    #[test]
    fn a_need_is_held_in_two_parts_its_units_and_its_pages() {
        use crate::claim_gas::{self, Pair, Run, DEFAULT_PAIR};
        let run = |counted: u64, pages: u64| Run {
            counted,
            called: 0,
            pages,
        };
        // (None of the four calls code: the third part of a need is 0 for
        // each. The test below is of a need that has one.)
        let parts = |units: u64, pages: u64| CheckNeed {
            units,
            called: 0,
            pages,
        };
        let four = [
            (VERIFY_K1, run(13_221_945, 1), parts(17_750_000, 1)),
            (VERIFY_R1, run(27_741_324, 1), parts(36_250_000, 1)),
            (VERIFY_BLS, run(866_957_006, 1), parts(1_127_250_000, 1)),
            (VERIFY_384, run(127_950_060, 1), parts(166_750_000, 1)),
        ];
        assert_eq!(
            [VERIFY_K1_RUN, VERIFY_R1_RUN, VERIFY_BLS_RUN, VERIFY_384_RUN],
            four.map(|(_, run, _)| run)
        );
        for (verifier, run, need) in four {
            assert_eq!(check_measured_run(verifier), Ok(run), "{verifier}");
            assert_eq!(check_need_parts(verifier), Ok(need), "{verifier}");
            assert_eq!(CheckNeed::by_the_rule(run), need, "{verifier}");
            // Under the default pair: the figure the library records, and
            // what the one rule makes of it.
            let figure = u64::try_from(run.used(DEFAULT_PAIR)).unwrap();
            assert_eq!(check_measured(verifier), Ok(figure), "{verifier}");
            assert_eq!(need.under(DEFAULT_PAIR), need_by_the_rule(figure));
            assert_eq!(check_need(verifier), Ok(need.under(DEFAULT_PAIR)));
            // The units alone hold the count and 30% more.
            assert!(need.units as u128 * 10 >= run.counted as u128 * 13);
            // Under any pair: the units, and each page at that pair's
            // price; and that covers what the run is charged there.
            for setup in [0, 3, 4, 300_000, 2_500_000, 16_000_000, 1 << 40] {
                let pair = Pair {
                    limit: 1 << 34,
                    setup,
                };
                let under = need.units + need.pages * claim_gas::page(setup);
                assert_eq!(need.under(pair), under, "{verifier}: {setup}");
                assert!(under as u128 >= run.used(pair), "{verifier}: {setup}");
                assert_eq!(check_needs_under(pair, &[verifier]), Ok(vec![under]));
                assert_eq!(
                    signature_budget(pair, &[verifier]).ok(),
                    claim_gas::budget(pair, &[under]),
                    "{verifier}: {setup}"
                );
            }
        }
        // EVERY PAGE IS COUNTED, and the need does not hang on the limit.
        // (A need of 17 pages, which is none of the four's: each of them
        // holds 1 page, and a need that counted one page whatever it
        // holds would show nowhere above.)
        let need = parts(126_750_000, 17);
        for limit in [0, 1, u64::MAX] {
            let pair = Pair {
                limit,
                setup: 4_000_000,
            };
            assert_eq!(need.under(pair), 126_750_000 + 17_000_000);
        }
        // Pages past 64 bits: the need is held at the largest number,
        // which no limit covers with a setup.
        let largest = Pair {
            limit: u64::MAX,
            setup: u64::MAX,
        };
        assert_eq!(need.under(largest), u64::MAX);
        assert_eq!(parts(u64::MAX, 1).under(DEFAULT_PAIR), u64::MAX);
        assert_eq!(
            signature_budget(largest, &[VERIFY_384]),
            Err(NoSignatureBudget::OverTheLimit(1))
        );
        // A verifier without a need has none in parts, and no run.
        for verifier in [VERIFY_BR1, AccountNumber::new(account_raw!("auth-sig"))] {
            assert_eq!(
                check_need_parts(verifier),
                check_need(verifier).map(|_| need)
            );
            assert_eq!(
                check_measured_run(verifier),
                check_need(verifier).map(|_| run(0, 0))
            );
            assert_eq!(
                check_needs_under(DEFAULT_PAIR, &[VERIFY_K1, verifier]),
                check_need(verifier).map(|_| vec![])
            );
        }
        assert_eq!(
            check_need_parts(VERIFY_BR1),
            Err(NoCheckNeed::NotMeasured(VERIFY_BR1))
        );
        // No verifier, no need: a transaction with no claim states 0.
        assert_eq!(check_needs_under(DEFAULT_PAIR, &[]), Ok(vec![]));
        assert_eq!(
            key_check_needs_under(DEFAULT_PAIR, Vec::<Vec<u8>>::new()),
            Ok(vec![])
        );
    }

    /// A NEED HAS A THIRD PART, THE CODES A CHECK CALLS
    /// (doc/consensus/claims-build.md, 5.7). A node charges a run three
    /// things ([`claim_gas::Run::used`]): its count, one `setup` for each
    /// code it called, and the price of a page for each page of every
    /// instance. A need states all three. `called` is a COUNT, priced at
    /// the pair's `setup` where a pair is known, as the pages are priced
    /// at its page. The rule makes the parts of a run that called code so
    /// that under the default pair the whole is the rule's number to the
    /// unit, and under every pair the need covers what the run is charged
    /// there. (The faults: a called code priced at nothing; a called code
    /// priced at the default `setup` whatever the pair's; the rule's
    /// units not less the called codes, so that the need under the
    /// default pair is over the rule's number.)
    ///
    /// The runs are EXAMPLES of the shape a checker has that gives each
    /// signature to another code (the counts are of the kind the Rust
    /// node's test `the_relays_shape` prints for 3 and for 15 signatures)
    /// and no measurement of a stored checker: no need of the table is
    /// made from them.
    #[test]
    fn a_need_has_a_third_part_for_the_codes_a_check_calls() {
        use crate::claim_gas::{self, Pair, Run, DEFAULT_PAIR};
        let run = |counted: u64, called: u64, pages: u64| Run {
            counted,
            called,
            pages,
        };
        let parts = |units: u64, called: u64, pages: u64| CheckNeed {
            units,
            called,
            pages,
        };
        // (the run; its need by the rule; the rule's number of what the
        // run is charged under the default pair)
        let cases = [
            // 40,740,174 charged: the count, one setup, two pages
            (run(39_240_174, 1, 2), parts(51_500_000, 1, 2), 53_000_000),
            // 197,547,153 charged
            (
                run(196_047_153, 1, 2),
                parts(255_500_000, 1, 2),
                257_000_000,
            ),
            // Two codes called and three pages: 43,750,000 charged
            (run(41_000_000, 2, 3), parts(54_250_000, 2, 3), 57_000_000),
        ];
        for (run, need, whole) in cases {
            // The rule takes a run that called code
            assert_eq!(CheckNeed::by_the_rule(run), need, "{run:?}");
            // Under the default pair: the rule's number, to the unit
            let charged = u64::try_from(run.used(DEFAULT_PAIR)).unwrap();
            assert_eq!(need_by_the_rule(charged), whole, "{run:?}");
            assert_eq!(need.under(DEFAULT_PAIR), whole, "{run:?}");
            // The units alone hold the count and 30% more
            assert!(need.units as u128 * 10 >= run.counted as u128 * 13);
            // Under any pair: the units, each called code at that pair's
            // setup, each page at that pair's price; and that covers what
            // the run is charged there
            for setup in [0, 3, 4, 300_000, 2_500_000, 16_000_000, 1 << 40] {
                let pair = Pair {
                    limit: 1 << 34,
                    setup,
                };
                let under = need.units + need.called * setup + need.pages * claim_gas::page(setup);
                assert_eq!(need.under(pair), under, "{run:?}: {setup}");
                assert!(under as u128 >= run.used(pair), "{run:?}: {setup}");
            }
        }
        // EVERY CALLED CODE IS COUNTED, at the pair's own setup, and the
        // need does not hang on the limit
        let need = parts(10, 3, 0);
        for limit in [0, 1, u64::MAX] {
            let pair = Pair {
                limit,
                setup: 4_000_000,
            };
            assert_eq!(need.under(pair), 12_000_010);
        }
        // Called codes past 64 bits: the need is held at the largest
        // number, which no limit covers with a setup
        let largest = Pair {
            limit: u64::MAX,
            setup: u64::MAX,
        };
        assert_eq!(parts(0, 2, 0).under(largest), u64::MAX);
        assert_eq!(parts(u64::MAX, 1, 0).under(DEFAULT_PAIR), u64::MAX);
        // A RUN THAT CALLED NOTHING HAS THE NEED IT HAD: the four standard
        // checkers call no code, and their needs under the default pair
        // have not moved by a unit
        let four = [
            (VERIFY_K1, VERIFY_K1_RUN, 18_000_000, VERIFY_K1_NEED),
            (VERIFY_R1, VERIFY_R1_RUN, 36_500_000, VERIFY_R1_NEED),
            (VERIFY_BLS, VERIFY_BLS_RUN, 1_127_500_000, VERIFY_BLS_NEED),
            (VERIFY_384, VERIFY_384_RUN, 167_000_000, VERIFY_384_NEED),
        ];
        for (verifier, run, whole, constant) in four {
            assert_eq!(run.called, 0, "{verifier}");
            let need = check_need_parts(verifier).unwrap();
            assert_eq!(need, CheckNeed::by_the_rule(run), "{verifier}");
            assert_eq!(need.called, 0, "{verifier}");
            assert_eq!(need.under(DEFAULT_PAIR), whole, "{verifier}");
            assert_eq!(constant, whole, "{verifier}");
            assert_eq!(check_need(verifier), Ok(whole), "{verifier}");
        }
    }

    /// A HEAD STATES THE PAGES OF A CHECK AT ITS OWN `setup`. A run pays,
    /// for each page its instance holds, the chain's `setup` divided by
    /// [`claim_gas::PAGES_A_SETUP`]: so the same check is charged more on
    /// a chain whose `setup` is larger ([`claim_gas::Run::used`], which
    /// is what a node says a run used under a pair). The budget a head
    /// states for a key covers the costliest check measured for the key's
    /// type AS IT IS CHARGED UNDER THE HEAD'S PAIR. (The fault: the pages
    /// stated at the default `setup`, 250,000 a page, whatever the head's.
    /// From the setups below on the check is over the budget, and a node
    /// refuses the transaction.)
    #[test]
    fn a_head_states_the_pages_of_a_check_at_its_own_setup() {
        use crate::claim_gas::{self, Pair, Refusal, Run};
        let head_under = |pair: Pair| {
            crate::SigningHead::of_block(
                77,
                &[7; 32],
                crate::TimePointSec::from_ticks(1_700_000_000),
                pair,
            )
        };
        let under = |setup: u64| Pair {
            limit: claim_gas::DEFAULT_LIMIT,
            setup,
        };
        // What a node keeps of the costliest run measured for each type's
        // verifier: the count with its call, no code called, the pages of
        // the instance. (Under the default pair it is the figure the
        // library records.)
        let k1 = (
            spki(KeyType::Secp256k1, &[2; 33]),
            VERIFY_K1,
            Run {
                counted: 13_221_945,
                called: 0,
                pages: 1,
            },
        );
        let r1 = (
            spki(KeyType::Secp256r1, &[2; 33]),
            VERIFY_R1,
            Run {
                counted: 27_741_324,
                called: 0,
                pages: 1,
            },
        );
        let p384 = (
            spki(KeyType::Secp384r1, &[2; 49]),
            VERIFY_384,
            Run {
                counted: 127_950_060,
                called: 0,
                pages: 1,
            },
        );
        let charged = |run: &Run, pair: Pair| u64::try_from(run.used(pair)).unwrap();
        for (_, verifier, run) in [&k1, &r1, &p384] {
            assert_eq!(
                Ok(charged(run, claim_gas::DEFAULT_PAIR)),
                check_measured(*verifier),
                "{verifier}"
            );
        }

        // THE FIRST `setup` AT WHICH THE NEED WITH ITS PAGES AT THE
        // DEFAULT IS UNDER WHAT THE CHECK IS CHARGED, under the default
        // limit; then one at which every `setup` near it is; then larger
        // ones. (Between the first two the pattern's rounding lets some
        // through.) The head's budget covers the check at each, and at
        // the one before the first.
        for ((key, verifier, run), first, more) in [
            (
                &k1,
                19_115_342,
                [19_128_450, 19_138_280, 32_000_000, 400_000_000],
            ),
            (
                &r1,
                35_036_470,
                [35_062_686, 35_072_516, 64_000_000, 400_000_000],
            ),
            (
                &p384,
                156_208_362,
                [156_313_226, 156_323_056, 200_000_000, 400_000_000],
            ),
        ] {
            // By the default page: within at the `setup` before, over
            // from this one.
            let by_default = [key_check_need(key).unwrap()];
            let at_default = |setup: u64| {
                let pair = under(setup);
                let pattern = claim_gas::budget(pair, &by_default).unwrap();
                claim_gas::settle(pair, pattern, &[charged(run, pair)])
            };
            assert!(at_default(first - 1).is_ok(), "{verifier}");
            assert_eq!(at_default(first), Err(Refusal::RunOver), "{verifier}");
            for setup in [first - 1, first].into_iter().chain(more) {
                let pair = under(setup);
                assert_eq!(at_default(setup).is_err(), setup >= first, "{verifier}");
                let head = head_under(pair);
                let stated = head.key_signature_budget([key]).unwrap();
                assert!(
                    claim_gas::settle(pair, stated, &[charged(run, pair)]).is_ok(),
                    "{verifier}: a setup of {setup}"
                );
                assert_eq!(
                    head.hash_tapos_for_keys([key])
                        .map(|tapos| tapos.claimBudget),
                    Ok(stated)
                );
                assert_eq!(key_signature_budget(pair, [key]), Ok(stated));
            }
        }
        // The three in one transaction, where each alone would be over.
        let pair = under(200_000_000);
        let stated = head_under(pair)
            .key_signature_budget([&k1.0, &p384.0, &r1.0])
            .unwrap();
        let used = [&k1, &p384, &r1].map(|(_, _, run)| charged(run, pair));
        assert!(claim_gas::settle(pair, stated, &used).is_ok());

        // UNDER A SMALLER `setup` a page costs less, and a head states
        // less than the need with its pages at the default: still what
        // the check is charged, and no more than that need.
        for setup in [300_000, 4, 3, 0] {
            let pair = under(setup);
            for (key, verifier, run) in [&k1, &r1, &p384] {
                let stated = head_under(pair).key_signature_budget([key]).unwrap();
                assert!(
                    claim_gas::settle(pair, stated, &[charged(run, pair)]).is_ok(),
                    "{verifier}: a setup of {setup}"
                );
                let by_default = claim_gas::budget(pair, &[key_check_need(key).unwrap()]);
                assert!(Some(stated) <= by_default, "{verifier}: a setup of {setup}");
            }
        }
        // (a page of 75,000 and not of 250,000: under this limit that is
        // another pattern)
        let pair = under(300_000);
        assert!(
            head_under(pair).key_signature_budget([&p384.0]).unwrap()
                < claim_gas::budget(pair, &[VERIFY_384_NEED]).unwrap()
        );

        // A `setup` whose pages are past 64 bits: no budget, and no panic.
        let largest = Pair {
            limit: u64::MAX,
            setup: u64::MAX,
        };
        assert_eq!(
            head_under(largest).key_signature_budget([&p384.0]),
            Err(NoSignatureBudget::OverTheLimit(1))
        );
    }

    /// THE LIBRARY'S OWN SIGNER STATES WHAT THE HEAD STATES. A transaction
    /// signed by [`crate::sign_transaction`] for a head, and a sign-in
    /// signed by [`crate::sign_login`] under a pair, carry the budget that
    /// covers the costliest check measured for the key's type AS IT IS
    /// CHARGED UNDER THAT PAIR: what the head states for the key
    /// ([`crate::SigningHead::key_signature_budget`]). (The fault: the
    /// signer asking the need with its pages at the default `setup`,
    /// 250,000 a page, whatever the head's. Under a larger `setup` that is
    /// less than the check is charged, and past the setups of the test
    /// above a node refuses what the key signed; under a smaller one it is
    /// more than the check needs.)
    ///
    /// UNDER THE DEFAULT PAIR EVERY BYTE IS PINNED: the header, the
    /// transaction's id and the proof (the key's signature, which is of
    /// that id and the block's) are the ones a signer gives that asks
    /// the need by the default page.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn the_librarys_signer_states_the_pages_of_a_check_at_the_heads_setup() {
        use crate::claim_gas::{self, Pair, Refusal, DEFAULT_PAIR};
        use std::str::FromStr;
        // One key, one block, one transaction: nothing here is drawn, and
        // a K1 signature is the same each time it is made.
        let wif = crate::wif_encode(&[0x11; 32], true, crate::WifNetwork::Mainnet).unwrap();
        let key = crate::AnyPrivateKey::from_str(&wif).unwrap();
        let keys = [key.checked_by([0x93; 32])];
        let public = key.public_key();
        assert_eq!(verifier_for(&public), Some(VERIFY_K1));
        let head_under = |pair: Pair| {
            crate::SigningHead::of_block(
                77,
                &[7; 32],
                crate::TimePointSec::from_ticks(1_700_000_000),
                pair,
            )
        };
        let under = |setup: u64| Pair {
            limit: claim_gas::DEFAULT_LIMIT,
            setup,
        };
        let a_transaction = |tapos: crate::Tapos| crate::Transaction {
            tapos,
            actions: vec![crate::login_action(
                "alice".parse().unwrap(),
                "tokens".parse().unwrap(),
                "any action",
                0,
            )],
            claims: vec![],
        };
        // What was signed for a head that carries `pair`, as a transaction
        // and as a sign-in: the packed transaction and the one proof.
        let signed_under = |pair: Pair| {
            let head = head_under(pair);
            let sent = a_transaction(head.hash_tapos());
            [
                crate::sign_transaction(sent.clone(), &head, &keys).unwrap(),
                crate::sign_login(sent, pair, &keys).unwrap(),
            ]
            .map(|signed| {
                assert_eq!(signed.proofs.len(), 1);
                let proof: Vec<u8> = signed.proofs[0].clone().into();
                (signed.transaction.bytes().to_vec(), proof)
            })
        };
        let header_of =
            |packed: &[u8]| psio::from_pssz::<crate::Transaction>(packed).unwrap().tapos;
        // The costliest run measured for a check by verify-k1, as a node
        // charges it under a pair.
        let run = check_measured_run(VERIFY_K1).unwrap();
        let charged = |pair: Pair| u64::try_from(run.used(pair)).unwrap();

        // UNDER THE DEFAULT PAIR EVERY BYTE IS PINNED. The header: the
        // head's, with the pattern of one K1 check.
        let head = head_under(DEFAULT_PAIR);
        let [(sent, proof), (login, login_proof)] = signed_under(DEFAULT_PAIR);
        assert_eq!(
            header_of(&sent),
            crate::Tapos {
                claimBudget: 4639,
                ..head.hash_tapos()
            }
        );
        assert_eq!(
            header_of(&login),
            crate::Tapos {
                refBlockIndex: 0,
                claimBudget: 4639,
                ..head.hash_tapos()
            }
        );
        // Its 13 bytes as they are packed, after the 4 of the size: the
        // expiration, the flags, the index (77, and 0 in a sign-in) and
        // the budget (4639).
        let hex = |bytes: &[u8]| psio::to_hex_lower(bytes);
        assert_eq!(hex(&sent[4..17]), "08f153650000000000004d1f12");
        assert_eq!(hex(&login[4..17]), "08f15365000000000000001f12");
        // The transaction's id, which with the block's id is all a key
        // signs (the hash of the tag, the block's id and this id), and
        // the proof: the key's signature of those bytes.
        let id = crate::sha256(&sent);
        assert_eq!(
            hex(&id),
            "0c91a6fd995914476503a6763e09e83e589d538352ab5dcd19ffba8e5950a2a1"
        );
        assert_eq!(
            hex(&proof),
            "b7a6e2052e7936762ad1aee47bd86d527c7ee79c15ee907e8e77af5a90e32da1\
             08c9f95fad0df33fe9d61cf28d8439de356026e4375cb6c75fc3d66451550cbe"
        );
        // The sign-in: the same transaction but for the block it names,
        // signed with no block in the block's place.
        let login_id = crate::sha256(&login);
        assert_eq!(
            hex(&login_id),
            "50cd63cf10e5a5769a95fb08e6642d1073a276d66d89228f8cc23327dc12821b"
        );
        assert_eq!(
            hex(&login_proof),
            "5a8065408aa3d292333e4a2a1b0ad677798e5313e1b95dab066f86f124d13678\
             5514f433ee1a41b673fc9359a2209e6010786fb74bd40e0558a28833ab930781"
        );

        // UNDER A `setup` PAST THE ONES AT WHICH THE NEED BY THE DEFAULT
        // PAGE STOPS HOLDING THE CHECK (the test above has the first):
        // that statement is refused here, and what the signer states is
        // not. It is what the head states for the key.
        for setup in [20_000_000, 32_000_000, 400_000_000] {
            let pair = under(setup);
            let by_default = claim_gas::budget(pair, &[key_check_need(&public).unwrap()]).unwrap();
            assert_eq!(
                claim_gas::settle(pair, by_default, &[charged(pair)]),
                Err(Refusal::RunOver),
                "a setup of {setup}"
            );
            let stated = head_under(pair).key_signature_budget([&public]).unwrap();
            for (packed, _) in signed_under(pair) {
                let header = header_of(&packed);
                assert!(
                    claim_gas::settle(pair, header.claimBudget, &[charged(pair)]).is_ok(),
                    "a setup of {setup}: {} is stated",
                    header.claimBudget
                );
                assert_eq!(header.claimBudget, stated, "a setup of {setup}");
            }
        }
        // Under a smaller `setup` a page costs less: the signer states
        // what the head states, which is less than by the default page.
        let pair = under(300_000);
        let stated = head_under(pair).key_signature_budget([&public]).unwrap();
        assert!(Some(stated) < claim_gas::budget(pair, &[key_check_need(&public).unwrap()]));
        for (packed, _) in signed_under(pair) {
            assert_eq!(header_of(&packed).claimBudget, stated);
            assert!(claim_gas::settle(pair, stated, &[charged(pair)]).is_ok());
        }
        // A caller that states the need itself is taken at its word under
        // every pair: the table is not asked, and nothing is added. (What
        // is stated here is under what the table has for the key.)
        let pair = under(16_000_000);
        let head = head_under(pair);
        let sent = a_transaction(head.hash_tapos());
        let signed = crate::sign_transaction_stating(sent, &head, &keys, &[7_000_000]).unwrap();
        assert_eq!(
            Some(header_of(signed.transaction.bytes()).claimBudget),
            claim_gas::budget(pair, &[7_000_000])
        );
    }

    /// UNDER THE DEFAULT PAIR EVERY NEED IS PINNED, to the unit: by a
    /// verifier, by a type, by a key, and through a head that carries the
    /// default pair. (The fault: a change to how the pages are stated
    /// that moves what a signer states on a chain with the default pair.)
    #[test]
    fn under_the_default_pair_every_need_is_pinned_to_the_unit() {
        use crate::claim_gas::{self, DEFAULT_PAIR};
        assert_eq!(
            DEFAULT_PAIR,
            claim_gas::Pair {
                limit: 4_294_967_296,
                setup: 1_000_000
            }
        );
        let head = crate::SigningHead::of_block(
            77,
            &[7; 32],
            crate::TimePointSec::from_ticks(1_700_000_000),
            DEFAULT_PAIR,
        );
        for (key_type, verifier, need) in [
            (KeyType::Secp256k1, VERIFY_K1, 18_000_000),
            (KeyType::Secp256r1, VERIFY_R1, 36_500_000),
            (KeyType::Secp384r1, VERIFY_384, 167_000_000),
        ] {
            let key = spki(key_type, &vec![2; key_type.coordinate_size() + 1]);
            assert_eq!(check_need(verifier), Ok(need));
            assert_eq!(key_type.check_need(), Ok(need));
            assert_eq!(key_check_need(&key), Ok(need));
            assert_eq!(key_check_needs([&key, &key]), Ok(vec![need, need]));
            let stated = claim_gas::budget(DEFAULT_PAIR, &[need]).unwrap();
            assert_eq!(signature_budget(DEFAULT_PAIR, &[verifier]), Ok(stated));
            assert_eq!(key_signature_budget(DEFAULT_PAIR, [&key]), Ok(stated));
            assert_eq!(head.key_signature_budget([&key]), Ok(stated));
            assert_eq!(
                head.hash_tapos_for_keys([&key])
                    .map(|tapos| tapos.claimBudget),
                Ok(stated)
            );
        }
        assert_eq!(check_need(VERIFY_BLS), Ok(1_127_500_000));
        let bls = claim_gas::budget(DEFAULT_PAIR, &[1_127_500_000]).unwrap();
        assert_eq!(signature_budget(DEFAULT_PAIR, &[VERIFY_BLS]), Ok(bls));
        assert_eq!(
            [
                VERIFY_K1_NEED,
                VERIFY_R1_NEED,
                VERIFY_BLS_NEED,
                VERIFY_384_NEED
            ],
            [18_000_000, 36_500_000, 1_127_500_000, 167_000_000]
        );
        // The patterns themselves: what a header of one claim carries.
        let patterns = [VERIFY_K1, VERIFY_R1, VERIFY_BLS, VERIFY_384]
            .map(|verifier| signature_budget(DEFAULT_PAIR, &[verifier]).unwrap());
        assert_eq!(patterns, [4639, 9155, 49570, 26638]);
    }

    /// HOW MANY CLAIMS OF EACH VERIFIER THE DEFAULT LIMIT HOLDS, each
    /// stated as a signer states it and with its setup: the numbers the
    /// text gives (doc/consensus/claims-build.md, 4.1, "The numbers"). One
    /// more of each is more than the whole limit.
    #[test]
    fn the_default_limit_holds_this_many_claims_of_each_verifier() {
        use crate::claim_gas::{budget, DEFAULT_PAIR};
        for (verifier, claims) in [
            (VERIFY_K1, 226),
            (VERIFY_R1, 114),
            (VERIFY_BLS, 3),
            (VERIFY_384, 25),
        ] {
            let need = check_need(verifier).unwrap();
            assert!(
                budget(DEFAULT_PAIR, &vec![need; claims]).is_some(),
                "{verifier}: {claims}"
            );
            assert_eq!(
                budget(DEFAULT_PAIR, &vec![need; claims + 1]),
                None,
                "{verifier}: {}",
                claims + 1
            );
        }
    }

    /// EVERY NEED IS MADE BY THE ONE RULE from the largest count measured
    /// for its verifier, which is recorded beside it: a need cannot be
    /// set by eye, and cannot drift from the rule. (The fault: three
    /// needs set by eye, 29%, 26% and 10% above their figures.)
    #[test]
    fn every_need_is_made_by_the_one_rule_from_its_measured_figure() {
        // The rule: 30% more, up to a multiple of 500,000.
        for (measured, need) in [
            (0, 0),
            (1, 500_000),
            // (384,615 and 30% is 499,999.5)
            (384_615, 500_000),
            (384_616, 1_000_000),
            (5_000_000, 6_500_000),
            (5_000_001, 7_000_000),
            (1 << 40, 1_429_365_500_000),
        ] {
            assert_eq!(need_by_the_rule(measured), need, "{measured}");
        }
        // The four: the figure, and what the rule makes of it.
        for (verifier, measured, need) in [
            // (the count with its call, and the one page each checker's
            // instance holds, at the default setup: 250,000)
            (VERIFY_K1, 13_221_945 + 250_000, 18_000_000),
            (VERIFY_R1, 27_741_324 + 250_000, 36_500_000),
            (VERIFY_BLS, 866_957_006 + 250_000, 1_127_500_000),
            (VERIFY_384, 127_950_060 + 250_000, 167_000_000),
        ] {
            assert_eq!(check_measured(verifier), Ok(measured), "{verifier}");
            assert_eq!(need_by_the_rule(measured), need, "{verifier}");
            assert_eq!(check_need(verifier), Ok(need), "{verifier}");
        }
        for (need, measured) in [
            (VERIFY_K1_NEED, VERIFY_K1_MEASURED),
            (VERIFY_R1_NEED, VERIFY_R1_MEASURED),
            (VERIFY_BLS_NEED, VERIFY_BLS_MEASURED),
            (VERIFY_384_NEED, VERIFY_384_MEASURED),
        ] {
            assert_eq!(need, need_by_the_rule(measured));
        }
        // A verifier that is not measured has no figure, as it has no need.
        assert_eq!(
            check_measured(VERIFY_BR1),
            Err(NoCheckNeed::NotMeasured(VERIFY_BR1))
        );
        let other = AccountNumber::new(account_raw!("auth-sig"));
        assert_eq!(check_measured(other), Err(NoCheckNeed::NotAVerifier(other)));
    }

    #[test]
    fn allowed_verifiers_per_key_type() {
        let mut point = vec![0x04];
        point.extend_from_slice(&[0x11; 64]);
        let k1 = spki(KeyType::Secp256k1, &point);
        let r1 = spki(KeyType::Secp256r1, &point);
        assert_eq!(allowed_verifiers(&k1), &[VERIFY_K1]);
        assert_eq!(allowed_verifiers(&r1), &[VERIFY_R1, VERIFY_BR1]);
        assert!(allowed_verifiers(&[]).is_empty());

        assert!(is_allowed_verifier(VERIFY_K1, &k1));
        assert!(!is_allowed_verifier(VERIFY_R1, &k1));
        assert!(!is_allowed_verifier(VERIFY_BR1, &k1));
        assert!(is_allowed_verifier(VERIFY_R1, &r1));
        assert!(is_allowed_verifier(VERIFY_BR1, &r1));
        assert!(!is_allowed_verifier(VERIFY_K1, &r1));
        assert!(!is_allowed_verifier(VERIFY_R1, &[]));
        assert!(!is_allowed_verifier(
            AccountNumber::new(account_raw!("auth-sig")),
            &r1
        ));

        assert_eq!(verified_key_type(VERIFY_BR1), Some(KeyType::Secp256r1));
        // The default is the first of the allowed verifiers.
        assert_eq!(verifier_for(&r1), Some(VERIFY_R1));
        assert_eq!(verifier_for(&k1), Some(VERIFY_K1));
    }

    #[test]
    fn both_curves_and_both_point_encodings() {
        let mut uncompressed = vec![0x04];
        uncompressed.extend_from_slice(&[0x11; 64]);
        let mut compressed = vec![0x02];
        compressed.extend_from_slice(&[0x11; 32]);
        for (key_type, service) in [
            (KeyType::Secp256k1, VERIFY_K1),
            (KeyType::Secp256r1, VERIFY_R1),
        ] {
            for point in [&uncompressed, &compressed] {
                let key = spki(key_type, point);
                assert_eq!(verifier_for(&key), Some(service));
                assert_eq!(super::key_type(&key), Some(key_type));
                assert_eq!(ec_point(&key, key_type), Some(&point[..]));
            }
            assert_eq!(verified_key_type(service), Some(key_type));
            assert_eq!(key_type.verifier(), service);
        }
        assert_eq!(
            verified_key_type(AccountNumber::new(account_raw!("auth-sig"))),
            None
        );
    }

    /// P-384: its own point sizes, its own verifier and no other, and a
    /// point of one curve's size under the other's identifier is no key.
    #[test]
    fn p384_keys() {
        let mut uncompressed = vec![0x04];
        uncompressed.extend_from_slice(&[0x11; 96]);
        let mut compressed = vec![0x02];
        compressed.extend_from_slice(&[0x11; 48]);
        assert_eq!(VERIFY_384.to_string(), "verify-384");
        assert_eq!(KeyType::Secp384r1.verifier(), VERIFY_384);
        assert_eq!(KeyType::Secp384r1.allowed_verifiers(), &[VERIFY_384]);
        assert_eq!(verified_key_type(VERIFY_384), Some(KeyType::Secp384r1));
        for (point, size) in [(&uncompressed, 120), (&compressed, 72)] {
            let key = spki(KeyType::Secp384r1, point);
            assert_eq!(key.len(), size);
            assert_eq!(key_type(&key), Some(KeyType::Secp384r1));
            assert_eq!(verifier_for(&key), Some(VERIFY_384));
            assert_eq!(ec_point(&key, KeyType::Secp384r1), Some(&point[..]));
            assert!(is_allowed_verifier(VERIFY_384, &key));
            for other in [VERIFY_K1, VERIFY_R1, VERIFY_BR1, VERIFY_BLS] {
                assert!(!is_allowed_verifier(other, &key));
            }
            for other in [KeyType::Secp256k1, KeyType::Secp256r1] {
                assert_eq!(ec_point(&key, other), None);
                // this curve's point under the other curve's identifier
                assert_eq!(verifier_for(&spki(other, point)), None);
            }
        }
        // and a 256-bit point under P-384's identifier
        let mut small = vec![0x04];
        small.extend_from_slice(&[0x11; 64]);
        assert_eq!(verifier_for(&spki(KeyType::Secp384r1, &small)), None);
        let mut small = vec![0x02];
        small.extend_from_slice(&[0x11; 32]);
        assert_eq!(verifier_for(&spki(KeyType::Secp384r1, &small)), None);
        // a 256-bit key is not P-384's verifier's
        let mut point = vec![0x04];
        point.extend_from_slice(&[0x11; 64]);
        assert!(!is_allowed_verifier(
            VERIFY_384,
            &spki(KeyType::Secp256r1, &point)
        ));
    }

    /// The one form of a key: the uncompressed point becomes 02 or 03 by
    /// the parity of Y, then X, for every type of key; everything else is
    /// answered as it is.
    #[test]
    fn a_key_in_either_form_has_one_compressed_form() {
        for key_type in KEY_TYPES {
            let size = key_type.coordinate_size();
            let x: Vec<u8> = (1..=size as u8).collect();
            for (last, prefix) in [(0x10u8, 0x02u8), (0x11, 0x03), (0x00, 0x02), (0xff, 0x03)] {
                let mut y = vec![0x55; size];
                y[size - 1] = last;
                let uncompressed = [&[0x04][..], &x, &y].concat();
                let compressed = [&[prefix][..], &x].concat();
                let wide = spki(key_type, &uncompressed);
                let narrow = spki(key_type, &compressed);
                assert_eq!(compressed_key(&wide), narrow);
                // (a key of the same type, as its verifiers require it)
                assert_eq!(super::key_type(&narrow), Some(key_type));
                assert_eq!(compressed_key(&narrow), narrow);
                // The hybrid form, which the verifiers refuse, is left
                for hybrid in [0x06, 0x07] {
                    let mut point = uncompressed.clone();
                    point[0] = hybrid;
                    let key = spki(key_type, &point);
                    assert_eq!(compressed_key(&key), key);
                }
            }
            // Another X is another key, whatever Y
            let mut other = vec![0x04];
            other.extend_from_slice(&vec![0x77; 2 * size]);
            let mut same_y = vec![0x04];
            same_y.extend_from_slice(&x);
            same_y.extend_from_slice(&vec![0x77; size]);
            assert_ne!(
                compressed_key(&spki(key_type, &other)),
                compressed_key(&spki(key_type, &same_y))
            );
        }
        // Bytes that are no key of a known type
        for bytes in [&b""[..], &[0x30], &[0u8; 91], b"-----BEGIN PUBLIC KEY-----"] {
            assert_eq!(compressed_key(bytes), bytes);
        }
        // (one byte more than a key)
        let mut point = vec![0x04];
        point.extend_from_slice(&[0x11; 64]);
        let mut trailing = spki(KeyType::Secp256k1, &point);
        trailing.push(0);
        assert_eq!(compressed_key(&trailing), trailing);
    }

    #[test]
    fn anything_else_has_no_verifier() {
        let mut point = vec![0x04];
        point.extend_from_slice(&[0x11; 64]);
        let good = spki(KeyType::Secp256r1, &point);
        assert!(verifier_for(&good).is_some());

        assert_eq!(verifier_for(&[]), None);
        assert_eq!(verifier_for(&[0x30]), None);
        assert_eq!(verifier_for(&[0u8; 91]), None);
        assert_eq!(verifier_for(b"-----BEGIN PUBLIC KEY-----"), None);

        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(verifier_for(&trailing), None);

        let mut truncated = good.clone();
        truncated.pop();
        assert_eq!(verifier_for(&truncated), None);

        // last byte of the curve identifier
        let mut other_curve = good.clone();
        other_curve[22] ^= 1;
        assert_eq!(verifier_for(&other_curve), None);

        let mut unused_bits = good.clone();
        let at = unused_bits.len() - 66;
        unused_bits[at] = 1;
        assert_eq!(verifier_for(&unused_bits), None);

        let mut wrong_length = good.clone();
        wrong_length[1] += 1;
        assert_eq!(verifier_for(&wrong_length), None);
    }
}
