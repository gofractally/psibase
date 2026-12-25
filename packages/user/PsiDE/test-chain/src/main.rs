//! SDK maintainers use this small program to refresh the editable script
//! after intentionally adopting a new native reference. Needs no file access.
fn main() {
    print!(
        "{}",
        pside_test_chain::generate_script().expect("read the native transactions")
    );
}
