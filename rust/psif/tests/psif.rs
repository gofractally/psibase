use psibase::{
    AccountNumber, Psif, QuerySchema, ServiceInterface, ServiceSchema, TableInfo, TablesSchema,
    UiEventsSchema,
};
use psif::{command, run, Command, Output, Part};
use psio::graphql::{Field, FieldType, GqlSchema, ObjectType};
use psio::pssz::schema_ir::SchemaBuilder;

fn service(ui_events: bool) -> ServiceInterface {
    let service = AccountNumber::from_exact("example").unwrap();
    ServiceInterface {
        name: "example".to_string(),
        schema: ServiceSchema {
            service,
            types: SchemaBuilder::new().finish(),
            actions: Default::default(),
            history: Default::default(),
            merkle: Default::default(),
            database: Some(Default::default()),
        },
        ui_events: ui_events.then(|| UiEventsSchema {
            service,
            types: SchemaBuilder::new().finish(),
            events: Vec::new(),
        }),
    }
}

fn tables() -> TablesSchema {
    let mut builder = SchemaBuilder::new();
    let row = builder.insert::<u32>().unwrap();
    let table = TableInfo {
        name: Some("RowTable".to_string()),
        table: 0,
        r#type: row,
        indexes: Vec::new(),
    };
    TablesSchema {
        types: builder.finish(),
        database: [("service".to_string(), vec![table])].into(),
    }
}

fn queries() -> QuerySchema {
    let mut builder = SchemaBuilder::new();
    let text = builder.insert::<String>().unwrap();
    let hello = Field {
        name: "hello".to_string(),
        ty: FieldType::Leaf {
            name: "String".to_string(),
            wire: text.clone(),
        },
        args: Vec::new(),
        signature: 7,
        description: None,
        deprecation: None,
    };
    let schema = GqlSchema {
        ir: builder.finish(),
        objects: vec![ObjectType {
            name: "Query".to_string(),
            slots: vec![None, Some(hello)],
            description: None,
        }],
        unions: Vec::new(),
        query: 0,
        mutation: None,
        string: text,
        scalars: Vec::new(),
    };
    QuerySchema::from_pssz(&schema.to_bytes().unwrap()).unwrap()
}

struct Sections {
    service: Vec<u8>,
    table: Vec<u8>,
    query: Vec<u8>,
}

fn sections() -> Sections {
    Sections {
        service: Psif::Service(service(true)).to_section(),
        table: Psif::Table(tables()).to_section(),
        query: queries().to_section(),
    }
}

fn custom(name: &str, contents: &[u8]) -> Vec<u8> {
    let body = [&[name.len() as u8][..], name.as_bytes(), contents].concat();
    assert!(body.len() < 0x4000);
    let size = [(body.len() & 0x7f) as u8 | 0x80, (body.len() >> 7) as u8];
    [&[0u8][..], &size, &body].concat()
}

fn module(sections: &[Vec<u8>]) -> Vec<u8> {
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    module.extend([1, 1, 0]);
    for section in sections {
        module.extend(section);
    }
    module
}

fn whole_module() -> Vec<u8> {
    let parts = sections();
    module(&[
        custom("name", b"names"),
        custom("service.psif", &parts.service),
        custom("table.psif", &parts.table),
        custom("query.pqls", &parts.query),
    ])
}

fn extract(module: &[u8], part: Part, out: &str) -> Result<Vec<u8>, String> {
    let command = Command::Extract {
        module: "m.wasm".to_string(),
        part,
        out: out.to_string(),
    };
    match run(&command, module)? {
        Output::File { name, bytes } => {
            assert_eq!(name, out);
            Ok(bytes)
        }
        other => panic!("{other:?} where a file was asked for"),
    }
}

type Files = Vec<(&'static str, Vec<u8>)>;

fn extract_all_and_absent(module: &[u8]) -> Result<(Files, Vec<&'static str>), String> {
    let command = Command::ExtractAll {
        module: "m.wasm".to_string(),
        directory: "parts/".to_string(),
    };
    match run(&command, module)? {
        Output::Directory {
            directory,
            files,
            absent,
        } => {
            assert_eq!(directory, "parts/");
            Ok((files, absent))
        }
        other => panic!("{other:?} where a directory was asked for"),
    }
}

fn extract_all(module: &[u8]) -> Result<Files, String> {
    extract_all_and_absent(module).map(|(files, _)| files)
}

fn show(name: &str, file: &[u8]) -> Result<String, String> {
    let command = Command::Show {
        file: name.to_string(),
    };
    match run(&command, file)? {
        Output::Text(text) => Ok(text),
        other => panic!("{other:?} where text was asked for"),
    }
}

fn to_graphql(file: &[u8]) -> Result<Vec<u8>, String> {
    let command = Command::ToGraphql {
        file: "x.pqls".to_string(),
        out: "x.graphql".to_string(),
    };
    match run(&command, file)? {
        Output::File { name, bytes } => {
            assert_eq!(name, "x.graphql");
            Ok(bytes)
        }
        other => panic!("{other:?} where a file was asked for"),
    }
}

#[test]
fn extract_gives_the_contents_of_the_parts_section() {
    let parts = sections();
    let module = whole_module();
    assert_eq!(
        extract(&module, Part::Service, "out.psif").unwrap(),
        parts.service
    );
    assert_eq!(
        extract(&module, Part::Table, "out.psif").unwrap(),
        parts.table
    );
    assert_eq!(
        extract(&module, Part::Query, "out.pqls").unwrap(),
        parts.query
    );
}

#[test]
fn a_directory_takes_every_part_the_module_has() {
    let parts = sections();
    assert_eq!(
        extract_all(&whole_module()).unwrap(),
        [
            ("service.psif", parts.service.clone()),
            ("table.psif", parts.table),
            ("query.pqls", parts.query.clone()),
        ]
    );
    let two = module(&[
        custom("query.pqls", &parts.query),
        custom("service.psif", &parts.service),
    ]);
    assert_eq!(
        extract_all(&two).unwrap(),
        [
            ("service.psif", parts.service.clone()),
            ("query.pqls", parts.query)
        ]
    );

    let absent = |module: &[u8]| extract_all_and_absent(module).unwrap().1;
    assert_eq!(absent(&whole_module()), [""; 0]);
    assert_eq!(absent(&two), ["table.psif"]);
    assert_eq!(
        absent(&module(&[custom("service.psif", &parts.service)])),
        ["table.psif", "query.pqls"]
    );
}

struct Scratch(std::path::PathBuf);

impl Scratch {
    const FILES: [&'static str; 6] = [
        "whole.wasm",
        "service-alone.wasm",
        "parts/service.psif",
        "parts/table.psif",
        "parts/query.pqls",
        "parts/of-another-tool",
    ];

    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("psif-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        Scratch(dir)
    }

    fn file(&self, name: &str) -> String {
        assert!(Self::FILES.contains(&name));
        self.0.join(name).to_str().unwrap().to_string()
    }

    fn parts(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join("parts"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        for name in Self::FILES {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        let _ = std::fs::remove_dir(self.0.join("parts"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[test]
fn a_directory_is_left_with_the_parts_of_the_module_last_taken_alone() {
    let scratch = Scratch::new();
    let parts = sections();
    let alone = Psif::Service(service(false)).to_section();
    std::fs::write(scratch.file("whole.wasm"), whole_module()).unwrap();
    std::fs::write(
        scratch.file("service-alone.wasm"),
        module(&[custom("service.psif", &alone)]),
    )
    .unwrap();
    let directory = format!("{}/", scratch.0.join("parts").to_str().unwrap());
    let extract = |module: &str| {
        let ended = std::process::Command::new(env!("CARGO_BIN_EXE_psif"))
            .args(["extract", &scratch.file(module), "-o", &directory])
            .output()
            .unwrap();
        assert!(ended.status.success(), "{ended:?}");
    };

    extract("whole.wasm");
    assert_eq!(
        scratch.parts(),
        ["query.pqls", "service.psif", "table.psif"]
    );
    assert_eq!(
        std::fs::read(scratch.file("parts/service.psif")).unwrap(),
        parts.service
    );
    std::fs::write(scratch.file("parts/of-another-tool"), b"kept").unwrap();

    extract("service-alone.wasm");
    assert_eq!(scratch.parts(), ["of-another-tool", "service.psif"]);
    assert_eq!(
        std::fs::read(scratch.file("parts/service.psif")).unwrap(),
        alone
    );

    extract("whole.wasm");
    assert_eq!(
        scratch.parts(),
        [
            "of-another-tool",
            "query.pqls",
            "service.psif",
            "table.psif"
        ]
    );
}

#[test]
fn the_json_of_a_part_and_show_agree() {
    let parts = sections();
    let module = whole_module();

    let service = extract(&module, Part::Service, "out.json").unwrap();
    let table = extract(&module, Part::Table, "out.json").unwrap();
    let query = extract(&module, Part::Query, "out.json").unwrap();
    assert_eq!(
        show("x.psif", &parts.service).unwrap().into_bytes(),
        service
    );
    assert_eq!(show("x.psif", &parts.table).unwrap().into_bytes(), table);
    assert_eq!(show("x.pqls", &parts.query).unwrap().into_bytes(), query);

    let text = |json: &[u8]| String::from_utf8(json.to_vec()).unwrap();
    assert_eq!(
        text(&service),
        format!("{}\n", self::service(true).to_json())
    );
    assert!(text(&service).starts_with("{\"schema\":{\"service\":\"example\","));
    assert!(text(&service).contains("},\"uiEvents\":{\"service\":\"example\","));
    assert_eq!(text(&table), format!("{}\n", tables().to_json()));
    assert!(text(&table).starts_with("{\"types\":{"));
    assert!(text(&table).contains("\"database\":{\"service\":[{\"name\":\"RowTable\","));
    assert_eq!(text(&query), "\"type Query {\\n  hello: String!\\n}\\n\"\n");

    assert_eq!(
        show("m.wasm", &module).unwrap(),
        format!(
            "{{\"service\":{},\"table\":{},\"query\":{}}}\n",
            text(&service).trim_end(),
            text(&table).trim_end(),
            text(&query).trim_end()
        )
    );
}

#[test]
fn a_part_the_module_does_not_have_is_absent() {
    let parts = sections();
    let bare = Psif::Service(service(false)).to_section();
    let only_service = module(&[custom("service.psif", &bare)]);
    assert_eq!(
        show("m.wasm", &only_service).unwrap(),
        format!("{{\"service\":{}}}\n", service(false).to_json())
    );
    assert!(!service(false).to_json().contains("uiEvents"));
    assert_eq!(
        extract(&only_service, Part::Table, "out.psif").unwrap_err(),
        "m.wasm carries no tables: it has no custom section named table.psif"
    );
    assert_eq!(
        extract(&only_service, Part::Query, "out.graphql").unwrap_err(),
        "m.wasm carries no query schema: it has no custom section named query.pqls"
    );

    let none = module(&[
        custom("name", b"names"),
        custom("service.psif2", &parts.service),
        custom("table.psif", &parts.table),
    ]);
    for said in [
        extract(&none, Part::Service, "out.psif").unwrap_err(),
        extract(&none, Part::Service, "out.json").unwrap_err(),
        extract_all(&none).unwrap_err(),
        show("m.wasm", &none).unwrap_err(),
    ] {
        assert_eq!(
            said,
            "m.wasm carries no interface: it has no custom section named service.psif"
        );
    }
}

#[test]
fn a_query_schema_is_written_as_graphql_text() {
    let parts = sections();
    let text = b"type Query {\n  hello: String!\n}\n";
    assert_eq!(
        extract(&whole_module(), Part::Query, "out.graphql").unwrap(),
        text
    );
    assert_eq!(to_graphql(&parts.query).unwrap(), text);
    assert_eq!(psio::graphql::to_sdl(queries().schema()).as_bytes(), text);
    assert!(to_graphql(&parts.service)
        .unwrap_err()
        .starts_with("x.pqls does not hold what its name says: "));
    assert_eq!(
        to_graphql(b"a compiled query, not a schema").unwrap_err(),
        "x.pqls is not one frame: the section does not begin with the frame's magic"
    );
}

#[test]
fn a_file_is_shown_as_the_part_it_holds() {
    let parts = sections();
    assert!(show("x.psif", &parts.service)
        .unwrap()
        .starts_with("{\"schema\":"));
    assert!(show("x.psif", &parts.table)
        .unwrap()
        .starts_with("{\"types\":"));
    assert!(show("x.psif", &parts.query)
        .unwrap_err()
        .starts_with("x.psif does not hold what its name says: "));
    assert!(show("x.pqls", &parts.table)
        .unwrap_err()
        .starts_with("x.pqls does not hold what its name says: "));
    assert!(show("x.psif", b"neither a module nor a frame")
        .unwrap_err()
        .starts_with("x.psif is not one frame: "));
}

#[test]
fn a_damaged_section_is_refused_with_its_refusal() {
    let parts = sections();
    let with = |name: &str, contents: &[u8]| {
        let mut sections = vec![
            ("service.psif", &parts.service[..]),
            ("table.psif", &parts.table[..]),
            ("query.pqls", &parts.query[..]),
        ];
        sections.iter_mut().find(|part| part.0 == name).unwrap().1 = contents;
        let sections: Vec<_> = sections
            .iter()
            .map(|(name, contents)| custom(name, contents))
            .collect();
        module(&sections)
    };
    let section = &parts.service;
    let twice = [section.clone(), section.clone()].concat();
    let mut other_magic = section.clone();
    other_magic[0] ^= 0xff;
    let something_else = psio::wasm_section::framed(b"bytes of something else");
    for (contents, refusal) in [
        (&twice[..], "is not one frame: a second frame follows"),
        (&section[..section.len() - 1], "it is cut short"),
        (
            &[section.clone(), vec![0]].concat()[..],
            "there are bytes after the frame",
        ),
        (&other_magic[..], "does not begin with the frame's magic"),
        (&b""[..], "too short to be a frame"),
        (&something_else[..], "does not hold what its name says: "),
        (
            &parts.table[..],
            "does not hold what its name says: it holds a service's tables",
        ),
    ] {
        let damaged = with("service.psif", contents);
        for said in [
            extract(&damaged, Part::Service, "out.psif").unwrap_err(),
            extract(&damaged, Part::Service, "out.json").unwrap_err(),
            extract_all(&damaged).unwrap_err(),
            show("m.wasm", &damaged).unwrap_err(),
        ] {
            assert!(
                said.starts_with("m.wasm: the custom section service.psif "),
                "{said}"
            );
            assert!(said.contains(refusal), "{said}");
        }
        assert_eq!(
            extract(&damaged, Part::Table, "out.psif").unwrap(),
            parts.table
        );
    }

    let other_table = with("table.psif", &something_else);
    assert!(extract(&other_table, Part::Table, "out.json")
        .unwrap_err()
        .starts_with("m.wasm: the custom section table.psif does not hold what its name says: "));
    let other_query = with("query.pqls", &parts.service);
    for said in [
        extract(&other_query, Part::Query, "out.pqls").unwrap_err(),
        extract(&other_query, Part::Query, "out.graphql").unwrap_err(),
        show("m.wasm", &other_query).unwrap_err(),
    ] {
        assert!(
            said.starts_with(
                "m.wasm: the custom section query.pqls does not hold what its name says: "
            ),
            "{said}"
        );
    }

    let two = module(&[
        custom("service.psif", section),
        custom("service.psif", section),
    ]);
    assert_eq!(
        show("m.wasm", &two).unwrap_err(),
        "m.wasm: the module has more than one custom section named service.psif"
    );
    assert!(extract(&whole_module()[..40], Part::Service, "out.psif")
        .unwrap_err()
        .starts_with("m.wasm: the section at byte "));
}

#[test]
fn the_arguments_name_one_command() {
    let args = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    let extract = |part, out: &str| {
        Ok(Command::Extract {
            module: "m.wasm".to_string(),
            part,
            out: out.to_string(),
        })
    };
    for (given, part, out) in [
        (
            &["extract", "m.wasm", "-o", "x.psif"][..],
            Part::Service,
            "x.psif",
        ),
        (
            &["extract", "-o", "x.psif", "m.wasm"][..],
            Part::Service,
            "x.psif",
        ),
        (
            &["extract", "m.wasm", "-o", "x.json"][..],
            Part::Service,
            "x.json",
        ),
        (
            &["extract", "m.wasm", "--table", "-o", "x.psif"][..],
            Part::Table,
            "x.psif",
        ),
        (
            &["extract", "--table", "m.wasm", "-o", "x.json"][..],
            Part::Table,
            "x.json",
        ),
        (
            &["extract", "m.wasm", "--query", "-o", "x.pqls"][..],
            Part::Query,
            "x.pqls",
        ),
        (
            &["extract", "m.wasm", "-o", "x.json", "--query"][..],
            Part::Query,
            "x.json",
        ),
        (
            &["extract", "m.wasm", "--query", "-o", "x.graphql"][..],
            Part::Query,
            "x.graphql",
        ),
    ] {
        assert_eq!(command(&args(given)), extract(part, out), "{given:?}");
    }
    assert_eq!(
        command(&args(&["extract", "m.wasm", "-o", "parts/"])),
        Ok(Command::ExtractAll {
            module: "m.wasm".to_string(),
            directory: "parts/".to_string()
        })
    );
    assert_eq!(
        command(&args(&["show", "x.psif"])),
        Ok(Command::Show {
            file: "x.psif".to_string()
        })
    );
    let to_graphql = Command::ToGraphql {
        file: "x.pqls".to_string(),
        out: "x.graphql".to_string(),
    };
    assert_eq!(
        command(&args(&["x.pqls", "-o", "x.graphql"])),
        Ok(to_graphql.clone())
    );
    assert_eq!(
        command(&args(&["-o", "x.graphql", "x.pqls"])),
        Ok(to_graphql.clone())
    );
    assert_eq!(to_graphql.input(), "x.pqls");
    assert_eq!(
        command(&args(&["x.graphql", "-o", "x.pqls"])),
        Err(format!("x.graphql: {}", psif::NOT_FROM_TEXT))
    );

    for (flag, refused) in [
        (None, "x.txt"),
        (None, "x"),
        (None, "x.psif.bak"),
        (None, "x.JSON"),
        (None, "x.pqls"),
        (None, "x.graphql"),
        (Some("--table"), "x.pqls"),
        (Some("--table"), "x.graphql"),
        (Some("--table"), "parts/"),
        (Some("--query"), "x.psif"),
        (Some("--query"), "parts/"),
    ] {
        let mut given = vec!["extract", "m.wasm", "-o", refused];
        given.extend(flag);
        let said = command(&args(&given)).unwrap_err();
        assert!(said.starts_with(&format!("{refused}: ")), "{said}");
        assert!(said.contains(".json"), "{said}");
    }
    for wrong in [
        &[][..],
        &["show"][..],
        &["extract", "m.wasm"][..],
        &["extract", "-o", "x.psif"][..],
        &["extract", "m.wasm", "-o"][..],
        &["extract", "m.wasm", "n.wasm", "-o", "x.psif"][..],
        &["extract", "m.wasm", "-o", "x.psif", "-o", "y.psif"][..],
        &["extract", "m.wasm", "--table", "--query", "-o", "x.json"][..],
        &["extract", "m.wasm", "--tables", "-o", "x.psif"][..],
        &["diff", "a.psif", "b.psif"][..],
        &["show", "a.psif", "b.psif"][..],
        &["x.pqls", "-o", "x.json"][..],
        &["x.pql", "-o", "x.graphql"][..],
        &["x.psif", "-o", "x.graphql"][..],
        &["x.pqls"][..],
    ] {
        assert_eq!(
            command(&args(wrong)),
            Err(psif::USAGE.to_string()),
            "{wrong:?}"
        );
    }
}
