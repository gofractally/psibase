//! The key an account answers a LIVE ASK under (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6C): a child
//! of its published first-contact extended key at a path of FOUR steps, where every app's first-contact child is
//! at three. So it is no app's key and no ancestor of one, and anybody computes its public half from the
//! `Account` row alone. DESIGN ONLY so far: this pins the derivation's vector and nothing uses it yet.
use psibase_app_keys::{ckd_pub, Xpub};

/// "ask", then three zeros.
pub const ASK_PATH: [u32; 4] = [0x0061_736b, 0, 0, 0];

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_ask_key_of_the_vector_account() {
    // alice's first-contact key on the chain 08..08 (vectors/app-keys.json).
    let first = unhex("03ef766a964d4744e1311fc4230eeb3cd36f4634b5a2ad36a3e830239fbbb619b55a3eb9ea4645ff56fe738b84aeadea0a83471b33a88dba4b8156a73e3eeac139");
    let mut node = Xpub::decode(&first).unwrap();
    for index in ASK_PATH {
        node = ckd_pub(&node, index).unwrap();
    }
    let hex: String = node.encode()[..33]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        hex,
        "020688bbfa11c2aab3a7e19af1af013e6509c9eb187d4749b4f15b3d618e9f6726"
    );
}
