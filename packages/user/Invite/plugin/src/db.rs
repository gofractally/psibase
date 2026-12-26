use crate::*;

use psibase_plugin::host::store::*;

use crate::bindings::base64::plugin as base64;
use crate::read::{invite_of, NotRead};
use crate::types::CurrentDetailsResponse;

pub struct InviteTokensTable {}
impl InviteTokensTable {
    // The details of imported invite tokens
    fn invite_tokens() -> Bucket {
        Bucket::new(
            Database {
                mode: DbMode::Transactional,
                duration: StorageDuration::Session,
            },
            "invites",
        )
    }

    // Details about this device's interactions with invites.
    fn device_history() -> Bucket {
        Bucket::new(
            Database {
                mode: DbMode::Transactional,
                duration: StorageDuration::Persistent,
            },
            "device-memory",
        )
    }

    // Details about an invite that don't change, but that don't need to be
    // preserved indefinitely.
    fn fixed_details() -> Bucket {
        Bucket::new(
            Database {
                mode: DbMode::NonTransactional,
                duration: StorageDuration::Session,
            },
            "fixed",
        )
    }

    // Details about an invite that can change at any time based on the
    // actions of others. Lasts in local storage only for this call context.
    fn current_details() -> Bucket {
        Bucket::new(
            Database {
                mode: DbMode::NonTransactional,
                duration: StorageDuration::Ephemeral,
            },
            "current",
        )
    }

    /// THE ONE READ OF AN INVITE FROM THE QUERY SERVICE: the `fields` of
    /// invite `invite_id`. None: the service answers that there is no such
    /// invite. A READ THAT FAILED IS THE PLUGIN'S ERROR, in the words it
    /// failed with (read.rs): it is not "no such invite", and it does not
    /// stop the plugin.
    fn read_invite<T: serde::de::DeserializeOwned>(
        invite_id: u32,
        fields: &str,
    ) -> Result<Option<T>, Error> {
        let query = format!("query {{ inviteById(inviteId: {invite_id}) {{ {fields} }} }}");
        let answer = host::server::post_graphql_get_json(&query).map_err(|error| error.message);
        Ok(invite_of(answer).map_err(|NotRead(why)| QueryError(why))?)
    }

    fn get_current_details(invite_id: u32) -> Result<Option<CurrentDetailsResponse>, Error> {
        if let Some(cached) = Self::current_details().get(&invite_id.to_string()) {
            return Ok(Some(
                psio::from_pssz::<CurrentDetailsResponse>(&cached).unwrap(),
            ));
        }

        let Some(current_details) =
            Self::read_invite::<CurrentDetailsResponse>(invite_id, "numAccounts")?
        else {
            return Ok(None);
        };
        Self::current_details().set(&invite_id.to_string(), &psio::to_pssz(&current_details));
        Ok(Some(current_details))
    }

    fn get_fixed_details(invite_id: u32, sym_key: Vec<u8>) -> Result<Option<FixedDetails>, Error> {
        if let Some(cached) = Self::fixed_details().get(&invite_id.to_string()) {
            return Ok(Some(psio::from_pssz::<FixedDetails>(&cached).unwrap()));
        }

        let Some(response) =
            Self::read_invite::<FixedDetailsResponse>(invite_id, "secret expiryDate")?
        else {
            return Ok(None);
        };

        let cred_key = aes::with_key::decrypt(
            &aes::types::Key {
                strength: aes::types::Strength::Aes128,
                key_data: sym_key,
            },
            base64::standard::decode(&response.secret)
                .unwrap()
                .as_slice(),
            &[],
        )
        .unwrap();

        let fixed_details = FixedDetails {
            expiry_date: response.expiryDate,
            private_key: String::from_utf8(cred_key).unwrap(),
        };
        Self::fixed_details().set(&invite_id.to_string(), &psio::to_pssz(&fixed_details));
        Ok(Some(fixed_details))
    }

    fn delete_fixed_details(invite_id: u32) {
        Self::fixed_details().delete(&invite_id.to_string());
    }

    /// Whether the invite can still be used on this device. An invite
    /// that COULD NOT BE READ is not "not valid": it is the read's error.
    fn is_valid(invite_id: u32, sym_key: &Vec<u8>) -> Result<bool, Error> {
        if let Some(invite_local) = Self::device_history().get(&invite_id.to_string()) {
            let invite_local = psio::from_pssz::<DeviceDetails>(&invite_local).unwrap();
            if invite_local.accepted || invite_local.rejected {
                // Already accepted or rejected
                return Ok(false);
            }
        }

        let Some(details) = Self::get_fixed_details(invite_id, sym_key.to_vec())? else {
            // Invite dne
            return Ok(false);
        };
        let expiry = DateTime::parse_from_rfc3339(&details.expiry_date)
            .unwrap()
            .with_timezone(&Utc);

        // Invite expired
        Ok(expiry > Utc::now())
    }

    pub fn decode_invite_token(token: String) -> Result<(u32, Vec<u8>), Error> {
        let data = base64::url::decode(&token)?;
        assert!(data.len() == 20, "invalid token");
        let invite_id = u32::from_le_bytes(data[..4].try_into().unwrap());
        let symmetric_key = &data[4..];

        Ok((invite_id, symmetric_key.to_vec()))
    }

    // (In each of these, `Err` is a read of the invite that failed: none
    // of them answers "no invite", or "not valid", for an invite that was
    // not read.)
    pub fn import(token: String) -> Result<Option<u32>, Error> {
        let (invite_id, sym_key) = Self::decode_invite_token(token.to_string()).unwrap();
        if !Self::is_valid(invite_id, &sym_key)? {
            Self::delete_fixed_details(invite_id);
            return Ok(None);
        }
        Self::invite_tokens().set(&host::client::get_sender(), token.as_bytes());
        Ok(Some(invite_id))
    }

    fn get_active_token() -> Result<Option<(u32, Vec<u8>)>, Error> {
        let Some(token) = Self::invite_tokens()
            .get(&host::client::get_active_app())
            .map(|data| String::from_utf8(data).unwrap())
        else {
            return Ok(None);
        };
        let (invite_id, sym_key) = Self::decode_invite_token(token)?;
        if !Self::is_valid(invite_id, &sym_key)? {
            return Ok(None);
        }
        Ok(Some((invite_id, sym_key)))
    }

    pub fn active_invite_id() -> Result<Option<u32>, Error> {
        Ok(Self::get_active_token()?.map(|(invite_id, _)| invite_id))
    }

    pub fn active_can_create_account() -> Result<bool, Error> {
        let Some(invite_id) = Self::active_invite_id()? else {
            return Ok(false);
        };

        if let Some(device) = Self::device_history().get(&invite_id.to_string()) {
            let device = psio::from_pssz::<DeviceDetails>(&device).unwrap();
            if device.account_created {
                return Ok(false);
            }
        }

        Ok(Self::get_current_details(invite_id)?.is_some_and(|details| details.numAccounts > 0))
    }

    // (In these three, there being no active invite is the plugin's error
    // too, `NoActiveInvite`: it stopped the plugin.)
    pub fn account_created() -> Result<(), Error> {
        let invite_id = Self::active_invite_id()?.ok_or(NoActiveInvite)?;
        let mut device = Self::device_history()
            .get(&invite_id.to_string())
            .map(|d| psio::from_pssz::<DeviceDetails>(&d).unwrap())
            .unwrap_or_default();
        device.account_created = true;
        Self::device_history().set(&invite_id.to_string(), &psio::to_pssz(&device));
        Ok(())
    }

    pub fn accepted() -> Result<(), Error> {
        let invite_id = Self::active_invite_id()?.ok_or(NoActiveInvite)?;
        let mut device = Self::device_history()
            .get(&invite_id.to_string())
            .map(|d| psio::from_pssz::<DeviceDetails>(&d).unwrap())
            .unwrap_or_default();
        device.accepted = true;
        Self::device_history().set(&invite_id.to_string(), &psio::to_pssz(&device));
        Ok(())
    }

    /// The key of the active invite's credential. An invite that the service
    /// says is not there any more is `InviteNotValid`.
    pub fn active_credential_key() -> Result<String, Error> {
        let (invite_id, sym_key) = Self::get_active_token()?.ok_or(NoActiveInvite)?;
        let details = Self::get_fixed_details(invite_id, sym_key)?.ok_or(InviteNotValid)?;
        Ok(details.private_key)
    }

    pub fn reject_active() -> Result<(), Error> {
        let Some((invite_id, _)) = Self::get_active_token()? else {
            return Ok(());
        };
        Self::delete_fixed_details(invite_id);

        let mut device = Self::device_history()
            .get(&invite_id.to_string())
            .map(|d| psio::from_pssz::<DeviceDetails>(&d).unwrap())
            .unwrap_or_default();
        device.rejected = true;
        Self::device_history().set(&invite_id.to_string(), &psio::to_pssz(&device));
        Ok(())
    }
}
