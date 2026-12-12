use async_graphql::{EmptyMutation, EmptySubscription, Schema};
use std::env;
use std::fs;
use std::path::PathBuf;
use virtual_server::rpc::Query;

fn main() {
    println!("cargo:rerun-if-changed=../service/src/rpc.rs");
    println!("cargo:rerun-if-changed=../service/src/lib.rs");
    println!("cargo:rerun-if-changed=../service/src/tables.rs");

    let schema = Schema::new(Query { user: None }, EmptyMutation, EmptySubscription);
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let schema_path = PathBuf::from(&manifest_dir)
        .join("..")
        .join("service")
        .join("schema.gql");

    // The file is beside the sources, where every build directory of this
    // tree shares it and where it is an input of the package: it is written
    // only when what it holds would change.
    let sdl = schema.sdl();
    if fs::read_to_string(&schema_path).ok().as_deref() != Some(sdl.as_str()) {
        fs::write(&schema_path, sdl).expect("Failed to write schema.gql");
    }
}
