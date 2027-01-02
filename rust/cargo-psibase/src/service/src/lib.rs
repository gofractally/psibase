// This module is linked to the service rlib to create a cdylib

#[no_mangle]
pub unsafe extern "C" fn called(
    sender: u64,
    service: u64,
    method: u64,
    args: *mut u8,
    args_len: u32,
) {
    service::service_wasm_interface::called(sender, service, method, args, args_len)
}

extern "C" {
    fn __wasm_call_ctors();
}

#[no_mangle]
pub unsafe extern "C" fn start(this_service: u64) {
    __wasm_call_ctors();
    service::service_wasm_interface::start(this_service)
}

#[no_mangle]
pub unsafe extern "C" fn psibase_proxy_kv_open_impl(
    db: u32,
    prefix: *const u8,
    prefix_len: u32,
    mode: u8,
) -> u32 {
    service::service_wasm_interface::psibase_service::psibase_proxy_kv_open_impl(
        db, prefix, prefix_len, mode,
    )
}

// Keep in sync with WRAPPER_SECTIONS of cargo-psibase, which writes the file.
include!("../sections.rs");
