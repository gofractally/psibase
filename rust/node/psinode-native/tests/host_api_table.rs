//! `doc/consensus/host-api.json` is the one table both nodes, both SDKs and
//! the import gate (`tools/check-wasm-imports.py`) read. This holds the
//! node's own tables to it: what a service may import and with which
//! signature, what it exports, and what an index service's call pays.

use psinode_native::index_gas::{self, Rule};
use psizam::admission::{HostFunction, HOST_FUNCTIONS, LOCAL_HOST_FUNCTIONS};
use serde_json::Value;

fn table() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../doc/consensus/host-api.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect(path)).expect("JSON")
}

fn types(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .expect("a list of types")
        .iter()
        .map(|t| match t.as_str() {
            Some("i32") => 0x7f,
            Some("i64") => 0x7e,
            other => panic!("not a type of a host function: {other:?}"),
        })
        .collect()
}

fn number(table: &Value, name: &str) -> u64 {
    table["numbers"][name]["value"].as_u64().unwrap_or_else(|| panic!("no number {name}"))
}

#[test]
#[ignore = "the table is the definition the node is being moved to (doc/consensus/host-api.md)"]
fn the_imports_are_the_tables() {
    let table = table();
    let imports = table["imports"].as_array().expect("imports");
    let of = |gate: &str| -> Vec<&Value> { imports.iter().filter(|i| i["gate"] == gate).collect() };
    let agree = |gate: &str, functions: &[HostFunction]| {
        let listed = of(gate);
        let names: Vec<&str> = listed.iter().map(|i| i["name"].as_str().unwrap()).collect();
        let own: Vec<&str> = functions.iter().map(|f| f.name).collect();
        assert_eq!(names, own, "the imports with gate {gate}, in the table's order");
        for (entry, function) in listed.iter().zip(functions) {
            assert_eq!(entry["module"], function.module, "{}", function.name);
            assert_eq!(types(&entry["params"]), function.params, "{}", function.name);
            assert_eq!(types(&entry["results"]), function.results, "{}", function.name);
        }
    };
    agree("chain", HOST_FUNCTIONS);
    agree("local", LOCAL_HOST_FUNCTIONS);
    assert_eq!(
        imports.len(),
        HOST_FUNCTIONS.len() + LOCAL_HOST_FUNCTIONS.len(),
        "an import with a gate no table of the node has"
    );
}

#[test]
#[ignore = "the table is the definition the node is being moved to (doc/consensus/host-api.md)"]
fn the_index_gas_is_the_tables() {
    let table = table();
    assert_eq!(number(&table, "HOST_CALL"), index_gas::HOST_CALL);
    assert_eq!(number(&table, "DATABASE_CALL"), index_gas::DATABASE_CALL);
    assert_eq!(number(&table, "HOST_BYTE"), index_gas::HOST_BYTE);
    assert_eq!(number(&table, "SHA256_BYTE"), index_gas::SHA256_BYTE);
    let imports = table["imports"].as_array().expect("imports");
    assert_eq!(imports.len(), index_gas::RULES.len(), "one rule for each import");
    for import in imports {
        let name = import["name"].as_str().unwrap();
        let want = match import["indexGas"].as_str().unwrap() {
            "refused" => Rule::Refused,
            "free" => Rule::Charged(0),
            amount => Rule::Charged(number(&table, amount)),
        };
        assert_eq!(index_gas::rule(name), want, "{name}");
    }
}
