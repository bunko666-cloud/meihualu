use pgrx::datum::{Array, Range, TimestampWithTimeZone};
use pgrx::prelude::*;

mod funnel;
mod path;
mod session;

::pgrx::pg_module_magic!(name, version);


/// 0.1.1: ±infinity values inside a timestamptz[] argument are rejected with SQLSTATE 22008.
/// In 0.1.0 they were converted to the extreme i64 values, which overflowed/wrapped in
/// timestamp arithmetic and produced meaningless results (same pattern as lanque 0.1.1).
/// NULL array arguments are handled before the function body (STRICT functions return NULL;
/// non-STRICT functions raise their existing NULL-argument error), so NULL is always checked
/// before infinity. NULL elements inside the array are still ignored.
#[inline]
fn reject_infinite_ts_array(a: &Array<TimestampWithTimeZone>, fn_name: &str, arg: &str) {
    for item in a.iter().flatten() {
        if !item.is_finite() {
            ereport!(
                PgLogLevel::ERROR,
                PgSqlErrorCode::ERRCODE_DATETIME_FIELD_OVERFLOW,
                format!("{fn_name}: infinite timestamp is not supported (argument \"{arg}\")"),
                "Remove 'infinity' or '-infinity' from the timestamp array."
            );
        }
    }
}

/// 0.1.1: a NULL argument that is not allowed raises SQLSTATE 22004 (null_value_not_allowed)
/// with the message [FN]: argument "[PARAM]" must not be NULL (same as lanque 0.1.2).
/// In 0.1.0 the two non-STRICT functions raised pgrx-style XX000 "N was null" /
/// "argument 3 must not be null". STRICT functions still return NULL for NULL arguments.
/// Checks run in argument order, and before the +/-infinity checks.
fn require_not_null<T>(v: Option<T>, fn_name: &str, arg: &str) -> T {
    match v {
        Some(x) => x,
        None => {
            ereport!(
                PgLogLevel::ERROR,
                PgSqlErrorCode::ERRCODE_NULL_VALUE_NOT_ALLOWED,
                format!("{fn_name}: argument \"{arg}\" must not be NULL")
            );
            unreachable!("ereport!(ERROR) does not return")
        }
    }
}

/// 0.1.1: shared upper bound for result arrays whose length is chosen by a user parameter
/// (same limit and message in meihualu and meihualu_portable).
pub(crate) const MAX_RESULT_ARRAY_LEN: i32 = 10_000_000;

// ── 1. Event Funnel (5 functions) ────────────────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_window_funnel(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    steps: Array<&str>,
    mode: default!(&str, "'default'"),
) -> i32 {
    reject_infinite_ts_array(&ts, "meihualu_window_funnel", "ts");
    funnel::window_funnel_text(window_secs, ts, events, steps, mode).0
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_window_funnel_i32(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<i32>,
    steps: Array<i32>,
    mode: default!(&str, "'default'"),
) -> i32 {
    reject_infinite_ts_array(&ts, "meihualu_window_funnel_i32", "ts");
    funnel::window_funnel_i32(window_secs, ts, events, steps, mode)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_funnel_step_times(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    steps: Array<&str>,
) -> Vec<f64> {
    reject_infinite_ts_array(&ts, "meihualu_funnel_step_times", "ts");
    let (_, times_us) = funnel::window_funnel_text(window_secs, ts, events, steps, "default");
    times_us.into_iter().map(|u| u as f64 / 1_000_000.0).collect()
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_funnel_counts(max_steps: i32, reached_steps: Array<i32>) -> Vec<i64> {
    if max_steps <= 0 {
        return Vec::new();
    }
    if max_steps > MAX_RESULT_ARRAY_LEN {
        ereport!(
            PgLogLevel::ERROR,
            PgSqlErrorCode::ERRCODE_PROGRAM_LIMIT_EXCEEDED,
            format!("meihualu_funnel_counts: max_steps {max_steps} is too large (limit {MAX_RESULT_ARRAY_LEN})")
        );
    }
    let m = max_steps as usize;
    let mut counts = vec![0i64; m];
    for r in reached_steps.iter().flatten() {
        if r > 0 {
            let cap = (r as usize).min(m);
            for slot in counts.iter_mut().take(cap) {
                *slot += 1;
            }
        }
    }
    counts
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_retention(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    anchor_event: &str,
    return_event: &str,
    bucket_secs: f64,
    num_buckets: i32,
) -> Vec<bool> {
    reject_infinite_ts_array(&ts, "meihualu_retention", "ts");
    funnel::retention(ts, events, anchor_event, return_event, bucket_secs, num_buckets)
}

// ── 2. Sessionization (5 functions) ──────────────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_ids(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Vec<Option<i32>> {
    reject_infinite_ts_array(&ts, "meihualu_session_ids", "ts");
    session::session_ids(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_count(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> i32 {
    reject_infinite_ts_array(&ts, "meihualu_session_count", "ts");
    session::session_count(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_durations(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> Vec<f64> {
    reject_infinite_ts_array(&ts, "meihualu_session_durations", "ts");
    session::session_durations(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_bounds(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Vec<Range<TimestampWithTimeZone>> {
    reject_infinite_ts_array(&ts, "meihualu_session_bounds", "ts");
    session::session_bounds(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_bounce_rate(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Option<f64> {
    reject_infinite_ts_array(&ts, "meihualu_session_bounce_rate", "ts");
    session::session_bounce_rate(ts, timeout_secs)
}

// ── 3. Path & Sequence Analysis (4 functions) ────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_path_transitions(
    ts: Option<Array<TimestampWithTimeZone>>,
    events: Option<Array<&str>>,
    timeout_secs: default!(Option<f64>, "NULL"),
    dedup_consecutive: default!(Option<bool>, true),
) -> Vec<String> {
    let ts = require_not_null(ts, "meihualu_path_transitions", "ts");
    let events = require_not_null(events, "meihualu_path_transitions", "events");
    let dedup_consecutive = require_not_null(dedup_consecutive, "meihualu_path_transitions", "dedup_consecutive");
    reject_infinite_ts_array(&ts, "meihualu_path_transitions", "ts");
    path::path_transitions(ts, events, timeout_secs, dedup_consecutive)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_path_compact(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    max_len: default!(i32, 10),
    dedup_consecutive: default!(bool, true),
) -> String {
    reject_infinite_ts_array(&ts, "meihualu_path_compact", "ts");
    path::path_compact(ts, events, max_len, dedup_consecutive)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_sequence_match(
    ts: Option<Array<TimestampWithTimeZone>>,
    events: Option<Array<&str>>,
    pattern: Option<Array<&str>>,
    max_gap_secs: default!(Option<f64>, "NULL"),
) -> bool {
    let ts = require_not_null(ts, "meihualu_sequence_match", "ts");
    let events = require_not_null(events, "meihualu_sequence_match", "events");
    let pattern = require_not_null(pattern, "meihualu_sequence_match", "pattern");
    reject_infinite_ts_array(&ts, "meihualu_sequence_match", "ts");
    path::sequence_match(ts, events, pattern, max_gap_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_time_between_events(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    from_event: &str,
    to_event: &str,
    mode: default!(&str, "'first'"),
) -> Option<f64> {
    reject_infinite_ts_array(&ts, "meihualu_time_between_events", "ts");
    path::time_between_events(ts, events, from_event, to_event, mode)
}
