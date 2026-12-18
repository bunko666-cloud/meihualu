<p align="center">
  <img src="assets/meihualu-logo.png" alt="meihualu logo" width="180" />
</p>

<h1 align="center">meihualu（台灣梅花鹿）</h1>

<p align="center">
  <strong>PostgreSQL Event Funnel (<code>windowFunnel</code>), Retention, Sessionization &amp; Path-Transition Extension in Rust (pgrx)</strong>
</p>

<p align="center">
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="https://bunko666-cloud.github.io/projects/">Projects Hub</a> ·
  <a href="LICENSE">Apache-2.0</a>
</p>

---

**`meihualu`** (*Cervus nippon taiouanus*, Formosan Sika Deer) brings ClickHouse-style **`windowFunnel`**, **cohort retention**, **inactivity sessionization**, and **user-journey path transitions** natively into PostgreSQL 19 via **14 zero-SPI, `IMMUTABLE PARALLEL SAFE` Rust (`pgrx 0.19.5`) functions**.

## Features (14 `IMMUTABLE PARALLEL SAFE` Functions)

### 1. Event Funnel & Retention (5 functions)
| Function | Description |
|---|---|
| `meihualu_window_funnel(window_secs, ts, events, steps, mode)` | ClickHouse-style `windowFunnel` (`default`, `strict_order`, `strict_deduplication`, `strict_increase`); handles unsorted input automatically |
| `meihualu_window_funnel_i32(window_secs, ts, events_int, steps_int, mode)` | Zero-string-allocation integer event-code `windowFunnel` |
| `meihualu_funnel_step_times(window_secs, ts, events, steps)` | Elapsed seconds from Step 1 to each reached step (`float8[]`) |
| `meihualu_funnel_counts(max_steps, reached_steps)` | Aggregate user funnel depths into `[step1_users, step2_users, ..., stepN_users]` |
| `meihualu_retention(ts, events, anchor_event, return_event, bucket_secs, num_buckets)` | Multi-bucket cohort retention bitmask (`bool[]`) from first `anchor_event` |

### 2. Sessionization (5 functions)
| Function | Description |
|---|---|
| `meihualu_session_ids(ts, timeout_secs)` | 1-based session ID per event (`int4[]`, preserving original array order) |
| `meihualu_session_count(ts, timeout_secs)` | Fast session count with inactivity timeout |
| `meihualu_session_durations(ts, timeout_secs)` | Duration in seconds (`last_ts - first_ts`) for each session |
| `meihualu_session_bounds(ts, timeout_secs)` | Session `[start_ts, end_ts]` intervals as `tstzrange[]` (composable with `lanque`) |
| `meihualu_session_bounce_rate(ts, timeout_secs)` | Fraction of single-event bounce sessions |

### 3. Path Transitions & Sequence Matching (4 functions)
| Function | Description |
|---|---|
| `meihualu_path_transitions(ts, events, timeout_secs, dedup_consecutive)` | Directed `'A -> B'` transition edges (`text[]`) with optional session breaks & consecutive dedup |
| `meihualu_path_compact(ts, events, max_len, dedup_consecutive)` | Compact user journey string (`'view -> cart -> checkout -> pay'`) |
| `meihualu_sequence_match(ts, events, pattern, max_gap_secs)` | Ordered subsequence match with optional max inter-step gap |
| `meihualu_time_between_events(ts, events, from_event, to_event, mode)` | Time-to-conversion in seconds (`first`, `min`, or `median`) |

## Verification & Single-Core Benchmark

Tested on Rocky Linux 10.3 (`x86_64`), PostgreSQL 19.0, Rust `1.100.1`, `pgrx 0.19.5`, `max_parallel_workers_per_gather = 0`, 5-run median, 20,000 unique users × 25 events (500,000 events), exact checksums:

- **Python Oracle Verification**: **526 / 526 checks passed**, 0 failures, `max_abs_err = 0.000e+00`.

| Case | `meihualu` (ms) | Pure SQL (ms) | Speedup | Checksum |
|---|---:|---:|---:|:---:|
| Q1 4-Step `windowFunnel` text (20k users × 25 events = 500k) | **32.41** | 697.79 | **21.53×** | EXACT |
| Q2 4-Step `windowFunnel` int4 (20k users × 25 events = 500k) | **28.09** | 611.09 | **21.76×** | EXACT |
| Q3 Session Count w/ 30-min Timeout (20k users × 25 events) | **11.32** | 170.92 | **15.09×** | EXACT |
| Q4 Path Transitions w/ Session Break & Dedup (20k × 25) | **47.38** | 248.82 | **5.25×** | EXACT |

## Quick Start

```sql
CREATE EXTENSION meihualu;

-- 1) 4-step conversion funnel within 1 hour
SELECT meihualu_window_funnel(
    3600,
    ARRAY['2025-06-01 10:00+08','2025-06-01 10:05+08','2025-06-01 10:12+08','2025-06-01 10:20+08']::timestamptz[],
    ARRAY['view','cart','checkout','pay'],
    ARRAY['view','cart','checkout','pay']
); -- 4

-- 2) Sessionization with 30-minute inactivity timeout
SELECT meihualu_session_ids(
    ARRAY['2025-06-01 10:00+08','2025-06-01 10:10+08','2025-06-01 11:30+08']::timestamptz[],
    1800
); -- {1,1,2}

-- 3) Directed path transitions for Sankey / Markov analysis
SELECT meihualu_path_transitions(
    ARRAY['2025-06-01 10:00+08','2025-06-01 10:02+08','2025-06-01 10:05+08']::timestamptz[],
    ARRAY['view','view','cart'],
    1800, true
); -- {"view -> cart"}
```

## Changes in 0.1.1

All 14 functions keep the same names and signatures. Upgrade from 0.1.0: install the 0.1.1 library, then run
`ALTER EXTENSION meihualu UPDATE TO '0.1.1';` (script `meihualu--0.1.0--0.1.1.sql`).

1. **`infinity` / `-infinity` timestamps are rejected.** Every function that takes a `timestamptz[]` argument
   (13 functions; `meihualu_funnel_counts` takes no timestamps) raises SQLSTATE `22008` (datetime_field_overflow),
   for example `meihualu_session_count: infinite timestamp is not supported (argument "ts")`, with the DETAIL
   `Remove 'infinity' or '-infinity' from the timestamp array.` - the same pattern as lanque 0.1.1.
   In 0.1.0 these values became the extreme int64 values and timestamp differences overflowed, e.g.
   `meihualu_session_durations(ARRAY['-infinity','infinity']::timestamptz[], 30)` returned `{-1e-06}`.
   `tstzrange` results of `meihualu_session_bounds` are unchanged for finite inputs.
2. **Result-size limits.** `meihualu_funnel_counts(max_steps, ...)` with `max_steps > 10000000` raises SQLSTATE `54000`
   (`meihualu_funnel_counts: max_steps 2147483647 is too large (limit 10000000)`) instead of aborting the backend
   (0.1.0: `memory allocation of 17179869176 bytes failed`). `meihualu_retention(..., num_buckets)` uses the same limit:
   `num_buckets > 10000000` raises `54000` (checked after the existing rules that return an empty array for invalid
   `bucket_secs` or `num_buckets <= 0`). Other allocations depend only on the length of the input arrays.
3. **NULL arguments of the non-STRICT functions.** `meihualu_path_transitions` and `meihualu_sequence_match` now raise
   SQLSTATE `22004` (null_value_not_allowed) with the message `<function>: argument "<param>" must not be NULL`
   (same style as lanque 0.1.2), instead of the pgrx-style XX000 `0 was null` / `argument 3 must not be null`.
   STRICT functions still return NULL for NULL arguments. NULL arguments are checked before infinity.

Regression script: `examples/regression_0.1.1.sql`. The pure SQL/PL/pgSQL edition
[meihualu_portable 0.1.1](https://github.com/bunko666-cloud/meihualu_portable) has the same behaviour.

## License

Apache License 2.0 — see [LICENSE](LICENSE).
