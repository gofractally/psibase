//! Writes the file the app's site serves at `/message-schema`: the app's
//! live notes, packed. `./build.sh app` runs it.
use psibase_client_plugin::message::Messages;
use std::io::Write;

fn main() {
    std::io::stdout().write_all(&teams_client_api::TeamsWire::published()).unwrap();
}
