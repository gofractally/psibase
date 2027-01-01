use nft_interface::{self as service, NID};
use psibase::AccountNumber;
use serde::Deserialize;
use serde_aux::field_attributes::deserialize_number_from_string;

#[derive(Deserialize, psio::GraphqlObject)]
#[graphql(complex)]
pub struct OwnerChangeEvent {
    #[serde(rename = "nftId", deserialize_with = "deserialize_number_from_string")]
    nft_id: NID,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    #[graphql(skip)]
    action: u8,
    account: AccountNumber,
    counter_party: AccountNumber,
    /// The text of the memo.
    memo: String,
}

#[psio::graphql_object(complex)]
impl OwnerChangeEvent {
    pub fn action(&self) -> String {
        match self.action {
            service::MINTED => "minted".to_string(),
            service::BURNED => "burned".to_string(),
            service::CREDITED => "credited".to_string(),
            service::DEBITED => "debited".to_string(),
            service::UNCREDITED => "uncredited".to_string(),
            _ => "unknown".to_string(),
        }
    }
}
