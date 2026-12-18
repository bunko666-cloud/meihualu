use pgrx::datum::{Array, TimestampWithTimeZone};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum FunnelMode {
    Default,
    StrictOrder,
    StrictDeduplication,
    StrictIncrease,
}

impl FunnelMode {
    pub fn parse(mode: &str) -> Self {
        match mode {
            "default" | "" => Self::Default,
            "strict_order" => Self::StrictOrder,
            "strict_deduplication" => Self::StrictDeduplication,
            "strict_increase" => Self::StrictIncrease,
            other => pgrx::error!(
                "invalid funnel mode '{}': expected 'default', 'strict_order', 'strict_deduplication', or 'strict_increase'",
                other
            ),
        }
    }
}

/// Core ClickHouse-compatible windowFunnel algorithm on (ts_us, step_idx) pairs.
/// `step_idx`: 0..num_steps for matched funnel step, -1 for non-step event.
/// Input `events` is sorted by ts_us (stable).
/// Returns (max_step_reached: 0..=num_steps, step_elapsed_us for best achieved prefix).
pub fn eval_window_funnel(
    events: &[(i64, i32)],
    num_steps: usize,
    window_us: i64,
    mode: FunnelMode,
) -> (i32, Vec<i64>) {
    if num_steps == 0 || events.is_empty() || window_us < 0 {
        return (0, Vec::new());
    }

    // For each step k (0..num_steps), store the latest start timestamp (first_ts)
    // and the step arrival timestamps that reached step k.
    // DP state: best_start[k] = Option<i64> (latest step-0 timestamp that validly reached step k)
    // We also track last_ts[k] for strict_increase & elapsed times.
    let mut best_start: Vec<Option<i64>> = vec![None; num_steps];
    let mut best_last_ts: Vec<i64> = vec![0; num_steps];
    let mut best_times: Vec<Vec<i64>> = vec![Vec::new(); num_steps];

    let mut max_reached: usize = 0;
    let mut max_reached_times: Vec<i64> = Vec::new();

    for &(t, step) in events {
        if step < 0 {
            continue;
        }
        let s = step as usize;

        if mode == FunnelMode::StrictDeduplication {
            // If we already reached step s and see s again before advancing, reset chain at s
            // (for s > 0, invalidate best_start[s] if it was active and we see duplicate s)
            if s > 0 && best_start[s].is_some() {
                best_start[s] = None;
            }
        }

        if mode == FunnelMode::StrictOrder {
            // In strict_order, an out-of-order funnel step invalidates chains expecting a different next step:
            // Specifically, if a chain is at step k (expecting k+1) and we see step s != k+1 and s != 0,
            // invalidate chain at k.
            for k in 0..num_steps {
                if best_start[k].is_some() && k + 1 != s && s != 0 {
                    best_start[k] = None;
                }
            }
        }

        if s == 0 {
            // Start or restart a funnel chain at step 0
            best_start[0] = Some(t);
            best_last_ts[0] = t;
            best_times[0].clear();
            best_times[0].push(0);
            if max_reached == 0 {
                max_reached = 1;
                max_reached_times = vec![0];
            }
        } else if let Some(start_t) = best_start[s - 1] {
            let within_window = t >= start_t && (t - start_t) <= window_us;
            let time_ok = if mode == FunnelMode::StrictIncrease {
                t > best_last_ts[s - 1]
            } else {
                t >= best_last_ts[s - 1]
            };
            if within_window && time_ok {
                // Advance chain from s-1 to s
                let should_update = match best_start[s] {
                    None => true,
                    Some(prev_start) => start_t >= prev_start,
                };
                if should_update {
                    best_start[s] = Some(start_t);
                    best_last_ts[s] = t;
                    let mut times = best_times[s - 1].clone();
                    times.push(t - start_t);
                    best_times[s] = times;
                    if s + 1 > max_reached {
                        max_reached = s + 1;
                        max_reached_times = best_times[s].clone();
                    }
                }
            }
        }
    }

    (max_reached as i32, max_reached_times)
}

#[inline]
pub fn ts_to_us(ts: TimestampWithTimeZone) -> i64 {
    i64::from(ts)
}

pub fn window_funnel_text(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    steps: Array<&str>,
    mode: &str,
) -> (i32, Vec<i64>) {
    let fmode = FunnelMode::parse(mode);
    let step_list: Vec<&str> = steps.iter().flatten().collect();
    let num_steps = step_list.len();
    if num_steps == 0 || window_secs < 0.0 || !window_secs.is_finite() {
        return (0, Vec::new());
    }
    let window_us = (window_secs * 1_000_000.0).round() as i64;

    let mut pairs: Vec<(i64, i32)> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for (t_opt, e_opt) in ts.iter().zip(events.iter()) {
        if let (Some(t), Some(e)) = (t_opt, e_opt) {
            let t_us = ts_to_us(t);
            let idx = step_list.iter().position(|&s| s == e).map(|i| i as i32).unwrap_or(-1);
            if idx >= 0 {
                if t_us < prev_t {
                    is_sorted = false;
                }
                prev_t = t_us;
                pairs.push((t_us, idx));
            }
        }
    }

    if !is_sorted {
        pairs.sort_by_key(|&(t, _)| t);
    }

    eval_window_funnel(&pairs, num_steps, window_us, fmode)
}

pub fn window_funnel_i32(
    window_secs: f64,
    ts: Array<TimestampWithTimeZone>,
    events: Array<i32>,
    steps: Array<i32>,
    mode: &str,
) -> i32 {
    let fmode = FunnelMode::parse(mode);
    let step_list: Vec<i32> = steps.iter().flatten().collect();
    let num_steps = step_list.len();
    if num_steps == 0 || window_secs < 0.0 || !window_secs.is_finite() {
        return 0;
    }
    let window_us = (window_secs * 1_000_000.0).round() as i64;

    let mut pairs: Vec<(i64, i32)> = Vec::new();
    let mut is_sorted = true;
    let mut prev_t = i64::MIN;

    for (t_opt, e_opt) in ts.iter().zip(events.iter()) {
        if let (Some(t), Some(e)) = (t_opt, e_opt) {
            let t_us = ts_to_us(t);
            let idx = step_list.iter().position(|&s| s == e).map(|i| i as i32).unwrap_or(-1);
            if idx >= 0 {
                if t_us < prev_t {
                    is_sorted = false;
                }
                prev_t = t_us;
                pairs.push((t_us, idx));
            }
        }
    }

    if !is_sorted {
        pairs.sort_by_key(|&(t, _)| t);
    }

    eval_window_funnel(&pairs, num_steps, window_us, fmode).0
}

pub fn retention(
    ts: Array<TimestampWithTimeZone>,
    events: Array<&str>,
    anchor_event: &str,
    return_event: &str,
    bucket_secs: f64,
    num_buckets: i32,
) -> Vec<bool> {
    if num_buckets <= 0 || bucket_secs <= 0.0 || !bucket_secs.is_finite() {
        return Vec::new();
    }
    if num_buckets > crate::MAX_RESULT_ARRAY_LEN {
        pgrx::ereport!(
            pgrx::PgLogLevel::ERROR,
            pgrx::PgSqlErrorCode::ERRCODE_PROGRAM_LIMIT_EXCEEDED,
            format!(
                "meihualu_retention: num_buckets {num_buckets} is too large (limit {})",
                crate::MAX_RESULT_ARRAY_LEN
            )
        );
    }
    let n = num_buckets as usize;
    let bucket_us = (bucket_secs * 1_000_000.0).round() as i64;
    if bucket_us <= 0 {
        return vec![false; n];
    }

    let mut anchor_ts: Option<i64> = None;
    let mut return_ts: Vec<i64> = Vec::new();

    for (t_opt, e_opt) in ts.iter().zip(events.iter()) {
        if let (Some(t), Some(e)) = (t_opt, e_opt) {
            let t_us = ts_to_us(t);
            if e == anchor_event {
                anchor_ts = Some(match anchor_ts {
                    None => t_us,
                    Some(prev) => prev.min(t_us),
                });
            }
            if e == return_event {
                return_ts.push(t_us);
            }
        }
    }

    let mut flags = vec![false; n];
    let Some(t0) = anchor_ts else {
        return flags;
    };
    flags[0] = true;

    for t in return_ts {
        if t >= t0 {
            let b = ((t - t0) / bucket_us) as usize;
            if b < n {
                flags[b] = true;
            }
        }
    }
    flags
}
