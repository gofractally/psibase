//! The ledger the rules run against, as this service's tables and its
//! calls to `accounts`, `nft`, `sites` and a token's policy.

use tok_policy as policy;
use crate::tables::tables::*;
use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::nft::Wrapper as Nfts;
use psibase::services::sites::Wrapper as Sites;
use psibase::{AccountNumber, ServiceWrapper, Table};
use tokens2_core::events::{self, Audience, Event, Kind};
use tokens2_core::ledger::{Config, HookCall, HookResult, IconType, Ledger, LedgerRead, Token};
use tokens2_core::{Account, Amount, Hash, Nid, Tid};

/// The tables of `service`. A query service reads another account's
/// tables and never writes.
pub struct Chain {
    pub service: AccountNumber,
    pub writable: bool,
}

fn acct(a: Account) -> AccountNumber {
    AccountNumber::new(a)
}

fn icon_path(token: Tid) -> String {
    let mut path = String::from("/icon/");
    path.push_str(&token.to_string());
    path
}

macro_rules! table {
    ($self:ident, $table:ident) => {
        if $self.writable {
            $table::read_write()
        } else {
            $table::with_service($self.service)
        }
    };
}

impl Chain {
    /// This service's own tables, inside an action.
    pub fn own() -> Chain {
        Chain { service: psibase::get_service(), writable: true }
    }
    /// The tables of the token service, from its query service.
    pub fn reader(service: AccountNumber) -> Chain {
        Chain { service, writable: false }
    }
}

impl Ledger for Chain {
    fn config(&self) -> Config {
        let row = table!(self, SettingsTable).get_index_pk().get(&()).unwrap_or_default();
        Config { last_token: row.last_token, sys_token: row.sys_token }
    }
    fn set_config(&mut self, config: &Config) {
        let row = SettingsRow { last_token: config.last_token, sys_token: config.sys_token };
        table!(self, SettingsTable).put(&row).unwrap();
    }
    fn token(&self, id: Tid) -> Option<Token> {
        table!(self, TokenTable).get_index_pk().get(&id).map(|r| Token {
            id: r.id,
            precision: r.precision,
            flags: r.flags,
            nft: r.nft,
            issued: r.issued,
            burned: r.burned,
            max_issued: r.max_issued,
            policy: r.policy.value,
            hooks: r.hooks,
        })
    }
    fn set_token(&mut self, t: &Token) {
        let row = TokenRow {
            id: t.id,
            precision: t.precision,
            flags: t.flags,
            nft: t.nft,
            issued: t.issued,
            burned: t.burned,
            max_issued: t.max_issued,
            policy: acct(t.policy),
            hooks: t.hooks,
        };
        table!(self, TokenTable).put(&row).unwrap();
    }
    fn icon(&self, token: Tid) -> Option<Hash> {
        table!(self, IconTable).get_index_pk().get(&token).map(|r| r.hash)
    }
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>) {
        let table = table!(self, IconTable);
        match hash {
            Some(hash) => table.put(&IconRow { token, hash }).unwrap(),
            None => table.erase(&token),
        }
    }
    fn balance(&self, account: Account, token: Tid) -> Option<Amount> {
        table!(self, BalanceTable).get_index_pk().get(&(acct(account), token)).map(|r| r.amount)
    }
    fn set_balance(&mut self, account: Account, token: Tid, amount: Option<Amount>) {
        let table = table!(self, BalanceTable);
        match amount {
            Some(amount) => table.put(&BalanceRow { account: acct(account), token, amount }).unwrap(),
            None => table.erase(&(acct(account), token)),
        }
    }
    fn pending(&self, creditor: Account, debitor: Account, token: Tid) -> Amount {
        table!(self, PendingTable)
            .get_index_pk()
            .get(&(acct(creditor), acct(debitor), token))
            .map_or(0, |r| r.amount)
    }
    fn set_pending(&mut self, creditor: Account, debitor: Account, token: Tid, amount: Amount) {
        let table = table!(self, PendingTable);
        if amount == 0 {
            table.erase(&(acct(creditor), acct(debitor), token));
        } else {
            let row = PendingRow { creditor: acct(creditor), debitor: acct(debitor), token, amount };
            table.put(&row).unwrap();
        }
    }
    fn user_flags(&self, account: Account) -> u8 {
        table!(self, UserConfTable).get_index_pk().get(&acct(account)).map_or(0, |r| r.flags)
    }
    fn set_user_flags(&mut self, account: Account, flags: u8) {
        let table = table!(self, UserConfTable);
        if flags == 0 {
            table.erase(&acct(account));
        } else {
            table.put(&UserConfRow { account: acct(account), flags }).unwrap();
        }
    }
    fn bal_flags(&self, account: Account, token: Tid) -> Option<u8> {
        table!(self, BalConfTable).get_index_pk().get(&(acct(account), token)).map(|r| r.flags)
    }
    fn set_bal_flags(&mut self, account: Account, token: Tid, flags: Option<u8>) {
        let table = table!(self, BalConfTable);
        match flags {
            Some(flags) => table.put(&BalConfRow { account: acct(account), token, flags }).unwrap(),
            None => table.erase(&(acct(account), token)),
        }
    }
    fn sub_created(&self, account: Account, sub: &str) -> bool {
        table!(self, SubTable).get_index_pk().get(&(acct(account), sub.to_string())).is_some()
    }
    fn set_sub_created(&mut self, account: Account, sub: &str, created: bool) {
        let table = table!(self, SubTable);
        if created {
            table.put(&SubRow { account: acct(account), sub: sub.to_string() }).unwrap();
        } else {
            table.erase(&(acct(account), sub.to_string()));
        }
    }
    fn sub_balance(&self, account: Account, sub: &str, token: Tid) -> Amount {
        table!(self, SubBalanceTable)
            .get_index_pk()
            .get(&(acct(account), sub.to_string(), token))
            .map_or(0, |r| r.amount)
    }
    fn set_sub_balance(&mut self, account: Account, sub: &str, token: Tid, amount: Amount) {
        let table = table!(self, SubBalanceTable);
        if amount == 0 {
            table.erase(&(acct(account), sub.to_string(), token));
        } else {
            let row = SubBalanceRow { account: acct(account), sub: sub.to_string(), token, amount };
            table.put(&row).unwrap();
        }
    }
    fn sub_holds_any(&self, account: Account, sub: &str) -> bool {
        let from = (acct(account), sub.to_string(), 0u32);
        let to = (acct(account), sub.to_string(), u32::MAX);
        table!(self, SubBalanceTable).get_index_pk().range(from..=to).next().is_some()
    }

    fn account_exists(&self, account: Account) -> bool {
        Accounts::call().exists(acct(account))
    }
    fn nft_owner(&self, nft: Nid) -> Option<Account> {
        Nfts::call().getNft(nft).map(|n| n.owner.value)
    }
    fn nft_mint(&mut self) -> Nid {
        Nfts::call().mint(None)
    }
    fn nft_credit(&mut self, nft: Nid, to: Account, _token: Tid) {
        // Straight to `to` if it accepts NFTs automatically, as an
        // account does unless it has said otherwise; else it waits.
        Nfts::call().transfer(nft, acct(to), "token ownership".into());
    }
    fn file_size(&self, hash: &Hash) -> Option<u32> {
        Sites::call().getSize(*hash)
    }
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash) {
        Sites::call().hardlink(icon_path(token).into(), kind.mime().to_string(), None, *hash);
    }
    fn unlink_icon(&mut self, token: Tid) {
        Sites::call().remove(icon_path(token).into());
    }
    fn policy_hooks(&mut self, policy: Account, token: Tid) -> u32 {
        policy::Wrapper::call_to(acct(policy)).tokHooks(token)
    }
    fn call_policy(&mut self, policy: Account, call: &HookCall) -> HookResult {
        let answer = policy::Wrapper::call_to(acct(policy)).tokHook(
            call.hook,
            call.token,
            acct(call.sender),
            acct(call.other),
            call.amount,
            call.text.clone(),
        );
        match answer {
            0 => HookResult::Continue,
            2 => HookResult::Skip,
            _ => HookResult::Abort,
        }
    }

    fn emit(&mut self, audience: Audience, event: Event) {
        // Stored, so that history can be paged through later. This goes
        // when the node's own history index exists (gofractally/psibase#2311).
        if event.kind() == Kind::History {
            crate::stored::record(&event);
        }
        // Streamed to the connections that may read it.
        let packed = events::pack(&audience, &event);
        unsafe {
            psibase::native_raw::emitEvent(event.kind() as u32, packed.as_ptr(), packed.len() as u32)
        }
    }
}

impl LedgerRead for Chain {
    fn balances_of(&self, account: Account) -> Vec<(Tid, Amount)> {
        let a = acct(account);
        table!(self, BalanceTable)
            .get_index_pk()
            .range((a, 0)..=(a, u32::MAX))
            .map(|r| (r.token, r.amount))
            .collect()
    }
    fn pending_of(&self, account: Account) -> Vec<(Account, Account, Tid, Amount)> {
        let a = acct(account);
        let lo = AccountNumber::new(0);
        let hi = AccountNumber::new(u64::MAX);
        let table = table!(self, PendingTable);
        let row = |r: PendingRow| (r.creditor.value, r.debitor.value, r.token, r.amount);
        let mut rows: Vec<_> =
            table.get_index_pk().range((a, lo, 0)..=(a, hi, u32::MAX)).map(row).collect();
        rows.extend(table.get_index_by_debitor().range((a, lo, 0)..=(a, hi, u32::MAX)).map(row));
        rows
    }
    fn bal_flags_of(&self, account: Account) -> Vec<(Tid, u8)> {
        let a = acct(account);
        table!(self, BalConfTable)
            .get_index_pk()
            .range((a, 0)..=(a, u32::MAX))
            .map(|r| (r.token, r.flags))
            .collect()
    }
    fn subs_created_of(&self, account: Account) -> Vec<String> {
        let a = acct(account);
        table!(self, SubTable)
            .get_index_pk()
            .range((a, String::new())..)
            .take_while(|r| r.account == a)
            .map(|r| r.sub)
            .collect()
    }
    fn sub_balances_of(&self, account: Account) -> Vec<(String, Tid, Amount)> {
        let a = acct(account);
        table!(self, SubBalanceTable)
            .get_index_pk()
            .range((a, String::new(), 0)..)
            .take_while(|r| r.account == a)
            .map(|r| (r.sub, r.token, r.amount))
            .collect()
    }
}
