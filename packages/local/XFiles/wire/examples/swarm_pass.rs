//! For tests of the tracker (`x-swarm`) on a scratch node: the public
//! half of a scratch host key, and a swarm pass signed with it, as the
//! host's door (`POST /v1/swarm-pass`) makes one.
//!
//!   swarm_pass public <secret hex>
//!   swarm_pass pass <secret hex> <host> <manifest id, hex of 36 bytes> <account> <expires_ms> <id, hex of 16 bytes> <chain id, hex of 32 bytes>
//!
//! A SCRATCH KEY ONLY: a real host's key is in its node's vault and is
//! never on a command line.
use xfiles_wire as wire;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secret = args.get(1).and_then(|hex| wire::from_hex(hex)).filter(|secret| secret.len() == 32).expect("a secret: 64 hex characters");
    match (args[0].as_str(), args.len()) {
        ("public", 2) => println!("{}", wire::hex(&wire::played::host_public(&secret).expect("a P-256 secret"))),
        ("pass", 8) => {
            let pass = wire::SwarmPass {
                chain: wire::from_hex(&args[7]).expect("a chain id in hex"),
                host: args[2].clone(),
                id: wire::from_hex(&args[6]).expect("an id in hex"),
                manifest: wire::from_hex(&args[3]).expect("a manifest id in hex"),
                account: args[4].clone(),
                charged: args[4].clone(),
                expires_ms: args[5].parse().expect("expires_ms"),
            };
            let signature = wire::played::host_sign(&secret, &wire::swarm_pass_digest(&pass)).expect("a signature");
            println!("{}", wire::swarm_pass_text(&wire::SignedSwarmPass { pass, signature }));
        }
        _ => panic!("usage: swarm_pass public <secret hex> | pass <secret hex> <host> <manifest hex> <account> <expires_ms> <id hex> <chain id hex>"),
    }
}
