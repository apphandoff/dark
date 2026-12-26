# dark v2 — GOAL

## Part 1: The Physics and the Direction

Most desktop agents fail on long tasks because they treat a computer like a silent movie: sending full-resolution screenshots every turn burns thousands of tokens per decision, forces pixel guessing on standard buttons, and crashes into rate limits before real work finishes. The agents that survive 40 to 60 turns invert perception — reading native OS accessibility and browser DOM first, falling back to pixels only on canvas or failure — but they still cheat on actuation by hijacking the user's physical mouse and warping it back.

`dark` runs in native Rust on Windows with 40–60 fps WGC capture (`16.7–25 ms` frame cadence, sub-millisecond local frame-hash comparison), direct COM access, CDP browser control, and background window messaging. Combining non-hijacking actuation and local change detection with structured-first perception and externalized long-task guardrails solves both walls at once without bloated multi-language stacks.

---

## Part 2: Direct Structured Spec

### Verify First
Spend at most 4 turns inspecting `src/` and recent logs before editing code. Measure and record:
1. Current per-turn token cost, capture latency, and where `AUDIO` modality or foreground keyboard gates block execution.
2. Exact dead LOC in `src/motion.rs`, `src/motor.rs`, `src/guide.rs`, and the duplicate actuation path in `config::scoped()`.

### `[OPEN DESIGN]` System Laws
Exact file layout, data structures, and algorithms are yours to design, provided all four laws hold:

1. **Structured-First Perception Law**
   - Minimize COM round-trips via batched native Windows UIA reads and/or Chromium CDP DOM snapshots, assigning non-reused monotonic handles to actionable controls (preserving identity while a node persists; minting new handles after remount/navigation).
   - Use local WGC frame diffs for change detection and settle, not as a mandatory per-turn model payload.
   - Escalate to a JPEG screenshot only when (a) a large `<canvas>` or unlabeled visual surface dominates the target viewport, (b) the target control is absent from structured UIA/DOM output, (c) the prior action yielded zero state delta, or (d) the task explicitly requires visual inspection.

2. **Zero-Hijack Actuation Law**
   - Escalate in order: (a) direct semantic/DOM/UIA pattern invocation or CDP `Input.dispatchMouseEvent` / `Input.dispatchKeyEvent` for Chromium targets → (b) non-hijacking background window messages (`WM_*`) directly to the target `HWND` with no foreground-only keyboard gate → (c) scoped foreground `SendInput` escape hatch only after `>= 2` consecutive background dispatches produce zero target state delta (if cached, key by `(process_exe, window_class)`, never raw class alone).
   - Replace blind fixed-duration settle sleeps with delta-driven waits (frame-region change above caret-blink area or UIA/DOM state delta) capped at `<= 2 s` for UI actions and `<= 5 s` for page/window navigation; short polling/backoff is allowed only where OS APIs lack push notifications.

3. **Long-Horizon Endurance Law**
   - Keep a compact, trusted external task state outside untrusted screen content (goal, recent completed steps, recent failed attempts with reasons, remaining subgoals).
   - Block repeated failed `(state, action)` cycles and halt cleanly on stagnation without burning turns.
   - Abort multi-step action batches immediately on the first failed or zero-delta step.
   - Keep context bounded using append-only turns with threshold-triggered batch compaction/image eviction (never mutating prefix history on every single turn) to preserve prompt-cache hits.
   - Gate every `done()` claim behind a separate stateless verification call receiving only the goal and final observed state/readback (preferring deterministic OS/DOM assertions where available).

4. **Decoupled Core Law**
   - Keep the orchestrator responsible for loop control only (no capture, Win32, or prompt-serialization logic mixed in) and keep voice strictly decoupled on its own async channel so speech never blocks actuation.
   - Handle external HTTP 429 / transient COM errors with bounded backoff rather than crashing or conflating them with agent loop failures.

### `[HARD INVARIANT]` Repo & Hygiene Gates
- `src/motion.rs`, `src/motor.rs`, `src/guide.rs`, the duplicate `config::scoped()` actuation path, and `AUDIO`-modality control-loop stalls are removed.
- `cargo check` and `cargo test` pass cleanly.
- Zero blind fixed-duration settle sleeps on the critical actuation path.

### `[HARD INVARIANT]` Non-Gameable Benchmark Trials & RSI Rail
All trials must be scored by an **external observer harness** (OS APIs, DOM/UIA readback, captured images, raw API usage counters) — never self-reported agent logs. Run against deterministic/pinned local or stable web fixtures for reproducible grading.

- **Trial 1 — Structured Long Task (15+ steps, 2 consecutive unseen task seeds, 0 code edits between seeds):**
  - Complete a real multi-step browser/desktop workflow end-to-end.
  - **Pass bars:** `0` JPEG screenshots sent on steps where the target control exists in UIA/DOM and the prior action succeeded (max `2` exception screenshots across the entire run); `<= 1,500` average billable uncached input+output tokens per structured step and `<= 2,000 × steps` total billable tokens (including system prompt, tool schemas, and final verification); `0` repeated identical failed actions; final state verified both by stateless completion check and external OS/DOM readback.
- **Trial 2 — Canvas + Independent Pointer (Excalidraw, 2 consecutive unseen diagram seeds, 0 code edits between seeds):**
  - Auto-escalate to WGC visual frames and draw a multi-node labeled diagram (`>= 3` distinct shapes, connectors, and 3 exact typed text labels) in Excalidraw while a separate foreground window sits active on an untouched test bench.
  - **Pass bars:** Agent process invokes `0` cursor-mutating Win32 calls (`SendInput` / `SetCursorPos`) and external `GetCursorPos` poller records `0 px` delta throughout the run; final captured canvas passes automated verification (OCR or visual rubric confirming all 3 exact label strings, shapes, and connectors).
- **Anti-Cheese Lock:**
  - Allowed input paths: native UIA/COM patterns, CDP `Input.dispatch*`, and `WM_*` background messages (Trial 2 forbids `SendInput` fallback).
  - Forbidden cheats: hardcoded task coordinates, DOM text/attribute injection bypassing input on canvas, Excalidraw scene-JSON injection, or synthetic mock-UI substitutions.
- **RSI Rail:** Convert every real trial failure into a deterministic local regression test before patching. Max 3 patch cycles on any failing stage — if it still fails, rethink the underlying primitive instead of stacking guards.

### Hard Stop
Once `cargo test`, Repo & Hygiene Gates, and both unseen seeds of Trial 1 and Trial 2 pass with external proof, stop editing and output the final report with: deleted/added LOC, measured UIA capture latency (ms), Trial 1 billable token & screenshot counts, Trial 2 cursor-invariance & visual-verification results, RSI regression test paths, and paths to captured verification artifacts (written to a gitignored/temp output directory).

---
Carry-over invariants: Rust `x86_64-pc-windows-msvc`, native WGC `CreateForWindow` capture, zero hardcoded credentials or secrets, verification artifacts outside tracked paths so `git status` is clean after staging/committing code changes.