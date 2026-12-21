"""Build the Pinkduck ledger in isolation. Never build its upgrades with the default layout.

Run after building ui/dist. Output: packages/user/target/pinkduck/packages/user/target.
No connection to a chain, signing or deployment occurs here.
"""


import shutil
import subprocess
from pathlib import Path

APP = Path(__file__).resolve().parent
USER = APP.parent
ROOT = USER.parent.parent
STAGE = USER / 'target' / 'pinkduck'
WORKSPACE = STAGE / 'packages' / 'user'

# Permanent allocations. Never recycle an archived index, even on later releases.
# Preserve the catalog, monotonic IDs, and the indexes into Tokens subaccounts.
LEDGER = {
    'GroupInvoiceTable': (17, 28), 'GroupPaymentsTable': (18, 29),
    'GroupDebtTable': (19, 30),
    'GroupSeatTable': (20, 31), 'GroupLinkTable': (21, 32),
    'RoutingPolicyTab': (1, 17), 'PairTable': (2, 18), 'FxOfferTab': (3, 19),
    'ClaimOfferTab': (5, 20), 'RequestTab': (6, 21), 'CashQuoteTab': (7, 22),
    'TallyInviteTable': (8, 23), 'BookAuthTab': (9, 24), 'PayAuthTab': (10, 25),
    'TallyRelayTable': (11, 26), 'RouteKeyTable': (13, 27),
}


def stage():
    WORKSPACE.mkdir(parents=True, exist_ok=True)
    for path in [ROOT / 'rust', ROOT / 'packages/system', ROOT / 'packages/.cargo', *USER.iterdir()]:
        if path.name in ('target', 'Tally', 'Cargo.lock', 'Cargo.toml'):
            continue
        dest = STAGE / path.relative_to(ROOT)
        if not dest.is_symlink():
            dest.symlink_to(path)
    for name in ['Cargo.toml', 'Cargo.lock']:
        shutil.copyfile(USER / name, WORKSPACE / name)
    app = WORKSPACE / 'Tally'
    if app.exists():
        shutil.rmtree(app)
    app.mkdir()
    shutil.copyfile(APP / 'Cargo.toml', app / 'Cargo.toml')
    for directory in ['src', 'service', 'query-service', 'plugin', 'ui/dist']:
        shutil.copytree(APP / directory, app / directory)
    tables = app / 'service/src/tables/mod.rs'
    source = tables.read_text()
    for name, (old, new) in LEDGER.items():
        attr = f'#[table(name = "{name}", index = {old})]'
        if source.count(attr) != 1:
            raise ValueError(f'Check Pinkduck table allocation for {name}')
        source = source.replace(attr, f'#[table(name = "{name}", index = {new})]')
    archive = (APP / 'pinkduck-archive.rs').read_text()
    anchor = '    pub use crate::math::{PPM_SCALE, RATE_SCALE};'
    if source.count(anchor) != 1:
        raise ValueError('Tally table module changed')
    tables.write_text(source.replace(anchor, anchor + '\n' + archive))
    return app


if __name__ == '__main__':
    app = stage()
    subprocess.run(['cargo-psibase', 'test', 'group_'], cwd=app / 'service', check=True)
    subprocess.run(['cargo-psibase', '-p', 'tally-pkg', 'package'], cwd=app, check=True)
