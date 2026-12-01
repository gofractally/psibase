use psibase::AccountNumber;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    static BILLABLE_ACCOUNT: Cell<Option<AccountNumber>> = const { Cell::new(None) };
    static BILL_TO_SUB: RefCell<Option<HashMap<AccountNumber, String>>> = const { RefCell::new(None) };
}

pub fn get_billable_account() -> Option<AccountNumber> {
    BILLABLE_ACCOUNT.with(|cell| cell.get())
}

pub fn set_billable_account(account: AccountNumber) {
    BILLABLE_ACCOUNT.with(|cell| cell.set(Some(account)));
}

pub fn get_sub(user: AccountNumber) -> Option<String> {
    BILL_TO_SUB.with_borrow(|map| map.as_ref().and_then(|m| m.get(&user).cloned()))
}

pub fn set_sub(user: AccountNumber, sub_account: String) {
    BILL_TO_SUB.with_borrow_mut(|map| {
        map.get_or_insert_with(HashMap::new)
            .insert(user, sub_account);
    });
}

/// Whether `account`'s balance in `sub_account` (its main balance when `None`)
/// is the one the running transaction is billed to. A change to that balance
/// changes what the transaction can afford, so its CPU limit must follow.
pub fn is_billed(account: AccountNumber, sub_account: &Option<String>) -> bool {
    get_billable_account() == Some(account) && get_sub(account) == *sub_account
}

/// The balance the running transaction is billed to, if it has one yet.
pub fn billed() -> Option<(AccountNumber, Option<String>)> {
    get_billable_account().map(|account| (account, get_sub(account)))
}
