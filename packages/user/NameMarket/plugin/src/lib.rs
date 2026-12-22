#[cfg(target_family = "wasm")]
#[allow(warnings)]
mod bindings;

#[cfg(any(target_family = "wasm", test))]
mod logic;

#[cfg(target_family = "wasm")]
mod plugin;
