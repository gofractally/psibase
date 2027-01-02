//! This defines macros for the [psibase crate](https://docs.rs/psibase). See the
//! documentation for that crate.

use authorized_macro::authorized_attr_impl;
use component_name_macro::component_name_macro_impl;
use graphql_macro::{queries_macro_impl, table_query_macro_impl, table_query_subindex_macro_impl};
use number_macro::{account_macro_impl, method_macro_impl};
use plugin_error_macro::plugin_error_derive_impl;
use proc_macro::TokenStream;
use proc_macro_error::proc_macro_error;
use psibase_macros_lib::service_macro::service_macro_impl;
use psibase_macros_lib::service_tables_macro::service_tables_macro_impl;
use psibase_macros_lib::ui_events_macro::ui_events_macro_impl;
use test_case_macro::test_case_macro_impl;

mod authorized_macro;
mod component_name_macro;
mod graphql_macro;
mod number_macro;
mod plugin_error_macro;
mod test_case_macro;

#[proc_macro_error]
#[proc_macro]
pub fn component_name(_item: TokenStream) -> TokenStream {
    component_name_macro_impl()
}

/// # psibase_plugin::ErrorEnum
///
/// Allows psibase plugins to use a standard `thiserror::Error` enum, making it convertible
/// to a standardized `host:types/types::Error` plugin error type. Standardizing on the error type
/// allows chaining errors across plugin boundaries.
///
/// ## Usage
///
/// ### Step 1
///
/// Use the `host:types/types::Error` type as your `Error` variant for fallible plugin functions.
/// ```wit
/// # world.wit
/// interface api {
///     use host:types/types.{error};
///     do-something: func() -> result<_, error>;
/// }
/// ```
///
/// ### Step 2
///
/// Tell wit-bindgen in your plugin to map `host:types/types` to `psibase_plugin::types`.
/// If you're compiling your plugin using cargo-component, this is done via the following
/// configuration in your `Cargo.toml`:
///
/// ```toml
/// [package.metadata.component.bindings.with]
/// "host:types/types" = "psibase_plugin::types"
/// ```
///
/// ### Step 3
///
/// In your plugin rust code, add the `ErrorType` enum with the necessary macro derives:
/// ```ignore
/// #[derive(Debug, psibase_plugin::ErrorEnum, thiserror::Error)]
/// #[repr(u32)]
/// pub enum ErrorType {
///     #[error("Parameter was invalid")]
///     InvalidParameter = 1,
///     #[error("Conversion error: {0}")]
///     ConversionError(String),
///     #[error("Custom error: {0}")]
///     CustomError(String),
/// ```
///
/// ### Step 4
///
/// Use the `ErrorType` enum in your plugin code:
///
/// ```ignore
/// if something_is_wrong {
///     return Err(ErrorType::CustomError("Something went wrong").into());
/// }
/// ```
///
#[proc_macro_error]
#[proc_macro_derive(PluginError)]
pub fn derive_plugin_error(input: TokenStream) -> TokenStream {
    plugin_error_derive_impl(input)
}

/// # psibase_plugin::authorized
///
/// Allows psibase plugins to annotate their functions with trust levels and whitelists.
/// For more information, see the [`psibase_plugin::trust`] documentation.
#[proc_macro_error]
#[proc_macro_attribute]
pub fn authorized(attr: TokenStream, item: TokenStream) -> TokenStream {
    authorized_attr_impl(attr, item)
}

/// Define a [psibase](https://psibase.io) service interface.
///
/// This macro defines the interface to a service so that other
/// services, test cases, and apps which push transactions to the
/// blockchain may use it. It also generates the documentation for
/// the interface, using user-provided documentation as the source.
///
/// # Example
///
/// ```ignore
/// /// This service adds and multiplies i32 numbers.
/// ///
/// /// This is where a detailed description would go.
/// #[psibase::service]
/// mod service {
///     /// Add two numbers together.
///     ///
///     /// See also [Self::multiply].
///     #[action]
///     fn add(a: i32, b: i32) -> i32 {
///         a + b
///     }
///
///     /// Multiplies two numbers together.
///     ///
///     /// See also [Self::add].
///     #[action]
///     fn multiply(a: i32, b: i32) -> i32 {
///         a * b
///     }
/// }
/// ```
///
/// The service module and the actions within it may be private;
/// the macro creates public definitions (below).
///
/// The macro copies the action documentation (like above) to the
/// [`Actions<T>` methods](#actions-struct). Use the `[Self::...]`
/// syntax like above within action documentation to refer to
/// other actions.
///
/// # Recursion Safety
///
/// The [`recursive` option](#options), which defaults to false,
/// controls whether the service can be reentered while it's
/// currently executing. This prevents a series of exploits
/// based on this pattern:
///
/// - Service `A` calls Service `B`
/// - Service `B` calls back into Service `A`
///
/// Service `A` may opt into allowing recursion by setting the
/// `recursive` option to true. This requires very careful
/// design to prevent exploits. The following is a non-exhaustive
/// list of potential attacks:
///
/// - `A` writes to a table, calls `B`, then writes to another
///   table. Since it was in the middle of writing, `A`'s overall
///   state is inconsistent. `B` calls a method on `A` which
///   malfunctions because of the inconsistency between the
///   two tables.
/// - `A` reads some rows from a table then calls `B`. `B` calls an
///   action in `A` which modifies the table. When `B` returns,
///   `A` relies on the previously-read, but now out of date,
///   data.
/// - `A` calls `B` while iterating through a table index. `B` calls
///   an action in `A` which modifies the table. When `B` returns,
///   the iteration is now in an inconsistent state.
///
/// Rust's borrow checker doesn't prevent these attacks since
/// nothing is mutably borrowed long term. Tables wrap psibase's
/// [kv native functions](https://docs.rs/psibase/latest/psibase/native_raw/index.html),
/// which treat the underlying KV store as if it were in an
/// `UnsafeCell`. The Rust table wrappers can't protect against
/// this since it's possible, and normal under recursion, to create
/// multiple wrappers covering the same data range.
///
/// # Generated Output
///
/// The macro adds the following definitions to the service module:
///
/// ```ignore
/// pub const  SERVICE: psibase::AccountNumber;
/// pub struct Wrapper;
/// pub struct Actions<T: psibase::Caller>;
/// pub mod    action_structs;
/// mod        service_wasm_interface;
/// ```
///
/// It reexports `SERVICE`, `Wrapper`, `Actions`, and `action_structs` as public in
/// the parent module. These names are [configurable](#options).
///
/// ## SERVICE constant
///
/// The `SERVICE` constant identifies the account the service is normally installed on. The
/// macro generates this from the package name, but this can be overridden using the `name`
/// option.
///
/// ## Wrapper struct
///
/// ```
/// pub struct Wrapper;
/// ```
///
/// The `Wrapper` struct makes it easy for other services, test cases, and Rust applications
/// to call into the service. It has the following implementation:
///
/// ```ignore
/// impl Wrapper {
///     // The account this service normally runs on
///     pub const SERVICE: psibase::AccountNumber;
///
///     // Call another service.
///     //
///     // `call_*` methods return an object which has methods (one per action) which
///     // call another service and return the result from the call. These methods are
///     // only usable by services.
///     pub fn call() -> Actions<psibase::ServiceCaller>;
///     pub fn call_to(service: psibase::AccountNumber)
///     -> Actions<psibase::ServiceCaller>;
///     pub fn call_from(sender: psibase::AccountNumber)
///     -> Actions<psibase::ServiceCaller>;
///     pub fn call_from_to(
///         sender: psibase::AccountNumber,
///         service: psibase::AccountNumber)
///     -> Actions<psibase::ServiceCaller>;
///
///     // push transactions to psibase::Chain.
///     //
///     // `push_*` methods return an object which has methods (one per action) which
///     // push transactions to a test chain and return a psibase::ChainResult or
///     // psibase::ChainEmptyResult. This final object can verify success or failure
///     // and can retrieve the return value, if any.
///     pub fn push(
///         chain: &psibase::Chain,
///     ) -> Actions<psibase::ChainPusher>;
///     pub fn push_to(
///         chain: &psibase::Chain,
///         service: psibase::AccountNumber,
///     ) -> Actions<psibase::ChainPusher>;
///     pub fn push_from(
///         chain: &psibase::Chain,
///         sender: psibase::AccountNumber,
///     ) -> Actions<psibase::ChainPusher>;
///     pub fn push_from_to(
///         chain: &psibase::Chain,
///         sender: psibase::AccountNumber,
///         service: psibase::AccountNumber,
///     ) -> Actions<psibase::ChainPusher>;
///
///     // Pack actions into psibase::Action.
///     //
///     // `pack_*` functions return an object which has methods (one per action)
///     // which pack the action's arguments as PSSZ and return a psibase::Action.
///     // The `pack_*` series of functions is mainly useful to applications which
///     // push transactions to blockchains.
///     pub fn pack() -> Actions<psibase::ActionPacker>;
///     pub fn pack_to(
///         service: psibase::AccountNumber,
///     ) -> Actions<psibase::ActionPacker>;
///     pub fn pack_from(
///         sender: psibase::AccountNumber,
///     ) -> Actions<psibase::ActionPacker>;
///     pub fn pack_from_to(
///         sender: psibase::AccountNumber,
///         service: psibase::AccountNumber,
///     ) -> Actions<psibase::ActionPacker>;
/// }
/// ```
///
/// ## Actions struct
///
/// ```ignore
/// pub struct Actions<T: psibase::Caller> {
///     pub caller: T,
/// }
/// ```
///
/// This struct's implementation contains a public method for each action. The methods have
/// the same names and arguments as the actions. The methods pass their arguments as a tuple
/// to either `Caller::call` or `Caller::call_returns_nothing`, returning the final result.
///
/// `Actions<T>` is part of the glue which makes `Wrapper` work; `Wrapper` methods return
/// `Actions<T>` instances with the appropriate inner `caller`. `Actions<T>` also documents
/// the actions themselves.
///
/// ## action_structs module
///
/// ```ignore
/// pub mod action_structs {...}
/// ```
///
/// `action_structs` contains a public struct for each action. Each struct has the same
/// name as its action and has the same fields as the action's arguments. The structs
/// are the argument records of the PSIO interface: the PSSZ of one is the action's
/// `rawData`.
///
/// ## service_wasm_interface module
///
/// This module defines the `start` and `called` WASM entry points. psinode
/// calls `start` to initialize the WASM whenever it is used within a
/// transaction. psinode calls `called` every time another service calls into
/// this WASM. `called` deserializes action data, calls into the appropriate
/// action function, and serializes the return value.
///
/// # The tester's host functions
///
/// In a test build for wasm (`cargo psibase test`) a service module also
/// brings `psibase_tester_polyfill`: the node's host functions as the tester
/// answers them, exported by their names. A crate's test module can hold
/// them once, so they come with the module that dispatches, the crate's own
/// service. A module with the [dispatch option](#options) false, which
/// declares another service for this crate to call, brings none; a crate
/// may hold any number of those beside its own service.
///
/// # Dead code warnings
///
/// When the [dispatch option](#options) is false, there is usually no code
/// remaining which calls the actions. The service macro adds `#[allow(dead_code)]`
/// to the service module when the dispatch option is false to prevent the
/// compiler from warning about it.
///
/// # Options
///
/// The service attribute has the following options. The defaults are shown:
///
/// ```ignore
/// #[psibase::service(
///     name = see_below,            // Account service is normally installed on
///     recursive = false,          // Allow service to be recursively entered?
///     constant = "SERVICE",       // Name of generated constant
///     actions = "Actions",        // Name of generated struct
///     wrapper = "Wrapper",        // Name of generated struct
///     structs = "action_structs", // Name of generated module
///     dispatch = see_below,       // Create service_wasm_interface?
///     pub_constant = true,        // Make constant public and reexport it?
/// )]
/// ```
///
/// `name` defaults to the package name.
///
/// `query = "Query"` names the root of the service's queries: the type
/// its `serveSys` gives `serve_pql` (a `psio::graphql_object`), or the
/// one it gives `serve_graphql`, which then has a `Default`. The
/// service's package then carries the schema of those queries as text
/// (`service/<account>.query.graphql`, from `Wrapper::query_sdl()`), so
/// that what the service answers is declared beside its code. A path is
/// read from inside the service module.
///
/// The module also holds `PsioActions`, a trait with one function per
/// action, declared with `#[psio::interface]`, and `psio_actions`, the
/// module that attribute generates: the interface (`psio_actions::Tag`), the
/// argument record of each action (`psio_actions::args::<action>`) and the
/// Schema IR of both; events likewise as `psio_history_events` and
/// `psio_merkle_events`. Every parameter and result type is a PSIO value,
/// named as the service module sees it and not through `self::` or `super::`.
///
/// Two actions whose names have the same method number are a compile error.
///
/// `dispatch` defaults to true: the module is the service this crate is
/// built as. A wasm build that is not a test build then holds the entry
/// points the node calls, and a wasm test build holds the tester's host
/// functions. `dispatch = false` declares a service for its callers
/// only, with neither: it is what a crate writes for a service it calls.
///
/// # An implementation held to its interface
///
/// `interface = "nft_interface::service"` says that the module implements
/// a service which another module declares: the module named, which is
/// in the service's interface crate, has `dispatch = false` and bodies
/// that never run.
///
/// ```ignore
/// #[psibase::service(
///     name = "nft",
///     interface = "nft_interface::service",
///     tables = "::nft_tables::tables",
/// )]
/// mod service {
///     #[action]
///     fn mint(nftId: Option<NID>) -> NID {
///         ..
///     }
/// }
/// ```
///
/// The module then holds the actions as they run and nothing a caller
/// uses: no `Wrapper`, `Actions`, `action_structs`, `SERVICE` or event of
/// its own. Callers, and the implementation itself, take those from the
/// interface.
///
/// The compiler holds the module to the interface. An action the
/// interface declares and the module lacks, an action the interface does
/// not declare, a parameter of another type or of another name,
/// parameters in another order, and another result are each a compile
/// error that names the action. The order is held by the names the
/// interface gives the parameters: an action it declares
/// `#[psio(positional)]` can be implemented only if it takes none.
///
/// The arguments of a call are decoded with the interface's argument
/// records, and the schema the service is deployed with
/// (`Implementation`) is the interface's actions and events with the
/// tables the `tables` option names.
///
/// `name` is the account the interface declares, letter for letter, and
/// the tables are that account's: another name, and tables that say they
/// are another account's, are each a compile error.
///
/// `interface` is the path of the interface's module from the root of
/// its crate (`crate::..` for a module of this crate). An interface that an
/// implementation names keeps the default names of its generated items:
/// the implementation takes `Wrapper` and `action_structs` from it by
/// those names.
///
/// `tables` names the tables module. Beside `interface` it is the path
/// of that module from the root of its crate where it begins with `::`
/// or `crate::`, and the name of a module beside this one otherwise. In
/// both forms the tables module says itself whose tables they are
/// (`#[psibase::service_tables(service = "..")]`). Without `interface`,
/// `tables` is the name of a module beside this one, which takes its
/// account from the service module; a value that begins with `::` or
/// `crate::` is refused.
///
/// `recursive`, `ui_events`, `query` and `psibase_mod` are options of the
/// implementation. Events and the annotations of an action belong to the
/// interface, and so do the options `constant`, `actions`, `wrapper`,
/// `structs`, `history_events`, `merkle_events`, `event_structs`,
/// `pub_constant` and `gql`: an implementation that gives one of them
/// another value than its default is refused, as is `dispatch = false`.
#[proc_macro_error]
#[proc_macro_attribute]
pub fn service(attr: TokenStream, item: TokenStream) -> TokenStream {
    service_macro_impl(
        proc_macro2::TokenStream::from(attr),
        proc_macro2::TokenStream::from(item),
        &psio::compress_name::method_to_number,
    )
    .into()
}

/// Declares the UI events of a service as one enum: each variant is an
/// event, a small operation the service sends to the signed-in accounts
/// it concerns and the client plugin applies to what it holds.
///
/// ```ignore
/// #[psibase::ui_events]
/// pub enum TokensUi {
///     /// `amount` of `token_id` moved from `from` to `to`.
///     #[bit(0)]
///     Transferred { token_id: u32, from: AccountNumber, to: AccountNumber, amount: u64 },
/// }
/// // the service, once, to both accounts it concerns:
/// TokensUi::Transferred { token_id, from, to, amount }.emit(&[from, to]);
/// // the client plugin:
/// TokensUi::decode(body.r#type, &body.data)
/// ```
///
/// Every variant carries `#[bit(n)]`, 0 to 55: the event's number, which
/// deployed plugins know it by. It is never changed or used again. An
/// event's data is the PSSZ record of its named fields; a variant grows
/// only by an optional field at its end.
///
/// The enum implements `psibase::UiEvents` (`emit`, `emit_public`,
/// `decode`, `MASK`). A service names it, `#[psibase::service(name =
/// "tokens", ui_events = "TokensUi")]`, and `Wrapper::ui_events_schema()`
/// then lists the events (`psibase::UiEventsSchema`).
///
/// **Put the enum in a crate of declarations only**: the enum and the
/// plain types its fields need. That crate is compiled into the service,
/// which emits and does nothing else with an event. What the plugin does
/// with one (its fold, its picture of the state) is the plugin's own code
/// and belongs in the plugin's crate, not beside the enum.
///
/// `psibase_mod = "crate"` names the psibase crate where it is not
/// `psibase`.
#[proc_macro_error]
#[proc_macro_attribute]
pub fn ui_events(attr: TokenStream, item: TokenStream) -> TokenStream {
    ui_events_macro_impl(
        proc_macro2::TokenStream::from(attr),
        proc_macro2::TokenStream::from(item),
    )
    .into()
}

/// Declares the tables of a service: each `#[table]` of the module.
///
/// ```ignore
/// #[psibase::service_tables]
/// mod tables {
///     #[table(name = "BalanceTable", index = 0)]
///     #[derive(psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
///     pub struct Balance {
///         #[primary_key]
///         pub owner: AccountNumber,
///         pub amount: u64,
///     }
/// }
/// ```
///
/// # A table over a record of another crate
///
/// A record that an action returns is declared in the service's interface
/// crate. The table that stores it names the record and declares the keys
/// itself, each as a function of the record:
///
/// ```ignore
/// #[table(index = 1, record = "Nft")]
/// pub struct NftTable;
///
/// impl NftTable {
///     #[primary_key]
///     fn by_id(nft: &Nft) -> NID {
///         nft.id
///     }
///
///     #[secondary_key(1)]
///     fn by_owner(nft: &Nft) -> (AccountNumber, NID) {
///         (nft.owner, nft.id)
///     }
/// }
/// ```
///
/// The table is a struct without fields and is named by it: fields, and
/// `name` beside `record`, are each refused.
///
/// The rows, the keys and the schema are those of the same table declared
/// on the record. A key function names a member of the record by the
/// field's Rust name. A member that the record's schema names otherwise
/// cannot be a key: the table is refused when its schema is built. The
/// table reads and writes the record itself (`put`, `remove`,
/// `get_index_pk`, `get_index`, and a `get_index_<key>` for each secondary
/// key), and is opened like any other (`NftTable::read()`, `Chain::open`).
///
/// # Options
///
/// `service = "nft_interface::SERVICE"` names the account whose tables
/// these are. It is for the tables module that an implementation
/// (`interface = ".."`) names, in a crate of its own or beside the
/// implementation; tables that a service module without `interface`
/// names with its `tables` option take the account from that module.
///
/// `psibase_mod = "crate"` names the psibase crate where it is not
/// `psibase`.
#[proc_macro_error]
#[proc_macro_attribute]
pub fn service_tables(attr: TokenStream, item: TokenStream) -> TokenStream {
    service_tables_macro_impl(
        proc_macro2::TokenStream::from(attr),
        proc_macro2::TokenStream::from(item),
    )
    .into()
}

/// Define a [psibase](https://psibase.io) test case.
///
/// Psibase tests run in WASM. They create block chains, push transactions,
/// and check the success or failure of those transactions to verify
/// correct service operation.
///
/// # Example
///
/// ```ignore
/// #[psibase::service]
/// mod service {
///     #[action]
///     fn add(a: i32, b: i32) -> i32 {
///         println!("Let's add {} and {}", a, b);
///         println!("Hopefully the result is {}", a + b);
///         a + b
///     }
/// }
///
/// #[psibase::test_case(services("example"))]
/// fn test_arith(chain: psibase::Chain) -> Result<(), psibase::Error> {
///     // Verify the action works as expected.
///     assert_eq!(Wrapper::push(&chain).add(3, 4).get()?, 7);
///
///     // Start a new block; this prevents the following transaction
///     // from being rejected as a duplicate.
///     chain.start_block();
///
///     // Print a trace; this allows us to see:
///     // * The service call chain. Something calls our service;
///     //   let's see what it is!
///     // * The service's prints, which are normally invisible
///     //   during testing
///     println!(
///         "\n\nHere is the trace:\n{}",
///         Wrapper::push(&chain).add(3, 4).trace
///     );
///
///     // If we got this far, then the test has passed
///     Ok(())
/// }
/// ```
///
/// You may define unit tests within service sources, or define separate
/// integration tests.
///
/// # Running tests
///
/// ```text
/// cargo psibase test
/// ```
///
/// This builds and runs both unit and integration tests. It also builds
/// any services the tests depend on. These appear in the `test_case`
/// macro's `services` parameter, or as arguments to the `include_service`
/// macro.
///
/// # Loading services
///
/// Services in the `services` parameter or in the `include_service` macro
/// reference packages which define services. They may be any of the
/// following:
///
/// * The name of the current package
/// * The name of any package the current package depends on
/// * The name of any package in the current workspace, if any
///
/// If the test function has an argument, e.g. `my_test(chain: psibase::Chain)`,
/// then the macro initializes a fresh chain, loads it with the requested
/// services, and passes it to the function. If the test function doesn't
/// have an argument, then the test may initialize a chain and load services
/// itself, like the following example.
///
/// ```ignore
/// #[psibase::test_case]
/// fn my_test() -> Result<(), psibase::Error> {
///     // TODO
/// }
/// ```
///
/// The `include_service` macro is only available to functions which have
/// the `psibase::test_case` attribute. It's not defined outside of these
/// functions.
#[proc_macro_error]
#[proc_macro_attribute]
pub fn test_case(attr: TokenStream, item: TokenStream) -> TokenStream {
    test_case_macro_impl(attr, item)
}

#[proc_macro_error]
#[proc_macro]
pub fn account(item: TokenStream) -> TokenStream {
    account_macro_impl(true, item)
}

#[proc_macro_error]
#[proc_macro]
pub fn account_raw(item: TokenStream) -> TokenStream {
    account_macro_impl(false, item)
}

#[proc_macro_error]
#[proc_macro]
pub fn method(item: TokenStream) -> TokenStream {
    method_macro_impl(true, item)
}

#[proc_macro_error]
#[proc_macro]
pub fn method_raw(item: TokenStream) -> TokenStream {
    method_macro_impl(false, item)
}

#[proc_macro_error]
#[proc_macro_attribute]
pub fn queries(attr: TokenStream, item: TokenStream) -> TokenStream {
    queries_macro_impl(attr, item)
}

#[proc_macro_error]
#[proc_macro]
pub fn table_query(item: TokenStream) -> TokenStream {
    table_query_macro_impl(item)
}

#[proc_macro_error]
#[proc_macro]
pub fn table_query_subindex(item: TokenStream) -> TokenStream {
    table_query_subindex_macro_impl(item)
}
