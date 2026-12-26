//! Public, verifiable receipts for native release decisions. Signing is only
//! reached from AppKit, before the proposed release is allowed to run.
use crate::{
    deployments::{Check, CORE},
    owner_key,
};
use psibase::{files_format as files, AccountNumber};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Owner {
    pub format: u32,
    pub authority: String,
    pub chain: String,
    pub account: String,
    pub verifier: String,
    pub seq: String,
    pub spki: String,
}
pub fn digest(text: &str) -> Check<[u8; 32]> {
    let d = files::digest_of_hex(text).ok_or("Invalid approval fingerprint")?;
    if files::hex(&d) != text {
        return Err("Noncanonical approval fingerprint".into());
    }
    Ok(d)
}
fn number(name: &str) -> Check<u64> {
    let n = AccountNumber::from_exact(name).map_err(|_| "Invalid approval account")?;
    if n.value == 0 || !name.starts_with(|c: char| c.is_ascii_lowercase()) || n.to_string() != name
    {
        return Err("Invalid approval account".into());
    }
    Ok(n.value)
}
impl Owner {
    pub fn key(&self) -> Check<Vec<u8>> {
        let key = files::unhex(&self.spki).ok_or("Invalid owner public key")?;
        if self.spki != files::hex(&key) {
            return Err("Invalid owner key encoding".into());
        }
        owner_key::validate(&self.verifier, &key)?;
        Ok(key)
    }
    pub fn sequence(&self) -> Check<u64> {
        let value = self
            .seq
            .parse::<u64>()
            .map_err(|_| "Invalid owner sequence")?;
        if self.seq != value.to_string() {
            return Err("Invalid owner sequence".into());
        }
        Ok(value)
    }
    pub fn id(&self) -> Check<u64> {
        number(&self.account)
    }
    pub fn validate(&self, authority: &str, chain: &str) -> Check<()> {
        if self.format != 1
            || self.authority != authority
            || self.chain != chain
            || self.spki.len() > 512
        {
            return Err("This owner record belongs to another chain or endpoint.".into());
        }
        digest(&self.chain)?;
        self.id()?;
        self.sequence()?;
        self.key()?;
        Ok(())
    }
}

// A local challenge is never supplied by the page or the release server.
// The before/after identities include site CID, service code, VM and linkage.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    pub app: String,
    pub from: String,
    pub to: String,
    pub automatic: bool,
    pub previous: String,
    pub counter: u64,
    pub nonce: String,
    pub core: String,
}
impl Intent {
    // Fixed width, domain separated from transactions and arbitrary messages.
    // Key and string fields use SHA-256; account numbers and sequences use LE.
    pub fn message(&self, owner: &Owner) -> Check<Vec<u8>> {
        if self.from == self.to
            || (self.automatic && CORE.contains(&self.app.as_str()))
            || self.counter == 0
        {
            return Err("Invalid owner upgrade request".into());
        }
        let mut bytes = b"psibase/native/release-approval/v1\0".to_vec();
        bytes.extend(digest(&owner.chain)?);
        bytes.extend(files::sha256(owner.authority.as_bytes()));
        bytes.extend(owner.id()?.to_le_bytes());
        bytes.extend(owner.sequence()?.to_le_bytes());
        bytes.extend(number(&owner.verifier)?.to_le_bytes());
        bytes.extend(files::sha256(&owner.key()?));
        bytes.extend(number(&self.app)?.to_le_bytes());
        bytes.extend(digest(&self.from)?);
        bytes.extend(digest(&self.to)?);
        bytes.push(self.automatic as u8);
        bytes.extend(digest(&self.core)?);
        bytes.extend(self.counter.to_le_bytes());
        bytes.extend(digest(&self.previous)?);
        bytes.extend(digest(&self.nonce)?);
        Ok(bytes)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    intent: Intent,
    signature: String,
}
impl Receipt {
    fn verify(&self, owner: &Owner) -> Check<[u8; 32]> {
        let signature = files::unhex(&self.signature).ok_or("Invalid owner signature")?;
        let mut bytes = self.intent.message(owner)?;
        if self.signature != files::hex(&signature)
            || !owner_key::verify(&owner.verifier, &owner.key()?, &bytes, &signature)
        {
            return Err("Invalid owner signature on this upgrade.".into());
        }
        bytes.extend(signature);
        Ok(files::sha256(&bytes))
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub owner: Owner,
    receipts: Vec<Receipt>,
}
#[derive(Clone)]
pub struct Pending {
    pub authority: String,
    pub chain: String,
    pub owner: Option<Owner>,
    pub intent: Intent,
}
pub struct Signed {
    pub owner: Owner,
    receipt: Receipt,
}
pub type Core = BTreeMap<String, String>;
fn core_id(core: &Core) -> Check<String> {
    let mut data = Vec::new();
    for name in CORE {
        data.extend(digest(core.get(name).ok_or("Incomplete protected set")?)?);
    }
    Ok(files::hex(&files::sha256(&data)))
}
impl Pending {
    pub fn create(
        authority: &str,
        chain: &str,
        history: Option<&History>,
        core: &Core,
        app: &str,
        from: &str,
        to: &str,
    ) -> Check<Self> {
        let (counter, previous) = match history {
            None => (1, [0; 32]),
            Some(h) => (h.receipts.len() as u64 + 1, h.last()?.verify(&h.owner)?),
        };
        let mut nonce = [0; 32];
        OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| "Cannot make upgrade challenge")?;
        let mut next = core.clone();
        if CORE.contains(&app) {
            if next.insert(app.into(), to.into()).as_deref() != Some(from) {
                return Err("Protected release changed before approval".into());
            }
        }
        let intent = Intent {
            app: app.into(),
            from: from.into(),
            to: to.into(),
            automatic: false,
            core: core_id(&next)?,
            counter,
            previous: files::hex(&previous),
            nonce: files::hex(&nonce),
        };
        Ok(Self {
            authority: authority.into(),
            chain: chain.into(),
            owner: history.map(|h| h.owner.clone()),
            intent,
        })
    }
    pub fn sign(
        &self,
        owner: Owner,
        automatic: bool,
        signer: impl FnOnce(&[u8]) -> Check<Vec<u8>>,
    ) -> Check<Signed> {
        owner.validate(&self.authority, &self.chain)?;
        if self.owner.as_ref().is_some_and(|o| *o != owner) {
            return Err("The upgrade owner has changed.".into());
        }
        let mut intent = self.intent.clone();
        intent.automatic = automatic;
        let signature = signer(&intent.message(&owner)?)?;
        let receipt = Receipt {
            intent,
            signature: files::hex(&signature),
        };
        receipt.verify(&owner)?;
        Ok(Signed { owner, receipt })
    }
    // Verify against the request the client retained, independent of the
    // signing UI. Neither the signature nor its signer chooses the target.
    pub fn accept(
        mut self,
        history: &mut Option<History>,
        approved: Signed,
        automatic: bool,
    ) -> Check<()> {
        let Signed { owner, receipt } = approved;
        owner.validate(&self.authority, &self.chain)?;
        self.intent.automatic = automatic;
        if self.intent != receipt.intent
            || self.owner.as_ref() != history.as_ref().map(|h| &h.owner)
            || self.owner.as_ref().is_some_and(|o| o != &owner)
        {
            return Err("Approval does not match this upgrade.".into());
        }
        receipt.verify(&owner)?;
        let log = history.get_or_insert_with(|| History {
            owner,
            receipts: Vec::new(),
        });
        let expected = match log.receipts.last() {
            None => [0; 32],
            Some(last) => last.verify(&log.owner)?,
        };
        if self.intent.counter != log.receipts.len() as u64 + 1
            || self.intent.previous != files::hex(&expected)
        {
            return Err("This upgrade approval has expired.".into());
        }
        log.receipts.push(receipt);
        Ok(())
    }
}
impl History {
    fn last(&self) -> Check<&Receipt> {
        self.receipts
            .last()
            .ok_or_else(|| "Missing owner approval".into())
    }
    pub fn verify(&self, authority: &str, chain: &str, core: &Core) -> Check<()> {
        self.owner.validate(authority, chain)?;
        // Replay in reverse to independently check the old and new protected
        // set at each step, including changes approved in a single session.
        let mut state = core.clone();
        let mut previous = [0; 32];
        self.last()?;
        for (i, r) in self.receipts.iter().enumerate() {
            if r.intent.counter != i as u64 + 1 || r.intent.previous != files::hex(&previous) {
                return Err("Owner approval history is incomplete.".into());
            }
            previous = r.verify(&self.owner)?;
        }
        for r in self.receipts.iter().rev() {
            let intent = &r.intent;
            if intent.core != core_id(&state)? {
                return Err("Protected pins differ from the signed release set.".into());
            }
            if CORE.contains(&intent.app.as_str())
                && state
                    .insert(intent.app.clone(), intent.from.clone())
                    .as_ref()
                    != Some(&intent.to)
            {
                return Err("Owner approved a different deployment.".into());
            }
        }
        Ok(())
    }
    // A rollback to a previously approved Vault still gets a distinct
    // generation. Never allow access to an earlier passkey or storage realm.
    pub fn vault_epoch(&self) -> Option<&str> {
        self.receipts
            .iter()
            .rev()
            .find(|r| r.intent.app == "vault")
            .map(|r| r.intent.nonce.as_str())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use p256::{
        ecdsa::SigningKey,
        pkcs8::{EncodePrivateKey, EncodePublicKey},
    };
    pub const HOST: &str = "test.localhost";
    pub fn chain() -> String {
        files::hex(&[42; 32])
    }
    fn hash(n: u8) -> String {
        files::hex(&[n; 32])
    }
    fn core() -> Core {
        CORE.into_iter().map(|a| (a.into(), hash(1))).collect()
    }
    fn owner(key: &SigningKey) -> Owner {
        Owner {
            format: 1,
            authority: HOST.into(),
            chain: chain(),
            account: "alice".into(),
            seq: "7".into(),
            verifier: "verify-r1".into(),
            spki: files::hex(key.verifying_key().to_public_key_der().unwrap().as_bytes()),
        }
    }
    pub fn authorize(p: &Pending, auto: bool) -> Check<Signed> {
        let key = SigningKey::from_slice(&[73; 32]).unwrap();
        let owner = owner(&key);
        p.sign(owner.clone(), auto, |m| {
            owner_key::sign_file(
                "verify-r1",
                &owner.key()?,
                m,
                key.to_pkcs8_der().unwrap().as_bytes(),
            )
        })
    }
    fn challenge(app: &str) -> Pending {
        Pending::create(HOST, &chain(), None, &core(), app, &hash(1), &hash(2)).unwrap()
    }
    #[test]
    fn owner_only_exact_transition_and_no_cross_chain_replay() {
        let p = challenge("vault");
        let mut proof = authorize(&p, false).unwrap();
        let verify = |o: &Owner, i: &Intent| {
            let signature = files::unhex(&proof.receipt.signature).unwrap();
            owner_key::verify(
                &o.verifier,
                &o.key().unwrap(),
                &i.message(o).unwrap(),
                &signature,
            )
        };
        assert!(verify(&proof.owner, &p.intent));
        for item in 0..4 {
            let mut other = proof.owner.clone();
            match item {
                0 => other.chain = hash(99),
                1 => other.account = "bob".into(),
                2 => other.seq = "8".into(),
                _ => other.authority = "other.test".into(),
            }
            assert!(!verify(&other, &p.intent));
        }
        for item in 0..7 {
            let mut other = p.intent.clone();
            match item {
                0 => other.app = "home".into(),
                1 => other.from = hash(3),
                2 => other.to = hash(4),
                3 => other.previous = hash(5),
                4 => other.counter = 77,
                5 => other.nonce = hash(10),
                _ => other.core = hash(88),
            }
            assert!(!verify(&proof.owner, &other));
        }
        assert!(challenge("vault")
            .accept(&mut None, authorize(&p, false).unwrap(), false)
            .is_err());
        assert!(authorize(&p, true).is_err());
        let active = SigningKey::random(&mut OsRng);
        assert!(p
            .sign(proof.owner.clone(), false, |m| owner_key::sign_file(
                "verify-r1",
                &proof.owner.key()?,
                m,
                active.to_pkcs8_der().unwrap().as_bytes()
            ))
            .is_err());
        proof.receipt.signature = files::hex(&[0; 64]);
        assert!(p.accept(&mut None, proof, false).is_err());
    }
    #[test]
    fn approval_history_checks_reversal_nonce_and_every_signature() {
        let mut h = None;
        let mut state = core();
        let p = challenge("vault");
        let first_epoch = p.intent.nonce.clone();
        let old = p.clone();
        p.clone()
            .accept(&mut h, authorize(&p, false).unwrap(), false)
            .unwrap();
        state.insert("vault".into(), hash(2));
        assert!(h.as_ref().unwrap().verify(HOST, &chain(), &core()).is_err());
        let revert = Pending::create(
            HOST,
            &chain(),
            h.as_ref(),
            &state,
            "vault",
            &hash(2),
            &hash(1),
        )
        .unwrap();
        revert
            .clone()
            .accept(&mut h, authorize(&revert, false).unwrap(), false)
            .unwrap();
        assert_ne!(h.as_ref().unwrap().vault_epoch().unwrap(), first_epoch);
        h.as_ref().unwrap().verify(HOST, &chain(), &core()).unwrap();
        assert!(old
            .accept(&mut h, authorize(&p, false).unwrap(), false)
            .is_err());
        h.as_mut().unwrap().receipts[0].signature = files::hex(&[4; 64]);
        assert!(h.unwrap().verify(HOST, &chain(), &core()).is_err());
    }
    #[test]
    fn ordinary_app_auto_consent_is_signed() {
        let p = challenge("tokens");
        assert!(p
            .clone()
            .accept(&mut None, authorize(&p, false).unwrap(), true)
            .is_err());
        let mut h = None;
        p.clone()
            .accept(&mut h, authorize(&p, true).unwrap(), true)
            .unwrap();
        assert!(h.unwrap().vault_epoch().is_none());
    }
}
