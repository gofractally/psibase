//! `doc/consensus/host-api.json` is the one table both nodes, both SDKs and
//! the import gate (`tools/check-wasm-imports.py`) read. This holds the
//! node's own tables to it: what a service may import and with which
//! signature, what it exports, and what an index service's call pays.

use psinode_native::index_gas::{self, Rule};
use psizam::admission::{HostFunction, HOST_FUNCTIONS, LOCAL_HOST_FUNCTIONS};
use serde_json::Value;

fn table() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../doc/consensus/host-api.json"
    );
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
    table["numbers"][name]["value"]
        .as_u64()
        .unwrap_or_else(|| panic!("no number {name}"))
}

#[test]
fn the_imports_are_the_tables() {
    let table = table();
    let imports = table["imports"].as_array().expect("imports");
    let of = |gate: &str| -> Vec<&Value> { imports.iter().filter(|i| i["gate"] == gate).collect() };
    let agree = |gate: &str, functions: &[HostFunction]| {
        let listed = of(gate);
        let names: Vec<&str> = listed.iter().map(|i| i["name"].as_str().unwrap()).collect();
        let own: Vec<&str> = functions.iter().map(|f| f.name).collect();
        assert_eq!(
            names, own,
            "the imports with gate {gate}, in the table's order"
        );
        for (entry, function) in listed.iter().zip(functions) {
            assert_eq!(entry["module"], function.module, "{}", function.name);
            assert_eq!(
                types(&entry["params"]),
                function.params,
                "{}",
                function.name
            );
            assert_eq!(
                types(&entry["results"]),
                function.results,
                "{}",
                function.name
            );
        }
    };
    // (the node's table of what a chain's service imports holds the one
    // debug-gated function too: admission tells them apart by the chain)
    let chain: Vec<HostFunction> = HOST_FUNCTIONS
        .iter()
        .copied()
        .filter(|f| f.name != psizam::admission::DEBUG_HOST_FUNCTION)
        .collect();
    agree("chain", &chain);
    let debug = of("debug");
    assert_eq!(debug.len(), 1);
    assert_eq!(debug[0]["name"], psizam::admission::DEBUG_HOST_FUNCTION);
    agree("local", LOCAL_HOST_FUNCTIONS);
    assert_eq!(
        imports.len(),
        HOST_FUNCTIONS.len() + LOCAL_HOST_FUNCTIONS.len(),
        "an import with a gate no table of the node has"
    );
}

#[test]
fn the_index_gas_is_the_tables() {
    let table = table();
    assert_eq!(number(&table, "HOST_CALL"), index_gas::HOST_CALL);
    assert_eq!(number(&table, "DATABASE_CALL"), index_gas::DATABASE_CALL);
    assert_eq!(number(&table, "HOST_BYTE"), index_gas::HOST_BYTE);
    assert_eq!(number(&table, "SHA256_BYTE"), index_gas::SHA256_BYTE);
    assert_eq!(number(&table, "SCAN_ROW"), index_gas::SCAN_ROW);
    assert_eq!(number(&table, "REMOVE_ROW"), index_gas::REMOVE_ROW);
    let imports = table["imports"].as_array().expect("imports");
    assert_eq!(
        imports.len(),
        index_gas::RULES.len(),
        "one rule for each import"
    );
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

/// The most bytes of an abort a node keeps. An abort can be an answer
/// (doc/consensus/claims-build.md, 3.5), so every node has to have the same
/// number: the table's.
#[test]
fn the_abort_maximum_is_the_tables() {
    assert_eq!(
        number(&table(), "MAX_ABORT_BYTES"),
        psinode_native::native_functions::MAX_ABORT_BYTES as u64
    );
}

/// The most handles an instance's table holds, the two a service starts
/// with included (doc/consensus/host-api.md, section 2): the table's
/// number, set and not only proposed.
#[test]
fn the_handle_limit_is_the_tables() {
    let table = table();
    assert_eq!(
        number(&table, "MAX_OPEN_HANDLES"),
        u64::from(psibase::WasmConfigRow::MAX_HANDLES)
    );
    assert_eq!(table["numbers"]["MAX_OPEN_HANDLES"]["status"], "set");
}

/// A module with these exports and nothing else, each a function of the
/// given type.
fn module_exporting(exports: &[(&str, &[&str], &[&str])]) -> Vec<u8> {
    let mut wat = String::from("(module (memory 1)");
    for (name, params, results) in exports {
        let params: String = params.iter().map(|t| format!(" (param {t})")).collect();
        let body: String = results.iter().map(|t| format!(" ({t}.const 0)")).collect();
        let results: String = results.iter().map(|t| format!(" (result {t})")).collect();
        wat += &format!(" (func (export \"{name}\"){params}{results}{body})");
    }
    wat += ")";
    wat::parse_str(&wat).expect("wat")
}

#[test]
fn the_exports_are_the_tables() {
    let table = table();
    let exports = table["exports"].as_array().expect("exports");
    let list = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_string())
            .collect()
    };
    let rows: Vec<(String, Vec<String>, Vec<String>, String)> = exports
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap().to_string(),
                list(&e["params"]),
                list(&e["results"]),
                e["required"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let admitted = |exports: &[(&str, &[&str], &[&str])]| {
        psizam::admission::admit(
            &module_exporting(exports),
            &psizam::admission::VmOptions::default(),
        )
        .is_ok()
    };
    fn refs(row: &(String, Vec<String>, Vec<String>, String)) -> (Vec<&str>, Vec<&str>) {
        (
            row.1.iter().map(String::as_str).collect(),
            row.2.iter().map(String::as_str).collect(),
        )
    }
    let always: Vec<&(String, Vec<String>, Vec<String>, String)> =
        rows.iter().filter(|row| row.3 == "always").collect();
    // With every required export, and each other export of the table in turn
    for row in &rows {
        let mut exports: Vec<(&str, Vec<&str>, Vec<&str>)> = Vec::new();
        for needed in always.iter().filter(|needed| needed.0 != row.0) {
            let (params, results) = refs(needed);
            exports.push((&needed.0, params, results));
        }
        let (params, results) = refs(row);
        exports.push((&row.0, params.clone(), results.clone()));
        let as_slices: Vec<(&str, &[&str], &[&str])> = exports
            .iter()
            .map(|(n, p, r)| (*n, p.as_slice(), r.as_slice()))
            .collect();
        assert!(admitted(&as_slices), "{} with the table's type", row.0);
        // The same export with one more parameter is another type
        let mut wrong = params.clone();
        wrong.push("i32");
        let mut refused = as_slices.clone();
        *refused.last_mut().unwrap() = (&row.0, wrong.as_slice(), results.as_slice());
        assert!(!admitted(&refused), "{} with another type", row.0);
    }
    // Without a required export
    for missing in &always {
        let others: Vec<(&str, Vec<&str>, Vec<&str>)> = always
            .iter()
            .filter(|row| row.0 != missing.0)
            .map(|row| {
                let (params, results) = refs(row);
                (row.0.as_str(), params, results)
            })
            .collect();
        let as_slices: Vec<(&str, &[&str], &[&str])> = others
            .iter()
            .map(|(n, p, r)| (*n, p.as_slice(), r.as_slice()))
            .collect();
        assert!(!admitted(&as_slices), "without {}", missing.0);
    }
}
