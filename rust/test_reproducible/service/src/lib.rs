/// Uses both versions of `dup`, with the same generic of each at the same
/// type: two crates of one name whose symbols differ only by the crate's id.
#[psibase::service(name = "repro-dup")]
mod service {
    #[action]
    fn describe(values: Vec<u32>, names: Vec<String>) -> String {
        format!(
            "{} {} {} {}",
            dup_one::describe(&values),
            dup_two::describe(&values),
            dup_one::describe(&names),
            dup_two::describe(&names),
        )
    }
}
