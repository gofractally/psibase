#[psibase::service(name = "wasmpow+1")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::{Error, Object, Result, SimpleObject};
    use psibase::{serve_graphql, AccountNumber, HttpReply, HttpRequest, ServiceWrapper};

    #[derive(SimpleObject)]
    struct Challenge {
        ticket: String,
        seed: String,
        parent: String,
        anchor: String,
        pow_height: String,
        difficulty: u8,
        round: String,
        expires_at: String,
        active: bool,
        epoch: String,
        target_shares_per_block: u32,
        token: u32,
        owner_sequence: String,
        block_num: u32,
    }

    #[derive(SimpleObject)]
    struct Reward {
        epoch: String,
        owner: AccountNumber,
        shares: String,
        total_shares: String,
        closed: bool,
        claimed: bool,
        claimable_units: String,
        token: u32,
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[derive(SimpleObject)]
    struct PowBlock {
        height: String,
        round: String,
        chain_id: String,
        anchor: String,
        parent: String,
        seed: String,
        difficulty: u8,
        ticket: String,
        owner: AccountNumber,
        sequence: String,
        nonce: String,
        digest: String,
    }

    impl From<wasmpow::tables::PowBlock> for PowBlock {
        fn from(block: wasmpow::tables::PowBlock) -> Self {
            Self {
                height: block.height.to_string(),
                round: block.round.to_string(),
                chain_id: hex(&block.chainId),
                anchor: hex(&block.anchor),
                parent: hex(&block.parent),
                seed: hex(&block.seed),
                difficulty: block.difficulty,
                ticket: hex(&block.ticket()),
                owner: block.winner.owner,
                sequence: block.winner.sequence.to_string(),
                nonce: block.winner.nonce.to_string(),
                digest: hex(&block.winner.digest),
            }
        }
    }

    struct Query;

    #[Object]
    impl Query {
        async fn pow_head(&self) -> Option<PowBlock> {
            wasmpow::Wrapper::call().powHead().map(Into::into)
        }

        async fn pow_block(&self, height: String) -> Result<Option<PowBlock>> {
            let height = height
                .parse::<u64>()
                .map_err(|_| Error::new("invalid POW height"))?;
            Ok(wasmpow::Wrapper::call().powBlock(height).map(Into::into))
        }

        async fn challenge(&self, owner: AccountNumber) -> Option<Challenge> {
            let view = wasmpow::Wrapper::call().challenge(owner)?;
            Some(Challenge {
                ticket: hex(&view.claimData),
                seed: hex(&view.seed),
                parent: hex(&view.parent),
                anchor: hex(&view.anchor),
                pow_height: view.powHeight.to_string(),
                difficulty: view.difficulty,
                round: view.round.to_string(),
                expires_at: view.expiresAt.to_string(),
                active: view.active,
                epoch: view.rewardEpoch.to_string(),
                target_shares_per_block: view.targetSharesPerBlock,
                token: view.token,
                owner_sequence: view.ownerSequence.to_string(),
                block_num: view.currentBlock,
            })
        }

        async fn reward(&self, owner: AccountNumber, epoch: String) -> Result<Option<Reward>> {
            let epoch: u64 = epoch
                .parse()
                .map_err(|_| Error::new("invalid reward epoch"))?;
            Ok(wasmpow::Wrapper::call()
                .reward(owner, epoch)
                .map(|view| Reward {
                    epoch: view.epoch.to_string(),
                    owner: view.owner,
                    shares: view.shares.to_string(),
                    total_shares: view.totalShares.to_string(),
                    closed: view.closed,
                    claimed: view.claimed,
                    claimable_units: view.claimableUnits.to_string(),
                    token: view.token,
                }))
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}
