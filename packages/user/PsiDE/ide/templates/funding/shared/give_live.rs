use psio::GraphqlObject;

/// Public campaign with a human-readable account name.
#[derive(Clone, Default, GraphqlObject)]
pub struct Campaign {
    pub id: u32,
    pub owner: String,
    pub title: String,
    pub story: String,
    pub goal: u64,
    pub raised: u64,
    pub closed: bool,
}

#[derive(Clone, Default, GraphqlObject)]
pub struct Receipt {
    pub id: u32,
    pub campaign: u32,
    pub donor: String,
    pub amount: u64,
}

#[derive(Clone, Default, GraphqlObject)]
pub struct Desk {
    pub user: String,
    pub precision: u8,
    pub campaigns: Vec<Campaign>,
    pub receipts: Vec<Receipt>,
}

pub struct Root(pub Desk);
#[psio::graphql_object(name = "Query")]
impl Root {
    /// Confirmed campaigns and contributions, newest first.
    fn desk(&self) -> Desk {
        self.0.clone()
    }
}
