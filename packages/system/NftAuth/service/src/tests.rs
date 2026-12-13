//! `auth-nft` on a tester chain: the owner of the control NFT signs for
//! the account; handing the NFT on hands the account on, and the registry
//! of roles hears of it from `nft` through this service.

#![allow(non_snake_case)]

use crate::tables::NftAuthTable;
use crate::{Wrapper, NO, RW};
use p256::ecdsa::{signature::hazmat::PrehashSigner, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use psibase::services::transact;
use psibase::services::{accounts, auth_sig, nft};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const DAVE: AccountNumber = account!("dave");
const SHOP: AccountNumber = account!("shop");
/// An account on auth-any that only asks.
const ASKER: AccountNumber = account!("asker");

// Public, deterministic test keys; never keys of anything real.
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes((&[n; 32]).into()).unwrap()
}

fn public(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_public_key_der()
        .unwrap()
        .as_bytes()
        .to_vec()
}

/// Pushes `actions` as one transaction signed with `keys`: with none, unsigned.
fn push(chain: &Chain, actions: Vec<Action>, keys: &[&SigningKey]) -> TransactionTrace {
    chain.start_block();
    let mut tx = Transaction {
        tapos: Default::default(),
        actions,
        claims: keys
            .iter()
            .map(|k| Claim {
                service: psibase::verifier_for(&public(k)).unwrap(),
                rawData: public(k).into(),
            })
            .collect(),
    };
    chain.fill_tapos(&mut tx, 2);
    let bytes = psio::to_pssz(&tx);
    let digest = psibase::sha256(&bytes);
    let proofs = keys
        .iter()
        .map(|k| {
            let signature: Signature = k.sign_prehash(&digest[..]).unwrap();
            // The verifiers only accept the low-S form.
            signature
                .normalize_s()
                .unwrap_or(signature)
                .to_bytes()
                .to_vec()
                .into()
        })
        .collect();
    chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs,
        subjectiveData: None,
    })
}

fn ok(trace: TransactionTrace) {
    trace.ok().unwrap();
}

fn refused(trace: TransactionTrace, text: &str) {
    trace.match_error(text).unwrap();
}

fn keyed_account(chain: &Chain, name: AccountNumber, key: &SigningKey) {
    chain.new_account(name).unwrap();
    let spec = || auth_sig::KeySpec::of(public(key).into());
    ok(push(
        chain,
        vec![
            auth_sig::Wrapper::pack_from(name).setKeys(spec(), spec()),
            accounts::Wrapper::pack_from(name).setAuthServ(auth_sig::SERVICE),
        ],
        &[],
    ));
}

/// What the shop does in the tests: it mints the NFT `id`. The NFT's
/// issuer says who sent it.
fn mint(sender: AccountNumber, id: u32) -> Action {
    nft::Wrapper::pack_from(sender).mint(Some(id))
}

fn issuer_of(chain: &Chain, id: u32) -> Option<AccountNumber> {
    nft::Wrapper::push_from(chain, ASKER)
        .getNft(id)
        .get()
        .unwrap()
        .map(|nft| nft.issuer)
}

/// What `action`, sent and signed by alice or bob, returns.
fn asked<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
    chain: &Chain,
    action: Action,
) -> T {
    let key = key_of(action.sender);
    let trace = push(chain, vec![action], &[&key]).ok().unwrap();
    // (what transact returns: one entry for each action)
    let returned = &trace.action_traces.last().unwrap().raw_retval;
    let mut results = psio::from_pssz::<Vec<Vec<u8>>>(returned).unwrap();
    psio::from_pssz::<T>(&results.swap_remove(0)).unwrap()
}

/// `who` (alice or bob, on auth-sig) asks whether it may act as the shop.
fn may(chain: &Chain, who: AccountNumber) -> u8 {
    asked(chain, Wrapper::pack_from(who).mayAct(SHOP, who))
}

/// A session of alice or bob with the registry of roles: the tester's
/// `login`, signed with the account's key.
fn session(chain: &Chain, who: AccountNumber) -> String {
    static LOGINS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = LOGINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let key = key_of(who);
    let tx = Transaction {
        tapos: Tapos {
            expiration: TimePointSec::from_chrono_floor(chrono::Utc::now()).unwrap()
                + Seconds::from_ticks(10 + n as i64),
            refBlockSuffix: 0,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
        },
        actions: vec![psibase::login_action(who, roles::SERVICE, "psibase.io")],
        claims: vec![Claim {
            service: psibase::verifier_for(&public(&key)).unwrap(),
            rawData: public(&key).into(),
        }],
    };
    let bytes = psio::to_pssz(&tx);
    let signature: Signature = key.sign_prehash(&psibase::sha256(&bytes)[..]).unwrap();
    let signature = signature.normalize_s().unwrap_or(signature);
    let signed = SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(bytes),
        proofs: vec![signature.to_bytes().to_vec().into()],
        subjectiveData: None,
    };
    let reply: serde_json::Value = chain
        .post(
            transact::SERVICE,
            "/login",
            HttpBody {
                contentType: "application/octet-stream".into(),
                body: psio::to_pssz(&signed).into(),
            },
        )
        .unwrap()
        .json()
        .unwrap();
    reply["access_token"].as_str().unwrap().to_string()
}

/// The accounts the registry of roles answers `who` (alice or bob) that
/// it may act as.
fn registered(chain: &Chain, who: AccountNumber) -> Vec<String> {
    chain.finish_block();
    let reply: serde_json::Value = chain
        .graphql_auth(
            roles::SERVICE,
            "query { roles { account authService } }",
            &session(chain, who),
        )
        .unwrap();
    reply["data"]["roles"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|role| {
            assert_eq!(role["authService"], Wrapper::SERVICE.to_string());
            role["account"].as_str().unwrap().to_string()
        })
        .collect()
}

fn key_of(who: AccountNumber) -> SigningKey {
    if who == ALICE {
        key(1)
    } else {
        key(2)
    }
}

/// The shop's control NFT.
fn deed(chain: &Chain) -> u32 {
    chain
        .open::<_, NftAuthTable>()
        .get_index_pk()
        .get(&SHOP)
        .unwrap()
        .nft
}

fn owner_of(chain: &Chain, id: u32) -> Option<AccountNumber> {
    nft::Wrapper::push_from(chain, ASKER)
        .getNft(id)
        .get()
        .unwrap()
        .map(|nft| nft.owner)
}

/// Alice (key 1) and bob (key 2) on auth-sig. The shop binds itself to
/// alice (who takes what she is offered), selects auth-nft, and has its
/// owner said in the registry of roles.
fn shop_of_alice(chain: &Chain) {
    keyed_account(chain, ALICE, &key(1));
    keyed_account(chain, BOB, &key(2));
    chain.new_account(ASKER).unwrap();
    chain.new_account(DAVE).unwrap();
    chain.new_account(SHOP).unwrap();
    ok(push(
        chain,
        vec![
            Wrapper::pack_from(SHOP).bind(ALICE),
            accounts::Wrapper::pack_from(SHOP).setAuthServ(Wrapper::SERVICE),
            Wrapper::pack_from(ASKER).refresh(SHOP),
        ],
        &[],
    ));
}

#[psibase::test_case(packages("NftAuth", "Roles", "AuthSig", "Nft"))]
fn the_owner_of_the_nft_signs_and_a_transfer_moves_control(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    shop_of_alice(&chain);
    let (a, b) = (key(1), key(2));
    let deed = deed(&chain);
    let no = "Authorization for shop";
    let shop = vec![SHOP.to_string()];
    let none: Vec<String> = vec![];
    assert_eq!(owner_of(&chain, deed), Some(ALICE));

    // Alice owns the deed: her key signs for the shop, nobody else's.
    refused(push(&chain, vec![mint(SHOP, 901)], &[]), no);
    refused(push(&chain, vec![mint(SHOP, 901)], &[&b]), no);
    ok(push(&chain, vec![mint(SHOP, 901)], &[&a]));
    assert_eq!(issuer_of(&chain, 901), Some(SHOP));
    assert_eq!(may(&chain, ALICE), RW);
    assert_eq!(may(&chain, BOB), NO);
    assert_eq!(registered(&chain, ALICE), shop);
    assert_eq!(registered(&chain, BOB), none);

    // Alice offers the deed to bob, who does not take what he is offered
    // at once. While it is on offer it is still hers, and so is the shop;
    // the registry says nothing new.
    ok(push(
        &chain,
        vec![nft::Wrapper::pack_from(BOB).setAutoDebit(Some(false))],
        &[&b],
    ));
    ok(push(
        &chain,
        vec![nft::Wrapper::pack_from(ALICE).credit(deed, BOB, "the shop".into())],
        &[&a],
    ));
    refused(push(&chain, vec![mint(SHOP, 902)], &[&b]), no);
    ok(push(&chain, vec![mint(SHOP, 902)], &[&a]));
    assert_eq!(may(&chain, BOB), NO);
    assert_eq!(registered(&chain, ALICE), shop);
    assert_eq!(registered(&chain, BOB), none);

    // Bob takes it: one action, of `nft`. Nobody sends auth-nft anything.
    ok(push(
        &chain,
        vec![nft::Wrapper::pack_from(BOB).debit(deed, "thanks".into())],
        &[&b],
    ));
    // The shop is bob's: his key signs for it, hers no longer.
    refused(push(&chain, vec![mint(SHOP, 903)], &[&a]), no);
    ok(push(&chain, vec![mint(SHOP, 903)], &[&b]));
    assert_eq!(issuer_of(&chain, 903), Some(SHOP));
    assert_eq!(may(&chain, ALICE), NO);
    assert_eq!(may(&chain, BOB), RW);
    // And the registry was told so, by `nft` through auth-nft.
    assert_eq!(registered(&chain, ALICE), none);
    assert_eq!(registered(&chain, BOB), shop);

    // The deed cannot be burned while it controls the shop.
    let burn = push(&chain, vec![nft::Wrapper::pack_from(BOB).burn(deed)], &[&b]);
    assert!(burn.error.is_some());
    assert_eq!(owner_of(&chain, deed), Some(BOB));
    ok(push(&chain, vec![mint(SHOP, 904)], &[&b]));
    Ok(())
}

#[psibase::test_case(packages("NftAuth", "Roles", "AuthSig", "Nft"))]
fn binding_and_who_is_answered(chain: psibase::Chain) -> Result<(), psibase::Error> {
    shop_of_alice(&chain);
    let a = key(1);
    let deed = deed(&chain);
    // The control NFT is one this service issued.
    assert_eq!(issuer_of(&chain, deed), Some(Wrapper::SERVICE));
    // One control NFT for an account; an owner other than the account.
    refused(
        push(&chain, vec![Wrapper::pack_from(SHOP).bind(BOB)], &[&a]),
        "has a control NFT already",
    );
    Wrapper::push_from(&chain, DAVE)
        .bind(DAVE)
        .match_error("another account than the one it controls")?;
    Wrapper::push_from(&chain, DAVE)
        .bind(account!("nobody"))
        .match_error("owner does not exist")?;
    // An account that has none cannot select the service.
    accounts::Wrapper::push_from(&chain, DAVE)
        .setAuthServ(Wrapper::SERVICE)
        .match_error("bind first")?;

    // A first owner who does not take what it is offered: until it has
    // the NFT the account cannot come under the service (nobody would
    // control it).
    let (slow, kiosk) = (account!("slow"), account!("kiosk"));
    chain.new_account(slow).unwrap();
    chain.new_account(kiosk).unwrap();
    nft::Wrapper::push_from(&chain, slow)
        .setAutoDebit(Some(false))
        .get()?;
    Wrapper::push_from(&chain, kiosk).bind(slow).get()?;
    let kiosk_nft = chain
        .open::<_, NftAuthTable>()
        .get_index_pk()
        .get(&kiosk)
        .unwrap()
        .nft;
    assert_eq!(owner_of(&chain, kiosk_nft), Some(Wrapper::SERVICE));
    accounts::Wrapper::push_from(&chain, kiosk)
        .setAuthServ(Wrapper::SERVICE)
        .match_error("has not taken the control NFT")?;
    nft::Wrapper::push_from(&chain, slow)
        .debit(kiosk_nft, "mine".into())
        .get()?;
    accounts::Wrapper::push_from(&chain, kiosk)
        .setAuthServ(Wrapper::SERVICE)
        .get()?;
    assert_eq!(
        Wrapper::push_from(&chain, slow).mayAct(kiosk, slow).get()?,
        RW
    );

    // Only `nft` says an NFT moved.
    Wrapper::push_from(&chain, DAVE)
        .nftMoved(deed, nft::notify::TAKEN, ALICE, DAVE)
        .match_error("only the nft service")?;

    // Nobody is told about another account.
    Wrapper::push_from(&chain, DAVE)
        .mayAct(SHOP, ALICE)
        .match_error("answered about itself")?;
    assert_eq!(
        Wrapper::push_from(&chain, DAVE).mayAct(SHOP, DAVE).get()?,
        NO
    );
    assert_eq!(
        Wrapper::push_from(&chain, DAVE).mayAct(DAVE, DAVE).get()?,
        NO
    );

    // The accounts that stand behind the shop: the deed's owner.
    let w = || Wrapper::push_from(&chain, DAVE);
    assert_eq!(w().getDlgsSys(SHOP, None).get()?, vec![ALICE]);
    assert!(w().isAuthSys(SHOP, vec![DAVE, ALICE], None).get()?);
    assert!(!w().isAuthSys(SHOP, vec![DAVE, BOB], None).get()?);
    assert!(w().isRejectSys(SHOP, vec![ALICE], None).get()?);
    assert!(!w().isRejectSys(SHOP, vec![BOB], None).get()?);

    // The deed handed to the shop itself (the shop, an account with no
    // code, takes what it is offered): the shop would be asking itself.
    // It is refused, and is now nobody's.
    ok(push(
        &chain,
        vec![nft::Wrapper::pack_from(ALICE).transfer(deed, SHOP, "yours".into())],
        &[&a],
    ));
    refused(
        push(&chain, vec![mint(SHOP, 905)], &[&a]),
        "Authorization for shop",
    );
    refused(
        push(&chain, vec![mint(SHOP, 905)], &[]),
        "Authorization for shop",
    );
    assert_eq!(
        w().getDlgsSys(SHOP, None).get()?,
        Vec::<AccountNumber>::new()
    );
    assert_eq!(registered(&chain, ALICE), Vec::<String>::new());
    Ok(())
}
