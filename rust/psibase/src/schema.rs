//! The schema of a service: its actions, events and tables over PSIO's
//! Schema IR.
//!
//! `ServiceSchema` and its three records are the Rust twins of the C++
//! records of the same names (`psibase/schema.hpp`); the document has two
//! encodings, I-JSON (schema files, `service/<account>.json`, the install
//! manifest, `GET …/schema`) and PSSZ (the argument of
//! `packages::setSchema` and the stored row).

use crate::services::transact::ServiceMethod;
use crate::{AccountNumber, Action, DbId, MethodNumber, SchemaMap};
use psio::pssz::dynamic::{self, CustomHandlers, JsonContext};
use psio::pssz::schema_ir::{self, AnyType, FunctionType, SchemaBuilder};
use psio::pssz::PsszError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// One component of an index key.
#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct FieldId {
    /// Member indexes from the row type down
    pub path: Vec<u32>,
    /// Name of a key transform, if any
    pub transform: Option<String>,
    /// The transform's result type, if any
    pub r#type: Option<AnyType>,
}

pub type IndexInfo = Vec<FieldId>;

#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TableInfo {
    /// Table type name ("AccountTable")
    pub name: Option<String>,
    /// Table number
    pub table: u16,
    /// Row type
    pub r#type: AnyType,
    /// `[0]` is the primary key
    pub indexes: Vec<IndexInfo>,
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct EventType {
    /// The event's argument list
    pub r#type: AnyType,
    /// "public" | "private"
    pub access: String,
}

pub type ActionMap = BTreeMap<String, FunctionType>;
pub type EventMap = BTreeMap<String, EventType>;
pub type DatabaseMap = BTreeMap<String, Vec<TableInfo>>;

pub fn db_name(db: DbId) -> String {
    match db {
        DbId::Service => "service".to_string(),
        DbId::Subjective => "subjective".to_string(),
        DbId::WriteOnly => "writeOnly".to_string(),
        DbId::Session => "session".to_string(),
        _ => panic!("Unsupported db"),
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ServiceSchema {
    /// The service's account
    pub service: AccountNumber,
    /// The Schema IR document; every node the other members name resolves in it
    pub types: psio::pssz::schema_ir::Schema,
    /// By action name as declared
    pub actions: ActionMap,
    /// By event name as declared
    pub history: EventMap,
    pub merkle: EventMap,
    /// "service" | "writeOnly" | "subjective" | "session"
    pub database: Option<DatabaseMap>,
}

/// The UI events a service declares (`#[psibase::ui_events]`): a document
/// of its own beside the service's schema. (`ServiceSchema` is the twin of
/// the C++ record, which the package and event services read and which
/// has no such member: a member added here alone would be a record the
/// two sides no longer agree on.)
#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct UiEventsSchema {
    /// The service's account
    pub service: AccountNumber,
    /// The Schema IR document the events' types resolve in
    pub types: psio::pssz::schema_ir::Schema,
    /// The events, in bit order
    pub events: Vec<crate::UiEventInfo>,
}

/// The entry of `map` whose name has the method number `method`. The key of
/// an action or event is its name exactly as declared; a caller holds its
/// number.
fn by_method<T>(map: &BTreeMap<String, T>, method: MethodNumber) -> Option<(&String, &T)> {
    map.iter()
        .find(|(name, _)| MethodNumber::from(name.as_str()) == method)
}

impl ServiceSchema {
    /// The action with the method number `method`, with its declared name.
    pub fn action(&self, method: MethodNumber) -> Option<(&String, &FunctionType)> {
        by_method(&self.actions, method)
    }
    /// The action called `name` (compared by method number).
    pub fn action_by_name(&self, name: &str) -> Option<(&String, &FunctionType)> {
        self.actions
            .get_key_value(name)
            .or_else(|| self.action(MethodNumber::from(name)))
    }
    pub fn history_event(&self, method: MethodNumber) -> Option<(&String, &EventType)> {
        by_method(&self.history, method)
    }
    pub fn merkle_event(&self, method: MethodNumber) -> Option<(&String, &EventType)> {
        by_method(&self.merkle, method)
    }
}

/// Panics unless the two schemas describe the same contract: the same
/// actions, events and (where `rhs` has them) tables, each with equivalent
/// types — the same bytes and the same text forms: member and parameter
/// names, variant alternative labels, custom ids, argument list forms
/// (`Compare::Contract`). The two may come from different languages: a
/// declaration and its twin are one contract.
#[cfg(test)]
pub(crate) fn assert_schemas_equivalent(lhs: &ServiceSchema, rhs: &ServiceSchema) {
    use psio::pssz::dynamic::Compare;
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
    for (levents, revents) in [(&lhs.history, &rhs.history), (&lhs.merkle, &rhs.merkle)] {
        for (name, lty) in levents {
            let Some((_, rty)) = by_method(revents, MethodNumber::from(name.as_str())) else {
                panic!("Missing event {}", name)
            };
            same(format!("Type for event {}", name), &lty.r#type, &rty.r#type);
            if lty.access != rty.access {
                panic!("Access for event {} does not match", name);
            }
        }
        for name in revents.keys() {
            if by_method(levents, MethodNumber::from(name.as_str())).is_none() {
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

#[cfg(test)]
pub(crate) fn assert_schema_matches_package<Wrapper: ToServiceSchema>() {
    use crate::{DirectoryRegistry, PackageRegistry, SchemaMap};
    use futures::executor::block_on;
    use std::collections::HashSet;
    use std::path::PathBuf;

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

/// The actions of a service: for each, the node of its argument list and
/// of its result, inserted in declaration order.
pub trait ToActionsSchema {
    fn to_schema(builder: &mut SchemaBuilder) -> ActionMap;
}

pub trait ToEventsSchema {
    fn to_schema(builder: &mut SchemaBuilder) -> EventMap;
}

pub trait ToIndexSchema {
    fn to_schema(builder: &mut SchemaBuilder) -> Vec<IndexInfo>;
}

pub trait ToDatabaseSchema {
    fn to_schema(builder: &mut SchemaBuilder) -> Option<DatabaseMap>;
}

pub struct EmptyDatabase;

impl ToDatabaseSchema for EmptyDatabase {
    fn to_schema(_builder: &mut SchemaBuilder) -> Option<DatabaseMap> {
        Some(DatabaseMap::new())
    }
}

/// No events of one kind.
pub struct NoEvents;

impl ToEventsSchema for NoEvents {
    fn to_schema(_builder: &mut SchemaBuilder) -> EventMap {
        EventMap::new()
    }
}

/// An action as its schema lists it: the node of its argument list and of
/// its result as `returns(...)` types it. Used by what
/// `#[psibase::service]` generates.
pub fn function_type<M>(builder: &mut SchemaBuilder) -> FunctionType
where
    M: psio::interface::Method + psio::pssz::schema_ir::ToPsszSchema,
{
    builder
        .insert_method::<M>()
        .unwrap_or_else(|e| panic!("the action {} has no schema: {e}", M::NAME))
}

/// The node of an event's argument list.
pub fn event_type<M>(builder: &mut SchemaBuilder, access: &str) -> EventType
where
    M: psio::pssz::schema_ir::ToPsszSchema,
{
    EventType {
        r#type: builder
            .insert::<M>()
            .expect("the argument list of an event has a schema"),
        access: access.to_string(),
    }
}

fn calls<T: ToServiceSchema + ?Sized>(
    builder: &mut SchemaBuilder,
) -> (ActionMap, EventMap, EventMap) {
    let actions = T::Actions::to_schema(builder);
    let history = T::HistoryEvents::to_schema(builder);
    let merkle = T::MerkleEvents::to_schema(builder);
    (actions, history, merkle)
}

pub trait ToServiceSchema {
    type HistoryEvents: ToEventsSchema;
    type MerkleEvents: ToEventsSchema;
    type Actions: ToActionsSchema;
    type Database: ToDatabaseSchema;
    type UiEvents: crate::ToUiEventsSchema;
    const SERVICE: AccountNumber;
    /// The spelling declared by the service, for the package builder.
    const SERVICE_NAME: &'static str = "";
    fn schema() -> ServiceSchema {
        let mut builder = SchemaBuilder::new();
        let (actions, history, merkle) = calls::<Self>(&mut builder);
        let database = Self::Database::to_schema(&mut builder);
        ServiceSchema {
            service: Self::SERVICE,
            types: builder.finish(),
            actions,
            history,
            merkle,
            database,
        }
    }
    /// The UI events the service declares. `None`: it names none
    /// (`#[psibase::service(ui_events = "..")]`).
    fn ui_events_schema() -> Option<UiEventsSchema> {
        let mut builder = SchemaBuilder::new();
        let events = <Self::UiEvents as crate::ToUiEventsSchema>::to_schema(&mut builder)?;
        Some(UiEventsSchema {
            service: Self::SERVICE,
            types: builder.finish(),
            events,
        })
    }
    /// The schema of the service's GraphQL queries, as text (SDL): what
    /// `GET /graphql` answers. `None`: the service declares no query root
    /// (`#[psibase::service(query = "..")]`).
    fn query_sdl() -> Option<String> {
        None
    }
    /// The schema of the service's packed queries, as the bytes it
    /// publishes at `/pql-schema`. `None`: the service declares no query
    /// root, or one that has no packed form.
    fn query_pql() -> Option<Vec<u8>> {
        None
    }
    fn actions_schema() -> ServiceSchema {
        let mut builder = SchemaBuilder::new();
        let actions = Self::Actions::to_schema(&mut builder);
        ServiceSchema {
            service: Self::SERVICE,
            types: builder.finish(),
            actions,
            history: Default::default(),
            merkle: Default::default(),
            database: Default::default(),
        }
    }
}

/// The text forms of psibase's custom types for schema-driven JSON
/// (`psio::pssz::dynamic`): `AccountNumber`, `MethodNumber` and a token's
/// `TokenName` as their names, a `ContentId` as the content id's text,
/// the token ledger's `Amount`, `Volume`, `Tag` and `Seq` as their decimal digits
/// in a string (a JSON number does not hold 64 bits, still less 128), a
/// `Checksum256` (a hash of 32 bytes) as its 64 hex digits, and a
/// `Decimal` (an amount with its decimal places) as its decimal number,
/// `"12.50"`.
/// The same ids, with the same texts, are in C++
/// `psibase::psibase_types()` and in the browser host's table
/// (`packages/user/Supervisor/ui/src/host/pql.ts`): a type added here is
/// added there.
pub fn schema_handlers() -> CustomHandlers {
    let mut handlers = CustomHandlers::new();
    handlers
        .add_type::<AccountNumber>()
        .expect("AccountNumber is a custom type");
    handlers
        .add_type::<MethodNumber>()
        .expect("MethodNumber is a custom type");
    handlers
        .add_type::<crate::services::token_types::TokenName>()
        .expect("TokenName is a custom type");
    handlers
        .add_type::<crate::services::token_types::ContentId>()
        .expect("ContentId is a custom type");
    handlers
        .add_type::<crate::services::tokens::Amount>()
        .expect("Amount is a custom type");
    handlers
        .add_type::<crate::services::tokens::Volume>()
        .expect("Volume is a custom type");
    handlers
        .add_type::<crate::services::tokens::Tag>()
        .expect("Tag is a custom type");
    handlers
        .add_type::<crate::services::tokens::Seq>()
        .expect("Seq is a custom type");
    handlers
        .add_type::<crate::Checksum256>()
        .expect("Checksum256 is a custom type");
    handlers
        .add_type::<crate::services::token_types::Decimal>()
        .expect("Decimal is a custom type");
    handlers
}

fn json_error(e: impl std::fmt::Display) -> PsszError {
    PsszError::from(e.to_string())
}

/// The JSON of the arguments of `service::method` packed in `raw_data`,
/// by the service's schema, with the declared spelling of the method; None
/// when the schema is not known or does not describe them.
pub fn action_data_to_json(
    schemas: &SchemaMap,
    handlers: &CustomHandlers,
    service: AccountNumber,
    method: MethodNumber,
    raw_data: &[u8],
) -> Option<(String, String)> {
    let schema = schemas.get(&service)?;
    let (name, action_type) = schema.action(method)?;
    let (text, _) = dynamic::pssz_to_json_with::<psio::IJson>(
        &schema.types,
        &action_type.params,
        raw_data,
        handlers,
    )
    .ok()?;
    Some((name.clone(), text))
}

/// The packed arguments of `service::method` from their JSON, by the
/// service's schema.
pub fn action_data_from_json(
    schemas: &SchemaMap,
    handlers: &CustomHandlers,
    service: AccountNumber,
    method: MethodNumber,
    data: &str,
) -> Result<Vec<u8>, anyhow::Error> {
    let Some(schema) = schemas.get(&service) else {
        return Err(anyhow::anyhow!("missing schema for {service}"));
    };
    let Some((_, action_type)) = schema.action(method) else {
        return Err(anyhow::anyhow!("Missing action {service}::{method}"));
    };
    dynamic::json_to_pssz_with::<psio::IJson>(
        &schema.types,
        &action_type.params,
        data.as_bytes(),
        handlers,
    )
    .map_err(|e| anyhow::anyhow!("{service}::{method}: {e}"))
}

/// [`schema_handlers`], and the presentation of an `Action` and of a
/// `ServiceMethod` by the schemas of the services they name:
///
/// * an action is `{sender, service, method, data}` where `data` is the
///   argument list decoded with the called service's schema and `method`
///   has its declared spelling; an action whose service or method the
///   schemas do not describe is `{sender, service, method, rawData}`. A
///   reader takes either form;
/// * a service method is `{service, method}` with the declared spelling.
pub fn action_handlers(schemas: Arc<SchemaMap>) -> CustomHandlers {
    action_handlers_recording(schemas, Arc::new(Mutex::new(Vec::new())))
}

/// [`action_handlers`]; a service that an action being read from JSON
/// calls and `schemas` has no schema for is pushed to `missing`.
pub fn action_handlers_recording(
    schemas: Arc<SchemaMap>,
    missing: Arc<Mutex<Vec<AccountNumber>>>,
) -> CustomHandlers {
    let mut handlers = schema_handlers();
    let (writing, reading) = (schemas.clone(), schemas.clone());
    handlers.add_json(
        "Action",
        move |pssz: &[u8], context: &JsonContext<'_>| {
            let act: Action = psio::from_pssz(pssz)?;
            let mut result = serde_json::Map::with_capacity(4);
            result.insert("sender".to_string(), act.sender.to_string().into());
            result.insert("service".to_string(), act.service.to_string().into());
            match action_data_to_json(
                &writing,
                context.handlers,
                act.service,
                act.method,
                &act.rawData,
            ) {
                Some((name, data)) => {
                    result.insert("method".to_string(), name.into());
                    result.insert(
                        "data".to_string(),
                        serde_json::from_str(&data).map_err(json_error)?,
                    );
                }
                None => {
                    result.insert("method".to_string(), act.method.to_string().into());
                    result.insert("rawData".to_string(), psio::to_hex(&act.rawData).into());
                }
            }
            Ok(serde_json::Value::Object(result).to_string())
        },
        move |json: &str, context: &JsonContext<'_>| {
            let value: serde_json::Value = serde_json::from_str(json).map_err(json_error)?;
            let text = |key: &str| {
                value
                    .get(key)
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| PsszError::from(format!("missing field {key}")))
            };
            let sender: AccountNumber = text("sender")?.parse().map_err(json_error)?;
            let service: AccountNumber = text("service")?.parse().map_err(json_error)?;
            let method = MethodNumber::from(text("method")?);
            let raw_data = if let Some(data) = value.get("data") {
                if !reading.contains_key(&service) {
                    missing.lock().unwrap().push(service);
                }
                action_data_from_json(
                    &reading,
                    context.handlers,
                    service,
                    method,
                    &data.to_string(),
                )
                .map_err(json_error)?
            } else {
                psio::from_hex(text("rawData")?).map_err(json_error)?
            };
            Ok(psio::to_pssz(&Action {
                sender,
                service,
                method,
                rawData: raw_data,
            }))
        },
    );
    let writing = schemas;
    handlers.add_json(
        "ServiceMethod",
        move |pssz: &[u8], _context: &JsonContext<'_>| {
            let value: ServiceMethod = psio::from_pssz(pssz)?;
            let method = writing
                .get(&value.service)
                .and_then(|schema| schema.action(value.method))
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| value.method.to_string());
            Ok(
                serde_json::json!({"service": value.service.to_string(), "method": method})
                    .to_string(),
            )
        },
        move |json: &str, _context: &JsonContext<'_>| {
            let value: serde_json::Value = serde_json::from_str(json).map_err(json_error)?;
            let text = |key: &str| {
                value
                    .get(key)
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| PsszError::from(format!("missing field {key}")))
            };
            Ok(psio::to_pssz(&ServiceMethod {
                service: text("service")?.parse().map_err(json_error)?,
                method: MethodNumber::from(text("method")?),
            }))
        },
    );
    handlers
}

/// Presents actions by the schemas of the services they call: the declared
/// spelling of a method, the arguments and the result as JSON
/// ([`action_handlers`]).
pub struct ActionDecoder {
    schemas: Arc<SchemaMap>,
    handlers: CustomHandlers,
}

impl ActionDecoder {
    pub fn new(schemas: Arc<SchemaMap>) -> Self {
        let handlers = action_handlers(schemas.clone());
        Self { schemas, handlers }
    }
    /// A decoder that knows no service.
    pub fn empty() -> Self {
        Self::new(Arc::new(SchemaMap::new()))
    }
    pub fn schemas(&self) -> &SchemaMap {
        &self.schemas
    }
    pub fn handlers(&self) -> &CustomHandlers {
        &self.handlers
    }
    /// Whether the schema of `service` describes `method`.
    pub fn describes(&self, service: AccountNumber, method: MethodNumber) -> bool {
        self.schemas
            .get(&service)
            .is_some_and(|schema| schema.action(method).is_some())
    }
    /// The method's name as the service declares it, or the text of its
    /// number.
    pub fn method_name(&self, service: AccountNumber, method: MethodNumber) -> String {
        self.schemas
            .get(&service)
            .and_then(|schema| schema.action(method))
            .map_or_else(|| method.to_string(), |(name, _)| name.clone())
    }
    /// The arguments of `action` as JSON: None when the schemas do not
    /// describe the action, an error when the bytes are not its arguments.
    pub fn args(&self, action: &Action) -> Option<Result<serde_json::Value, anyhow::Error>> {
        let schema = self.schemas.get(&action.service)?;
        let (_, action_type) = schema.action(action.method)?;
        Some(self.to_value(schema, &action_type.params, &action.rawData))
    }
    /// The result of `service::method` as JSON: None when the schemas do
    /// not describe the action or it has no result.
    pub fn retval(
        &self,
        service: AccountNumber,
        method: MethodNumber,
        raw_retval: &[u8],
    ) -> Option<Result<serde_json::Value, anyhow::Error>> {
        let schema = self.schemas.get(&service)?;
        let (_, action_type) = schema.action(method)?;
        let result_type = action_type.result.as_ref()?;
        Some(self.to_value(schema, result_type, raw_retval))
    }
    fn to_value(
        &self,
        schema: &ServiceSchema,
        ty: &AnyType,
        bytes: &[u8],
    ) -> Result<serde_json::Value, anyhow::Error> {
        let (text, _) =
            dynamic::pssz_to_json_with::<psio::IJson>(&schema.types, ty, bytes, &self.handlers)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(serde_json::from_str(&text)?)
    }
    /// The packed arguments of `service::method` from their JSON.
    pub fn pack_args(
        &self,
        service: AccountNumber,
        method: MethodNumber,
        data: &serde_json::Value,
    ) -> Result<Vec<u8>, anyhow::Error> {
        action_data_from_json(
            &self.schemas,
            &self.handlers,
            service,
            method,
            &data.to_string(),
        )
    }
}

/// What the arguments of an action name besides their own service.
#[derive(Default)]
pub struct NestedCalls {
    /// The actions packed inside the arguments
    pub actions: Vec<Action>,
    /// The service methods named in the arguments
    pub methods: Vec<ServiceMethod>,
}

/// The actions and service methods inside the arguments of
/// `service::method`, by the service's schema (one level: an action found
/// is not looked into). Nothing when the schema does not describe the
/// arguments or they are not valid.
pub fn nested_calls(
    schemas: &SchemaMap,
    service: AccountNumber,
    method: MethodNumber,
    raw_data: &[u8],
) -> NestedCalls {
    let found = Arc::new(Mutex::new(NestedCalls::default()));
    if let Some(schema) = schemas.get(&service) {
        if let Some((_, action_type)) = schema.action(method) {
            let mut handlers = schema_handlers();
            let actions = found.clone();
            handlers.add_check("Action", move |pssz: &[u8]| {
                actions
                    .lock()
                    .unwrap()
                    .actions
                    .push(psio::from_pssz::<Action>(pssz)?);
                Ok(())
            });
            let methods = found.clone();
            handlers.add_check("ServiceMethod", move |pssz: &[u8]| {
                methods
                    .lock()
                    .unwrap()
                    .methods
                    .push(psio::from_pssz::<ServiceMethod>(pssz)?);
                Ok(())
            });
            let _ = dynamic::validate_pssz_with(
                &schema.types,
                &action_type.params,
                raw_data,
                &handlers,
            );
        }
    }
    let mut found = found.lock().unwrap();
    std::mem::take(&mut *found)
}

pub fn create_schema<T: ToServiceSchema>() -> ServiceSchema {
    T::schema()
}

// Keep ServiceSchema and the on-chain PSSZ unchanged. A builder installing
// a new service needs the original spelling, which a hash cannot supply.
fn with_service_name(number: AccountNumber, name: &str, json: String) -> String {
    if number.is_hashed() {
        let mut document: serde_json::Value = serde_json::from_str(&json).unwrap();
        document["service"] = name.into();
        document.to_string()
    } else {
        json
    }
}

/// What a caller of a service needs: its account, its actions, its events,
/// and the types those reach. No table is in it: a change to a table, or to
/// a record that tables alone reach, leaves its bytes as they were. A record
/// that an action or an event reaches as well (an action that returns a
/// table's row) is one of its types, and a change to that record changes
/// its bytes, as a change to an action, an event or a UI event does.
///
/// A module `cargo psibase` builds carries it in the custom section
/// [`ServiceInterface::SECTION`], as a [`Psif`].
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
pub struct ServiceInterface {
    /// The service's name as it declares it: the name of the account
    /// `schema.service`, or empty where the service declares none. The
    /// number of a long name does not give the name back, so the name of
    /// such an account is never empty.
    pub name: String,
    /// The service's schema without its tables: the actions, and the
    /// history and merkle events. Its `database` names no table: it is
    /// empty, or `None` where the service's whole schema has none.
    pub schema: ServiceSchema,
    /// The UI events the service declares, when it declares any.
    pub ui_events: Option<UiEventsSchema>,
}

/// The tables of a service, and the types they reach.
///
/// A module carries it in the custom section [`TablesSchema::SECTION`], as
/// a [`Psif`], when the service has a table.
///
/// The types have the names the service's whole schema gives them, and
/// that schema enters the types of the actions and events first: a type an
/// action reaches as well is here under the name [`ServiceInterface`] has
/// for it, and [`ServiceInterface::schema_with`] joins the two. A type
/// with no name of its own is named by its place in that order, so a
/// change to an action or an event can change these bytes too.
#[derive(
    Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack, psio::JsonText, psio::Serde,
)]
pub struct TablesSchema {
    /// The Schema IR document the tables' types resolve in
    pub types: psio::pssz::schema_ir::Schema,
    /// "service" | "writeOnly" | "subjective" | "session"
    pub database: DatabaseMap,
}

/// What a `.psif` file holds, and the section of its kind: the PSSZ bytes
/// of this, in one frame (`psio::wasm_section`).
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
pub enum Psif {
    Service(ServiceInterface),
    Table(TablesSchema),
}

/// The schema of the packed queries a module serves.
///
/// A module carries it in the custom section [`QuerySchema::SECTION`], as
/// one frame around the bytes the service publishes at `/pql-schema`
/// (`psio::graphql::GqlSchema::to_bytes`), when the service declares a
/// query root that has the packed form; a `.pqls` file of a schema is the
/// section's contents. The bytes hold no description: what is said about a
/// type or a field does not change them.
#[derive(Debug, Clone, PartialEq)]
pub struct QuerySchema {
    bytes: Vec<u8>,
    schema: psio::graphql::GqlSchema,
}

/// Every part of a service's interface that its module carries.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleInterface {
    pub service: ServiceInterface,
    /// `None`: the service has no table.
    pub table: Option<TablesSchema>,
    /// `None`: the service declares no query root, or one that has no
    /// packed form.
    pub query: Option<QuerySchema>,
}

/// What the schema generator of a service prints, as PSSZ: the bytes each
/// section of the module is to frame, as they go into it.
#[derive(Debug, Clone, PartialEq, psio::PsszPack, psio::PsszUnpack)]
pub struct GeneratedInterface {
    /// The PSSZ bytes of the [`Psif`] of [`ServiceInterface::SECTION`].
    pub service: Vec<u8>,
    /// Those of the [`Psif`] of [`TablesSchema::SECTION`].
    pub table: Option<Vec<u8>>,
    /// The bytes of the [`QuerySchema`].
    pub query: Option<Vec<u8>>,
    /// The schema of the declared query root as GraphQL text with its
    /// descriptions (`<crate>.query.graphql`). The packed form holds no
    /// description, and a root may have no packed form, so the text is not
    /// made from `query`.
    pub query_text: Option<String>,
}

/// Why the contents of a section, or a file that holds them, are not the
/// document their name says.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentsError {
    /// They are not one frame.
    Frame(psio::wasm_section::FrameError),
    /// The frame's bytes are not the document.
    Document(String),
}

impl std::fmt::Display for ContentsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContentsError::Frame(error) => write!(f, "is not one frame: {error}"),
            ContentsError::Document(error) => {
                write!(f, "does not hold what its name says: {error}")
            }
        }
    }
}

impl std::error::Error for ContentsError {}

/// Why the interface a module carries cannot be read.
#[derive(Debug, Clone, PartialEq)]
pub enum PsifError {
    /// The bytes are not a wasm module that can be read.
    Module(psio::wasm_section::ModuleError),
    /// The module has no custom section of the name.
    NoSection(&'static str),
    /// The custom section of the name is not what it is to be.
    Section(&'static str, ContentsError),
    /// The interface and the tables are not parts of one schema
    /// ([`ServiceInterface::schema_with`]).
    Parts(String),
}

impl std::fmt::Display for PsifError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PsifError::Module(error) => write!(f, "{error}"),
            PsifError::NoSection(name) => {
                write!(f, "the module has no custom section named {name}")
            }
            PsifError::Section(name, error) => write!(f, "the custom section {name} {error}"),
            PsifError::Parts(error) => write!(
                f,
                "the sections {} and {} are not parts of one schema: {error}",
                ServiceInterface::SECTION,
                TablesSchema::SECTION
            ),
        }
    }
}

impl std::error::Error for PsifError {}

fn exact<T>(bytes: &[u8]) -> Result<T, ContentsError>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    psio::pssz::decode_strict::<psio::pssz::Pssz, T>(bytes)
        .map_err(|error| ContentsError::Document(error.to_string()))
}

fn wrong(section: &'static str) -> impl Fn(ContentsError) -> PsifError {
    move |error| PsifError::Section(section, error)
}

fn unframed(contents: &[u8]) -> Result<&[u8], ContentsError> {
    psio::wasm_section::unframed(contents).map_err(ContentsError::Frame)
}

fn table_roots(database: &DatabaseMap) -> impl Iterator<Item = &AnyType> {
    database.values().flatten().flat_map(|table| {
        let keys = table.indexes.iter().flatten();
        std::iter::once(&table.r#type).chain(keys.filter_map(|key| key.r#type.as_ref()))
    })
}

fn reached<'a>(
    types: &'a schema_ir::Schema,
    roots: impl IntoIterator<Item = &'a AnyType>,
) -> (HashSet<&'a str>, Option<&'a str>) {
    use schema_ir::AnyValue;
    let entries: HashMap<&str, &AnyType> = types
        .types
        .iter()
        .map(|entry| (entry.name.as_str(), &*entry.r#type))
        .collect();
    let mut reached = HashSet::new();
    let mut nowhere = None;
    let mut open: Vec<&AnyType> = roots.into_iter().collect();
    while let Some(ty) = open.pop() {
        match &ty.value {
            AnyValue::Struct(schema_ir::Struct { members, .. })
            | AnyValue::Object(schema_ir::Object { members, .. })
            | AnyValue::Variant(schema_ir::Variant { members, .. }) => {
                open.extend(members.iter().map(|member| &*member.r#type))
            }
            AnyValue::Tuple(tuple) => open.extend(tuple.members.iter().map(|member| &**member)),
            AnyValue::Array(schema_ir::Array { r#type, .. })
            | AnyValue::List(schema_ir::List { r#type })
            | AnyValue::BoundedList(schema_ir::BoundedList { r#type, .. })
            | AnyValue::Option(schema_ir::Optional { r#type })
            | AnyValue::Nested(schema_ir::Nested { r#type })
            | AnyValue::Custom(schema_ir::Custom { r#type, .. })
            | AnyValue::Enum(schema_ir::Enum { r#type, .. }) => open.push(r#type),
            AnyValue::Resource(resource) => {
                for method in &resource.methods {
                    open.extend(method.params.iter().map(|param| &*param.r#type));
                    open.extend(method.result.as_deref());
                }
            }
            AnyValue::Int(_) | AnyValue::Float(_) => {}
            AnyValue::Type(reference) => match entries.get_key_value(reference.r#type.as_str()) {
                Some((name, entry)) => {
                    if reached.insert(*name) {
                        open.push(*entry);
                    }
                }
                None => nowhere = nowhere.or(Some(reference.r#type.as_str())),
            },
        }
    }
    (reached, nowhere)
}

fn tables_of(whole: &ServiceSchema, calls: usize) -> Option<TablesSchema> {
    let database = whole
        .database
        .clone()
        .filter(|database| !database.is_empty())?;
    let (reached, _) = reached(&whole.types, table_roots(&database));
    let mut types = whole.types.clone();
    let mut at = 0;
    types.types.retain(|entry| {
        at += 1;
        at > calls || reached.contains(entry.name.as_str())
    });
    Some(TablesSchema { types, database })
}

impl ServiceInterface {
    /// The name of the custom section, and of the file.
    pub const SECTION: &'static str = "service.psif";

    fn check(&self) -> Result<(), String> {
        let service = self.schema.service;
        let named = self
            .name
            .parse::<crate::AccountName>()
            .is_ok_and(|name| name.number() == service);
        if service.is_hashed() && !named {
            return Err(format!(
                "the account {service} is the hash of a long name, and {:?} is not that name",
                self.name
            ));
        }
        if !named && !self.name.is_empty() {
            return Err(format!(
                "{:?} is not the name of the account {service}",
                self.name
            ));
        }
        let database = self.schema.database.as_ref();
        if database.is_some_and(|database| !database.is_empty()) {
            return Err("it names tables, which a service's interface does not".to_string());
        }
        match &self.ui_events {
            Some(ui_events) if ui_events.service != service => Err(format!(
                "the UI events are those of the account {}, not of {service}",
                ui_events.service
            )),
            _ => Ok(()),
        }
    }

    /// The interface in the bytes a frame holds.
    pub fn from_pssz(bytes: &[u8]) -> Result<Self, ContentsError> {
        Psif::from_pssz(bytes).and_then(Psif::service)
    }

    /// The interface in the contents of the section, or in a `.psif` file.
    pub fn from_section(contents: &[u8]) -> Result<Self, ContentsError> {
        Self::from_pssz(unframed(contents)?)
    }

    /// The service's whole schema, as `packages::setSchema` and the schema
    /// files take it: the actions and events, and the tables of `tables`.
    ///
    /// An error says why the two are not parts of one schema: a type both
    /// name is not the same type in each, the tables reach a type that
    /// neither holds, or there are tables where the interface says that the
    /// schema has no database.
    pub fn schema_with(&self, tables: Option<&TablesSchema>) -> Result<ServiceSchema, String> {
        let mut schema = self.schema.clone();
        let Some(tables) = tables else {
            return Ok(schema);
        };
        if schema.database.is_none() {
            return Err(
                "there are tables, and the service's interface says its schema has no database"
                    .to_string(),
            );
        }
        let own: HashMap<&str, &schema_ir::Member> = self
            .schema
            .types
            .types
            .iter()
            .map(|entry| (entry.name.as_str(), entry))
            .collect();
        for entry in &tables.types.types {
            match own.get(entry.name.as_str()) {
                None => schema.types.types.push(entry.clone()),
                Some(held) if *held == entry => {}
                Some(_) => {
                    return Err(format!(
                        "the service's interface and the tables do not agree on the type {}",
                        entry.name
                    ))
                }
            }
        }
        if let (_, Some(name)) = reached(&schema.types, table_roots(&tables.database)) {
            return Err(format!(
                "the tables reach the type {name}, which neither they nor the service's \
                 interface hold"
            ));
        }
        schema.database = Some(tables.database.clone());
        Ok(schema)
    }

    /// The UI-events document as I-JSON (`<crate>.ui-events.json`,
    /// `service/<account>.ui-events.json`), when the service declares UI
    /// events.
    pub fn ui_events_json(&self) -> Option<String> {
        self.ui_events.as_ref().map(|ui_events| {
            with_service_name(ui_events.service, &self.name, psio::to_ijson(ui_events))
        })
    }

    /// The interface as one JSON object: `schema`, and `uiEvents` where the
    /// service declares UI events.
    pub fn to_json(&self) -> String {
        let schema = with_service_name(
            self.schema.service,
            &self.name,
            psio::to_ijson(&self.schema),
        );
        match self.ui_events_json() {
            Some(ui_events) => format!("{{\"schema\":{schema},\"uiEvents\":{ui_events}}}"),
            None => format!("{{\"schema\":{schema}}}"),
        }
    }
}

impl TablesSchema {
    /// The name of the custom section, and of the file.
    pub const SECTION: &'static str = "table.psif";

    fn check(&self) -> Result<(), String> {
        if self.database.is_empty() {
            return Err("it names no table".to_string());
        }
        Ok(())
    }

    /// The tables in the bytes a frame holds.
    pub fn from_pssz(bytes: &[u8]) -> Result<Self, ContentsError> {
        Psif::from_pssz(bytes).and_then(Psif::table)
    }

    /// The tables in the contents of the section, or in a `.psif` file.
    pub fn from_section(contents: &[u8]) -> Result<Self, ContentsError> {
        Self::from_pssz(unframed(contents)?)
    }

    /// The tables as I-JSON.
    pub fn to_json(&self) -> String {
        psio::to_ijson(self)
    }
}

impl Psif {
    /// The section a module carries the document in.
    pub fn section(&self) -> &'static str {
        match self {
            Psif::Service(_) => ServiceInterface::SECTION,
            Psif::Table(_) => TablesSchema::SECTION,
        }
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Psif::Service(service) => service.check(),
            Psif::Table(table) => table.check(),
        }
    }

    /// The bytes a frame holds.
    pub fn to_pssz(&self) -> Vec<u8> {
        psio::to_pssz(self)
    }

    /// The contents of the section: what a `.psif` file holds.
    pub fn to_section(&self) -> Vec<u8> {
        psio::wasm_section::framed(&self.to_pssz())
    }

    /// The document in the bytes a frame holds.
    pub fn from_pssz(bytes: &[u8]) -> Result<Self, ContentsError> {
        let psif = exact::<Psif>(bytes)?;
        psif.check().map_err(ContentsError::Document)?;
        Ok(psif)
    }

    /// The document in the contents of a section, or in a `.psif` file.
    pub fn from_section(contents: &[u8]) -> Result<Self, ContentsError> {
        Self::from_pssz(unframed(contents)?)
    }

    /// The document as JSON: [`ServiceInterface::to_json`] or
    /// [`TablesSchema::to_json`].
    pub fn to_json(&self) -> String {
        match self {
            Psif::Service(service) => service.to_json(),
            Psif::Table(table) => table.to_json(),
        }
    }

    fn service(self) -> Result<ServiceInterface, ContentsError> {
        match self {
            Psif::Service(service) => Ok(service),
            Psif::Table(_) => Err(ContentsError::Document(
                "it holds a service's tables".to_string(),
            )),
        }
    }

    fn table(self) -> Result<TablesSchema, ContentsError> {
        match self {
            Psif::Table(table) => Ok(table),
            Psif::Service(_) => Err(ContentsError::Document(
                "it holds a service's interface".to_string(),
            )),
        }
    }
}

impl QuerySchema {
    /// The name of the custom section, and of the file.
    pub const SECTION: &'static str = "query.pqls";

    /// The schema in the bytes a frame holds.
    pub fn from_pssz(bytes: &[u8]) -> Result<Self, ContentsError> {
        match psio::graphql::GqlSchema::from_bytes(bytes) {
            Ok(schema) => Ok(QuerySchema {
                bytes: bytes.to_vec(),
                schema,
            }),
            Err(error) => Err(ContentsError::Document(error.to_string())),
        }
    }

    /// The schema in the contents of a section, or in a `.pqls` file.
    pub fn from_section(contents: &[u8]) -> Result<Self, ContentsError> {
        Self::from_pssz(unframed(contents)?)
    }

    /// The bytes a frame holds.
    pub fn to_pssz(&self) -> &[u8] {
        &self.bytes
    }

    /// The contents of the section: what a `.pqls` file holds.
    pub fn to_section(&self) -> Vec<u8> {
        psio::wasm_section::framed(&self.bytes)
    }

    pub fn schema(&self) -> &psio::graphql::GqlSchema {
        &self.schema
    }

    /// The schema as GraphQL text (SDL), with no description.
    pub fn sdl(&self) -> String {
        psio::graphql::to_sdl(&self.schema)
    }

    /// The schema as JSON: its GraphQL text ([`QuerySchema::sdl`]) in a
    /// string.
    pub fn to_json(&self) -> String {
        serde_json::Value::from(self.sdl()).to_string()
    }
}

impl ModuleInterface {
    /// The names of the custom sections, in the order a module carries
    /// them.
    pub const SECTIONS: [&'static str; 3] = [
        ServiceInterface::SECTION,
        TablesSchema::SECTION,
        QuerySchema::SECTION,
    ];

    /// The interface the service `T` declares.
    ///
    /// Panics when the service's account number is the hash of a long name
    /// and the service does not declare that name, and when the parts do
    /// not give back the service's schema.
    pub fn of<T: ToServiceSchema>() -> Self {
        let whole = T::schema();
        let mut builder = SchemaBuilder::new();
        let (actions, history, merkle) = calls::<T>(&mut builder);
        let schema = ServiceSchema {
            service: T::SERVICE,
            types: builder.finish(),
            actions,
            history,
            merkle,
            database: whole.database.as_ref().map(|_| DatabaseMap::new()),
        };
        let table = tables_of(&whole, schema.types.types.len());
        let query = T::query_pql().map(|packed| match QuerySchema::from_pssz(&packed) {
            Ok(query) => query,
            Err(error) => panic!("the schema of the queries of {} {error}", T::SERVICE),
        });
        let interface = ModuleInterface {
            service: ServiceInterface {
                name: T::SERVICE_NAME.to_string(),
                schema,
                ui_events: T::ui_events_schema(),
            },
            table,
            query,
        };
        if let Err(error) = interface.check() {
            panic!("{error}");
        }
        match interface.schema() {
            Ok(joined) => assert!(
                joined == whole,
                "the interface and the tables of {} do not give back its schema",
                T::SERVICE
            ),
            Err(error) => panic!("the schema of {}: {error}", T::SERVICE),
        }
        interface
    }

    fn check(&self) -> Result<(), String> {
        self.service.check()?;
        match &self.table {
            Some(table) => table.check(),
            None => Ok(()),
        }
    }

    /// The contents of the custom section `name` of a wasm module. `None`:
    /// the module has no section of the name.
    pub fn section_of<'a>(
        module: &'a [u8],
        name: &'static str,
    ) -> Result<Option<&'a [u8]>, PsifError> {
        match psio::wasm_section::custom_section(module, name) {
            Ok(section) => Ok(section.map(|section| section.contents)),
            Err(error) => Err(PsifError::Module(error)),
        }
    }

    /// The interface a wasm module carries. A module without the section
    /// [`ServiceInterface::SECTION`] carries none.
    pub fn from_module(module: &[u8]) -> Result<Self, PsifError> {
        let part = |name| Self::section_of(module, name);
        let [service, table, query] = Self::SECTIONS;
        let contents = part(service)?.ok_or(PsifError::NoSection(service))?;
        let interface = ModuleInterface {
            service: ServiceInterface::from_section(contents).map_err(wrong(service))?,
            table: part(table)?
                .map(TablesSchema::from_section)
                .transpose()
                .map_err(wrong(table))?,
            query: part(query)?
                .map(QuerySchema::from_section)
                .transpose()
                .map_err(wrong(query))?,
        };
        interface.schema().map_err(PsifError::Parts)?;
        Ok(interface)
    }

    /// The service's whole schema: [`ServiceInterface::schema_with`] the
    /// tables.
    pub fn schema(&self) -> Result<ServiceSchema, String> {
        self.service.schema_with(self.table.as_ref())
    }

    /// The service's whole schema as I-JSON: the file `<crate>.schema.json`
    /// beside a built module, and `service/<account>.json` of a package.
    pub fn schema_json(&self) -> Result<String, String> {
        let schema = self.schema()?;
        Ok(with_service_name(
            self.service.schema.service,
            &self.service.name,
            psio::to_ijson(&schema),
        ))
    }

    /// Every part as one JSON object: `service`, and `table` and `query`
    /// where the module carries them, each as the part's own `to_json`
    /// writes it.
    pub fn to_json(&self) -> String {
        let mut json = format!("{{\"service\":{}", self.service.to_json());
        if let Some(table) = &self.table {
            json.push_str(",\"table\":");
            json.push_str(&table.to_json());
        }
        if let Some(query) = &self.query {
            json.push_str(",\"query\":");
            json.push_str(&query.to_json());
        }
        json.push('}');
        json
    }
}

impl GeneratedInterface {
    /// What the generator of the service `T` prints. Panics where
    /// [`ModuleInterface::of`] does.
    pub fn of<T: ToServiceSchema>() -> Self {
        let interface = ModuleInterface::of::<T>();
        GeneratedInterface {
            service: Psif::Service(interface.service).to_pssz(),
            table: interface.table.map(|table| Psif::Table(table).to_pssz()),
            query: interface.query.map(|query| query.bytes),
            query_text: T::query_sdl(),
        }
    }

    /// The sections the module is to carry, in the order it carries them:
    /// the name of each, and the bytes its frame holds.
    pub fn sections(&self) -> Vec<(&'static str, &[u8])> {
        let [service, table, query] = ModuleInterface::SECTIONS;
        let mut sections = vec![(service, &self.service[..])];
        sections.extend(self.table.as_deref().map(|bytes| (table, bytes)));
        sections.extend(self.query.as_deref().map(|bytes| (query, bytes)));
        sections
    }

    /// The interface the printed bytes are.
    pub fn interface(&self) -> Result<ModuleInterface, PsifError> {
        let [service, table, query] = ModuleInterface::SECTIONS;
        let interface = ModuleInterface {
            service: ServiceInterface::from_pssz(&self.service).map_err(wrong(service))?,
            table: self
                .table
                .as_deref()
                .map(TablesSchema::from_pssz)
                .transpose()
                .map_err(wrong(table))?,
            query: self
                .query
                .as_deref()
                .map(QuerySchema::from_pssz)
                .transpose()
                .map_err(wrong(query))?,
        };
        if interface.query.is_some() && self.query_text.is_none() {
            return Err(wrong(query)(ContentsError::Document(
                "no GraphQL text of the schema is printed with it".to_string(),
            )));
        }
        interface.schema().map_err(PsifError::Parts)?;
        Ok(interface)
    }
}

/// Prints the PSSZ bytes of the service's [`GeneratedInterface`]. `cargo
/// psibase` runs it once in the tester and makes the module's sections, and
/// the documents beside the module, from what it prints.
pub fn print_interface_impl<T: ToServiceSchema>() {
    use std::io::Write;
    let mut out = std::io::stdout();
    out.write_all(&psio::to_pssz(&GeneratedInterface::of::<T>()))
        .and_then(|()| out.flush())
        .expect("the interface could not be written");
}

#[cfg(test)]
mod named_service {
    use super::{ModuleInterface, ServiceSchema, ToServiceSchema};

    #[crate::service(
        name = "abcdefghijklmnopqrstuvwx",
        dispatch = false,
        psibase_mod = "crate"
    )]
    mod service {
        #[action]
        fn hello() {}
    }

    #[test]
    fn package_schema_preserves_the_service_name() {
        let schema = Wrapper::schema();
        assert!(schema.service.is_hashed());
        let json = ModuleInterface::of::<Wrapper>().schema_json().unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap()["service"],
            "abcdefghijklmnopqrstuvwx"
        );
        assert_eq!(psio::from_ijson::<ServiceSchema>(&json).unwrap(), schema);
    }
}
