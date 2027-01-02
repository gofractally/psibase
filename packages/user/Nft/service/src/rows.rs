use nft_interface::{
    notify, CreditRecord, Nft, NftHolder, Wrapper, BURNED, CREDITED, DEBITED, MINTED, NID,
    UNCREDITED,
};
use nft_tables::tables::{
    Burned, BurnedTable, ConfigRow, ConfigTable, CreditTable, IssuerNotify, IssuerNotifyTable,
    NftHolderTable, NftTable, UserPending, UserPendingTable,
};
use nft_tables::{first_available_id, status, NftStatus};
use psibase::{abort_message, get_sender, AccountNumber, Memo, ServiceWrapper, Table};

pub mod issuer_notify {
    use super::*;

    pub fn mask(issuer: AccountNumber) -> u8 {
        IssuerNotifyTable::read()
            .get_index_pk()
            .get(&issuer)
            .map_or(0, |row| row.mask)
    }

    pub fn set(issuer: AccountNumber, mask: u8) {
        let table = IssuerNotifyTable::read_write();
        if mask == 0 {
            table.erase(&issuer);
        } else {
            table.put(&IssuerNotify { issuer, mask }).unwrap();
        }
    }
}

/// Tells the issuer of `nft` that it moved, inline, if the issuer
/// asked to be told of this kind of movement. Called after the
/// movement is made, so the issuer sees it done if it looks; the call
/// failing fails the movement (an issuer may refuse one).
///
/// An issuer is not told of what it does itself (the sender of this
/// action is the issuer): it knows, it is in the middle of doing it,
/// and a service is not entered again while it runs. This is the
/// rule for a policy asked about its own act: skip.
fn tell(nft: &Nft, what: u8, from: AccountNumber, to: AccountNumber) {
    if get_sender() == nft.issuer || issuer_notify::mask(nft.issuer) & what == 0 {
        return;
    }
    nft_interface::issuer::Wrapper::call_to(nft.issuer).nftMoved(nft.id, what, from, to);
}

pub mod config {
    use super::*;

    pub fn add() {
        assert!(get().is_none(), "config row already exists");
        let new_instance = ConfigRow { next_id: 0 };
        save(&new_instance);
    }

    pub fn get() -> Option<ConfigRow> {
        ConfigTable::read().get_index_pk().get(&())
    }

    pub fn get_assert() -> ConfigRow {
        get().expect("config row does not exist")
    }

    pub fn get_next_id(row: &mut ConfigRow) -> NID {
        let next_id = first_available_id(row.next_id.wrapping_add(1));
        row.next_id = next_id;
        save(row);
        next_id
    }

    fn save(row: &ConfigRow) {
        ConfigTable::read_write().put(row).unwrap();
    }
}

pub mod nfts {
    use super::*;

    pub fn get(nft_id: NID) -> Option<Nft> {
        NftTable::read().get_index_pk().get(&nft_id)
    }

    pub fn check_is_owner(nft: &Nft, account: AccountNumber) {
        assert_eq!(nft.owner, account, "Missing required authority");
    }

    pub fn get_assert(nft_id: NID) -> Nft {
        match status(nft_id) {
            NftStatus::Active(nft) => nft,
            NftStatus::Burned => abort_message("NFT was burned"),
            NftStatus::Available => abort_message("NFT does not exist"),
        }
    }

    pub fn new(sender: AccountNumber, id: NID) -> Nft {
        Nft {
            id,
            issuer: sender,
            owner: sender,
        }
    }

    pub fn add(id: Option<NID>) -> Nft {
        let sender = get_sender();
        let id = match id {
            Some(id) => {
                assert!(id != 0, "NFT ID invalid");
                match status(id) {
                    NftStatus::Available => id,
                    NftStatus::Active(_) | NftStatus::Burned => {
                        abort_message("NFT ID already taken")
                    }
                }
            }
            None => config::get_next_id(&mut config::get_assert()),
        };
        let nft = new(sender, id);
        save(&nft);
        Wrapper::emit().history().ownerChange(
            nft.id,
            MINTED,
            sender,
            Wrapper::SERVICE,
            "Minted".into(),
        );
        crate::events::emit(&crate::events::Event::Minted {
            nft: nft.id,
            issuer: sender.value,
        });
        nft
    }

    pub fn burn(nft: &Nft) {
        assert!(
            credits::get(nft.id).is_none(),
            "cannot burn nft while credited"
        );
        Wrapper::emit().history().ownerChange(
            nft.id,
            BURNED,
            nft.owner,
            Wrapper::SERVICE,
            "Burned".into(),
        );
        crate::events::emit(&crate::events::Event::Burned {
            nft: nft.id,
            owner: nft.owner.value,
        });
        burned::add(nft.id);
        erase(nft);
        tell(nft, notify::BURNED, nft.owner, AccountNumber::new(0));
    }

    pub fn set_owner(nft: &mut Nft, owner: AccountNumber) {
        nft.owner = owner;
        save(nft);
    }

    fn erase(nft: &Nft) {
        NftTable::read_write().erase(&nft.id);
    }

    fn save(nft: &Nft) {
        NftTable::read_write().put(nft).unwrap()
    }
}

pub mod credits {
    use super::*;

    fn new(nftId: NID, creditor: AccountNumber, debitor: AccountNumber) -> CreditRecord {
        CreditRecord {
            nftId,
            creditor,
            debitor,
        }
    }

    pub fn get(nft_id: NID) -> Option<CreditRecord> {
        CreditTable::read().get_index_pk().get(&nft_id)
    }

    pub fn add(
        nft_id: NID,
        creditor: AccountNumber,
        debitor: AccountNumber,
        memo: Memo,
    ) -> CreditRecord {
        assert!(get(nft_id).is_none(), "NFT already credited to an account");
        assert!(
            creditor != debitor,
            "Creditor and debitor cannot be the same",
        );
        psibase::services::accounts::Wrapper::call()
            .getAccount(debitor)
            .expect("Receiver DNE");

        let new_instance = new(nft_id, creditor, debitor);
        save(&new_instance);

        crate::events::emit(&crate::events::Event::Offered {
            nft: nft_id,
            creditor: creditor.value,
            debitor: debitor.value,
            memo: memo.to_string(),
        });
        Wrapper::emit().history().ownerChange(
            new_instance.nftId,
            CREDITED,
            creditor,
            debitor,
            memo,
        );

        pending::add(creditor, debitor, nft_id);
        tell(
            &nfts::get_assert(nft_id),
            notify::OFFERED,
            creditor,
            debitor,
        );

        new_instance
    }

    pub fn debit(credit: &CreditRecord, memo: Memo) {
        let mut nft = nfts::get_assert(credit.nftId);
        nfts::set_owner(&mut nft, credit.debitor);

        crate::events::emit(&crate::events::Event::Accepted {
            nft: credit.nftId,
            creditor: credit.creditor.value,
            debitor: credit.debitor.value,
            memo: memo.to_string(),
        });
        Wrapper::emit().history().ownerChange(
            credit.nftId,
            DEBITED,
            credit.debitor,
            credit.creditor,
            memo,
        );

        pending::remove(credit.creditor, credit.debitor, credit.nftId);
        erase(credit);
        tell(&nft, notify::TAKEN, credit.creditor, credit.debitor);
    }

    pub fn uncredit(credit: &CreditRecord, memo: Memo) {
        assert!(
            nfts::get_assert(credit.nftId).owner == get_sender(),
            "Only the creditor may perform this action",
        );

        crate::events::emit(&crate::events::Event::TakenBack {
            nft: credit.nftId,
            creditor: credit.creditor.value,
            debitor: credit.debitor.value,
            memo: memo.to_string(),
        });
        Wrapper::emit().history().ownerChange(
            credit.nftId,
            UNCREDITED,
            credit.creditor,
            credit.debitor,
            memo,
        );

        pending::remove(credit.creditor, credit.debitor, credit.nftId);
        erase(credit);
        tell(
            &nfts::get_assert(credit.nftId),
            notify::TAKEN_BACK,
            credit.creditor,
            credit.debitor,
        );
    }

    fn save(credit: &CreditRecord) {
        CreditTable::read_write().put(credit).unwrap();
    }

    fn erase(credit: &CreditRecord) {
        CreditTable::read_write().erase(&credit.nftId);
    }
}

mod pending {
    use super::*;

    fn new(user: AccountNumber, nft_id: NID) -> UserPending {
        UserPending { user, nft_id }
    }

    pub fn add(creditor: AccountNumber, debitor: AccountNumber, nft_id: NID) {
        save(&new(creditor, nft_id));
        save(&new(debitor, nft_id));
    }

    fn save(row: &UserPending) {
        UserPendingTable::read_write().put(row).unwrap();
    }

    pub fn remove(creditor: AccountNumber, debitor: AccountNumber, nft_id: NID) {
        let table = UserPendingTable::read_write();
        table.erase(&(creditor, nft_id));
        table.erase(&(debitor, nft_id));
    }
}

mod burned {
    use super::*;

    pub fn add(id: NID) {
        BurnedTable::read_write().put(&Burned { id }).unwrap();
    }
}

pub mod holders {
    use super::*;

    pub fn set(account: AccountNumber, autodebit: bool) {
        NftHolderTable::read_write()
            .put(&NftHolder { account, autodebit })
            .unwrap();
    }

    /// Drop a stored setting so the next read uses the default.
    pub fn remove(account: AccountNumber) {
        NftHolderTable::read_write().erase(&account);
    }
}
