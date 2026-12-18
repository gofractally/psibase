//! Time is PSIO's: the four psibase names are `psio::time` values, with
//! PSIO's API (`from_ticks` / `ticks`, `to_unit` / `floor` / `ceil`, the
//! operators, `Display` / `FromStr`, serde, chrono and GraphQL).
//!
//! `Seconds` / `MicroSeconds` name the *durations* here; PSIO's units of the
//! same meaning are `psio::time::Seconds` / `psio::time::Micros`.

/// Seconds since the Unix epoch.
pub type TimePointSec = psio::time::TimePoint<psio::time::Seconds>;
/// Microseconds since the Unix epoch.
pub type TimePointUSec = psio::time::TimePoint<psio::time::Micros>;
/// The time of a block (gofractally/psibase#2581): seconds since 1970 in
/// 32 unsigned bits, to 2106. C++ `psibase::TimePointSec32`. Packed as a
/// plain `u32`; its text has no fraction of a second.
pub type TimePointSec32 = psio::time::TimePoint<psio::time::Seconds, u32>;

/// A block's time as 64-bit seconds (what expirations are counted in).
pub fn seconds_of(time: TimePointSec32) -> TimePointSec {
    TimePointSec::from_ticks(i64::from(time.ticks()))
}

/// A block's time in microseconds: for a service whose own rows and
/// events keep times in microseconds.
pub fn micros_of(time: TimePointSec32) -> TimePointUSec {
    TimePointUSec::from_ticks(i64::from(time.ticks()) * 1_000_000)
}

/// A block's time from 64-bit seconds since 1970; `None` for a time that
/// is not within 1970 to 2106 (nothing is cut to 32 bits).
pub fn block_time_from_seconds(seconds: i64) -> Option<TimePointSec32> {
    u32::try_from(seconds).ok().map(TimePointSec32::from_ticks)
}
/// A number of seconds.
pub type Seconds = psio::time::Duration<psio::time::Seconds>;
/// A number of microseconds.
pub type MicroSeconds = psio::time::Duration<psio::time::Micros>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_and_keys_are_the_tick_count() {
        let t = TimePointSec::from_ticks(1795342530);
        assert_eq!(psio::to_pssz(&t), 1795342530i64.to_le_bytes());
        assert_eq!(
            psio::from_pssz::<TimePointSec>(&psio::to_pssz(&t)).unwrap(),
            t
        );
        assert_eq!(psio::to_key(&t), psio::to_key(&1795342530i64));
        assert_eq!(psio::to_key(&t), [0x80, 0, 0, 0, 0x6b, 0x02, 0xc0, 0xc2]);
        let t = TimePointUSec::from_ticks(-1);
        assert_eq!(psio::to_pssz(&t), (-1i64).to_le_bytes());
        assert_eq!(
            psio::to_key(&t),
            [0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]
        );
        assert_eq!(psio::to_pssz(&Seconds::from_ticks(5)), 5i64.to_le_bytes());
        assert_eq!(psio::to_key(&Seconds::from_ticks(5)), psio::to_key(&5i64));
        assert_eq!(
            psio::to_pssz(&MicroSeconds::from_ticks(5)),
            5i64.to_le_bytes()
        );
        assert_eq!(
            psio::to_key(&MicroSeconds::from_ticks(5)),
            psio::to_key(&5i64)
        );
        assert_eq!(
            psio::to_key(&Some(t)),
            [1, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]
        );
    }

    #[test]
    fn json_is_psio_text() {
        let sec = TimePointSec::from_ticks(1795342530);
        let usec = TimePointUSec::from_ticks(1795342530123456);
        // Before PSIO's types: "2026-11-22T10:15:30+00:00" and
        // "2026-11-22T10:15:30.123456+00:00".
        assert_eq!(
            serde_json::to_string(&sec).unwrap(),
            r#""2026-11-22T10:15:30Z""#
        );
        assert_eq!(
            serde_json::to_string(&usec).unwrap(),
            r#""2026-11-22T10:15:30.123456Z""#
        );
        // A whole second in microseconds has its six digits (before: none).
        assert_eq!(
            serde_json::to_string(&TimePointUSec::from_ticks(1795342530000000)).unwrap(),
            r#""2026-11-22T10:15:30.000000Z""#
        );
        assert_eq!(sec.to_string(), "2026-11-22T10:15:30Z");
        assert_eq!(usec.to_string(), "2026-11-22T10:15:30.123456Z");

        // What C++ writes, and what this crate wrote before.
        for text in [
            r#""2026-11-22T10:15:30Z""#,
            r#""2026-11-22T10:15:30+00:00""#,
            r#""2026-11-22T12:15:30+02:00""#,
            r#""2026-11-22T10:15:30.000Z""#,
        ] {
            assert_eq!(serde_json::from_str::<TimePointSec>(text).unwrap(), sec);
        }
        for text in [
            r#""2026-11-22T10:15:30.123456Z""#,
            r#""2026-11-22T10:15:30.123456+00:00""#,
            r#""2026-11-22T10:15:30.123456000Z""#,
        ] {
            assert_eq!(serde_json::from_str::<TimePointUSec>(text).unwrap(), usec);
        }
        assert_eq!(
            serde_json::from_str::<TimePointUSec>(r#""2026-11-22T10:15:30Z""#).unwrap(),
            sec.into()
        );
        // A fraction the unit cannot hold is an error (before: dropped).
        assert!(serde_json::from_str::<TimePointSec>(r#""2026-11-22T10:15:30.5Z""#).is_err());

        // A duration is its tick count (before: {"value":5}).
        assert_eq!(serde_json::to_string(&Seconds::from_ticks(5)).unwrap(), "5");
        assert_eq!(
            serde_json::to_string(&MicroSeconds::from_ticks(-5)).unwrap(),
            "-5"
        );
        assert_eq!(
            serde_json::from_str::<Seconds>("5").unwrap(),
            Seconds::from_ticks(5)
        );
    }

    #[test]
    fn graphql_scalars_are_psio_s() {
        use async_graphql::{InputType, OutputType};
        // Before: TimePointSec, TimePointUSec; the durations were not scalars.
        assert_eq!(<TimePointSec as OutputType>::type_name(), "DateTimeSeconds");
        assert_eq!(
            <TimePointUSec as OutputType>::type_name(),
            "DateTimeMicroseconds"
        );
        assert_eq!(<Seconds as OutputType>::type_name(), "Seconds");
        assert_eq!(<MicroSeconds as OutputType>::type_name(), "Microseconds");
        let sec = TimePointSec::from_ticks(1795342530);
        assert_eq!(
            sec.to_value(),
            async_graphql::Value::String("2026-11-22T10:15:30Z".into())
        );
        assert_eq!(
            <TimePointSec as InputType>::parse(Some(async_graphql::Value::String(
                "2026-11-22T10:15:30+00:00".into()
            )))
            .unwrap(),
            sec
        );
    }

    #[test]
    fn unit_conversions() {
        let usec = TimePointUSec::from_ticks(1795342530123456);
        let sec = TimePointSec::from_ticks(1795342530);
        assert_eq!(usec.floor::<psio::time::Seconds>(), sec);
        assert_eq!(
            usec.ceil::<psio::time::Seconds>(),
            sec + Seconds::from_ticks(1)
        );
        assert_eq!(
            sec.to_unit::<psio::time::Micros>().unwrap().ticks(),
            1795342530000000
        );
        assert_eq!(
            MicroSeconds::from(Seconds::from_ticks(2)),
            MicroSeconds::from_ticks(2_000_000)
        );
    }
}
