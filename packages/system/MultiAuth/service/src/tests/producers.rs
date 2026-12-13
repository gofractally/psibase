//! The producers' authority under `auth-multi`, defined by the producers
//! service, on a chain that is already booted; and the owner's example:
//! founder, producers, www.
//!
//! The tester's packages hold the C++ `producers`. The prototype's change
//! is in the Rust form of that service
//! (`packages/system/Producers/service-rs`), whose built module the node's
//! own test keeps; these tests install that module over `producers`.

use super::*;
use psibase::services::{producers as prods, setcode};

const RUST_PRODUCERS: &[u8] =
    include_bytes!("../../../../../../rust/node/psinode-native/tests/data/producers-service.wasm");

const WEAK: AccountNumber = prods::PRODUCER_ACCOUNT_WEAK;
const STRONG: AccountNumber = prods::PRODUCER_ACCOUNT_STRONG;
/// The tester chain's one producer: an account on auth-any, with no block key.
const PROD: AccountNumber = account!("prod");
const WWW: AccountNumber = account!("www");
const FOUNDER: AccountNumber = account!("founder");

/// What the boot would do: the two authority accounts come under
/// auth-multi, each with the producers' accounts and its threshold, and
/// name the producers service the definer of their sets. Then the Rust
/// `producers` replaces the C++ one.
fn move_authority(chain: &Chain) {
    for account in [WEAK, STRONG] {
        ok(push(
            chain,
            vec![
                Wrapper::pack_from(account).setAuth(account, vec![PROD], 1),
                Wrapper::pack_from(account).setDefiner(account, Some(prods::SERVICE)),
                accounts::Wrapper::pack_from(account).setAuthServ(Wrapper::SERVICE),
                Wrapper::pack_from(account).refresh(account),
            ],
            &[],
        ));
    }
    ok(push(
        chain,
        vec![setcode::Wrapper::pack_from(prods::SERVICE).setCode(
            prods::SERVICE,
            0,
            0,
            RUST_PRODUCERS.to_vec().into(),
        )],
        &[],
    ));
}

fn keyless(name: AccountNumber) -> Producer {
    Producer {
        name,
        auth: Claim::default(),
        finality: None,
    }
}

/// Blocks until a change of consensus that was asked for is in force.
fn in_force(chain: &Chain) {
    for _ in 0..5 {
        chain.start_block();
    }
}

fn authority(chain: &Chain, account: AccountNumber) -> (Vec<AccountNumber>, u8) {
    let set = set_of(chain, account).unwrap();
    assert_eq!(set.definer, Some(prods::SERVICE));
    (set.members, set.threshold)
}

fn key_check(chain: &Chain, account: AccountNumber, claims: Vec<Claim>) -> bool {
    prods::Wrapper::push_from(chain, ASKER)
        .checkAuthSys(
            0,
            account,
            ServiceMethod {
                service: nft::SERVICE,
                method: method!("mint"),
            },
            claims,
        )
        .get()
        .unwrap()
}

#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn every_change_of_the_producers_sets_their_authority(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    for name in [ALICE, BOB, CAROL, DAVE, ASKER] {
        open_account(&chain, name);
    }
    move_authority(&chain);
    assert_eq!(authority(&chain, WEAK), (vec![PROD], 1));
    assert_eq!(authority(&chain, STRONG), (vec![PROD], 1));

    // The producers service authorizes nobody by keys: not by a block
    // key, and not by a producer having none.
    assert!(!key_check(&chain, STRONG, vec![]));
    assert!(!key_check(&chain, WEAK, vec![]));

    // The producers' accounts cannot change the set that is defined for
    // them, though they are its members (prod is on auth-any: unsigned
    // is enough to act as the authority).
    Wrapper::push_from(&chain, STRONG)
        .setAuth(STRONG, vec![DAVE], 1)
        .match_error("only the definer")?;
    Wrapper::push_from(&chain, DAVE)
        .setAuth(STRONG, vec![DAVE], 1)
        .match_error("only the definer")?;

    let producers = || prods::Wrapper::push_from(&chain, prods::SERVICE);
    // setProducers: three producers under CFT. Weak is 1, strong 3/2+1.
    producers()
        .setProducers(vec![keyless(PROD), keyless(ALICE), keyless(BOB)])
        .get()?;
    // (at once: the new producers' accounts are the authority from the
    // block that asked for the change)
    assert_eq!(authority(&chain, WEAK), (vec![PROD, ALICE, BOB], 1));
    assert_eq!(authority(&chain, STRONG), (vec![PROD, ALICE, BOB], 2));
    // The registry of roles has followed, in that same transaction: the
    // new producers are listed for the two authority accounts.
    assert_eq!(registered(&chain, ALICE), names(&[WEAK, STRONG]));
    assert_eq!(registered(&chain, CAROL), names(&[]));
    in_force(&chain);

    // removeProducer: two producers. Strong is 2/2+1.
    producers().removeProducer(BOB).get()?;
    assert_eq!(authority(&chain, WEAK), (vec![PROD, ALICE], 1));
    assert_eq!(authority(&chain, STRONG), (vec![PROD, ALICE], 2));
    assert_eq!(registered(&chain, BOB), names(&[]));
    in_force(&chain);

    // addProducer: a registered candidate.
    prods::Wrapper::push_from(&chain, CAROL)
        .regCandidate("".into(), Claim::default(), Vec::new())
        .get()?;
    producers().addProducer(CAROL).get()?;
    assert_eq!(authority(&chain, STRONG), (vec![PROD, ALICE, CAROL], 2));
    in_force(&chain);

    // setConsensus: four producers under BFT. Weak is (4+2)/3, strong 4*2/3+1.
    producers()
        .setConsensus(ConsensusData::BftConsensus(BftConsensus {
            producers: vec![keyless(PROD), keyless(ALICE), keyless(CAROL), keyless(DAVE)],
        }))
        .get()?;
    assert_eq!(authority(&chain, WEAK), (vec![PROD, ALICE, CAROL, DAVE], 2));
    assert_eq!(
        authority(&chain, STRONG),
        (vec![PROD, ALICE, CAROL, DAVE], 3)
    );
    Ok(())
}

// The owner's example. `www` is on auth-delg owned by the producers'
// authority; that is auth-multi, 1 of 1: founder; founder is on auth-sig
// with its own key. Founder's other key signs blocks.
#[psibase::test_case(packages("MultiAuth", "Roles", "AuthSig", "AuthDelegate", "Nft"))]
fn founder_producers_www(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (account_key, block_key) = (key(21), key(22));
    for name in [ALICE, BOB, CAROL, DAVE, ASKER] {
        open_account(&chain, name);
    }
    keyed_account(&chain, FOUNDER, &account_key);
    chain.new_account(WWW).unwrap();
    ok(push(
        &chain,
        vec![
            auth_delegate::Wrapper::pack_from(WWW).setOwner(STRONG),
            accounts::Wrapper::pack_from(WWW).setAuthServ(auth_delegate::SERVICE),
        ],
        &[],
    ));
    move_authority(&chain);

    // Founder registers the key it signs blocks with, proving it holds it,
    // and becomes the one producer.
    let block_claim = claim(&block_key);
    let mut proven = b"psibase:candidate-key:v1".to_vec();
    proven.extend_from_slice(&FOUNDER.value.to_le_bytes());
    proven.extend_from_slice(&psio::to_pssz(&block_claim));
    ok(push(
        &chain,
        vec![prods::Wrapper::pack_from(FOUNDER).regCandidate(
            "".into(),
            block_claim.clone(),
            sign(&block_key, &psibase::sha256(&proven)[..]),
        )],
        &[&account_key],
    ));
    ok(push(
        &chain,
        vec![
            prods::Wrapper::pack_from(prods::SERVICE).setProducers(vec![Producer {
                name: FOUNDER,
                auth: block_claim.clone(),
                finality: None,
            }]),
        ],
        &[],
    ));
    assert_eq!(authority(&chain, STRONG), (vec![FOUNDER], 1));
    in_force(&chain);
    assert_eq!(
        prods::Wrapper::push_from(&chain, ASKER)
            .getProducers()
            .get()?,
        vec![FOUNDER]
    );

    // "founder, producers, www": sent as www, signed only with founder's
    // account key.
    ok(push(&chain, vec![mint(WWW, 801)], &[&account_key]));
    assert_eq!(issuer_of(&chain, 801), Some(WWW));
    // The same, signed only with the producer's block-signing key.
    refused(
        push(&chain, vec![mint(WWW, 802)], &[&block_key]),
        "Authorization for www",
    );
    refused(
        push(&chain, vec![mint(WWW, 802)], &[]),
        "Authorization for www",
    );
    assert_eq!(issuer_of(&chain, 802), None);
    // Nor does the producers service take the block key for anything.
    assert!(!key_check(&chain, STRONG, vec![block_claim.clone()]));
    assert!(!key_check(&chain, WEAK, vec![block_claim]));

    // Three producers: the strong authority is 2 of them. (The change is
    // sent as `producers`, which the authority owns through root: founder signs.)
    ok(push(
        &chain,
        vec![prods::Wrapper::pack_from(prods::SERVICE).setProducers(vec![
            keyless(ALICE),
            keyless(BOB),
            keyless(CAROL),
        ])],
        &[&account_key],
    ));
    assert_eq!(authority(&chain, STRONG), (vec![ALICE, BOB, CAROL], 2));
    in_force(&chain);
    // (Alice, bob and carol are on auth-any, so that they can be sent as
    // without keys here: any two of them "sign" whatever is sent as www.
    // What follows is therefore about proposals, not about keys.)

    // Alice proposes an action as www, with a reason.
    let action = mint(WWW, 803);
    let id = Wrapper::push_from(&chain, ALICE)
        .propose(
            STRONG,
            vec![action.clone()],
            "the site needs its NFT".into(),
            HOUR,
        )
        .get()?;
    assert_eq!(issuer_of(&chain, 803), None);
    // Bob and carol see it.
    for who in [BOB, CAROL] {
        let waiting = Wrapper::push_from(&chain, who).awaiting(who).get()?;
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].id, id);
        assert_eq!(waiting[0].account, STRONG);
        assert_eq!(waiting[0].proposer, ALICE);
        assert_eq!(waiting[0].reason, "the site needs its NFT");
        assert_eq!(waiting[0].approvals, vec![ALICE]);
        assert_eq!(
            psio::to_pssz(&waiting[0].actions),
            psio::to_pssz(&vec![action.clone()])
        );
    }
    // Dave, who is no producer, can neither propose nor approve nor read it.
    Wrapper::push_from(&chain, DAVE)
        .propose(STRONG, vec![mint(WWW, 804)], "mine".into(), HOUR)
        .match_error("only a member")?;
    Wrapper::push_from(&chain, DAVE)
        .approve(id)
        .match_error("only a member")?;
    assert!(Wrapper::push_from(&chain, DAVE)
        .awaiting(DAVE)
        .get()?
        .is_empty());
    Wrapper::push_from(&chain, DAVE)
        .awaiting(BOB)
        .match_error("answered about itself")?;
    Wrapper::push_from(&chain, DAVE)
        .proposalsOf(STRONG)
        .match_error("only a member")?;
    assert_eq!(issuer_of(&chain, 803), None);

    // Bob approves as himself: the action runs as www.
    Wrapper::push_from(&chain, BOB).approve(id).get()?;
    assert_eq!(issuer_of(&chain, 803), Some(WWW));
    assert_eq!(issuer_of(&chain, 804), None);
    // Carol's approval finds nothing.
    Wrapper::push_from(&chain, CAROL)
        .approve(id)
        .match_error("no such proposal")?;
    Ok(())
}
