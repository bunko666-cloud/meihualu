# Changelog

## 0.1.1 — 2026-12-18

- Reject `infinity` / `-infinity` values in `timestamptz[]` arguments of all 13 functions that take timestamps, with SQLSTATE `22008` (message style as lanque 0.1.1).
- `meihualu_funnel_counts`: `max_steps > 10000000` raises SQLSTATE `54000` instead of aborting the backend.
- `meihualu_retention`: `num_buckets > 10000000` raises SQLSTATE `54000` (same shared limit).
- `meihualu_path_transitions` / `meihualu_sequence_match`: NULL arguments raise SQLSTATE `22004` with `<function>: argument "<param>" must not be NULL` (style as lanque 0.1.2) instead of XX000 `N was null` / `argument 3 must not be null`. NULL is checked before infinity.
- Upgrade script `meihualu--0.1.0--0.1.1.sql`; regression script `examples/regression_0.1.1.sql`.

## 0.1.0 — 2026-12-18

- Initial release: 14 `IMMUTABLE PARALLEL SAFE` functions for event funnels, retention, sessionization and path analysis.
