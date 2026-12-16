#[cfg(test)]
mod tests {
    /// The package as built: its service, its site's files and both of its scripts (the store's listing).
    #[psibase::test_case(packages("Teams"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }
}
