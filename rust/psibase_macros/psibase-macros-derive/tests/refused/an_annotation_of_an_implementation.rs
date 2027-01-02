use psibase_macros_derive::service;

#[service(name = "kept", interface = "kept_interface::service")]
mod service {
    #[action]
    #[psio(positional)]
    fn put(n: u64) {}
}

fn main() {}
