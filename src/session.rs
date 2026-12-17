use pgrx::datum::{Array, Range, RangeBound, TimestampWithTimeZone};

#[inline]
fn ts_to_us(ts: TimestampWithTimeZone) -> i64 {
    i64::from(ts)
}

#[inline]
fn us_to_ts(us: i64) -> TimestampWithTimeZone {
    TimestampWithTimeZone::try_from(us).expect("valid PG timestamptz")
}

/// Extract non-null (ts_us, original_index) pairs, sorted by ts_us if needed.
fn collect_sorted_ts(ts: Array<TimestampWithTimeZone>) -> (usize, Vec<(i64, usize)>) {
    let mut items: Vec<(i64, usize)> = Vec::new();
    let mut total_len = 0usize;
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for (idx, t_opt) in ts.iter().enumerate() {
        total_len = idx + 1;
        if let Some(t) = t_opt {
            let t_us = ts_to_us(t);
            if t_us < prev_t {
                is_sorted = false;
            }
            prev_t = t_us;
            items.push((t_us, idx));
        }
    }
    if !is_sorted {
        items.sort_by_key(|&(t, _)| t);
    }
    (total_len, items)
}

pub fn session_ids(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> Vec<Option<i32>> {
    if timeout_secs < 0.0 || !timeout_secs.is_finite() {
        pgrx::error!("timeout_secs must be non-negative and finite");
    }
    let timeout_us = (timeout_secs * 1_000_000.0).round() as i64;
    let (total_len, items) = collect_sorted_ts(ts);
    let mut out: Vec<Option<i32>> = vec![None; total_len];
    if items.is_empty() {
        return out;
    }

    let mut sid: i32 = 1;
    let mut prev_t = items[0].0;
    out[items[0].1] = Some(sid);

    for &(t, orig_idx) in &items[1..] {
        if t - prev_t > timeout_us {
            sid += 1;
        }
        out[orig_idx] = Some(sid);
        prev_t = t;
    }
    out
}

pub fn session_count(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> i32 {
    if timeout_secs < 0.0 || !timeout_secs.is_finite() {
        pgrx::error!("timeout_secs must be non-negative and finite");
    }
    let timeout_us = (timeout_secs * 1_000_000.0).round() as i64;
    let mut vals: Vec<i64> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for t in ts.iter().flatten() {
        let t_us = ts_to_us(t);
        if t_us < prev_t {
            is_sorted = false;
        }
        prev_t = t_us;
        vals.push(t_us);
    }
    if vals.is_empty() {
        return 0;
    }
    if !is_sorted {
        vals.sort_unstable();
    }
    let mut count = 1i32;
    for w in vals.windows(2) {
        if w[1] - w[0] > timeout_us {
            count += 1;
        }
    }
    count
}

pub fn session_durations(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> Vec<f64> {
    if timeout_secs < 0.0 || !timeout_secs.is_finite() {
        pgrx::error!("timeout_secs must be non-negative and finite");
    }
    let timeout_us = (timeout_secs * 1_000_000.0).round() as i64;
    let mut vals: Vec<i64> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for t in ts.iter().flatten() {
        let t_us = ts_to_us(t);
        if t_us < prev_t {
            is_sorted = false;
        }
        prev_t = t_us;
        vals.push(t_us);
    }
    if vals.is_empty() {
        return Vec::new();
    }
    if !is_sorted {
        vals.sort_unstable();
    }

    let mut durs: Vec<f64> = Vec::new();
    let mut s_start = vals[0];
    let mut s_end = vals[0];
    for &t in &vals[1..] {
        if t - s_end > timeout_us {
            durs.push((s_end - s_start) as f64 / 1_000_000.0);
            s_start = t;
            s_end = t;
        } else {
            s_end = t;
        }
    }
    durs.push((s_end - s_start) as f64 / 1_000_000.0);
    durs
}

pub fn session_bounds(
    ts: Array<TimestampWithTimeZone>,
    timeout_secs: f64,
) -> Vec<Range<TimestampWithTimeZone>> {
    if timeout_secs < 0.0 || !timeout_secs.is_finite() {
        pgrx::error!("timeout_secs must be non-negative and finite");
    }
    let timeout_us = (timeout_secs * 1_000_000.0).round() as i64;
    let mut vals: Vec<i64> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for t in ts.iter().flatten() {
        let t_us = ts_to_us(t);
        if t_us < prev_t {
            is_sorted = false;
        }
        prev_t = t_us;
        vals.push(t_us);
    }
    if vals.is_empty() {
        return Vec::new();
    }
    if !is_sorted {
        vals.sort_unstable();
    }

    let mut out: Vec<Range<TimestampWithTimeZone>> = Vec::new();
    let mut s_start = vals[0];
    let mut s_end = vals[0];
    for &t in &vals[1..] {
        if t - s_end > timeout_us {
            out.push(Range::new(
                RangeBound::Inclusive(us_to_ts(s_start)),
                RangeBound::Inclusive(us_to_ts(s_end)),
            ));
            s_start = t;
            s_end = t;
        } else {
            s_end = t;
        }
    }
    out.push(Range::new(
        RangeBound::Inclusive(us_to_ts(s_start)),
        RangeBound::Inclusive(us_to_ts(s_end)),
    ));
    out
}

pub fn session_bounce_rate(ts: Array<TimestampWithTimeZone>, timeout_secs: f64) -> Option<f64> {
    if timeout_secs < 0.0 || !timeout_secs.is_finite() {
        pgrx::error!("timeout_secs must be non-negative and finite");
    }
    let timeout_us = (timeout_secs * 1_000_000.0).round() as i64;
    let mut vals: Vec<i64> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for t in ts.iter().flatten() {
        let t_us = ts_to_us(t);
        if t_us < prev_t {
            is_sorted = false;
        }
        prev_t = t_us;
        vals.push(t_us);
    }
    if vals.is_empty() {
        return None;
    }
    if !is_sorted {
        vals.sort_unstable();
    }

    let mut total_sessions = 0u64;
    let mut bounce_sessions = 0u64;
    let mut cur_len = 1u64;
    let mut prev = vals[0];

    for &t in &vals[1..] {
        if t - prev > timeout_us {
            total_sessions += 1;
            if cur_len == 1 {
                bounce_sessions += 1;
            }
            cur_len = 1;
        } else {
            cur_len += 1;
        }
        prev = t;
    }
    total_sessions += 1;
    if cur_len == 1 {
        bounce_sessions += 1;
    }
    Some(bounce_sessions as f64 / total_sessions as f64)
}
