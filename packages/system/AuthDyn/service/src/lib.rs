#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::services::auth_dyn::int_wrapper;
    use psibase::services::transact::ServiceMethod;
    use psibase::{
        services::auth_dyn::policy::DynamicAuthPolicy, AccountNumber, ServiceWrapper, Table,
    };

    #[table(name = "ManagementTable", index = 0)]
    #[derive(
        SimpleObject,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Management {
        #[primary_key]
        pub account: AccountNumber,
        pub manager: AccountNumber,
    }

    impl Management {
        #[secondary_key(1)]
        fn by_manager(&self) -> (AccountNumber, AccountNumber) {
            (self.manager, self.account)
        }

        fn new(account: AccountNumber, manager: AccountNumber) -> Self {
            Self { account, manager }
        }

        pub fn get(account: AccountNumber) -> Option<Self> {
            ManagementTable::read().get_index_pk().get(&account)
        }

        pub fn get_assert(account: AccountNumber) -> Self {
            Self::get(account).expect("failed to find management")
        }

        pub fn has_policy(&self) -> bool {
            int_wrapper::call_to(self.manager).has_policy(self.account)
        }

        pub fn dynamic_policy(&self, service_method: Option<ServiceMethod>) -> DynamicAuthPolicy {
            int_wrapper::call_to(self.manager).get_policy(self.account, service_method)
        }

        pub fn set(account: AccountNumber, policy: AccountNumber) -> Self {
            let instance = Self::new(account, policy);
            instance.save();
            instance
        }

        pub fn assert_has_policy(&self) {
            assert!(
                self.has_policy(),
                "management service does not support user",
            )
        }

        fn save(&self) {
            ManagementTable::read_write().put(self).unwrap();
        }
    }
}

#[psibase::service(name = "auth-dyn", tables = "tables", recursive = true)]
pub mod service {
    use crate::tables::Management;
    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::services::transact::ServiceMethod;
    use psibase::*;

    /// (A numbered name of this service's own, `auth-dyn+1` to
    /// `auth-dyn+255`, is refused here in the words `accounts` has for a
    /// numbered name: `accounts` lets a base make its numbered names, and
    /// the base it would see is this service, whoever asked.)
    #[action]
    #[allow(non_snake_case)]
    fn newAccount(account: AccountNumber) {
        create(account, None)
    }

    #[action]
    #[allow(non_snake_case)]
    fn newNamed(name: String) {
        let id = AccountNumber::from_exact(&name).expect("invalid account name");
        assert!(
            is_account_name(&name) && id.is_hashed(),
            "expected a hashed account name"
        );
        create(id, Some(name))
    }

    fn create(account: AccountNumber, spelling: Option<String>) {
        // A numbered name is its base's to make: `accounts` asks that the
        // sender be the base, and the sender it sees here is this service.
        // So a numbered name of this service's own would be made for
        // whoever asks. It is nobody's to make here.
        if account.is_subaccount() && account.base() == Wrapper::SERVICE {
            abort_message("Subaccounts can only be created by the primary account");
        }
        if let Some(management) = Management::get(account) {
            // Idempotency safety: if management already exists, only the current
            // manager may call this again — prevents other callers from being
            // misled into thinking they now manage the account.
            assert_eq!(
                management.manager,
                get_sender(),
                "new manager conflicts with pre-existing manager",
            );
        } else {
            Management::set(account, get_sender());
        }
        let mode = services::accounts::NewAccountMode::MatchExisting;
        if let Some(name) = spelling {
            Accounts::call().newNamed(name, Wrapper::SERVICE, mode);
        } else {
            Accounts::call().newAccount(account, Wrapper::SERVICE, mode);
        }
    }

    #[action]
    fn set_mgmt(account: AccountNumber, manager: AccountNumber) {
        assert!(Accounts::call().exists(account), "account does not exist");

        let sender = get_sender();
        let existing_management = Management::get(account);
        if let Some(existing_management) = existing_management {
            assert_eq!(
                sender, existing_management.manager,
                "existing managements must be updated by management account",
            )
        } else {
            assert!(
                Accounts::call().exists(manager),
                "manager account does not exist",
            );
            assert_eq!(
                sender, account,
                "new policies must be created by user account",
            );
        }

        let management = Management::set(account, manager);
        management.assert_has_policy();
    }

    #[action]
    #[allow(non_snake_case)]
    #[allow(unused_variables)]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        abort_message(&format!(
            "Account {} can only be exercised through staged transactions.",
            sender.to_string()
        ))
    }

    #[action]
    #[allow(non_snake_case)]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        Management::get_assert(sender)
            .dynamic_policy(method)
            .authorizers
            .into_iter()
            .map(|authorizer| authorizer.account)
            .collect()
    }

    #[action]
    #[allow(non_snake_case)]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        is_auth(sender, authorizers, method, true)
    }

    #[action]
    #[allow(non_snake_case)]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        is_auth(sender, rejecters, method, false)
    }

    fn is_auth(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
        is_approval: bool,
    ) -> bool {
        let policy = Management::get_assert(sender).dynamic_policy(method);
        assert_ne!(policy.threshold, 0, "multi auth threshold cannot be 0");

        let total_possible_weight = policy.authorizers.iter().fold(0u8, |acc, authorizer| {
            acc.checked_add(authorizer.weight).unwrap()
        });

        if policy.threshold > total_possible_weight {
            return !is_approval;
        }

        let required_weight = if is_approval {
            policy.threshold
        } else {
            total_possible_weight - policy.threshold + 1
        };

        let total_weight_approved = policy
            .authorizers
            .into_iter()
            .filter(|authorizer| authorizers.contains(&authorizer.account))
            .fold(0u8, |acc, authorizer| {
                acc.checked_add(authorizer.weight).unwrap()
            });

        total_weight_approved >= required_weight
    }

    #[action]
    #[allow(non_snake_case)]
    fn canAuthUserSys(user: AccountNumber) {
        let management = Management::get(user).expect("no manager set for user");
        management.assert_has_policy();
    }
}

#[cfg(test)]
mod tests;
