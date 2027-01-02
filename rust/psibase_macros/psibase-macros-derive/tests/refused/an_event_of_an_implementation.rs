use psibase_macros_derive::service;

#[service(name = "kept", interface = "kept_interface::service")]
mod service {
    #[event(history)]
    fn stored(n: u64) {}
}

fn main() {}
