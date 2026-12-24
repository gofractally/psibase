//! ADDS THAT HAVE NOT REACHED THE CHAIN (gofractally/psibase#2624).
//!
//! Adding an app whose listing states no need of the person's files asks
//! nothing and sends nothing: the add is KEPT on this device, in one row
//! for the account (the host's table; it is still there when the plugin
//! starts again), and the store's lists are answered with it at once.
//!
//! WHAT CARRIES A KEPT ADD TO THE CHAIN: a transaction THE ACCOUNT ITSELF
//! makes that this plugin builds or is asked into. Every transaction of
//! the store's own (an add with a need, a remove, a review) begins with
//! the kept adds; and the Files app's plugin asks for the kept add of an
//! app when that app first writes into a transaction of its own
//! (`pending_into`). Nothing else does: no host asks a plugin for what it
//! has pending when some other transaction goes out.
//!
//! WHOSE: a row is the account's that pressed Add, by its NUMBER, and is
//! read only for the account signed in now. Another account signed in at
//! this client (also one the person acts as) has a row of its own and
//! never carries this one's.
//!
//! WHEN A KEPT ADD IS OVER: the chain says the account has the app (read
//! before every ride, and said by the service's own event), or the
//! account removes it before it rode, which sends nothing.

use psibase_client_plugin::{self as pcp, rt, table, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// The most adds kept for an account. One more is sent at once, with
/// those kept, as a transaction.
pub const MAX_KEPT: usize = 16;

/// A ride is not repeated for this long: the chain is asked whether the
/// add landed only when the transaction that carried it has had time to.
pub const RIDE_SETTLES_S: u64 = 60;

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptAdd {
    /// The app's account, as text.
    pub app: String,
    /// Seconds: when a transaction last carried it (0: never).
    pub rode: u64,
}

/// An account's adds that have not reached the chain, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeptAdds {
    /// The account's number.
    pub account: u64,
    pub apps: Vec<KeptAdd>,
}
table!(KeptAdds, persistent, u64, |row| row.account);

thread_local! {
    /// Apps the chain has spoken of for the signed-in account since the
    /// row was last read (the service's `Mine` event): their kept add is
    /// over, whichever way the event went.
    static SETTLED: RefCell<Vec<String>> = RefCell::default();
}

/// The chain said whether the signed-in account has `app`: its kept add,
/// if there is one, is over.
pub fn settled(app: &str) {
    let _ = SETTLED.try_with(|s| s.borrow_mut().push(app.to_string()));
}

fn me() -> u64 {
    rt::user_number().value
}

async fn write(row: &KeptAdds) -> Result<()> {
    if row.apps.is_empty() {
        Table::<KeptAdds>::new().erase(&row.account).await
    } else {
        Table::<KeptAdds>::new().put(row).await
    }
}

/// The signed-in account's kept adds, without those the chain has spoken
/// of. Nobody signed in: none.
pub async fn of_mine() -> Result<Vec<KeptAdd>> {
    let account = me();
    if account == 0 {
        return Ok(Vec::new());
    }
    let Some(mut row) = Table::<KeptAdds>::new().get(&account).await? else {
        let _ = SETTLED.try_with(|s| s.borrow_mut().clear());
        return Ok(Vec::new());
    };
    let settled = SETTLED
        .try_with(|s| std::mem::take(&mut *s.borrow_mut()))
        .unwrap_or_default();
    if row.apps.iter().any(|kept| settled.contains(&kept.app)) {
        row.apps.retain(|kept| !settled.contains(&kept.app));
        write(&row).await?;
    }
    Ok(row.apps)
}

/// Whether the signed-in account's add of `app` is kept.
pub async fn has(app: &str) -> Result<bool> {
    Ok(of_mine().await?.iter().any(|kept| kept.app == app))
}

/// Keeps the signed-in account's add of `app`. False: as many are kept as
/// may be ([`MAX_KEPT`]), and this one is not.
pub async fn keep(app: &str) -> Result<bool> {
    let mut apps = of_mine().await?;
    if apps.iter().any(|kept| kept.app == app) {
        return Ok(true);
    }
    if apps.len() >= MAX_KEPT {
        return Ok(false);
    }
    apps.push(KeptAdd {
        app: app.to_string(),
        rode: 0,
    });
    write(&KeptAdds {
        account: me(),
        apps,
    })
    .await?;
    Ok(true)
}

/// The signed-in account's kept adds of `apps` are over (they are on the
/// chain, or were taken back). Whether any was kept.
pub async fn drop_all(apps: &[String]) -> Result<bool> {
    let mut kept = of_mine().await?;
    let before = kept.len();
    kept.retain(|k| !apps.contains(&k.app));
    if kept.len() == before {
        return Ok(false);
    }
    write(&KeptAdds {
        account: me(),
        apps: kept,
    })
    .await?;
    Ok(true)
}

/// A transaction that is on its way carries the kept adds of `apps`: they
/// are not carried again until it has had time to land.
pub async fn rode(apps: &[String]) -> Result<()> {
    let mut kept = of_mine().await?;
    // (Never 0, which says "never rode".)
    let now = (pcp::now_ms() / 1000).max(1);
    for k in kept.iter_mut().filter(|k| apps.contains(&k.app)) {
        k.rode = now;
    }
    write(&KeptAdds {
        account: me(),
        apps: kept,
    })
    .await
}

/// Whether a kept add may ride now: it never rode, or the transaction
/// that carried it has had time to land (and the chain is asked again).
pub fn may_ride(kept: &KeptAdd) -> bool {
    kept.rode == 0 || (pcp::now_ms() / 1000).saturating_sub(kept.rode) > RIDE_SETTLES_S
}
