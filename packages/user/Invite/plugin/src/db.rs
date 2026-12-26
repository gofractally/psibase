use crate::*;

use psibase_plugin::host::store::*;

use crate::bindings::base64::plugin as base64;
use crate::read::{invite_of, NotRead};
use crate::token::{self, Device, Kept, Sealed};
use crate::types::CurrentDetailsResponse;

/// THIS DEVICE, AS token.rs ASKS FOR IT: the host's decoders and keys, the
/// plugin's query service and the four buckets. What a link's text and a kept
/// record come to is decided there, and under a test; nothing here stops on
/// either.
pub struct InviteTokensTable {}
impl InviteTokensTable {
    fn bucket(kept: Kept) -> Bucket {
        let (mode, duration) = match kept {
            // The tokens of imported invites
            Kept::Tokens => (DbMode::Transactional, StorageDuration::Session),
            // Details about this device's interactions with invites.
            Kept::Noted => (DbMode::Transactional, StorageDuration::Persistent),
            // Details about an invite that don't change, but that don't need
            // to be preserved indefinitely.
            Kept::Opened => (DbMode::NonTransactional, StorageDuration::Session),
            // Details about an invite that can change at any time based on
            // the actions of others. Lasts in local storage only for this
            // call context.
            Kept::Left => (DbMode::NonTransactional, StorageDuration::Ephemeral),
        };
        Bucket::new(Database { mode, duration }, kept.bucket())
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
}

impl Device for InviteTokensTable {
    type Failed = Error;

    fn sender(&self) -> String {
        host::client::get_sender()
    }

    fn active_app(&self) -> String {
        host::client::get_active_app()
    }

    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn decode_url(&self, text: &str) -> Option<Vec<u8>> {
        base64::url::decode(text).ok()
    }

    fn decode_standard(&self, text: &str) -> Option<Vec<u8>> {
        base64::standard::decode(text).ok()
    }

    fn open(&self, key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let key = aes::types::Key {
            strength: aes::types::Strength::Aes128,
            key_data: key.to_vec(),
        };
        aes::with_key::decrypt(&key, sealed, &[]).ok()
    }

    // (The host answers with the public key of text that is a private key,
    // and with an error for any other; it keeps nothing.)
    fn is_key(&self, text: &str) -> bool {
        host::crypto::pub_from_priv(&text.to_string()).is_ok()
    }

    fn read_sealed(&mut self, invite_id: u32) -> Result<Option<Sealed>, Error> {
        let answer = Self::read_invite::<FixedDetailsResponse>(invite_id, "secret expiryDate")?;
        Ok(answer.map(|answer| Sealed {
            secret: answer.secret,
            expiry_date: answer.expiryDate,
        }))
    }

    fn read_left(&mut self, invite_id: u32) -> Result<Option<u16>, Error> {
        let answer = Self::read_invite::<CurrentDetailsResponse>(invite_id, "numAccounts")?;
        Ok(answer.map(|answer| answer.numAccounts))
    }

    fn get(&self, kept: Kept, name: &str) -> Option<Vec<u8>> {
        Self::bucket(kept).get(name)
    }

    fn set(&mut self, kept: Kept, name: &str, value: &[u8]) {
        Self::bucket(kept).set(name, value);
    }

    fn delete(&mut self, kept: Kept, name: &str) {
        Self::bucket(kept).delete(name);
    }
}

// (In each of these, `Err` is a link that does not read or does not open
// its invite, or a read of the invite that failed: none of them answers "no
// invite", or "not valid", for an invite that was not read.)
impl InviteTokensTable {
    /// The id of the invite that a link's text names.
    pub fn invite_id_of(link: &str) -> Result<u32, Error> {
        Ok(token::token_of(&Self {}, link)?.invite_id)
    }

    /// `None`: the invite cannot be used on this device any more.
    pub fn import(link: &str) -> Result<Option<u32>, Error> {
        token::import(&mut Self {}, link)
    }

    pub fn active_invite_id() -> Result<Option<u32>, Error> {
        token::active_id(&mut Self {})
    }

    pub fn active_can_create_account() -> Result<bool, Error> {
        token::can_create(&mut Self {})
    }

    // (In these three, there being no active invite is the plugin's error
    // too, `NoActiveInvite`: it stopped the plugin.)
    pub fn account_created() -> Result<(), Error> {
        token::note_created(&mut Self {})
    }

    pub fn accepted() -> Result<(), Error> {
        token::note_accepted(&mut Self {})
    }

    /// The key of the active invite's credential.
    pub fn active_credential_key() -> Result<String, Error> {
        token::credential_key(&mut Self {})
    }

    pub fn reject_active() -> Result<(), Error> {
        token::reject_active(&mut Self {})
    }
}
