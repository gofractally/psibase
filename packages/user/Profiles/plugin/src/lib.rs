#[allow(warnings)]
mod bindings;

use bindings::{
    accounts::query::api::get_account,
    exports::profiles::plugin::{
        api::Guest as Api, contacts::Contact, contacts::Guest as Contacts,
    },
    host::accounts::api::get_current_user,
    host::{self, types::types::Error},
    permissions,
    profiles::plugin::types::{Avatar, Profile as PluginProfile},
    transact::plugin::api::add_action_to_transaction,
};

mod errors;
use errors::ErrorType;

mod contact_table;

use crate::trust::*;
use contact_table::ContactTable;

psibase::define_trust! {
    descriptions {
        Low => "
            - Manage (add and remove) contacts
        ",
        Medium => "
            - Update your profile
        ",
        High => "
            - Read all your contacts
        ",
    }
    functions {
        None => [],
        Low => [set, remove],
        Medium => [set_profile],
        High => [get],
    }
}

struct ProfilesPlugin;

fn check_account_exists(account: &str) -> Result<(), Error> {
    get_account(account)?
        .ok_or(ErrorType::NoAccountFound(account.to_string()).into())
        .map(|_| ())
}

fn user() -> Result<String, Error> {
    get_current_user().ok_or(ErrorType::NoUserLoggedIn().into())
}

impl Contacts for ProfilesPlugin {
    fn set(contact: Contact, overwrite: bool) -> Result<(), Error> {
        assert_authorized_with_whitelist(FunctionName::set, vec![])?;
        check_account_exists(&contact.account)?;

        ContactTable::new(user()?).set(contact, overwrite)
    }

    fn remove(account: String) -> Result<(), Error> {
        assert_authorized_with_whitelist(FunctionName::remove, vec![])?;
        check_account_exists(&account)?;

        ContactTable::new(user()?).remove(&account)
    }

    fn get() -> Result<Vec<Contact>, Error> {
        assert_authorized_with_whitelist(FunctionName::get, vec![])?;

        let contacts = ContactTable::new(user()?).get_contacts();

        Ok(contacts
            .into_iter()
            .map(|c| Contact {
                account: c.account.to_string(),
                nickname: c.nickname,
                email: c.email,
                phone: c.phone,
            })
            .collect())
    }
}

impl Api for ProfilesPlugin {
    fn set_profile(profile: PluginProfile) -> Result<(), Error> {
        assert_authorized_with_whitelist(FunctionName::set_profile, vec![])?;

        let packed_profile_args = psio::to_pssz(&profiles::action_structs::setProfile {
            display_name: profile.display_name.unwrap_or_default(),
            bio: profile.bio.unwrap_or_default(),
        });

        add_action_to_transaction(
            <profiles::action_structs::setProfile as psio::interface::Method>::NAME,
            &packed_profile_args,
        )
    }

    // An account's picture is a file of its own files, which the Files
    // app's plugin writes for the Profile app's page
    // (gofractally/psibase#2524): the service has no action for it, and
    // this plugin, which builds transactions of the service's actions,
    // cannot set or remove one.
    fn upload_avatar(_avatar: Avatar) -> Result<(), Error> {
        Err(ErrorType::PictureIsAFile().into())
    }

    fn remove_avatar() -> Result<(), Error> {
        Err(ErrorType::PictureIsAFile().into())
    }

    fn has_read_permission() -> bool {
        permissions::plugin::api::has_auth(
            &host::client::api::get_sender(),
            permissions::plugin::types::TrustLevel::High,
            &[],
        )
    }
}

bindings::export!(ProfilesPlugin with_types_in bindings);
