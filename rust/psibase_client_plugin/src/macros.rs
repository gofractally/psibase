//! Declaring an interface once, and exporting a module.

/// Declares an interface: the methods a module answers (or the events it
/// emits), once, as plain signatures.
///
/// ```ignore
/// interface! {
///     pub trait Api = "tokens" {
///         fn token(id: u32) -> Option<TokenInfo>;
///         fn watch(token: u32, on: bool);
///     }
/// }
/// ```
///
/// From `trait Api` this makes, with `#[psio::interface]`:
/// - module `api`: the argument record of each method (`api::args::token`,
///   with its pSSZ, its JSON and its schema), `api::Tag` (the interface for
///   a schema) and `api::Proxy<C>` (one function per method: with a
///   [`Remote`](crate::Remote) caller, `proxy.token(3).await` packs, sends,
///   awaits and unpacks);
///
/// and for the side that answers:
/// - trait `ApiHandler`: one `async fn` per method, returning
///   `Result<T>`. A module implements it on a unit struct;
/// - `api_dispatch(&handler, method, body)`: unpacks a delivered request,
///   calls the `async fn`, packs its result.
///
/// Parameter and result types are owned and are named as the module that
/// holds the declaration sees them. An interface is declared at module
/// level, one per module with the same trait name.
#[macro_export]
macro_rules! interface {
    (
        $(#[$meta:meta])*
        $vis:vis trait $Trait:ident = $name:literal {
            $(
                $(#[$fmeta:meta])*
                fn $method:ident ( $($p:ident : $t:ty),* $(,)? ) $(-> $r:ty)? ;
            )*
        }
    ) => {
        $crate::paste::paste! {
            $(#[$meta])*
            #[::psio::interface(name = $name)]
            $vis trait $Trait {
                $(
                    $(#[$fmeta])*
                    fn $method(&self $(, $p: $t)*) $(-> $r)?;
                )*
            }

            #[doc = "What answers the interface `" $name "`: an `async fn` per method."]
            #[allow(async_fn_in_trait)]
            $vis trait [<$Trait Handler>] {
                $(
                    $(#[$fmeta])*
                    async fn $method(&self $(, $p: $t)*) -> $crate::Result<$crate::__result!($($r)?)>;
                )*
            }

            #[doc = "Unpacks a request of the interface `" $name "`, calls its `async fn`, packs the result."]
            #[allow(unused_variables)]
            $vis async fn [<$Trait:snake _dispatch>]<H: [<$Trait Handler>]>(
                handler: &H,
                method: &str,
                body: &[u8],
            ) -> $crate::Result<::std::vec::Vec<u8>> {
                $(
                    if method == stringify!($method) {
                        let args = ::psio::from_pssz::<[<$Trait:snake>]::args::$method>(body)
                            .map_err(|e| $crate::Error::from(::std::format!("{}: bad arguments: {}", method, e)))?;
                        let result = handler.$method($(args.$p),*).await?;
                        return <[<$Trait:snake>]::args::$method as ::psio::interface::Method>::result_to_pssz(&result)
                            .map_err($crate::Error::from);
                    }
                )*
                ::core::result::Result::Err($crate::Error::unknown_method(method))
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __result {
    () => {
        ()
    };
    ($r:ty) => {
        $r
    };
}

/// Makes the crate a module a broker can load: the exports `alloc`,
/// `deliver` and `schema`.
///
/// ```ignore
/// export! {
///     interfaces: [api::Tag, events::Tag],
///     tables: [Token, Balance],
///     dispatch: |message| async move { api_dispatch(&Plugin, &message.method, &message.body).await },
/// }
/// ```
///
/// `interfaces` and `tables` are what `schema` reports; `dispatch` is given
/// each incoming request or notification ([`Incoming`](crate::Incoming):
/// who sent it, the method, the packed arguments) and returns the packed
/// result.
///
/// A module that answers a request more than once ([`live`](crate::live)),
/// or asks another module such a request, says so first:
///
/// ```ignore
/// export! {
///     contract: 6,
///     interfaces: [api::Tag],
///     tables: [],
///     dispatch: |message| async move { api_dispatch(&Plugin, &message.method, &message.body).await },
/// }
/// ```
///
/// Without `contract` a module is of [`CONTRACT`](crate::CONTRACT). The
/// number written is [`CONTRACT_STREAMS`](crate::CONTRACT_STREAMS), as a
/// literal: any other number does not compile, so a source written for an
/// older contract is not built as a module of this one by being built
/// again. (`contract: 6` with one of the three parts missing or out of
/// place does not compile either, and is told so: not told its number.)
#[macro_export]
macro_rules! export {
    (
        interfaces: [$($interface:ty),* $(,)?],
        tables: [$($table:ty),* $(,)?],
        dispatch: $dispatch:expr $(,)?
    ) => {
        /// The module's dispatcher, as the runtime takes it.
        pub fn __dispatcher(message: $crate::Incoming) -> $crate::LocalFuture<$crate::Result<::std::vec::Vec<u8>>> {
            ::std::boxed::Box::pin(($dispatch)(message))
        }

        $crate::__export_rest! {
            contract: $crate::CONTRACT,
            interfaces: [$($interface),*],
            tables: [$($table),*],
        }
    };
    (
        contract: 6,
        interfaces: [$($interface:ty),* $(,)?],
        tables: [$($table:ty),* $(,)?],
        dispatch: $dispatch:expr $(,)?
    ) => {
        /// The module's dispatcher, as the runtime takes it: a request the
        /// client says was withdrawn is the runtime's to drop.
        pub fn __dispatcher(message: $crate::Incoming) -> $crate::LocalFuture<$crate::Result<::std::vec::Vec<u8>>> {
            if $crate::live::withdrawn(&message) {
                return ::std::boxed::Box::pin(async { ::core::result::Result::Ok(::std::vec::Vec::new()) });
            }
            ::std::boxed::Box::pin(($dispatch)(message))
        }

        $crate::__export_rest! {
            contract: $crate::CONTRACT_STREAMS,
            interfaces: [$($interface),*],
            tables: [$($table),*],
        }
    };
    // `contract: 6` is said and what follows it is not the three parts:
    // the number is right, so the words are about the rest. (Without this
    // arm such a source fell to the next one and was told to write the
    // `contract: 6` it has.)
    (
        contract: 6,
        $($rest:tt)*
    ) => {
        ::core::compile_error!(
            "export!: `contract: 6` is right; after it come `interfaces: [..]`, \
             `tables: [..]` and `dispatch: ..`, each once and in that order, and \
             one of them is missing, misspelled or out of place"
        );
    };
    (
        contract: $other:literal,
        $($rest:tt)*
    ) => {
        ::core::compile_error!(
            "export!: a module that answers more than once says `contract: 6` \
             (psibase_client_plugin::CONTRACT_STREAMS); no other number is a \
             contract of this library, and a module that does not names none"
        );
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __export_rest {
    (
        contract: $contract:expr,
        interfaces: [$($interface:ty),*],
        tables: [$($table:ty),*],
    ) => {
        /// The contract this module is of: what its export `contract` says.
        pub const __CONTRACT: u32 = $contract;

        /// What the export `contract` answers: the module's own number,
        /// or the one THIS BUILD says in its place
        /// (`PSIBASE_CLIENT_CONTRACT`, for the test of a client refusing
        /// a module it does not know). Worked out as the module is built:
        /// an override that is no number, or is not above every contract
        /// of this library, does not compile (see `__said_contract`).
        pub const __CONTRACT_SAID: u32 = $crate::__said_contract(
            __CONTRACT,
            ::core::option_env!("PSIBASE_CLIENT_CONTRACT"),
        );

        /// The packed schema: the interfaces with their argument lists, and
        /// the tables' row types as `table.<Name>`.
        pub fn __schema() -> ::std::vec::Vec<u8> {
            let mut builder = ::psio::pssz::schema_ir::SchemaBuilder::new();
            $(
                if let Err(e) = builder.insert_interface::<$interface>() {
                    panic!("schema: {e}");
                }
                if let Err(e) = builder.insert_argument_lists::<$interface>() {
                    panic!("schema: {e}");
                }
            )*
            $(
                if let Err(e) = builder.insert_named::<$table>(::std::format!(
                    "table.{}",
                    <$table as $crate::table::Row>::NAME
                )) {
                    panic!("schema: table {}: {e}", <$table as $crate::table::Row>::NAME);
                }
            )*
            ::psio::to_pssz(&builder.finish())
        }

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn alloc(len: usize) -> *mut u8 {
            $crate::rt::alloc(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub unsafe extern "C" fn deliver(ptr: *mut u8, len: usize) {
            $crate::rt::deliver_raw(ptr, len, __dispatcher)
        }

        /// The version of the contract this module was built for.
        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn contract() -> u32 {
            __CONTRACT_SAID
        }

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub unsafe extern "C" fn schema(out: *mut u8) -> usize {
            $crate::rt::schema_raw(out, &__schema())
        }
    };
}
