use crate::Desk;

pub trait Read {
    fn desk(&self) -> Desk;
}
pub struct Query(pub Box<dyn Read>);
#[psio::graphql_object]
impl Query {
    /// The newest 64 campaigns and newest 64 public receipts.
    fn desk(&self) -> Desk {
        self.0.desk()
    }
}
