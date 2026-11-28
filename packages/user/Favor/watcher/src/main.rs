//! Watches an FX rate and keeps a two-way Favor rate posted with a short expiry.
//!
//! Each update is four `st_fx_ofr` actions, the same four the UI's "two-way
//! rate" form posts: each direction, for each debt side. If this process
//! stops, the offers expire and stop being taken.
//!
//! By default it only prints what it would post. Pass `--send --key <pem>` to
//! push the actions with `psibase push`.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Same scale as the chain: `to_raw = from_raw * fx / RATE_SCALE`.
const RATE_SCALE: u128 = 1_000_000;
const PPM_SCALE: u128 = 1_000_000;
const DEFAULT_API: &str = "http://psibase.localhost:8080";

/// Same test deploy.sh uses: a localhost chain takes unsigned transactions.
fn cfg_is_local(api: &str) -> bool {
    let host = api.split_once("://").map_or(api, |(_, h)| h);
    host.starts_with("localhost") || host.contains(".localhost")
}

const HELP: &str = "\
favor-watcher: keep a two-way Favor rate posted from a live FX rate.

Required:
  --poster ACCOUNT     the account that posts the rate (signs with --key)
  --limit-a AMOUNT     most you will take of asset A, e.g. 500

Options:
  --a SYMBOL           first asset (default AUD)
  --b SYMBOL           second asset (default USD)
  --limit-b AMOUNT     most of asset B. Default: --limit-a at the market rate
  --spread-pct N       your fee, taken off each direction (default 1.0)
  --ttl-secs N         how long a post lives (default 900)
  --interval-secs N    how often to check the rate (default 60)
  --max-jump-pct N     refuse to post if the rate moves more than this between
                       two checks (default 3)
  --api URL            chain API (default http://psibase.localhost:8080)
  --once               check and post once, then exit
  --send               push the actions. Without it, only print them
  --key PATH           PEM key of --poster. Needed for a remote chain; a
                       localhost chain takes unsigned transactions

Environment (or a .env file in this directory or its parent):
  WISE_API_TOKEN       Wise API token (read only is enough)
  WISE_RATES_URL       default https://api.wise.com/2026Q4/rates
";

struct Config {
    poster: String,
    sym_a: String,
    sym_b: String,
    limit_a: String,
    limit_b: Option<String>,
    spread_ppm: u128,
    ttl_secs: i64,
    interval_secs: u64,
    max_jump_ppm: u128,
    api: String,
    once: bool,
    send: bool,
    key: Option<String>,
    token: String,
    rates_url: String,
}

struct Asset {
    id: u16,
    precision: u32,
}

#[derive(Default)]
struct State {
    last_seen_fx: Option<u128>,
    last_posted_fx: Option<u128>,
    last_posted_at: i64,
}

fn main() {
    let cfg = match parse_args() {
        Ok(Some(cfg)) => cfg,
        Ok(None) => {
            print!("{HELP}");
            return;
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{HELP}");
            std::process::exit(2);
        }
    };

    let (a, b) = match lookup_assets(&cfg) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    eprintln!(
        "watching {}/{} as {} ({})",
        cfg.sym_a.to_uppercase(),
        cfg.sym_b.to_uppercase(),
        cfg.poster,
        if cfg.send { "sending" } else { "dry run" }
    );

    let mut state = State::default();
    loop {
        if let Err(e) = tick(&cfg, &a, &b, &mut state) {
            eprintln!("[{}] skipped: {e}", rfc3339(now()));
        }
        if cfg.once {
            break;
        }
        std::thread::sleep(Duration::from_secs(cfg.interval_secs));
    }
}

fn tick(cfg: &Config, a: &Asset, b: &Asset, state: &mut State) -> Result<(), String> {
    let rate = fetch_rate(cfg)?;
    let market_fx = market_fx(&rate, a.precision, b.precision)
        .ok_or_else(|| format!("rate {rate} cannot be converted"))?;

    // A feed that jumps is more likely wrong than the market. Posting nothing
    // is safe, because the last post expires on its own.
    if let Some(seen) = state.last_seen_fx {
        let jump = relative_change_ppm(market_fx, seen);
        if jump > cfg.max_jump_ppm {
            state.last_seen_fx = Some(market_fx);
            return Err(format!(
                "rate moved {:.2}% between checks (limit {:.2}%); not posting",
                jump as f64 / 10_000.0,
                cfg.max_jump_ppm as f64 / 10_000.0
            ));
        }
    }
    state.last_seen_fx = Some(market_fx);

    let t = now();
    let due = match state.last_posted_fx {
        None => true,
        Some(posted) => {
            let moved = relative_change_ppm(market_fx, posted);
            // Repost when the market has used up half the spread, or before
            // the last post is close to expiring.
            moved * 2 >= cfg.spread_ppm || t - state.last_posted_at >= cfg.ttl_secs / 3
        }
    };
    if !due {
        return Ok(());
    }

    let (forward, back) = exchange_rates(market_fx, cfg.spread_ppm)
        .ok_or("spread consumes the market rate")?;

    let raw_a = human_to_raw(&cfg.limit_a, a.precision).ok_or("bad --limit-a")?;
    let raw_b = match &cfg.limit_b {
        Some(v) => human_to_raw(v, b.precision).ok_or("bad --limit-b")?,
        None => u64::try_from(raw_a as u128 * market_fx / RATE_SCALE)
            .map_err(|_| "limit too large".to_string())?,
    };
    if raw_a == 0 || raw_b == 0 {
        return Err("a limit rounds to zero".into());
    }

    let expires = t + cfg.ttl_secs;
    let actions = build_actions(cfg, a, b, forward, back, raw_a, raw_b, expires);

    println!(
        "[{}] market 1 {} = {} {} | quoting 1 {} = {} {}, 1 {} = {} {} | expires {}",
        rfc3339(t),
        cfg.sym_a.to_uppercase(),
        rate,
        cfg.sym_b.to_uppercase(),
        cfg.sym_a.to_uppercase(),
        human_rate(forward, a.precision, b.precision),
        cfg.sym_b.to_uppercase(),
        cfg.sym_b.to_uppercase(),
        human_rate(back, b.precision, a.precision),
        cfg.sym_a.to_uppercase(),
        rfc3339(expires),
    );

    if cfg.send {
        push(cfg, &actions)?;
    } else {
        println!("{}", serde_json::to_string_pretty(&actions).unwrap());
    }
    state.last_posted_fx = Some(market_fx);
    state.last_posted_at = t;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_actions(
    cfg: &Config,
    a: &Asset,
    b: &Asset,
    forward: u64,
    back: u64,
    raw_a: u64,
    raw_b: u64,
    expires: i64,
) -> Value {
    let rows = [
        (a.id, b.id, forward, raw_a, true),
        (a.id, b.id, forward, raw_a, false),
        (b.id, a.id, back, raw_b, true),
        (b.id, a.id, back, raw_b, false),
    ];
    Value::Array(
        rows.iter()
            .map(|(from, to, fx, remaining, creditor)| {
                // Packed bytes, not JSON `data`: the CLI looks an action up in
                // the service schema by its canonical name, and `st_fx_ofr`
                // canonicalises to `stqfzjur`, which that lookup misses.
                json!({
                    "sender": cfg.poster,
                    "service": "favor",
                    "method": "st_fx_ofr",
                    "rawData": hex(&pack_fx_offer(
                        *from, *to, *creditor, *fx, *remaining, expires, false,
                    )),
                })
            })
            .collect(),
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Fracpack bytes of `st_fx_ofr(from_asset, to_asset, poster_is_creditor,
/// fee_fixed, fx_rate, remaining, expires_at, rebook_only)` with a zero fee.
///
/// A 30 byte fixed part, then the two `Quantity` values on the heap, each a
/// two byte size and eight bytes. The `Quantity` fields in the fixed part are
/// offsets to those. The tests check this against bytes the service's own
/// `fracpack` produced.
fn pack_fx_offer(
    from: u16,
    to: u16,
    poster_is_creditor: bool,
    fx_rate: u64,
    remaining: u64,
    expires_secs: i64,
    rebook_only: bool,
) -> Vec<u8> {
    const FIXED: u16 = 30;
    // Where each field sits in the buffer, so its offset can be worked out.
    const FEE_AT: u32 = 2 + 2 + 2 + 1;
    const REMAINING_AT: u32 = FEE_AT + 4 + 8;
    const HEAP: u32 = 2 + FIXED as u32;
    let fee_offset = HEAP - FEE_AT;
    let remaining_offset = HEAP + 10 - REMAINING_AT;

    let mut out = Vec::with_capacity(52);
    out.extend(FIXED.to_le_bytes());
    out.extend(from.to_le_bytes());
    out.extend(to.to_le_bytes());
    out.push(poster_is_creditor as u8);
    out.extend(fee_offset.to_le_bytes());
    out.extend(fx_rate.to_le_bytes());
    out.extend(remaining_offset.to_le_bytes());
    out.extend(expires_secs.to_le_bytes());
    out.push(rebook_only as u8);
    // heap: fee_fixed, then remaining
    out.extend(8u16.to_le_bytes());
    out.extend(0u64.to_le_bytes());
    out.extend(8u16.to_le_bytes());
    out.extend(remaining.to_le_bytes());
    out
}

fn push(cfg: &Config, actions: &Value) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!("favor-watcher-{}.json", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.write_all(actions.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    drop(file);
    // A local chain takes unsigned transactions, so the key is optional there.
    let mut cmd = Command::new("psibase");
    cmd.args(["push", "-a", &cfg.api]);
    if let Some(key) = cfg.key.as_deref() {
        cmd.args(["-s", key]);
    }
    let status = cmd.arg(&path).status();
    let _ = std::fs::remove_file(&path);
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("psibase push failed ({s})")),
        Err(e) => Err(format!("could not run psibase: {e}")),
    }
}

// ---- rate math ----------------------------------------------------------

/// Chain `fx_rate` for a human "B per 1 A" rate: `to_raw = from_raw * fx /
/// RATE_SCALE`, so `fx = rate * 10^prec_b * RATE_SCALE / 10^prec_a`.
///
/// This works from the rate directly. The UI form rounds the rate to the
/// second asset's precision first, which for two-decimal currencies would
/// turn 0.6534 into 0.65.
fn market_fx(rate: &str, prec_a: u32, prec_b: u32) -> Option<u128> {
    const DIGITS: u32 = 9;
    let scaled = parse_scaled(rate, DIGITS)?;
    let num = scaled
        .checked_mul(10u128.pow(prec_b))?
        .checked_mul(RATE_SCALE)?;
    let den = 10u128.pow(DIGITS).checked_mul(10u128.pow(prec_a))?;
    let fx = num / den;
    (fx > 0).then_some(fx)
}

/// Forward and back chain rates for a market rate and a percent taken off each.
/// Same arithmetic as `favor::math::try_exchange_rates`, which the plugin uses.
fn exchange_rates(market_fx: u128, spread_ppm: u128) -> Option<(u64, u64)> {
    if market_fx == 0 || spread_ppm >= PPM_SCALE {
        return None;
    }
    let keep = PPM_SCALE - spread_ppm;
    let forward = u64::try_from(market_fx.checked_mul(keep)? / PPM_SCALE).ok()?;
    if forward == 0 {
        return None;
    }
    let back = u64::try_from(
        RATE_SCALE
            .checked_mul(RATE_SCALE)?
            .checked_mul(keep)?
            .checked_div(market_fx.checked_mul(PPM_SCALE)?)?,
    )
    .ok()?;
    (back > 0).then_some((forward, back))
}

/// Human "to per 1 from" for a chain rate, for printing.
fn human_rate(fx: u64, prec_from: u32, prec_to: u32) -> String {
    let v = fx as f64 / RATE_SCALE as f64 * 10f64.powi(prec_from as i32)
        / 10f64.powi(prec_to as i32);
    format!("{v:.6}")
}

fn relative_change_ppm(new: u128, old: u128) -> u128 {
    if old == 0 {
        return u128::MAX;
    }
    new.abs_diff(old) * PPM_SCALE / old
}

/// "12.345" -> 12_345_000_000 at 9 digits. Extra digits are dropped.
fn parse_scaled(s: &str, digits: u32) -> Option<u128> {
    let s = s.trim();
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let whole: u128 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let mut frac = frac.to_string();
    frac.truncate(digits as usize);
    while frac.len() < digits as usize {
        frac.push('0');
    }
    let frac: u128 = frac.parse().ok()?;
    whole.checked_mul(10u128.pow(digits))?.checked_add(frac)
}

/// A human amount at an asset's precision. Refuses more decimals than it has.
fn human_to_raw(s: &str, precision: u32) -> Option<u64> {
    let t = s.trim();
    if let Some((_, frac)) = t.split_once('.') {
        if frac.len() > precision as usize {
            return None;
        }
    }
    u64::try_from(parse_scaled(t, precision)?).ok()
}

// ---- I/O ----------------------------------------------------------------

fn fetch_rate(cfg: &Config) -> Result<String, String> {
    let url = format!(
        "{}?source={}&target={}",
        cfg.rates_url,
        cfg.sym_a.to_uppercase(),
        cfg.sym_b.to_uppercase()
    );
    let headers = [format!("Authorization: Bearer {}", cfg.token)];
    let body = curl(&url, &headers, None)?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("bad Wise reply: {e}"))?;
    let rate = v
        .get(0)
        .and_then(|r| r.get("rate"))
        .and_then(Value::as_f64)
        .ok_or("Wise reply has no rate")?;
    if !rate.is_finite() || rate <= 0.0 {
        return Err(format!("Wise returned an unusable rate: {rate}"));
    }
    Ok(format!("{rate:.9}").trim_end_matches('0').trim_end_matches('.').to_string())
}

fn lookup_assets(cfg: &Config) -> Result<(Asset, Asset), String> {
    let url = favor_graphql_url(&cfg.api)?;
    let body = curl(
        &url,
        &["content-type: application/json".to_string()],
        Some(r#"{"query":"{ assets { id symbol precision } }"}"#),
    )
    .map_err(|e| format!("could not reach Favor at {url}: {e}"))?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let list = v
        .pointer("/data/assets")
        .and_then(Value::as_array)
        .ok_or("Favor returned no assets")?;
    let find = |symbol: &str| -> Result<Asset, String> {
        let row = list
            .iter()
            .find(|r| {
                r.get("symbol")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.eq_ignore_ascii_case(symbol))
            })
            .ok_or_else(|| format!("asset {} is not registered in Favor", symbol.to_uppercase()))?;
        let num = |key: &str| -> Option<u64> {
            match row.get(key)? {
                Value::Number(n) => n.as_u64(),
                Value::String(s) => s.parse().ok(),
                _ => None,
            }
        };
        Ok(Asset {
            id: u16::try_from(num("id").ok_or("asset has no id")?).map_err(|e| e.to_string())?,
            precision: u32::try_from(num("precision").ok_or("asset has no precision")?)
                .map_err(|e| e.to_string())?,
        })
    };
    Ok((find(&cfg.sym_a)?, find(&cfg.sym_b)?))
}

/// `http://psibase.localhost:8080` -> `http://favor.psibase.localhost:8080/graphql`.
fn favor_graphql_url(api: &str) -> Result<String, String> {
    let api = api.trim_end_matches('/');
    let (scheme, host) = api.split_once("://").ok_or("--api needs a scheme")?;
    Ok(format!("{scheme}://favor.{host}/graphql"))
}

/// GET, or POST when `body` is set. The request goes to curl on stdin, so a
/// token never shows up in the process list.
fn curl(url: &str, headers: &[String], body: Option<&str>) -> Result<String, String> {
    let quote = |s: &str| {
        let mut out = String::from("\"");
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    };
    let mut config = format!("url = {}\n", quote(url));
    for h in headers {
        config.push_str(&format!("header = {}\n", quote(h)));
    }
    if let Some(b) = body {
        config.push_str(&format!("data = {}\n", quote(b)));
    }
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", "20", "--fail", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run curl: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(config.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---- config -------------------------------------------------------------

fn parse_args() -> Result<Option<Config>, String> {
    let mut args = std::env::args().skip(1);
    let mut opts: HashMap<String, String> = HashMap::new();
    let mut flags: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--once" | "--send" => flags.push(arg),
            name if name.starts_with("--") => {
                let value = args.next().ok_or(format!("{name} needs a value"))?;
                opts.insert(name.trim_start_matches("--").to_string(), value);
            }
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    let flag = |name: &str| flags.iter().any(|f| f == name);
    let get = |name: &str| opts.get(name).cloned();
    let num = |name: &str, default: &str| -> Result<String, String> {
        Ok(get(name).unwrap_or_else(|| default.to_string()))
    };

    let env = load_env();
    let token = std::env::var("WISE_API_TOKEN")
        .ok()
        .or_else(|| env.get("WISE_API_TOKEN").cloned())
        .filter(|t| !t.trim().is_empty())
        .ok_or("WISE_API_TOKEN is not set (put it in a .env file)")?;
    let rates_url = std::env::var("WISE_RATES_URL")
        .ok()
        .or_else(|| env.get("WISE_RATES_URL").cloned())
        .unwrap_or_else(|| "https://api.wise.com/2026Q4/rates".to_string());

    // A percent to four decimals is parts per million: 1.0% is 10_000 ppm.
    let spread_ppm = parse_scaled(&num("spread-pct", "1.0")?, 4)
        .ok_or("--spread-pct must be a number like 1.5")?;
    let max_jump_ppm = parse_scaled(&num("max-jump-pct", "3")?, 4)
        .ok_or("--max-jump-pct must be a number")?;
    if spread_ppm >= PPM_SCALE {
        return Err("--spread-pct must be under 100".into());
    }

    let send = flag("--send");
    let key = get("key");
    // A remote chain rejects unsigned transactions, so ask for a key there.
    let local = cfg_is_local(&get("api").unwrap_or_else(|| DEFAULT_API.into()));
    if send && key.is_none() && !local {
        return Err("--send to a remote chain needs --key".into());
    }

    Ok(Some(Config {
        poster: get("poster").ok_or("--poster is required")?,
        sym_a: get("a").unwrap_or_else(|| "AUD".into()),
        sym_b: get("b").unwrap_or_else(|| "USD".into()),
        limit_a: get("limit-a").ok_or("--limit-a is required")?,
        limit_b: get("limit-b"),
        spread_ppm,
        ttl_secs: num("ttl-secs", "900")?
            .parse()
            .map_err(|_| "--ttl-secs must be a whole number")?,
        interval_secs: num("interval-secs", "60")?
            .parse()
            .map_err(|_| "--interval-secs must be a whole number")?,
        max_jump_ppm,
        api: get("api").unwrap_or_else(|| DEFAULT_API.into()),
        once: flag("--once"),
        send,
        key,
        token,
        rates_url,
    }))
}

/// KEY=VALUE lines from `.env` here, else in the parent directory.
fn load_env() -> HashMap<String, String> {
    let text = ["./.env", "../.env"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (k, v) = line.split_once('=')?;
            Some((
                k.trim().to_string(),
                v.trim().trim_matches('"').trim_matches('\'').to_string(),
            ))
        })
        .collect()
}

// ---- time ---------------------------------------------------------------

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Unix seconds as RFC 3339 in UTC, e.g. `2027-01-15T08:00:00+00:00`.
fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+00:00",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_matches_the_service_example() {
        // The service docs: 5% on 1.20 is forward 1_140_000 and back 791_666.
        assert_eq!(exchange_rates(1_200_000, 50_000), Some((1_140_000, 791_666)));
        assert_eq!(exchange_rates(1_000_000, 0), Some((1_000_000, 1_000_000)));
        assert_eq!(exchange_rates(1_200_000, 1_000_000), None);
    }

    #[test]
    fn market_rate_keeps_more_than_asset_precision() {
        // Two-decimal assets. The rate keeps its own digits.
        assert_eq!(market_fx("0.65", 2, 2), Some(650_000));
        assert_eq!(market_fx("0.653456", 2, 2), Some(653_456));
        // Different precisions move the scale.
        assert_eq!(market_fx("2", 0, 2), Some(200_000_000));
        assert_eq!(market_fx("0", 2, 2), None);
    }

    #[test]
    fn amounts_respect_precision() {
        assert_eq!(human_to_raw("12.5", 2), Some(1_250));
        assert_eq!(human_to_raw("500", 2), Some(50_000));
        assert_eq!(human_to_raw("1.234", 2), None);
        assert_eq!(human_to_raw("abc", 2), None);
    }

    /// Bytes produced by the service's own `fracpack` for `st_fx_ofr`.
    #[test]
    fn packed_offer_matches_fracpack() {
        assert_eq!(
            hex(&pack_fx_offer(7, 144, true, 658_201, 500, 1_800_000_000, false)),
            "1e00070090000119000000190b0a00000000001700000000d2496b0000000000080000000000000000000800f401000000000000"
        );
        assert_eq!(
            hex(&pack_fx_offer(144, 7, false, 1_489_057, 3_324_250, 0, false)),
            "1e00900007000019000000a1b8160000000000170000000000000000000000000800000000000000000008005ab9320000000000"
        );
        assert_eq!(
            hex(&pack_fx_offer(1, 2, true, u64::MAX, u64::MAX, -5, true)),
            "1e00010002000119000000ffffffffffffffff17000000fbffffffffffffff01080000000000000000000800ffffffffffffffff"
        );
    }

    #[test]
    fn percent_becomes_ppm() {
        assert_eq!(parse_scaled("1.0", 4), Some(10_000));
        assert_eq!(parse_scaled("0.5", 4), Some(5_000));
        assert_eq!(parse_scaled("5", 4), Some(50_000));
    }

    #[test]
    fn change_is_relative() {
        assert_eq!(relative_change_ppm(1_010_000, 1_000_000), 10_000);
        assert_eq!(relative_change_ppm(990_000, 1_000_000), 10_000);
    }

    #[test]
    fn times_are_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00+00:00");
        assert_eq!(rfc3339(1_800_000_000), "2027-01-15T08:00:00+00:00");
    }

    #[test]
    fn graphql_url_is_the_favor_subdomain() {
        assert_eq!(
            favor_graphql_url("http://psibase.localhost:8080/").unwrap(),
            "http://favor.psibase.localhost:8080/graphql"
        );
    }
}
