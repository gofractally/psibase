//! `auth-nft`: whoever owns an NFT controls an account (PROTOTYPE,
//! gofractally/psibase#2536).
//!
//! An account comes under this service by `bind(owner)`: this service
//! MINTS a control NFT for it and hands it to the account's first owner.
//! When a transaction is sent as the account, the NFT's owner is read from
//! `nft` at that moment and that owner's own auth service is asked to
//! accept the transaction's claims (as `auth-delg` asks its owner).
//! Handing the NFT on hands the account on: nobody sends this service
//! anything.
//!
//! Why this service mints the NFT: `nft` tells an NFT's ISSUER of its
//! movements (`nft::setNotify`, `nftMoved`), and nobody else. As the
//! issuer this service hears when a control NFT is taken by a new owner,
//! and says so in the registry of roles (`roles`), which is what a menu
//! reads. Authority never rests on that: it is always the owner `nft`
//! has now. An NFT of another issuer cannot control an account here.
//!
//! - "Owner" is `nft`'s: an NFT on offer and not yet taken is still its
//!   holder's, and so is the account.
//! - A control NFT cannot be burned while its account is under this
//!   service: the movement is refused (this prototype's choice).
//! - While the NFT is this service's own (the first owner has not taken
//!   it) or the account's own, nobody controls the account; an account
//!   cannot select this service before its first owner has the NFT.
#![allow(non_snake_case)]

pub const NO: u8 = 0;
pub const RW: u8 = 2;

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    #[table(name = "NftAuthTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NftAuthRow {
        #[primary_key]
        pub account: AccountNumber,
        /// The control NFT, which this service issued.
        pub nft: u32,
    }
    impl NftAuthRow {
        #[secondary_key(1)]
        fn by_nft(&self) -> u32 {
            self.nft
        }
    }
}

// (`recursive`: the NFT's owner may itself be an account under this
// service; and `nft` calls `nftMoved` here.)
#[psibase::service(name = "auth-nft", recursive = true, tables = "tables")]
pub mod service {
    use crate::tables::*;
    use crate::*;
    use psibase::services::nft::notify::{BURNED, TAKEN};
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::{accounts, nft};
    use psibase::*;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn nft_of(account: AccountNumber) -> Option<u32> {
        NftAuthTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.nft)
    }

    fn in_force(account: AccountNumber) -> bool {
        accounts::Wrapper::call().getAuthOf(account) == get_service()
    }

    /// An owner that can control `account`: not this service (the NFT has
    /// not been taken) and not the account itself (it would ask itself).
    fn able(owner: AccountNumber, account: AccountNumber) -> bool {
        owner != account && owner != get_service()
    }

    /// The account that controls `account` now: the owner of its control
    /// NFT as `nft` has it.
    fn controller(account: AccountNumber) -> Option<AccountNumber> {
        let owner = nft::Wrapper::call().getNft(nft_of(account)?)?.owner;
        able(owner, account).then_some(owner)
    }

    /// The sender is to be controlled by whoever owns a new NFT, which is
    /// minted here and handed to `owner`. Once `owner` has it (at once,
    /// if it takes what it is offered), the sender selects this service
    /// (`accounts::setAuthServ`).
    #[action]
    fn bind(owner: AccountNumber) {
        let sender = get_sender();
        check(
            nft_of(sender).is_none(),
            "the account has a control NFT already",
        );
        check(
            accounts::Wrapper::call().exists(owner),
            "owner does not exist",
        );
        check(
            able(owner, sender),
            "the owner is another account than the one it controls",
        );
        // This service is told when a control NFT is taken or burned.
        nft::Wrapper::call().setNotify(TAKEN | BURNED);
        let id = nft::Wrapper::call().mint(None);
        NftAuthTable::read_write()
            .put(&NftAuthRow {
                account: sender,
                nft: id,
            })
            .unwrap();
        nft::Wrapper::call().transfer(id, owner, "control of an account".into());
    }

    /// `nft` says a control NFT moved. Taken by a new owner: the registry
    /// of roles is told (the old owner may no longer act as the account,
    /// the new one may). Burned: refused while the account is under this
    /// service. Nothing else here can fail a movement.
    #[action]
    fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
        check(
            get_sender() == nft::SERVICE,
            "only the nft service says an NFT moved",
        );
        let Some(row) = NftAuthTable::read().get_index_by_nft().get(&nft_id) else {
            return;
        };
        let account = row.account;
        // (`nft` is in the middle of the movement: it is not asked anything.)
        if !in_force(account) {
            return;
        }
        if what == BURNED {
            abort_message("this NFT controls an account: it cannot be burned");
        }
        if what == TAKEN {
            if able(from, account) {
                roles::Wrapper::call().tell(from, account, false);
            }
            if able(to, account) {
                roles::Wrapper::call().tell(to, account, true);
            }
        }
    }

    /// Says in the registry of roles who may act as `account` now.
    /// Anybody may. For an account that has just selected this service
    /// (nothing could be said before).
    #[action]
    fn refresh(account: AccountNumber) {
        check(
            nft_of(account).is_some() && in_force(account),
            "account is not controlled by auth-nft",
        );
        if let Some(owner) = controller(account) {
            roles::Wrapper::call().tell(owner, account, true);
        }
    }

    /// The NFT's owner's own auth service accepts these claims.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        check(
            nft_of(sender).is_some(),
            "sender has no control NFT in auth-nft",
        );
        let Some(owner) = controller(sender) else {
            return false;
        };
        let auth = accounts::Wrapper::call().getAuthOf(owner);
        AuthWrapper::call_to(auth).checkAuthSys(flags, owner, action, claims)
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(
            nft_of(user).is_some(),
            "account has no control NFT in auth-nft: bind first",
        );
        check(
            controller(user).is_some(),
            "the account's first owner has not taken the control NFT",
        );
    }

    /// The NFT's owner, if there is one.
    #[action]
    #[allow(unused_variables)]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        controller(sender).into_iter().collect()
    }

    /// Whether the NFT's owner is among `authorizers`.
    #[action]
    #[allow(unused_variables)]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        controller(sender).is_some_and(|owner| authorizers.contains(&owner))
    }

    /// Whether the NFT's owner is among `rejecters`.
    #[action]
    #[allow(unused_variables)]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        controller(sender).is_some_and(|owner| rejecters.contains(&owner))
    }

    /// May `who` act as `account`: `RW` (2) if `who` owns the NFT that
    /// controls the account now, otherwise `NO` (0). Answered to `who`
    /// only.
    #[action]
    fn mayAct(account: AccountNumber, who: AccountNumber) -> u8 {
        check(
            get_sender() == who,
            "not authorized: an account is answered about itself",
        );
        if controller(account) == Some(who) && in_force(account) {
            RW
        } else {
            NO
        }
    }
}

#[cfg(test)]
mod tests;
