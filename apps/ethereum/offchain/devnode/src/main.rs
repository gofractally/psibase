//! TEST TOOL. `eth-devnode`: a development Ethereum node in memory, for the
//! tests and the walk of the Ethereum app's wallet, and the two commands
//! that give an address ETH and coins on it; with `--evidence`, the node of
//! the bridge's test evidence's own chain. NEVER USE IT WITH ANYTHING OF
//! VALUE: see the library's first page.
use eth_devnode::{beacon, give, http, node};
use ethbridge_fixtures::{chain::Key, vault};
use revm::primitives::{Address, U256};
use serde_json::json;
use std::{
    io::Write,
    sync::{Arc, Mutex},
};

const USAGE: &str = "\
eth-devnode: a TEST TOOL, a development Ethereum node in memory. Never use
it with anything of value.

  eth-devnode serve --key-file <file> [--port <port>] [--chain-id <id>]
      Serves Ethereum's JSON-RPC over plain HTTP on 127.0.0.1:<port> (0,
      the default: a free port). The account of the key in <file> (32
      bytes in hex, a TEST key its caller made) holds 1,000,000 ETH and
      the whole supply of the two test coins. Says one line of JSON when
      it listens: the port, the chain id (default 1337), the funded
      address and each coin's address.

  eth-devnode serve ... --beacon <network.json>
      With either form of serve: A TEST BEACON CHAIN around the node's
      blocks is answered on a light client's two routes (GET
      /eth/v1/beacon/light_client/finality_update and .../updates), on the
      clock of the relay's network in <network.json> (genesis_root,
      genesis_time, forks). ONE KNOWN TEST KEY signs as the whole sync
      committee (the relay's test committee): it proves nothing of any
      network. A block is final there 24 to 36 seconds after its date.
      The line said then has \"beacon\": true.

  eth-devnode serve ... --clock <file>
      With either form of serve, FOR A TEST THAT MOVES THE TIME ITSELF:
      the node's time is the seconds since 1970 that <file> says (digits),
      read anew at every request, and not the machine's. A block is dated
      by it, and the test beacon chain's slot is counted from it.

  eth-devnode serve --evidence [--port <port>]
      EVIDENCE MODE, still a TEST TOOL: the chain served is the Ethereum
      bridge's test evidence's own (chain 1337), as its generator runs it:
      the vault, the two coins registered with it, the deposits and the
      three executed batches, one payment of which the vault keeps. No key
      file: the funded account is the evidence's own deployer, with what
      its run left it. The line it says also names the vault and the
      receiver that refuses ETH, and says \"evidence\": true.

  eth-devnode give-eth --port <port> --key-file <file> <address> <wei>
      Sends <wei> of the funded account's ETH to <address>.

  eth-devnode give-coins --port <port> --key-file <file> <coin> <address> <units>
      Sends <units> (the coin's smallest unit) of the funded account's
      coins of the contract <coin> to <address>.

  For a node in evidence mode, give-eth and give-coins take --evidence in
  place of --key-file <file>.
";

fn main() {
    if let Err(why) = run(std::env::args().skip(1).collect()) {
        eprintln!("eth-devnode: {why}");
        std::process::exit(1);
    }
}

/// Takes `--name value` out of the arguments.
fn option(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    if at + 1 >= args.len() {
        return Err(format!("{name} is followed by its value"));
    }
    args.remove(at);
    Ok(Some(args.remove(at)))
}

/// Takes the bare `--name` out of the arguments: whether it was there.
fn flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|arg| arg != name);
    args.len() != before
}

/// EVIDENCE MODE names its own funded account: a key file beside it is a
/// mistake, said before anything is done.
fn no_key_file(args: &[String]) -> Result<(), String> {
    match args.iter().any(|arg| arg == "--key-file") {
        true => Err("--evidence takes no --key-file: the funded account is the test evidence's own deployer".to_string()),
        false => Ok(()),
    }
}

/// The key in a file its caller wrote: 32 bytes in hex. Nothing of it is
/// ever said, not in a refusal either. With `--evidence`: the key of the
/// test evidence's deployer, which the generator's library makes.
fn key(args: &mut Vec<String>) -> Result<Key, String> {
    if flag(args, "--evidence") {
        no_key_file(args)?;
        return Ok(node::evidence_key());
    }
    let file = option(args, "--key-file")?.ok_or("--key-file <file> is needed")?;
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
    let digits = text.trim().trim_start_matches("0x");
    if digits.len() != 64 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{file} does not hold a key: 32 bytes in hex"));
    }
    Ok(Key::new(digits))
}

fn port(args: &mut Vec<String>) -> Result<Option<u16>, String> {
    option(args, "--port")?
        .map(|port| port.parse().map_err(|_| format!("{port} is not a port")))
        .transpose()
}

fn address(text: &str) -> Result<Address, String> {
    match hex::decode(text.trim_start_matches("0x")) {
        Ok(bytes) if bytes.len() == 20 => Ok(Address::from_slice(&bytes)),
        _ => Err(format!("{text} is not an address: 20 bytes in hex")),
    }
}

fn amount(text: &str) -> Result<U256, String> {
    U256::from_str_radix(text, 10).map_err(|_| format!("{text} is not an amount: digits only"))
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    if args.is_empty() {
        return Err(format!("which command?\n\n{USAGE}"));
    }
    match args.remove(0).as_str() {
        "serve" => {
            let evidence = flag(&mut args, "--evidence");
            let key = match evidence {
                true => no_key_file(&args).map(|()| None)?,
                false => Some(key(&mut args)?),
            };
            let port = port(&mut args)?.unwrap_or(0);
            let chain_id = match option(&mut args, "--chain-id")? {
                None if evidence => vault::CHAIN_ID,
                None => node::CHAIN_ID,
                Some(id) => id.parse().map_err(|_| format!("{id} is not a chain id"))?,
            };
            // (The evidence's chain is the one its proofs are of: it has
            // the id it was run with, and no other.)
            if evidence && chain_id != vault::CHAIN_ID {
                return Err(format!(
                    "the test evidence's chain is {}: --evidence cannot be chain {chain_id}",
                    vault::CHAIN_ID
                ));
            }
            let beacon = match option(&mut args, "--beacon")? {
                None => None,
                Some(file) => {
                    let text =
                        std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
                    let network = serde_json::from_str(&text)
                        .map_err(|e| format!("{file} is not a relay's network: {e}"))?;
                    Some(beacon::Beacon::new(network).map_err(|why| format!("{file}: {why}"))?)
                }
            };
            let clock = match option(&mut args, "--clock")? {
                None => http::Clock::default(),
                Some(file) => http::Clock::of_file(&file)?,
            };
            if !args.is_empty() {
                return Err(format!("what is {}?\n\n{USAGE}", args[0]));
            }
            let mut node = match &key {
                Some(key) => node::Node::new(chain_id, key, clock.now()),
                None => node::Node::of_evidence(),
            };
            node.beacon = beacon;
            let listener = http::listen(port)
                .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            let hex = |a: Address| format!("0x{}", hex::encode(a.as_slice()));
            let mut said = json!({
                "devnode": "TEST TOOL: never use it with anything of value",
                "port": port,
                "chainId": chain_id,
                "funded": hex(node.funded),
                "coins": { "TestCoin": hex(node.test_coin), "TetherLike": hex(node.tether_like) },
            });
            if let Some(evidence) = &node.evidence {
                said["evidence"] = json!(true);
                said["vault"] = json!(hex(evidence.vault));
                said["refuser"] = json!(hex(evidence.refuser));
            }
            if node.beacon.is_some() {
                said["beacon"] = json!(true);
            }
            println!("{said}");
            std::io::stdout().flush().map_err(|e| e.to_string())?;
            http::serve(listener, Arc::new(Mutex::new(node)), clock);
            Ok(())
        }
        command @ ("give-eth" | "give-coins") => {
            let key = key(&mut args)?;
            let port = port(&mut args)?.ok_or("--port <port> is needed: the node's")?;
            let given = match (command, &args[..]) {
                ("give-eth", [to, wei]) => give::eth(port, &key, address(to)?, amount(wei)?)?,
                ("give-coins", [coin, to, units]) => {
                    give::coins(port, &key, address(coin)?, address(to)?, amount(units)?)?
                }
                _ => return Err(format!("{command} was not given what it needs\n\n{USAGE}")),
            };
            println!("{}", json!({ "hash": given.hash, "block": given.block }));
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(format!("{other} is not a command\n\n{USAGE}")),
    }
}
