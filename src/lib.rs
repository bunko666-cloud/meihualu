use pgrx::datum::{Array, Range, TimestampWithTimeZone};
use pgrx::prelude::*;

mod funnel;
mod path;
mod session;

::pgrx::pg_module_magic!(name, version);

// ── 1. Event Funnel (5 functions) ────────────────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_window_funnel(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    steps: Array<&str>,
    mode: default!(&str, "'default'"),
) -> i32 {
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
    funnel::window_funnel_i32(window_secs, ts, events, steps, mode)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_funnel_step_times(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    steps: Array<&str>,
) -> Vec<f64> {
    let (_, times_us) = funnel::window_funnel_text(window_secs, ts, events, steps, "default");
    times_us.into_iter().map(|u| u as f64 / 1_000_000.0).collect()
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_funnel_counts(max_steps: i32, reached_steps: Array<i32>) -> Vec<i64> {
    if max_steps <= 0 {
        return Vec::new();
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
    funnel::retention(ts, events, anchor_event, return_event, bucket_secs, num_buckets)
}

// ── 2. Sessionization (5 functions) ──────────────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_ids(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Vec<Option<i32>> {
    session::session_ids(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_count(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> i32 {
    session::session_count(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_durations(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> Vec<f64> {
    session::session_durations(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_bounds(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Vec<Range<TimestampWithTimeZone>> {
    session::session_bounds(ts, timeout_secs)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_session_bounce_rate(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Option<f64> {
    session::session_bounce_rate(ts, timeout_secs)
}

// ── 3. Path & Sequence Analysis (4 functions) ────────────────────────────────

#[pg_extern(immutable, parallel_safe)]
fn meihualu_path_transitions(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    timeout_secs: default!(Option<f64>, "NULL"),
    dedup_consecutive: default!(bool, true),
) -> Vec<String> {
    path::path_transitions(ts, events, timeout_secs, dedup_consecutive)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_path_compact(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    max_len: default!(i32, 10),
    dedup_consecutive: default!(bool, true),
) -> String {
    path::path_compact(ts, events, max_len, dedup_consecutive)
}

#[pg_extern(immutable, parallel_safe)]
fn meihualu_sequence_match(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    pattern: Array<&str>,
    max_gap_secs: default!(Option<f64>, "NULL"),
) -> bool {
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
    path::time_between_events(ts, events, from_event, to_event, mode)
}
