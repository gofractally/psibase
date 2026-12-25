//! The optical wire format is independent of the action's wire format.
//! Zero bytes and non-UTF8 bytes are significant. No part of the QR is logged.
use ecdsa::RecoveryId;
use p256::ecdsa::{Signature, VerifyingKey};
use psibase_client_plugin::{Error, Result};
use tickets_core::{statement, Scan};

pub struct Presentation {
    pub id: u32,
    pub issued: u32,
    signature: Signature,
}

pub struct Evidence {
    pub claim: Vec<u8>,
    pub proof: Vec<u8>,
}

impl Presentation {
    pub fn decode(code: &[u8]) -> Result<Self> {
        let bytes: &[u8; 72] = code
            .try_into()
            .map_err(|_| Error::new("Scan a Tickets entry code"))?;
        let id = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
        let issued = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let signature = Signature::from_slice(&bytes[8..])
            .map_err(|_| Error::new("Invalid entry signature"))?;
        if id == 0 || signature.normalize_s().is_some() {
            return Err(Error::new("Invalid entry code"));
        }
        Ok(Self {
            id,
            issued,
            signature,
        })
    }

    /// The holder signs the canonical statement, never the usher's transaction.
    /// Recovery runs only on the scanner. The stateless verifier independently
    /// checks the public key, commitment and signature.
    pub fn evidence(&self, event: u64, scan: &Scan) -> Result<Evidence> {
        if scan.event != event || scan.id != self.id {
            return Err(Error::new("Wrong event"));
        }
        if scan.used != 0 {
            return Err(Error::new("Already used"));
        }
        if !scan.eligible || scan.key.len() != 32 {
            return Err(Error::new("This ticket is not ready for entry"));
        }
        let context = scan
            .context
            .as_slice()
            .try_into()
            .map_err(|_| Error::new("The ticket is not prepared"))?;
        let hash = statement(context, self.issued);
        let mut found = None;
        for n in 0..=RecoveryId::MAX {
            let Some(which) = RecoveryId::from_byte(n) else {
                continue;
            };
            let Ok(key) = VerifyingKey::recover_from_prehash(&hash, &self.signature, which) else {
                continue;
            };
            let key = key.to_encoded_point(true);
            if psibase::sha256(key.as_bytes()).as_slice() == scan.key
                && found.replace(key).is_some()
            {
                return Err(Error::new("Ambiguous entry signature"));
            }
        }
        let key = found.ok_or_else(|| Error::new("This code does not match the current ticket"))?;
        let mut proof = key.as_bytes().to_vec();
        proof.extend_from_slice(&self.signature.to_bytes());
        let mut claim = scan.key.clone();
        claim.extend_from_slice(&hash);
        Ok(Evidence { claim, proof })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};

    #[test]
    fn raw_web_crypto_layout_and_recovery() {
        let key = SigningKey::from_slice(&[1; 32]).unwrap();
        let point = key.verifying_key().to_encoded_point(true);
        let mut scan = Scan {
            event: 7,
            id: 0xff00fe01,
            context: vec![4; 32],
            key: psibase::sha256(point.as_bytes()).to_vec(),
            eligible: true,
            ..Default::default()
        };
        let issued = 1_800_000_059u32;
        let message = [&b"tickets/admit/v1"[..], &[4; 32], &issued.to_le_bytes()].concat();
        assert_eq!(psibase::sha256(&message), statement([4; 32], issued));
        let sig: Signature = key.sign(&message);
        let low = sig.normalize_s().unwrap_or(sig);
        let mut code = scan.id.to_le_bytes().to_vec();
        code.extend_from_slice(&issued.to_le_bytes());
        code.extend_from_slice(&low.to_bytes());
        assert_eq!(code.len(), 72);
        let pass = Presentation::decode(&code).unwrap();
        let evidence = pass.evidence(7, &scan).unwrap();
        assert_eq!(evidence.claim.len(), 64);
        assert_eq!(evidence.proof.len(), 97);
        assert_eq!(&evidence.proof[..33], point.as_bytes());
        assert_eq!(&evidence.claim[..32], &scan.key);
        assert!(pass.evidence(8, &scan).is_err());
        for index in [0, 4, 8, 71] {
            code[index] ^= 1;
            assert!(Presentation::decode(&code)
                .and_then(|p| p.evidence(7, &scan))
                .is_err());
            code[index] ^= 1;
        }
        assert!(Presentation::decode(&code[..71]).is_err());
        scan.context[0] ^= 1;
        assert!(pass.evidence(7, &scan).is_err());
        scan.context[0] ^= 1;
        scan.used = issued + 2;
        assert!(pass.evidence(7, &scan).is_err());
        scan.used = 0;
        scan.key[0] ^= 1;
        assert!(pass.evidence(7, &scan).is_err());
    }
}
