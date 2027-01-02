use futures::executor::block_on;
use psibase::{
    DirectoryRegistry, EventType, MethodNumber, PackageRegistry, SchemaMap, ServiceSchema,
    TableInfo, ToServiceSchema,
};
use psio::pssz::dynamic::{self, Compare};
use psio::pssz::schema_ir::AnyType;
use std::collections::HashSet;
use std::path::PathBuf;

/// Panics unless the two schemas describe the same contract: the same
/// actions, events and (where `rhs` has them) tables, each with equivalent
/// types — the same bytes and the same text forms: member and parameter
/// names, variant alternative labels, custom ids, argument list forms
/// (`Compare::Contract`). The two may come from different languages: a
/// declaration and its twin are one contract.
fn assert_schemas_equivalent(lhs: &ServiceSchema, rhs: &ServiceSchema) {
    let same = |what: String, lty: &AnyType, rty: &AnyType| {
        let result = dynamic::equivalent(&lhs.types, lty, &rhs.types, rty, Compare::Contract);
        if !result.ok {
            panic!(
                "{} does not match: {} ({})",
                what, result.reason, result.path
            );
        }
    };
    for (name, lty) in &lhs.actions {
        let Some((_, rty)) = rhs.action_by_name(name) else {
            panic!("Missing action {}", name);
        };
        same(
            format!("Parameter types for action {}", name),
            &lty.params,
            &rty.params,
        );
        match (&lty.result, &rty.result) {
            (Some(lres), Some(rres)) => same(format!("Return type for {}", name), lres, rres),
            (None, None) => (),
            (Some(..), None) => panic!("Missing return type for {}", name),
            (None, Some(..)) => panic!("Extra return type for {}", name),
        }
    }
    for name in rhs.actions.keys() {
        if lhs.action_by_name(name).is_none() {
            panic!("Extra action {}", name);
        }
    }
    type EventOf = fn(&ServiceSchema, MethodNumber) -> Option<(&String, &EventType)>;
    for (levents, revents, event) in [
        (
            &lhs.history,
            &rhs.history,
            ServiceSchema::history_event as EventOf,
        ),
        (&lhs.merkle, &rhs.merkle, ServiceSchema::merkle_event),
    ] {
        for (name, lty) in levents {
            let Some((_, rty)) = event(rhs, MethodNumber::from(name.as_str())) else {
                panic!("Missing event {}", name)
            };
            same(format!("Type for event {}", name), &lty.r#type, &rty.r#type);
            if lty.access != rty.access {
                panic!("Access for event {} does not match", name);
            }
        }
        for name in revents.keys() {
            if event(lhs, MethodNumber::from(name.as_str())).is_none() {
                panic!("Extra event {}", name);
            }
        }
    }
    // Allow tables to be missing
    if let Some(rdb) = &rhs.database {
        for (db, rtables) in rdb {
            let empty_tables = Vec::new();
            let ltables = lhs
                .database
                .as_ref()
                .and_then(|tables| tables.get(db))
                .unwrap_or(&empty_tables);
            // Compare tables by their declared numeric `table` index
            let l_by_idx: std::collections::HashMap<u16, &TableInfo> =
                ltables.iter().map(|t| (t.table, t)).collect();

            for rtab in rtables {
                let Some(ltab) = l_by_idx.get(&rtab.table) else {
                    let table_name = rtab.name.as_ref().map_or("<unnamed>", |n| n.as_str());
                    panic!("Extra table {}::{} (index {})", db, table_name, rtab.table);
                };

                let table_name = ltab
                    .name
                    .as_ref()
                    .or(rtab.name.as_ref())
                    .map_or("<unnamed>", |n| n.as_str());
                same(
                    format!("Type for table {}::{}", db, table_name),
                    &ltab.r#type,
                    &rtab.r#type,
                );
                if ltab.indexes.len() < rtab.indexes.len() {
                    panic!("Too many indexes for table {}::{}", db, table_name);
                }
                for (lindex, rindex) in std::iter::zip(&ltab.indexes, &rtab.indexes) {
                    if lindex.len() != rindex.len() {
                        panic!("Index does not match in {}::{}", db, table_name);
                    }
                    for (lfield, rfield) in std::iter::zip(lindex, rindex) {
                        let tymatch = match (&lfield.r#type, &rfield.r#type) {
                            (Some(lty), Some(rty)) => {
                                dynamic::equivalent(
                                    &lhs.types,
                                    lty,
                                    &rhs.types,
                                    rty,
                                    Compare::Contract,
                                )
                                .ok
                            }
                            (None, None) => true,
                            _ => false,
                        };
                        if !tymatch
                            || lfield.path != rfield.path
                            || lfield.transform != rfield.transform
                        {
                            panic!("Index does not match in {}::{}", db, table_name);
                        }
                    }
                }
            }
        }
    }
}

fn assert_schema_matches_package<Wrapper: ToServiceSchema>() {
    let my_schema = Wrapper::schema();
    let registry = DirectoryRegistry::new(
        PathBuf::from(std::env::var("PSIBASE_DATADIR").unwrap()).join("packages"),
    );
    let index = registry.index().unwrap();
    let mut accounts = HashSet::new();
    accounts.insert(my_schema.service);
    let mut schemas = SchemaMap::new();
    let mut names = Vec::new();
    for info in &index {
        if info.accounts.contains(&my_schema.service) {
            names.push(info.name.as_str());
            let package = block_on(registry.get_by_info(info)).unwrap();
            package.get_schemas(&mut accounts, &mut schemas).unwrap();
        }
    }
    assert!(
        !names.is_empty(),
        "Cannot find package containing {}",
        my_schema.service
    );
    let real_schema = schemas.get(&my_schema.service).unwrap_or_else(|| {
        panic!(
            "no schema for service {} after loading {};",
            my_schema.service,
            names.join(", "),
        )
    });
    assert_schemas_equivalent(real_schema, &my_schema);
}

macro_rules! verify_schema {
    ($($service:ident)*) => {$(
        #[test]
        fn $service() {
            assert_schema_matches_package::<psibase::services::$service::Wrapper>();
        }
    )*};
}

verify_schema! {
    accounts appstore auth_any auth_delegate auth_dyn auth_none auth_sig brotli_svc common_api
    cpu_limit db dyn_ld events http_server ipfs merkle nft packages producers r_events registry
    setcode sites staged_tx tokens transact verify_bls verify_br1 verify_k1 verify_r1 x_admin
    x_db x_http x_keys x_packages x_sites
}
