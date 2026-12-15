#[crate::service(name = "registry", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn setMetadata(
        name: String,
        short_description: String,
        long_description: String,
        icon: String,
        icon_mime_type: String,
        tags: Vec<String>,
    ) {
        unimplemented!()
    }

    #[action]
    fn publish() {
        unimplemented!()
    }

    #[action]
    fn unpublish() {
        unimplemented!()
    }

    #[event(history)]
    pub fn appStatusChanged(app_account_id: crate::AccountNumber, status: u32) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
