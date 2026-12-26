//! Replay protection as this signer applies it (gofractally/psibase#2512):
//! which of the two modes a transaction is signed in, the sequence of a
//! sequenced one, and which of the node's refusals say that the sequence
//! was used; and the header of either mode and what its proofs are over
//! (gofractally/psibase#3275). Nothing here calls the host: `types.rs`
//! reads the head and keeps the memory, `lib.rs` decides what the person
//! is told.

use psibase::{SigningHead, Tapos};

/// THE HEADER of a transaction with `claims` claims, made for `head`. It
/// names the head's block, counts its expiration or its sequence from the
/// head's time, and states the budget for its proofs: one check of a
/// signature for EVERY claim, under the head's pair.
///
/// `sequenced`: `None` for the hash mode. For a sequenced transaction, the
/// last sequence this browser signed for its account (`None` in it: none).
/// The header's sequence is handed back with it, and to `signed`, which
/// writes the memory.
///
/// `None`: the chain's limit for proofs does not cover the claims. No
/// header is made, so nothing is signed, and `signed` is NOT called: a
/// sequence is remembered only for a transaction that is made.
pub fn header(
    head: &SigningHead,
    claims: usize,
    sequenced: Option<Option<u32>>,
    signed: impl FnOnce(u32),
) -> Option<(Tapos, Option<u32>)> {
    let Some(last_signed) = sequenced else {
        return Some((head.hash_tapos_for(claims)?, None));
    };
    let budget = head.signature_budget(claims)?;
    let sequence = next_sequence(head.headTime.ticks(), last_signed);
    signed(sequence);
    Some((
        Tapos {
            claimBudget: budget,
            ..Tapos::sequenced(sequence, head.refBlockIndex)
        },
        Some(sequence),
    ))
}

/// WHAT THE PROOFS OF A TRANSACTION ARE OVER: the hash a key signs for the
/// packed transaction and the block of `head`, whose whole id is in it. Not
/// the transaction's id, and not the 86 bytes that hash is of.
///
/// `None` where the transaction's header does not name the head's block
/// (`psibase::NOT_THE_HEADS_BLOCK`): a signature for one block under a
/// header that names another is refused by every node, so none is made.
pub fn proof_input(head: &SigningHead, packed: &[u8]) -> Option<[u8; 32]> {
    head.bytes_to_sign(packed)
        .map(|bytes| psibase::sha256(&bytes))
}

/// A sequence may be at most this far above the block's time in seconds
/// (`SystemService::maxSequenceAhead`).
pub const MAX_SEQUENCE_AHEAD: i64 = 3600;

/// The sequence to sign: `max(the head block's time in seconds, the last
/// one signed for the account + 1)`.
///
/// `last_signed` is this browser's memory. One that the chain could not
/// hold is not believed: no block accepts a sequence more than
/// `MAX_SEQUENCE_AHEAD` above its time, and time does not go back, so the
/// account's last sequence is never further above the head than that. A
/// memory above it is of another chain that was served from this address
/// (a test chain started again), and is dropped.
pub fn next_sequence(head_seconds: i64, last_signed: Option<u32>) -> u32 {
    let from_head = head_seconds.clamp(1, u32::MAX as i64) as u32;
    match last_signed {
        Some(last) if (last as i64) <= head_seconds + MAX_SEQUENCE_AHEAD => {
            from_head.max(last.saturating_add(1))
        }
        _ => from_head,
    }
}

/// Whether the node's words say that a sequenced transaction's sequence is
/// not above its account's last: Accounts' refusal of a trial (HTTP 500:
/// the `text` of the refusal, `txSequenceUsed`, which Transact passes up
/// as its own), and RTransact's two answers for one that was waiting
/// (PUSH-LEVELS.md).
// (Accounts refuses inside Transact's own run of the transaction, so the
// words reach the pusher as the top-level failure's text only while a
// callee's text is passed up: the open decision of host-api.md 15.6.)
pub fn is_sequence_refusal(text: &str) -> bool {
    text.contains("is not above the last of ")
        || text.contains("or another of its account with the same sequence, was applied")
        || text.contains("A later transaction of this account was applied")
}

/// SEQUENCED where the first action is sent by the account this browser is
/// signed in as: a person's account, whose key may ask before it signs,
/// and that can take longer than the ten seconds of the other mode. HASH
/// otherwise: the first action's sender was set by a plugin (the invite
/// plugin's sender hook: the account every invited visitor sends from) or
/// nobody is signed in. Such an account is sent from by many at once, who
/// know nothing of each other's sequences; its transaction is signed by a
/// key this frame holds, at once.
///
/// WHOSE THE FIRST ACTION IS, IS SAID BY NUMBER. `first_sender` is the text
/// of the sender's NUMBER; `signed_in` is the NAME the account signed in
/// with. Where the name does not fit the number (a hashed account) the
/// number's text is `#...` and never that name: the two texts are not
/// compared (`rust/psibase_client_plugin/src/names.rs`,
/// gofractally/psibase#2718).
///
/// Returns the account a SEQUENCED transaction's sequence is of, by the
/// name it signed in with: what the sequence memory is kept under, what the
/// account's last sequence is read from the chain by, and what the person
/// is told. None: the transaction is signed in the hash mode.
pub fn sequenced_account<'a>(first_sender: &str, signed_in: Option<&'a str>) -> Option<&'a str> {
    let number = |text: &str| {
        psibase::AccountNumber::from_exact(text)
            .ok()
            .filter(|account| account.value != 0)
    };
    let user = signed_in?;
    (number(user).is_some() && number(user) == number(first_sender)).then_some(user)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sequenced(first_sender: &str, signed_in: Option<&str>) -> bool {
        sequenced_account(first_sender, signed_in).is_some()
    }

    #[test]
    fn the_sequence_is_the_heads_time_or_one_above_the_last_signed() {
        assert_eq!(next_sequence(1_800_000_000, None), 1_800_000_000);
        assert_eq!(next_sequence(1_800_000_000, Some(0)), 1_800_000_000);
        assert_eq!(
            next_sequence(1_800_000_000, Some(1_799_999_990)),
            1_800_000_000
        );
        // A burst within one second of the head runs ahead of it.
        assert_eq!(
            next_sequence(1_800_000_000, Some(1_800_000_000)),
            1_800_000_001
        );
        assert_eq!(
            next_sequence(1_800_000_000, Some(1_800_000_007)),
            1_800_000_008
        );
        // Up to what the chain could hold.
        assert_eq!(
            next_sequence(1_800_000_000, Some(1_800_003_600)),
            1_800_003_601
        );
        // Never 0: the chain accepts no sequence that is not above 0.
        assert_eq!(next_sequence(0, None), 1);
        assert_eq!(next_sequence(-5, None), 1);
    }

    #[test]
    fn a_memory_the_chain_could_not_hold_is_dropped() {
        // Another chain at this address, whose clock was ahead.
        assert_eq!(
            next_sequence(1_800_000_000, Some(1_800_003_601)),
            1_800_000_000
        );
        assert_eq!(next_sequence(1_800_000_000, Some(u32::MAX)), 1_800_000_000);
    }

    #[test]
    fn the_nodes_three_refusals_for_a_used_sequence_are_known() {
        assert!(is_sequence_refusal(
            "transaction sequence 1800000000 is not above the last of alice, 1800000000: this or a later transaction of the account was applied"
        ));
        assert!(is_sequence_refusal(
            "This transaction, or another of its account with the same sequence, was applied."
        ));
        assert!(is_sequence_refusal(
            "A later transaction of this account was applied; sign it again."
        ));
        // Not these: nothing is signed again for them.
        assert!(!is_sequence_refusal("transaction has expired"));
        assert!(!is_sequence_refusal(
            "transaction's reference block is more than 120 blocks old"
        ));
        assert!(!is_sequence_refusal("Insufficient token balance"));
        assert!(!is_sequence_refusal(
            "transaction sequence is more than 3600 above the block's time in seconds"
        ));
    }

    #[test]
    fn the_signed_in_account_signs_sequenced_and_a_hooked_sender_hash() {
        assert!(sequenced("alice", Some("alice")));
        // The invite plugin's sender: every invited visitor sends from it.
        assert!(!sequenced("invited-sys", Some("alice")));
        assert!(!sequenced("invited-sys", None));
    }

    /// The text of an account's number, as `make_transaction` says the
    /// first action's sender: `#...` for an account whose name is hashed.
    fn written(name: &str) -> String {
        psibase::AccountNumber::from_exact(name)
            .unwrap()
            .to_string()
    }

    /// THE FAULT THIS CATCHES (gofractally/psibase#2718 item 9): the mode
    /// chosen by comparing the TEXT of the first sender's number with the
    /// NAME the browser is signed in as. For an account whose name does
    /// not fit its number (a hashed one: the number's text is `#...`, never
    /// the name) the two are different texts of one account, so a person's
    /// own transaction was never sequenced: it was signed in the hash mode,
    /// which expires seconds after the head and is meant for a key this
    /// frame holds, while the person's key may still be asking.
    #[test]
    fn the_signed_in_account_signs_sequenced_whether_or_not_its_name_is_hashed() {
        // The names of issue 2718's rule: one that is hashed, one that
        // reads back; and another hashed one.
        let (hashed, readable, other) = ("tkbznonku", "tkaghnhqw", "mhcfhrdpw");
        assert!(written(hashed).starts_with('#') && written(other).starts_with('#'));
        assert_eq!(written(readable), readable);
        for user in [readable, hashed] {
            assert!(
                sequenced(&written(user), Some(user)),
                "{user} sends its own transaction: the sender is written {}",
                written(user)
            );
            // The sequence is the account's by the name it signed in with.
            assert_eq!(sequenced_account(&written(user), Some(user)), Some(user));
            // A hooked sender, hashed or not, and nobody signed in: hash.
            assert!(!sequenced(&written(other), Some(user)));
            assert!(!sequenced("invited-sys", Some(user)));
            assert!(!sequenced(&written(user), None));
        }
        // No account on either side is nobody's.
        assert!(!sequenced("", Some("")));
        assert!(!sequenced("", None));
    }

    // -----------------------------------------------------------------
    // The header and what is signed (gofractally/psibase#3275), held to
    // the vector file both nodes and the browser library read.

    // (The head of the vectors: 390 at 1,800,000,000, naming block 387 with
    // the index 3; under a pair that gives the budgets the vectors'
    // transactions state, 0x2000 for one claim and 0x4000 for two.)
    use crate::signing_head::tests::{case, head_of_the_vectors_budgets as head, unhex, vectors};

    /// The header a case of the vectors' transactions is written with.
    fn header_of(name: &str) -> Tapos {
        let tapos = &case(&vectors(), "transactions", name)["tapos"];
        let number = |member: &str| tapos[member].as_u64().unwrap();
        Tapos {
            expiration: psibase::TimePointSec::from_ticks(
                tapos["expiration"].as_str().unwrap().parse().unwrap(),
            ),
            flags: number("flags") as u16,
            refBlockIndex: number("refBlockIndex") as u8,
            claimBudget: number("claimBudget") as u16,
        }
    }

    fn no_memory(_: u32) {
        panic!("the sequence memory was written for a transaction that has no sequence")
    }

    /// THE FAULT: a hash-mode header that states no budget (0: the node
    /// then runs no check and refuses the first claim), a budget for one
    /// claim whatever the transaction carries, or an expiration or an
    /// index that are not the head's.
    #[test]
    fn a_hash_mode_header_is_the_heads_with_the_budget_for_every_claim() {
        assert_eq!(
            [0, 1, 2].map(|claims| header(&head(), claims, None, no_memory)),
            [
                "no claim",
                "one action, one claim, a recent block",
                "two actions, two claims"
            ]
            .map(|name| Some((header_of(name), None)))
        );
    }

    /// THE FAULT: a sequenced header without the budget, or naming another
    /// block than the head's, or with a sequence that is not the one after
    /// the memory's; and a memory that is not told the sequence signed.
    #[test]
    fn a_sequenced_header_names_the_heads_block_and_its_sequence_is_remembered() {
        // (The vectors' sequenced case names an old block, by the index
        // 129, with the sequence 1,800,000,008.)
        let old = SigningHead {
            refBlockIndex: 129,
            ..head()
        };
        let mut remembered = vec![];
        let made = header(&old, 1, Some(Some(1_800_000_007)), |sequence| {
            remembered.push(sequence)
        });
        assert_eq!(
            (made, remembered),
            (
                Some((header_of("sequenced, an old block"), Some(1_800_000_008))),
                vec![1_800_000_008]
            )
        );
        // Nothing remembered: the head's time in seconds.
        assert_eq!(
            header(&head(), 2, Some(None), |_| ()),
            Some((
                Tapos {
                    claimBudget: 16384,
                    ..Tapos::sequenced(1_800_000_000, 3)
                },
                Some(1_800_000_000)
            ))
        );
    }

    /// A head under whose pair no signature can be paid for.
    fn poor() -> SigningHead {
        SigningHead {
            claimGasLimit: 1,
            ..head()
        }
    }

    /// THE FAULT: a hash-mode transaction made with a budget of 0, or of
    /// what the limit happens to allow, where the chain's limit does not
    /// cover its claims: signed, sent and refused.
    #[test]
    fn no_hash_mode_header_where_the_limit_does_not_cover_the_claims() {
        assert_eq!(header(&poor(), 1, None, no_memory), None);
    }

    /// THE FAULT: the same for a sequenced one; and its sequence written to
    /// the memory although no transaction is made: the next one signed for
    /// the account would skip a sequence nothing used.
    #[test]
    fn no_sequenced_header_and_no_memory_where_the_limit_does_not_cover_the_claims() {
        let mut remembered = vec![];
        let made = header(&poor(), 1, Some(None), |sequence| remembered.push(sequence));
        assert_eq!((made, remembered), (None, vec![]));
    }

    /// THE FAULT: the transaction's id handed down to the auth plugins and
    /// the host's key (as before gofractally/psibase#3275), or a hash that
    /// leaves the block's id out: the node checks every proof against the
    /// hash for the named block and refuses.
    #[test]
    fn the_proofs_are_over_the_signed_hash_for_the_heads_block() {
        let file = vectors();
        let signed: Vec<_> = [
            "one action, one claim, a recent block",
            "the same transaction on a fork with another block 387",
            "two actions, two claims",
        ]
        .iter()
        .map(|name| {
            let written = case(&file, "transactions", name);
            let on = SigningHead {
                refBlockId: unhex(&written["blockId"]).try_into().unwrap(),
                ..head()
            };
            (
                proof_input(&on, &unhex(&written["transaction"])).map(|hash| hash.to_vec()),
                Some(unhex(&written["signedHash"])),
            )
        })
        .collect();
        assert_eq!(
            signed.iter().map(|(made, _)| made).collect::<Vec<_>>(),
            signed
                .iter()
                .map(|(_, written)| written)
                .collect::<Vec<_>>()
        );
    }

    /// THE FAULT: a signature made for the head's block under a header
    /// that names another block.
    #[test]
    fn a_transaction_whose_header_names_another_block_gets_no_proof() {
        let written = case(&vectors(), "transactions", "sequenced, an old block");
        assert_eq!(proof_input(&head(), &unhex(&written["transaction"])), None);
    }
}
