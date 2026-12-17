use pgrx::datum::{Array, TimestampWithTimeZone};

#[inline]
fn ts_to_us(ts: TimestampWithTimeZone) -> i64 {
    i64::from(ts)
}

macro_rules! collect_sorted_events {
    ($ts:expr, $events:expr) => {{
        let mut items: Vec<(i64, &str)> = Vec::new();
        let mut is_sorted = true;
        let mut prev_t = i64::MIN;
        for (t_opt, e_opt) in $ts.iter().zip($events.iter()) {
            if let (Some(t), Some(e)) = (t_opt, e_opt) {
                let t_us = ts_to_us(t);
                if t_us < prev_t {
                    is_sorted = false;
                }
                prev_t = t_us;
                items.push((t_us, e));
            }
        }
        if !is_sorted {
            items.sort_by_key(|&(t, _)| t);
        }
        items
    }};
}

pub fn path_transitions(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    timeout_secs: Option<f64>,
    dedup_consecutive: bool,
) -> Vec<String> {
    let timeout_us = timeout_secs.map(|s| {
        if s < 0.0 || !s.is_finite() {
            pgrx::error!("timeout_secs must be non-negative and finite");
        }
        (s * 1_000_000.0).round() as i64
    });

    let items = collect_sorted_events!(ts, events);
    if items.len() < 2 {
        return Vec::new();
    }

    let mut edges: Vec<String> = Vec::new();
    let mut prev_t = items[0].0;
    let mut prev_e = items[0].1;

    for &(t, e) in &items[1..] {
        let session_break = match timeout_us {
            Some(lim) => (t - prev_t) > lim,
            None => false,
        };
        if session_break {
            prev_t = t;
            prev_e = e;
            continue;
        }
        if dedup_consecutive && e == prev_e {
            prev_t = t;
            continue;
        }
        let mut s = String::with_capacity(prev_e.len() + 4 + e.len());
        s.push_str(prev_e);
        s.push_str(" -> ");
        s.push_str(e);
        edges.push(s);
        prev_t = t;
        prev_e = e;
    }
    edges
}

pub fn path_compact(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    max_len: i32,
    dedup_consecutive: bool,
) -> String {
    if max_len <= 0 {
        return String::new();
    }
    let items = collect_sorted_events!(ts, events);
    if items.is_empty() {
        return String::new();
    }

    let limit = max_len as usize;
    let mut out = String::new();
    let mut count = 0usize;
    let mut prev_e: Option<&str> = None;

    for &(_, e) in &items {
        if dedup_consecutive && prev_e == Some(e) {
            continue;
        }
        if count > 0 {
            out.push_str(" -> ");
        }
        out.push_str(e);
        prev_e = Some(e);
        count += 1;
        if count >= limit {
            break;
        }
    }
    out
}

pub fn sequence_match(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    pattern: Array<&str>,
    max_gap_secs: Option<f64>,
) -> bool {
    let pat: Vec<&str> = pattern.iter().flatten().collect();
    if pat.is_empty() {
        return true;
    }
    let max_gap_us = max_gap_secs.map(|s| {
        if s < 0.0 || !s.is_finite() {
            pgrx::error!("max_gap_secs must be non-negative and finite");
        }
        (s * 1_000_000.0).round() as i64
    });

    let items = collect_sorted_events!(ts, events);
    if items.is_empty() {
        return false;
    }

    let m = pat.len();
    let mut state: Vec<Option<i64>> = vec![None; m];

    for &(t, e) in &items {
        for k in (0..m).rev() {
            if pat[k] == e {
                if k == 0 {
                    state[0] = Some(t);
                    if m == 1 {
                        return true;
                    }
                } else if let Some(prev_t) = state[k - 1] {
                    let gap_ok = match max_gap_us {
                        Some(lim) => (t - prev_t) <= lim,
                        None => true,
                    };
                    if gap_ok {
                        state[k] = Some(t);
                        if k + 1 == m {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub fn time_between_events(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    from_event: &str,
    to_event: &str,
    mode: &str,
) -> Option<f64> {
    if !matches!(mode, "first" | "min" | "median") {
        pgrx::error!("invalid mode '{}': expected 'first', 'min', or 'median'", mode);
    }
    let items = collect_sorted_events!(ts, events);
    if items.is_empty() {
        return None;
    }

    let mut deltas: Vec<i64> = Vec::new();
    let mut pending_from: Option<i64> = None;

    for &(t, e) in &items {
        if e == to_event {
            if let Some(t0) = pending_from {
                let dt = t - t0;
                if mode == "first" {
                    return Some(dt as f64 / 1_000_000.0);
                }
                deltas.push(dt);
                pending_from = None;
            }
        }
        if e == from_event && pending_from.is_none() {
            pending_from = Some(t);
        }
    }

    if deltas.is_empty() {
        return None;
    }
    match mode {
        "min" => deltas.into_iter().min().map(|d| d as f64 / 1_000_000.0),
        "median" => {
            deltas.sort_unstable();
            let n = deltas.len();
            let med = if n % 2 == 1 {
                deltas[n / 2] as f64
            } else {
                (deltas[n / 2 - 1] as f64 + deltas[n / 2] as f64) / 2.0
            };
            Some(med / 1_000_000.0)
        }
        _ => unreachable!(),
    }
}
