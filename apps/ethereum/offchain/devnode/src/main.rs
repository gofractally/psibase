//! TEST TOOL. `eth-devnode`: a development Ethereum node in memory, for the
//! tests and the walk of the Ethereum app's wallet, and the two commands
//! that give an address ETH and coins on it. NEVER USE IT WITH ANYTHING OF
//! VALUE: see the library's first page.
use eth_devnode::{give, http, node};
use ethbridge_fixtures::chain::Key;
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

  eth-devnode give-eth --port <port> --key-file <file> <address> <wei>
      Sends <wei> of the funded account's ETH to <address>.

  eth-devnode give-coins --port <port> --key-file <file> <coin> <address> <units>
      Sends <units> (the coin's smallest unit) of the funded account's
      coins of the contract <coin> to <address>.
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

/// The key in a file its caller wrote: 32 bytes in hex. Nothing of it is
/// ever said, not in a refusal either.
fn key(args: &mut Vec<String>) -> Result<Key, String> {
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
            let key = key(&mut args)?;
            let port = port(&mut args)?.unwrap_or(0);
            let chain_id = match option(&mut args, "--chain-id")? {
                None => node::CHAIN_ID,
                Some(id) => id.parse().map_err(|_| format!("{id} is not a chain id"))?,
            };
            if !args.is_empty() {
                return Err(format!("what is {}?\n\n{USAGE}", args[0]));
            }
            let node = node::Node::new(chain_id, &key, http::now());
            let listener = http::listen(port)
                .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            let hex = |a: Address| format!("0x{}", hex::encode(a.as_slice()));
            println!(
                "{}",
                json!({
                    "devnode": "TEST TOOL: never use it with anything of value",
                    "port": port,
                    "chainId": chain_id,
                    "funded": hex(node.funded),
                    "coins": { "TestCoin": hex(node.test_coin), "TetherLike": hex(node.tether_like) },
                })
            );
            std::io::stdout().flush().map_err(|e| e.to_string())?;
            http::serve(listener, Arc::new(Mutex::new(node)));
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
