// No argument: the service's schema. `ui-events`: its UI-events document.
// `query`: the schema of its GraphQL queries. (Nothing when it declares
// none.)
fn main() {
    let asked = std::env::args().nth(1);
    if asked.as_deref() == Some("query") {
        service::service_wasm_interface::psibase::print_query_schema_impl::<
            service::service_wasm_interface::Wrapper,
        >()
    } else if asked.as_deref() == Some("ui-events") {
        service::service_wasm_interface::psibase::print_ui_events_schema_impl::<
            service::service_wasm_interface::Wrapper,
        >()
    } else {
        service::service_wasm_interface::psibase::print_schema_impl::<
            service::service_wasm_interface::Wrapper,
        >()
    }
}

mod psibase_tester_polyfill {
    #![allow(non_snake_case)]

    use psibase::native_raw::KvHandle;
    use psibase::tester;
    use psibase::tester_raw;
    use psibase::{DbId, KvMode};
    use service::service_wasm_interface::psibase;

    // The host functions of the new host API, as the service macro's own
    // tester polyfill has them (psibase_macros, gen_polyfill): the two
    // lists are the same.
    #[no_mangle]
    pub unsafe extern "C" fn getResult(_dest: *mut u8, _dest_size: i32, _offset: u32) -> i64 {
        panic!("getResult not supported in tester");
    }

    #[no_mangle]
    pub unsafe extern "C" fn writeConsole(message: *const u8, len: u32) {
        print!(
            "{}",
            std::str::from_utf8(std::slice::from_raw_parts(message, len as usize)).unwrap()
        );
    }

    #[no_mangle]
    pub unsafe extern "C" fn abortMessage(message: *const u8, len: u32) -> ! {
        tester_raw::abortMessage(message, len)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvOpen(
        db: DbId,
        key: *const u8,
        key_len: u32,
        mode: KvMode,
    ) -> KvHandle {
        tester::polyfill::kvOpen(db, key, key_len, mode)
    }

    #[no_mangle]
    pub unsafe extern "C" fn psibase_proxy_kv_open(
        db: DbId,
        key: *const u8,
        key_len: u32,
        mode: KvMode,
    ) -> KvHandle {
        tester::polyfill::kvOpen(db, key, key_len, mode)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvOpenAt(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        mode: KvMode,
    ) -> KvHandle {
        tester::polyfill::kvOpenAt(db, key, key_len, mode)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvClose(handle: KvHandle) {
        tester::polyfill::kvClose(handle)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvGet(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        dest: *mut u8,
        dest_size: i32,
        offset: u32,
    ) -> i64 {
        tester::polyfill::kvGet(db, key, key_len, dest, dest_size, offset)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvScan(
        db: KvHandle,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        dest: *mut u8,
        dest_size: i32,
        max_rows: u32,
        max_value: u32,
    ) -> i64 {
        tester::polyfill::kvScan(
            db, lower, lower_len, upper, upper_len, flags, dest, dest_size, max_rows, max_value,
        )
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvRemoveRange(
        db: KvHandle,
        lower: *const u8,
        lower_len: u32,
        upper: *const u8,
        upper_len: u32,
        flags: u32,
        max_rows: u32,
    ) -> i64 {
        tester::polyfill::kvRemoveRange(db, lower, lower_len, upper, upper_len, flags, max_rows)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvPut(
        db: KvHandle,
        key: *const u8,
        key_len: u32,
        value: *const u8,
        value_len: u32,
        flags: u32,
    ) -> i64 {
        tester::polyfill::kvPut(db, key, key_len, value, value_len, flags)
    }

    #[no_mangle]
    pub unsafe extern "C" fn kvRemove(db: KvHandle, key: *const u8, key_len: u32) {
        tester::polyfill::kvRemove(db, key, key_len)
    }

    #[no_mangle]
    pub unsafe extern "C" fn setRetval(_retval: *const u8, _len: u32) {
        panic!("setRetval not supported in tester");
    }
    #[no_mangle]
    pub unsafe extern "C" fn call(
        _sender: u64,
        _service: u64,
        _method: u64,
        _args: *const u8,
        _args_len: u32,
        _flags: u64,
        _dest: *mut u8,
        _dest_size: i32,
    ) -> i64 {
        panic!("call not supported in tester");
    }
}
