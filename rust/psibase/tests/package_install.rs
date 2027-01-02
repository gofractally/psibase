use psibase::services::events::{action_structs, Wrapper, SERVICE};
use psibase::{CodeRow, PrettyAction, SchemaMap, ServiceInfo, ToServiceSchema};

/// How a package's install script (`postinstall`, JSON packed by the
/// service's schema) writes a group's members: lists of column NUMBERS.
#[test]
fn group_members_in_an_install_script_are_lists_of_numbers() {
    let mut schemas = SchemaMap::new();
    schemas.insert(SERVICE, std::sync::Arc::new(Wrapper::schema()));
    let pack = |members: &str| {
        let text = format!(
            r#"{{"sender":"example","service":"events","method":"addGroupIndex","data":{{"db":0,"service":"example","event":"moved","name":"any_address","members":{members},"second":0}}}}"#
        );
        let action: PrettyAction = psio::from_ijson(&text).unwrap();
        action.to_action(&schemas)
    };
    let action = pack("[[1,2,5,7],[3,4,6,8]]").unwrap();
    let args = psio::from_pssz::<action_structs::addGroupIndex>(&action.rawData).unwrap();
    assert_eq!(args.members, vec![vec![1u16, 2, 5, 7], vec![3, 4, 6, 8]]);
    assert_eq!(args.name, "any_address");
    assert_eq!(args.second, 0);
    // Hex text is bytes' form, and these are not bytes: refused
    assert!(pack(r#"["01020507","03040608"]"#).is_err());
}

/// A package's manifest names the flag of an index service that
/// cannot fail; the installer hands it to `setcode::setFlags`.
#[test]
fn a_package_names_the_flag() {
    let info = ServiceInfo {
        flags: vec!["indexCannotFail".into()],
        ..Default::default()
    };
    assert_eq!(info.parse_flags(), CodeRow::INDEX_CANNOT_FAIL);
    assert_eq!(CodeRow::INDEX_CANNOT_FAIL, 1 << 4);
}
