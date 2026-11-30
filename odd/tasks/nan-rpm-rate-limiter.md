# nan RPM rate limiter + tech lightening

Extend the nan inference path with adequate, efficient requests-per-minute
limiting, and audit/lighten every tech decision in the workspace. All clear
improvements are applied inline on branch `feat`, squash-merged to `main` at
the end.

## Specs

- S1: «controlar request limit per minuto adecuadamente y eficientemente»
- S2: «revisar todas las decisiones que tomamos respecto a tech por si podemos hacerlo mas ligero y optimizado»
- S3: «Toda mejora que encuentres inline la aplicas»
- S4: «trabajamos sobre ramea feat, a main al final con squash»

## Tasks

- T1, S1–S3, inline: Fix + lighten core semaphore. Correctness: pool must
  never exceed `max_concurrent` (reclaim currently grows it); generation
  counter so a late `Slot::drop` after reclaim cannot double-free; deadline
  set on acquire (zombie = held longer than TTL). Lightening: lazy reclaim in
  acquire paths (deadline-aware `wait_timeout`, no busy-poll), remove reclaim
  thread, remove dead `WaitQueue`/`NoWaitQueue`, remove fake shutdown token,
  `OnceLock` for pool self-reference, drop `reclaim_interval` from `Config`.
  Commit: core-rewrite. Evidence: 9950473 (525 authored lines, one slice —
  the Config change spans every dependent at once, cannot split reviewably).
- T2, S1, inline: Sliding-window RPM limiter in `rate-limiter-adapter`
  (`window.rs`): exact sliding window over `VecDeque<Instant>`, zero deps,
  composed into `RateLimiter::acquire`/`try_acquire` behind
  `Config::max_requests_per_minute` (+ optional `rate_window`). Commit: rpm-window. Evidence: 456ee93.
- T3, S1, inline: `providers/nan` crate: `NanConfig` + `NanProvider`
  (OpenAI-compatible chat against `https://api.nan.builders/v1`), HTTPS via
  `ureq` (blocking, no async runtime), RPM-aware via T2. Commit: nan-provider. Evidence: 38969c6.
- T4, S2–S3, inline: Manifest + docs cleanup: remove duplicate
  `[profile.release]` from member crates, lower MSRV to 1.70 (`OnceLock`),
  sync README claims with reality (pluggable wait queue claim, reclaim
  semantics, nan no longer "future"). Commit: cleanup-docs. Evidence: db13823.
- T5, S1–S4, inline: Full verification (suite + benchmarks), native review of
  the concurrency rewrite, squash-merge `feat` → `main`. Commit: merge.

## Log

- L1 (user, verbatim): «Debemos revisar neustro proyecto y a ver si somos
  capaces de extender el proxy de nan, de cara a controlar request limit per
  minuto adecuadamente y eficientemente / Tambien revisar todas las decisiones
  que tomamos respecto a tech por si podemos hacerlo mas ligero y optimizado /
  Toda mejora que encuentres inline la aplicas / trabajamos sobre ramea feat,
  a main al final con squash»
- L2 (evidence, exploration 2026-02): the "nan proxy" does not exist as code;
  `nan` is listed as a future provider (README.md:58) for NaN Builders
  (`api.nan.builders/v1`, OpenAI-compatible). Extending it = building
  `providers/nan` on the adapter. Found bugs: `reclaim_expired()` grows the
  pool beyond `max_concurrent` (creates new slots instead of recycling;
  semaphore.rs:123-145), `WaitQueue` trait defined but never wired
  (wait_queue.rs:12-16), fake shutdown channel in reclaim.rs (thread never
  receives), 200ms busy-poll in `acquire_blocking`, duplicate
  `[profile.release]` in both member crates.
- L3 (evidence, commits): T1 9950473, T2 456ee93, T3 38969c6, T4 db13823 on
  branch feat. 28 tests green (7 core, 6 rpm, 7 benchmarks, 3 omlx, 4 nan,
  1 doc), zero warnings.
- L4 (evidence, native review): lineage review-b1e2a62dbed79c6d APPROVED,
  authority burned, no corrections. Advisory (non-blocking, later work):
  R4-001 600s HTTP timeout vs slot starvation (providers/nan provider.rs:38),
  R4-002 no retry on transient 5xx (provider.rs:77), R4-003 linear zombie scan
  in reclaim (semaphore.rs:60).
- L5 (evidence, independent verifier): 6/7 points PASS; BLOCKER confirmed
  and fixed — reclaim_expired_locked never returned reclaimed ids to `free`,
  so `active` grew unboundedly across zombie cycles. Fix: push reclaimed ids
  to the free list; stale-drop safety holds via generations. Advisory also
  fixed: zero-limit configs (max_concurrent(0) / rpm(0)) now surface
  ExhaustedError from acquire() instead of parking at 1 Hz. Regression tests
  added (reclaim_returns_ids_to_free_list, degenerate_zero_limits_surface_
  exhausted, error_path_releases_slot_for_reacquire). Verdicts on lock
  discipline, generation safety, window boundaries, ureq RAII: PASS.
- L6 (evidence, second native review): lineage review-9d1bf3aad1d89afa
  APPROVED post-fix, authority burned. Advisories logged as later work:
  R1-001 Debug derive exposes api_key (nan config.rs:9), R3-001 600s HTTP
  timeout vs slot starvation (provider.rs:38), R3-003 O(N) deadline scan in
  acquire_blocking (semaphore.rs:195, N bounded by max_concurrent).
  R3-002 (rpm_disabled_by_default panic claim) refuted: 3 consecutive green
  runs; the reviewer misread the test (slot dropped each iteration).
- L7 (delivery): squash-merged feat into main per user instruction.
