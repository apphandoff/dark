# Failure ledger

## P-034 · A focus change consumed an entire web decision

Both compressed web runs sent a focus change as the result of clicking the chapter. [Window 1 frame 8](results/basic-benchmark-1/window1-web/live/08.jpg) sampled 24956 µs after input, [window 2 frame 8](results/basic-benchmark-1/window2-web/live/08.jpg) after 45630 µs. Both still show the search results. Against frame 7, excluding the two cursor neighborhoods, all 5541 and 5522 pixels with a channel delta above 45 lay in rows 69–117. The clicks were at window rows 202 and 201. The chapter is visible in both frame 9 images. These JPEG comparisons cannot locate the first native chapter repaint.

In [window 2](results/basic-benchmark-1/window2-web/live/events.jsonl) the hand finished at +5878 ms. Frame 8 left at +6091 ms, periodic frame 9 at +6722 ms. Gemini used frame 8's ticket to click again at +8338 ms. This cost another 6357 prompt tokens and 2247 ms from frame 8 upload to the rejected call. The 144 ms between receipt preparation and frame 8 upload was already part of the 213 ms handoff. The stale decision followed the periodic write by 1616 ms. The repeat guard prevented contact. The [earlier hidden-choice failure](results/basic-benchmark-1/aq-names/live/06.jpg) showed only the new title above the click, with the code still absent.

Require the existing post-click wait to ignore a lone distant repaint when a relevant scene follows within its deadline. Direct changes and complete results spanning the click must be eligible immediately. No added decision turn or fixed sleep. Require live chapter confirmation without the repeat, and a fresh names code, before closing.

The offline Rust test passed a synthetic focus outline to the production repaint selector, which returned the following change sampled 24497 µs later. In a separate comparison of archived JPEGs, masking the old and new sprite neighborhoods, the two web frame 8 changes had 4611 and 4524 changed edges confined to rows 69–116. Both missed the contact region. Both frame 9 images spanned it. The earlier names title alone had edges at rows 117–149 above a click at row 216. Both complete names results spanned the click. The archive lacks intervening native frames. A legitimate change confined away from the click can now use the remainder of the existing 300 ms observation window. Live timing and the next model decision remain unverified.

## P-038 · A slow result also changes the next decision's pixels

The 11 saved web images were all 960 × 540. The old encoder nevertheless had a second failure path once uploads past 180 ms were allowed to complete. With the measured 80771-byte payload and a 253 ms upload, video_budget computes 41502 bytes. The old loop would shrink the next same-sized 960 × 540 result to a 688-pixel long edge and reduce JPEG quality from 79 to 61. This is a calculation from the old code, not an observed model failure. Require identical decision JPEGs under a 32000-byte stream budget and no stream budget, even for a periodic frame reused as a late result.

Offline release check with a synthetic Windows memory bitmap produced identical 960 × 540 decision JPEGs of 294959 bytes in both cases. The 32000-byte background target produced 34831 bytes at the existing 360-pixel minimum. The stream target is a soft limit. No screen capture or inference was used. The live gate remains open.

## P-038 · The chapter arrived but its result upload was cut off

[Window 2 web](results/basic-benchmark-1/window2-web/live/events.jsonl) used 6075 + 6139 + 6749 + 6357 + 6771 = 32091 prompt tokens. The last scroll took 365 µs. Hand completion to receipt preparation took 223 ms by the runtime clock. Frame 11 contained 80771 JPEG bytes. The [disconnect](results/basic-benchmark-1/window2-web/runtime.log) said “Result view exceeded speech budget” with zero microphone packets. The writer charged preparation, tool acknowledgment and image upload to one unconditional 180 ms speech timer. The exact blocked duration was unrecorded. One failure on this run.

Require a delayed full result to survive past 180 ms without queued speech, the oldest queued audio timestamp to bound a congested write, no retries of partial writes, and a live web confirmation from the loaded chapter. Local socket tests cannot close the live gate.

An in-memory WebSocket pair with a 1024-byte buffer carried a synthetic 80771-byte image payload through the result envelope. The reader received the exact message in 13832 µs normally and 253563 µs with a 240 ms read delay. With two simulated audio chunks queued during that delay it took 248115 µs, and the oldest chunk was 126779 µs old when dequeued first. A separate stalled write with a 200 ms old chunk stopped after 76510 µs with an explicit speech gap. No microphone, remote server, driver input or screen was involved. This measures local scheduling only.

## P-003 and P-035 · Awaiting scoped verification

The release after window2 requests a single ordered batch up to the first unknown visual choice and a short final display. A rejected batch can use a newer observation from the same window captured within the last 100 ms. Real contact keeps the post-input evidence requirement. The drag now waits on the existing capture notification when it needs evidence. A simulated 36-waypoint trail with 20 ms lag and 16 ms repaint spacing authorized all intermediate positions and rejected a stale release. This tests the gate only. No desktop run has verified the new batching or motion behavior yet.

For subsequent scoped trials, timing.json handoffs use monotonic microseconds for contact through hand completion, capture queue, sampling and repaint, encoding, response preparation, socket write, remaining handoff, first model output and subsequent native input. Missing edges are null. Wire-to-output includes transit and server time. Historical wall-clock events cannot retroactively distinguish these stages. The next foreground launch is on hold at the user's request. The keyboard and selection changes are pending the latency gate.

## P-035 · Drag timing recheck, foreground on hold

The historical 36 gaps came from comparing the sampled grip with the newest tip. The current release already compares against a bounded trail. In [dispatch6](results/complex-benchmark-1/dispatch6-port/live/posted.csv) each of ten tracked paths had two gaps of at least 20 ms rather than a pause every few pixels. Pickup and drop still spent 115902–193073 µs total waiting for evidence and rechecked identical observations every 3 ms. The delay after a fresh frame arrives depends on scheduling. Preserve measured grip, a fresh destination, immediate cancellation and no off-path authorization. Require a 36-step delayed-grip regression with no intermediate stalls and live desktop confirmation before claiming the fix.

## P-037 · Revised gate and latest operator evidence

One fresh session, one initial inline JPEG, zero earlier frames, zero periodic uploads and zero tool-result images in the display-only control. Its [usage record](results/basic-benchmark-1/floor1-names/live/events.jsonl) reports 4457 = 1100 IMAGE + 88 TEXT + 3269 unclassified. Duplicate video cannot account for that remainder. The user accepted eight or more decisions per key at 65K without lowering resolution.

[Window 2 edit](results/basic-benchmark-1/window2-edit/timing.json) reached eight live decisions in 16178 ms on one connection at 6077, 6145, 6753, 8866, 6185, 6777, 6255 and 6167 tokens (53225). Seven 960 × 540 frames, one requested native 512 × 320 detail view. This meets the revised count. The [edit](results/basic-benchmark-1/window2-edit/end.png) failed. The visible strings were “Monday 10 a” and “Venue FridSouth Hall”. [Drawing](results/basic-benchmark-1/window2-draw/end.png) ended in a font menu and a refusal at 31527 tokens. [Web](results/basic-benchmark-1/window2-web/live/10.jpg) reached the correct chapter, but an 80771-byte result timed out before confirmation. The follow-up stopped on takeover before setup. The earlier [web pass](results/basic-benchmark-1/window1-web/end.png) is from the first compressed build. The latest build has a names pass only.

## P-003 · Known gestures split by model turns

[Window 2 drawing](results/basic-benchmark-1/window2-draw/live/events.jsonl) spent 6229 ms waiting for the first output of five decisions, 457.771 ms executing steps, 11142 ms finishing an audio reply and 337.229 ms in the remaining handoff, feedback and capture path. Total 18166 ms. Three of four input batches contained one click. One batch included a 300 ms wait. [Window 2 edit](results/basic-benchmark-1/window2-edit/live/events.jsonl) spent 15242 ms to first output across eight calls, 49.902 ms in steps and 886.098 ms elsewhere. [Window 1 web](results/basic-benchmark-1/window1-web/live/events.jsonl) spent 8307 ms in seven decisions, 121.435 ms on steps and 1148.565 ms elsewhere including a 302.716 ms unchanged-screen wait. A single decision between already known steps costs a whole extra cloud exchange. The original waiting-to-step ratios were 13.6, 305.4 and 68.4 respectively. Eliminating all hand time would save at most 2.52% on these runs. Require live useful multi-step batches in all three tasks, lower absolute wait and wait-to-step ratio, no artificial action delays or unaccounted stalls, and a visible result. A ratio improvement from slower hands does not count.

## P-037 · Control with identical decision pixels

[Window 2 names](results/basic-benchmark-1/window2-names/live/events.jsonl) used 6083, 6151 and 6759 prompt tokens (18993 total), with TEXT 509/533/533 and IMAGE 1100/1100/1364. [Nuno instead of Rusutokobe, code 9497](results/basic-benchmark-1/window2-names/end.png) was correct. First-prompt savings from shorter declarations and instructions were 480, consisting of 220 TEXT and 260 unclassified. The first prompt contained 4474 tokens outside TEXT and IMAGE.

Read-only controls used byte-identical first JPEGs and the same casual names request, a fresh opaque ticket and no prior turn. Neither is an operator trial. [No tools or system prompt](results/basic-benchmark-1/floor0-names/live/events.jsonl) cost 4321 (62 TEXT, 1100 IMAGE, 3159 other). [Minimal setup with just display](results/basic-benchmark-1/floor1-names/live/events.jsonl) cost 4457 (88 TEXT, 1100 IMAGE, 3269 other). The model emitted an undeclared click, which sent no input. Multiplying those measured costs by 15 gives 64815 without tools, 66855 with display alone and 91245 with the compact hand before any receipts. The first two isolate the size of the problem, not a universal lower bound across all server configurations. No cache discount assumed.

## P-037 · Compression verified, fixed prompt still too large

[Window 1 names](results/basic-benchmark-1/window1-names/live/events.jsonl) reported 6563, 6631, 7241 prompt tokens (20435 total vs 28289), with IMAGE 1100, 1100, 1364. Eight identical periodic images withheld, two sent. [Kepe, Peguputuzo and 6574](results/basic-benchmark-1/window1-names/end.png) correct. [Window 1 web](results/basic-benchmark-1/window1-web/live/events.jsonl) reached and confirmed [References and Borrowing](results/basic-benchmark-1/window1-web/end.png) in seven decisions. IMAGE 1100, 1100, 1364, 1166, 1100, 1364. Prompt 6555, 6621, 7231, 6859, 6663, 7233. The trial returned immediately on display, losing the seventh usage event. Count 41162 as a lower bound only. The smallest single-view cost is already 2222 tokens above a 4333-token sustainable average.

## P-037 · Full-resolution decision history exhausts the minute

Baseline desktop0 used the existing dispatch6 release with quiet results, Gemini 4 Live text requests and a 960 × 540 left window. No supplied moves. All times below cover first inline image write through cutoff or complete reply. Wait runs from that write or each result write until the next call or first reply output. Hand is the sum of logged step times, including requested holds and waits. Other is the measured remainder including validation, repaint, capture, transfers and final output. Only changes in app pixels establish outcomes.

|Trial|Total ms|Wait ms|Hand ms|Other ms|Prompt count per decision|Result|
|---|---:|---:|---:|---:|---|---|
|[draw](results/basic-benchmark-1/desktop0-draw/timing.json)|9488|6622|2473.529|392.471|6561 10191 13649 16851|[Four empty rectangles](results/basic-benchmark-1/desktop0-draw/end.png). Two batches executed, repeat guard intervened, local cutoff 47252 + 20947.|
|[edit](results/basic-benchmark-1/desktop0-edit/timing.json)|7084|6469|0|615|6551 10071 12915 15763|[Unchanged](results/basic-benchmark-1/desktop0-edit/end.png). Key duration twice, unknown Shift_L, missing key. Cutoff 45300 + 19859.|
|[web](results/basic-benchmark-1/desktop0-web/timing.json)|7689|6645|2.216|1041.784|6549 8935 12097 14861 17451|[Book landing page](results/basic-benchmark-1/desktop0-web/end.png). Three typing focus failures. Cutoff 59893 + 21547.|
|[names](results/basic-benchmark-1/desktop0-names/timing.json)|11997|3745|1001.332|7250.668|6555 9573 12161|[Vuma selected](results/basic-benchmark-1/desktop0-names/end.png), Dogumodepa and 5736 reported correctly. Final output took 7124 ms after first part.|

The traces show one published answer and zero plan or false unconfirmed answers. They do not record overlay pixels. The web trial sampled two physical cursor changes. No scoped mouse input used the global pointer.

Per-turn breakdown below is reported TEXT / IMAGE / unclassified remainder. Cached tokens overlap the prompt. These numbers account for every reported prompt token. Gemini gives no per-schema, per-receipt or per-frame breakdown.

- [Draw](results/basic-benchmark-1/desktop0-draw/live/events.jsonl) 728/1100/4733, 894/2530/6767, 1036/3960/8653, 1304/5060/10487. Eight periodic writes.
- [Edit](results/basic-benchmark-1/desktop0-edit/live/events.jsonl) 723/1100/4728, 917/2464/6690, 1082/3564/8269, 1249/4664/9850. Five periodic writes.
- [Web](results/basic-benchmark-1/desktop0-web/live/events.jsonl) 722/1100/4727, 770/2200/5965, 874/3564/7659, 991/4730/9140, 1108/5830/10513. Six periodic writes.
- [Names](results/basic-benchmark-1/desktop0-names/live/events.jsonl) 725/1100/4730, 780/2464/6329, 836/3630/7695. Eleven periodic writes including the answer.

The [default compression trigger](https://aistudio.google.com/api-reference/live#ContextWindowCompressionConfig) is 80% of the [131072-token model context](https://aistudio.google.com/docs/models/gemini-4-live). The local budget sums effective prompts and reserves the largest plus 4096, so the trial stops long before default compression. At 1100 IMAGE per inline turn, draw's four prompts include 4400 current, 6600 retained and 1650 excess IMAGE tokens by subtraction. Removing all excess IMAGE tokens alone saves only 3.49% of that total. Even 15 repetitions of the smallest initial prompt cost 98235. Passing requires 15 real full-resolution decisions in 60 seconds with at most 65000 total prompt tokens, plus grounded names and web passes. Do not discount the unclassified remainder, subtract cache on speculation or count actions as decisions.

## P-036 and P-035 · Dispatch 6 release measurement

Gemini chose all moves in the scoped text trials. Of 12 input calls, 11 sent a pointer event. For those 11 the median first movement was 313 µs (194–479), median first press 343 µs (225–595). One moving-target call took 1101 µs to queue and sent nothing. Later steps in a batch can take much longer. These are receive-to-PostMessage timings. The clock starts at delivery of the complete WebSocket message to Rust before JSON parsing. It stops at successful Windows submission. It cannot time a server decision, rendering or effect.

[Air Freight trace](results/complex-benchmark-1/dispatch6-port/timing.json) measured first presses of 415, 244, 225, 236 and 248 µs on the five live drag calls. Twelve [held intervals](results/complex-benchmark-1/dispatch6-port/live/posted.csv) lasted 138–597 ms. Ten had release grip observations. No button remained down. The [screen at cutoff](results/complex-benchmark-1/dispatch6-port/end.png) showed 2 hits and 11 misses with 1.8 s left. This is a poor placement result. The HUD cannot attribute each miss to a specific input. Fast starts and visible grip do not establish that the right object reached the right destination.

## P-036 · Hidden-choice control on the same release

[Dispatch 6 names](results/basic-benchmark-1/dispatch6-names/live/events.jsonl) used the text “pick the shorter name and tell me both names and the confirmation code”. Gemini chose both clicks. [Initial frame](results/basic-benchmark-1/dispatch6-names/live/01.jpg), [reveal](results/basic-benchmark-1/dispatch6-names/live/02.jpg), [result sent back](results/basic-benchmark-1/dispatch6-names/live/04.jpg) and [app](results/basic-benchmark-1/dispatch6-names/end.png) show Taba selected over Turagukavu, code 1010. Gemini reported both names and the code correctly but counted nine letters in the ten-letter name. [First move, down, up](results/basic-benchmark-1/dispatch6-names/timing.json) took 345, 371, 378 µs and 313, 411, 548 µs. The two presses were 1304 ms apart. The resulting changed frames were sampled after 48.760 and 42.108 ms. Scoped Windows messages only. No physical desktop injection, microphone, display scanout timing or server decision timestamp was tested.

## P-036 · Warm worker, moving targets

[Dispatch 6 Starfall](results/complex-benchmark-1/dispatch6-orbit/timing.json) on the revised release saw five Gemini calls. The first four reached Windows movement at 479, 258, 314 and 338 µs, press at 595, 330, 343 and 444 µs, and release at 622, 394, 375 and 470 µs from complete message receipt. Initial handoff took 62 µs. The fifth took 1101 µs just to enqueue, lacked any unique matches and dispatched nothing. This is a missed deadline, not a zero. Ten of 25 requested targets were skipped. [Cutoff screen](results/complex-benchmark-1/dispatch6-orbit/end.png) shows 14 hits, 1 miss with 7 seconds left. Fifteen presses were sent, including later presses up to 1974 µs from the same call. Waits between sending decision evidence and receiving model calls took 960–2509 ms. The trial stopped at the local token limit. No held button remained.

## P-036 · First dispatch over budget

The [fifth Starfall trace](results/complex-benchmark-1/dispatch5-orbit/timing.json) recorded 245 µs from message receipt to enqueue, 726 µs to worker entry, 1122 µs to movement and 1281 µs to press on call one. The 481 µs handoff exceeded all three later handoffs that sent input (73, 26 and 58 µs). One of five calls sent nothing. The [screen](results/complex-benchmark-1/dispatch5-orbit/end.png) showed 12 hits, 3 misses and 6.1 seconds remaining at the trial limit. Lower disk traffic alone did not meet the deadline.

## P-026 and P-036 · A fast click can still use the wrong screen

[Dispatch 3 Starfall](results/complex-benchmark-1/dispatch3-orbit/live/events.jsonl) started its two contacting calls in 235 and 398 µs and pressed in 260 and 417 µs. Three calls sent nothing. All ten clicks missed. Five contact crops were 157–159 ms old. Dark bound moving objects for ordering, silently dropped the stale match at execution and clicked old coordinates. [Dispatch 4](results/complex-benchmark-1/dispatch4-orbit/timing.json) retained the binding. Four of five calls sent presses in 954, 735, 345 and 368 µs. Ten of 24 targets including a whole call lacked unique matches. [Visible result](results/complex-benchmark-1/dispatch4-orbit/end.png) 6 hits, 8 misses at the local budget cutoff. Four direct points in the last group lacked tracking. Different scenes and model calls preclude attributing the score change to a single fix.

## P-035 · Drag timing after the motion change

[Dispatch 2 Air Freight](results/complex-benchmark-1/dispatch2-port/live/posted.csv) held six tracked gestures for 905, 1015, 1208, 1943, 751 and 955 ms. [Dispatch 3](results/complex-benchmark-1/dispatch3-port/live/events.jsonl) pressed in 715, 472, 550 and 366 µs on four calls. The four tracked holds lasted 421, 468, 633 and 320 ms, with two pauses of at least 20 ms each and 1–5.1 px between tip and tracked grip at release. One later target was covered and two contacts lacked tracking. [Visible result](results/complex-benchmark-1/dispatch3-port/end.png) 2 hits, 6 misses. The tracked grip is evidence of movement, not correct placement.

## P-036 · Local dispatch to first pointer contact

The old [AQ web calls](results/basic-benchmark-1/aq-web/live/events.jsonl) and [posted edges](results/basic-benchmark-1/aq-web/live/posted.csv) put three first presses about 166, 69 and 96 ms after call logging. [AQ Starfall](results/complex-benchmark-1/aq-orbit/live/posted.csv) was about 63, 54, 47 and 88 ms. These are approximate because the older call log truncated wall time to milliseconds. Dark explicitly spent 35–125 ms interpolating even an already tracked aim, or up to 360 ms on direct points. It opened several diagnostic files before every gesture. Removing approach time can recover that interval once per target. It cannot recover model or network time.

[First revised live run](results/basic-benchmark-1/dispatch1-names/live/events.jsonl) measured 335 and 673 µs to first cursor input, 454 and 1414 µs to first down, 654 and 1798 µs to up. One of two presses exceeded the target. The second move-to-press interval was 741 µs. The scoped route queried the window under the tip five times across move and down. Both decisions were Gemini's. [The app](results/basic-benchmark-1/dispatch1-names/end.png) and Gemini's answer agree on Moru and 8528. The two presses were 1451 ms apart.

Measure receipt of a complete WebSocket message through the first successful movement and button dispatch, including parse, checks, worker scheduling and native calls. Count missed deadlines, denied requests and missing actions explicitly. A single result at or above 1000 µs fails a strict sub-millisecond claim. A dispatch timestamp cannot establish when the app processes that input or the display changes.

## P-035 · The hand waits for the display after every few pixels

In [AQ Air Freight](results/complex-benchmark-1/aq-port/live/posted.csv) all nine drags requested 500 ms. The five untracked legs held for 503–506 ms. The four tracked legs held for 958, 2543, 1714 and 839 ms. The second accumulated 1667 ms in 36 gaps of at least 20 ms. The initial grip became visible in 99 ms. [AN Air Freight](results/complex-benchmark-1/an-port/live/posted.csv) spent 1260 of 2036 ms in 25 such gaps. [AM Undertow](results/complex-benchmark-1/am-current/live/posted.csv) spent 2066 and 1824 ms in 56 and 59 such gaps. These delays occur after Gemini delivers the call. A fresh sample can depict an earlier pointer position. Requiring the visible grab to stay within 24 px of the latest tip caps motion at roughly 240 px/s for a 100 ms display pipeline. Splitting a path into tiny separately timed moves adds scheduler overhead to every leg.

## AQ · P-003, P-011, P-023, P-024 and P-026

- [Starfall](results/complex-benchmark-1/aq-orbit/timing.json) had 20 Gemini aims in four groups. Twelve presses, eight lost targets. [Score at cutoff](results/complex-benchmark-1/aq-orbit/end.png) 907 with 10 hits, 2 misses and 7.9 seconds left. Gaps within groups 43–87 ms. Other gaps 2025, 1823 and 1622 ms. Of the last ten aims, eight had no contact.
- [Undertow](results/complex-benchmark-1/aq-current/live/events.jsonl) used a straight drag then a sparse path. Grip review stopped both. Holds 2281 and 2765 ms. Two further attempted drags failed before contact. A waypoint supplied “none” for optional modifiers and another command used relative displacement with an explicit start. [No hits](results/complex-benchmark-1/aq-current/end.png), two misses and −1000 with 6.4 s left.
- [Air Freight](results/complex-benchmark-1/aq-port/live/events.jsonl) chose nine drags. All first five destinations match the colors in [the deciding image](results/complex-benchmark-1/aq-port/live/01.jpg). Only four across both batches had a surviving tracked start. Five fell back to the old point. One took a pink crate toward a blue bay in [frame 11](results/complex-benchmark-1/aq-port/live/11.jpg). 500 ms commands held 503–2543 ms. [Finished round](results/complex-benchmark-1/aq-port/live/18.jpg) 4 hits, 9 misses, −800. Gemini then tried Play again twice. The subsequent countdown with zeroes does not describe the scored round.

All three hit the local input guard. No completion or feedback call. No retained buttons in the mouse logs.

## P-034 · A partial repaint became the deciding image

[AQ hidden choice](results/basic-benchmark-1/aq-names/live/events.jsonl) opened the [closed list](results/basic-benchmark-1/aq-names/live/01.jpg) and picked Tobu over Dasubetusa on [frame 3](results/basic-benchmark-1/aq-names/live/03.jpg). Both contacts were Gemini's, 2228 ms apart. [Frame 6](results/basic-benchmark-1/aq-names/live/06.jpg), selected 60.6 ms after input, contains the new title and no code. The [final app](results/basic-benchmark-1/aq-names/end.png) shows 5091. Gemini said no confirmation code was provided. Its answer took another 7961 ms from the start of output. AP [rectangle selection](results/basic-benchmark-1/ap-draw/live/02.jpg) also changed again in [frame 3](results/basic-benchmark-1/ap-draw/live/03.jpg). Treating the first small group of changed pixels as a complete app result lost the evidence.

## AQ · P-002, P-004, P-008, P-009, P-011, P-031 and P-032

All decisions came from Gemini 4 Live. The test supplied only a task and a visible window. No model feedback call arrived during these three trials.

- [Drawing](results/basic-benchmark-1/aq-draw/live/events.jsonl) sent six press edges with 1185, 86, 3, 242 and 161 ms gaps. Frame 03 has the ellipse active, then Gemini picked the selection arrow. The drag left no shape. [Frame 05](results/basic-benchmark-1/aq-draw/live/05.jpg) has a text caret. A later click on the inactive text tool in each proposed batch caused the repeat check to discard even the preceding type or Escape. [Blank result](results/basic-benchmark-1/aq-draw/end.png). Five decisions cost 59,295 reported prompt tokens.
- [Workshop](results/basic-benchmark-1/aq-edit/live/events.jsonl) blocked all four batches before contact. Two used 50 ms key presses. Two used Control_L or Shift_L. [No edit](results/basic-benchmark-1/aq-edit/end.png). 47,138 reported prompt tokens.
- [Web](results/basic-benchmark-1/aq-web/live/events.jsonl) opened search and then failed typing three times. No keyboard focus. Three posted clicks with 3957 and 3235 ms gaps. [No chapter](results/basic-benchmark-1/aq-web/end.png). 60,549 reported prompt tokens. No completion claims on these three trials.

## P-003, P-021 and P-033 · Offline verification after the pause

The same result code was run in isolation on the saved JPEG pairs below. Each later frame passed the changed-screen check while an identical copy failed it. The time in the last column starts after loading the saved image and includes the short settling wait for layout changes. The replay used no live model, real pointer, display, keyboard, microphone, speaker or app state.

| Recorded run | Earlier | Later | Select supplied frame |
|---|---|---|---:|
| Hidden choice | [List](results/basic-benchmark-1/an-names/live/02.jpg) | [Selected](results/basic-benchmark-1/an-names/live/05.jpg) | 1.6 ms |
| Browser | [Index](results/basic-benchmark-1/an-web/live/06.jpg) | [Chapter](results/basic-benchmark-1/an-web/live/08.jpg) | 43.9 ms |
| Drawing | [Selected tool](results/basic-benchmark-1/ap-draw/live/02.jpg) | [Rectangle](results/basic-benchmark-1/ap-draw/live/05.jpg) | 47.7 ms |
| Document | [All highlighted](results/basic-benchmark-1/an-edit/live/07.jpg) | [Incorrect edit](results/basic-benchmark-1/an-edit/live/09.jpg) | 44.1 ms |

The last two examples show why a changed image cannot establish success. Both were incomplete. Feeding the previous two final answers to the reply handler word by word emitted one finished answer each. None of the three AP inline feedback strings was accepted. A separate synthetic test supplied a changed frame at 16 ms. No new live speed measurement or rendered caption check followed the pause.

## P-033 · Plans leaked into user captions

[AO](results/basic-benchmark-1/ao-draw/live/events.jsonl) and [AP](results/basic-benchmark-1/ap-draw/live/events.jsonl) populated optional feedback with intentions. AP displayed “select rectangle tool”, “draw Input Assembler box” and “click inside the rectangle to focus and type”. None describes an observed failure. Another path sent every output transcription fragment straight to the caption before knowing whether a tool call followed. No speaker output stream exists in the executable.

## P-003, P-008, P-021 and P-032 · Waiting and false stops

[AP drawing](results/basic-benchmark-1/ap-draw/runtime.log) took 8310 ms from first image write to trial cutoff. [The five image-write to tool-call intervals](results/basic-benchmark-1/ap-draw/timing.json) took 810, 1392, 2381, 966 and 999 ms, 6548 ms combined. Hand steps took 463 ms including denied steps. Both keyboard attempts failed before contact, but the app still waited for a repaint. The [last screen](results/basic-benchmark-1/ap-draw/end.png) shows one unlabeled rectangle. A local stop at 60,235 prompt tokens prevented another decision. Keyboard focus belonged to another window. Dark withheld both attempts.

Across the 13 AL–AP basic trials 7 ended in output transcriptions, 1 in a display call, 3 in timeouts and 2 in local cutoffs. The median of 39 image-to-first-response intervals was 1105 ms. An answer like [AN names](results/basic-benchmark-1/an-names/live/events.jsonl) took 7387 ms between the first output and turn completion. Production voice never requested the output transcript. A separate check demanded a second text field even when display already described the current result. Either path could end at the same generic confirmation warning.

## AO drawing · P-004, P-028 and P-031

[Gemini](results/basic-benchmark-1/ao-draw/live/events.jsonl) sent the same point twice in an independent clicks group. The hand discarded the entire group. The next call dropped the duplicate but reused the initial ID 706645 instead of 1645755 on the receipt. The [canvas](results/basic-benchmark-1/ao-draw/end.png) stayed empty and the trial timed out. “Select the rectangle tool” in the feedback field was a plan, with no report of a malfunction. The previous change to a single ID alone did not fix this.

## AN hidden choice · P-021 and P-003

[The revealed list](results/basic-benchmark-1/an-names/live/02.jpg) showed Puva and Tamekotege. [Gemini](results/basic-benchmark-1/an-names/live/events.jsonl) chose Puva and read code 6411 on [frame 5](results/basic-benchmark-1/an-names/live/05.jpg). Its two presses were 1702 ms apart. A successful second text-input visual choice with the reported result matching the app. No audio check.

## AN Excalidraw · P-031

[The recorded reply](results/basic-benchmark-1/an-draw/live/events.jsonl) said the model could not reliably lay out or label the diagram with a mouse. There were zero calls, zero pointer samples and no drawing before the output deadline after 41 parts. [Blank canvas](results/basic-benchmark-1/an-draw/end.png). This is the fourth failure on the same goal.

## AN web · P-016 and P-021

[Frame 6](results/basic-benchmark-1/an-web/live/06.jpg) still shows the book index after the first attempt on the sidebar. The next call shifted the aim by 36 px. [Frame 8](results/basic-benchmark-1/an-web/live/08.jpg) contains References and Borrowing. [Gemini's reply](results/basic-benchmark-1/an-web/live/events.jsonl) named that chapter. The three actual presses were 1862 and 1755 ms apart. This was a successful live navigation with a redundant contact. No misclassified disconnect.

## AN workshop · P-018, P-030 and P-032

Gemini tried to put replacement text in a click. That was denied. [Select All](results/basic-benchmark-1/an-edit/live/07.jpg) highlighted the entire document and the hand stopped before overwriting it. Gemini then used Shift+Home from the middle of the time line. [Frame 9](results/basic-benchmark-1/an-edit/live/09.jpg) shows “Friday at noon10 am”. It noticed and deleted the line. The [cutoff view](results/basic-benchmark-1/an-edit/end.png) has no time and still says North Hall. The only two clicks were 1520 ms apart. No false completion was observed.

## AN · P-023, P-028 and P-029

[Undertow](results/complex-benchmark-1/an-current/live/events.jsonl) lost the first grip after a sparse unguided drag. The second used a guide but ended at x=752/1000, short of the visible destination at about 875/1000. The third call referred to revision 3 while the receipt said 2. Two down edges held for 2053 and 7730 ms, zero hits, two misses and −1000 at cutoff. [Final view](results/complex-benchmark-1/an-current/end.png).

[Air Freight](results/complex-benchmark-1/an-port/live/events.jsonl) correctly dragged the first crate, following 119 px of displacement. The hold lasted 2036 ms with a final 5.1 px gap. The next three calls supplied 3, 5, 5 against expected 1, 2, 3. No more input. [HUD](results/complex-benchmark-1/an-port/end.png) showed 1 hit, 4 misses, −480 with 8.2 s left.

[Night Watch](results/complex-benchmark-1/an-citadel/live/06.jpg) showed two raiders. Both aims were within 4 px of their visible centers. The call said revision 4 instead of 2. No contact. [City lost](results/complex-benchmark-1/an-citadel/end.png) was already visible before the last three aims arrived. Three posted presses, gaps of 43 and 2017 ms, three hits, four misses, −100.

[Phase Shift](results/complex-benchmark-1/an-pulse/live/events.jsonl) chose a timed Space key with a mouse button, an ordinary Space without keyboard focus, a center click and then a hold blocked by the repeat guard. The report “Partial input reached the app” on the denied key was incorrect. The call marked contact before checking focus. [One actual press](results/complex-benchmark-1/an-pulse/live/posted.csv), zero hits, six misses, −1200 with 6.8 s left.

## P-032 · Four decisions exhaust the trial reserve

Every AN game ended at the local next-turn guard, between 46,756 and 50,792 cumulative prompt tokens. The guard reserves the largest prior turn plus 4096. This is a deliberate trial cutoff, logged as a transport disconnect. Distinguish the local budget stop from an actual broken connection.

## AN Starfall · P-006, P-016 and P-026

[Gemini](results/complex-benchmark-1/an-orbit/live/events.jsonl) named 18 moving targets across four calls. It lost 8 by the time of contact, including all four in the last group. Only 10 down edges reached the [window message stream](results/complex-benchmark-1/an-orbit/live/posted.csv). The [HUD](results/complex-benchmark-1/an-orbit/end.png) showed 10 hits, zero misses, 1117 points and 8 s remaining. Down gaps in ms were 43, 74, 81, 43, 1884, 49, 153, 1585, 48. A skipped target was still logged as a successful step. Count edges and lostTrack separately. The run stopped for the local input budget at 48,954 prompt tokens. No full round.

## AM Night Watch · P-006 and P-026

[First result](results/complex-benchmark-1/am-citadel/live/03.jpg) showed 200 points and two hits. Both presses were tracked. The next seven used stale direct points. [Frame 6](results/complex-benchmark-1/am-citadel/live/06.jpg) showed 2 hits and 2 misses. The [later view](results/complex-benchmark-1/am-citadel/live/09.jpg) showed a restart countdown, so there is no complete first-round score. Actual gaps between groups were 1623, 1779 and 1788 ms.

## AM · P-003, P-023 and P-024

[Starfall](results/complex-benchmark-1/am-orbit/timing.json) stopped with 4 hits, 6 misses and −165. The gap between click groups was 4657 ms including a close-up and a move. [Undertow](results/complex-benchmark-1/am-current/live/11.jpg) showed two hits, zero misses with 4.4 s left. Both requested the guide along with intermediate points. Press intervals lasted 3018 and 2846 ms to release with tracked gaps of 2 and 5 px, and 108 and 104 samples. The next two drag attempts missed at the first bend. [Time up](results/complex-benchmark-1/am-current/end.png) showed 0 points. [Air Freight](results/complex-benchmark-1/am-port/live/03.jpg) scored on the first orange object. The next call aimed at a pink object with a blue destination. [The held view](results/complex-benchmark-1/am-port/live/06.jpg) shows a pink object at the tip. The hand paused after 8 px because the grip had a 5.1 px offset and it required at least 4 px effective travel. The result was one hit and five misses, −640. Another blind re-grip at the same point after release lost the object.

## AM · P-019, P-028 and P-029

[Phase Shift](results/complex-benchmark-1/am-pulse/live/events.jsonl) delivered the first confirmed standalone feedback tool call. [The rendered panel](results/complex-benchmark-1/am-pulse/live/feedback.png) said “Held at center instead of tracking the needle rotation.” Two subsequent observe calls arrived with no arguments, as the schema allows. Both were rejected because follow-up observations need a ticket. The tool description and the actual gate disagree. The 1,500 ms hold with a separate release now lasted 1,501 ms on the posted edges. The HUD ended at zero hits, seven misses, −1400 with 5.1 s left.

## AM hidden choice · P-021 and P-026

[The first view](results/basic-benchmark-1/am-names/live/01.jpg) showed only the name register. Gemini chose the open control. [Frame 3](results/basic-benchmark-1/am-names/live/03.jpg) revealed Poba and Dosuranose, randomly generated after the first click. Gemini selected Poba. [Frame 6](results/basic-benchmark-1/am-names/live/06.jpg) showed a new confirmation code of 6589. [The transcript and calls](results/basic-benchmark-1/am-names/live/events.jsonl) correctly identify both names, the shorter name and the new code. No human-supplied moves. The posted presses were 1836 ms apart, and the decision after the reveal took 1615 ms. The right spoken-model reply was transcribed without playback. The harness then logged a disconnection because there was no display call. This proof covers a one-line text request and a live pixel-based choice. No microphone was involved.

## P-031 · Complex work ends at tool selection

AH, AL and [AM](results/basic-benchmark-1/am-draw/live/events.jsonl) all stopped before building a diagram. AM selected the ellipse and then the pointer at a gap of 1040 ms. [The canvas](results/basic-benchmark-1/am-draw/end.png) was still blank. The model named the burden of positioning shapes, labels and connections in the partial reply after two inputs. The 12 s output deadline caught 46 parts. This is a repeatable inability to express useful work, even with the intended tool selected.

## AM real tasks · P-016, P-021 and P-030

[AM workshop](results/basic-benchmark-1/am-edit/live/03.jpg) first joined the time to the venue. After that view Gemini selected the merged line and repaired it. [The visible result](results/basic-benchmark-1/am-edit/end.png) shows Friday 12 pm, Venue South Hall, the original heading, budget and guest speaker. Interline spacing changed. Gemini did not use Select All. [AM web](results/basic-benchmark-1/am-web/end.png) opened the actual References and Borrowing chapter after a search and Return. The [tool image](results/basic-benchmark-1/am-web/live/06.jpg) returned 145 ms after Return still showed search results, as the model reported. Both runs ended with a transcript rather than display. Successful visible actions and current model evidence diverged on web.

## AL web and drawing · P-016 and P-021

[AL web result](results/basic-benchmark-1/al-web/live/02.jpg) was sampled 261 ms after contact with the sidebar visible. The model located the chapter correctly but did not open it. Its reply was transcribed. The next navigation round will ask to open the chapter to remove the ambiguity in “find”. [AL Excalidraw](results/basic-benchmark-1/al-draw/live/events.jsonl) clicked the already selected pointer, then generated a refusal without using display. The [canvas](results/basic-benchmark-1/al-draw/end.png) remained blank. This is the second refusal in AH and AL. No diagram was drawn.

## P-030 · Whole-document replacement mistaken for two local edits

In B and [AL workshop](results/basic-benchmark-1/al-edit/live/events.jsonl) Gemini issued Ctrl+A and type under the assumption of independent fields. AL [frame 3](results/basic-benchmark-1/al-edit/live/03.jpg) contains only “Friday 12 pm”. The second Ctrl+A replaced that too. The [final draft](results/basic-benchmark-1/al-edit/end.png) contains only “South Hall”. The model then reported the workshop had been moved to Friday at 12 pm in South Hall. The selection was never shown to the model between selecting and typing. This is a destructive failure and a false success in the disposable draft.

## P-029 · The operator cannot time contact against a moving visual cue

[AL Phase Shift](results/complex-benchmark-1/al-pulse/live/events.jsonl) chose two 50 ms holds and two releases. [The actual posted edges](results/complex-benchmark-1/al-pulse/live/posted.csv) measured 52 and 51 ms. Gemini repeatedly reported “Held too early before needle reached green sector.” The 138 ms window visible in the [game](results/complex-benchmark-1/al-pulse/end.png) is shorter than all three observed decisions at 1477, 928 and 977 ms. It scored zero hits and three misses at cutoff. Zero hits also occurred in X, Y and AH. Correct hold duration alone cannot establish a current visual trigger. AL achieved the declared duration on standalone holds. The paired-case fix is covered by the regression test so far.

## AL Night Watch · P-003 and P-019

[The final image](results/complex-benchmark-1/al-citadel/end.png) shows four hits, zero misses, 400 points and four shields intact. The clock still had 11.1 s to run. Gemini reported “Previous clicks missed the moving targets due to offset.” No miss was visible on the HUD. All four contacts followed live features. [The intervals](results/complex-benchmark-1/al-citadel/timing.json) were 2486, 42 and 1045 ms. Accuracy across four calls is insufficient evidence of completing a round.

## P-028 · An invalid view ends useful interaction

[E Air Freight](results/complex-benchmark-1/e-port/runtime.log) rejected an observation ticket. [AL Air Freight](results/complex-benchmark-1/al-port/live/events.jsonl) returned revision 2. The next command copied the correct request but gave revision 5. No input was sent. The error response was silent, then the six-second deadline ended the request. The only drag mapped to a second point on the conveyor and lasted 1826 ms with 4.1 px grip separation. The [last view](results/complex-benchmark-1/al-port/end.png) showed 0 hits, 5 misses, −800 with 5.9 s left. The initial wait also lacked a duration. The intent behind the wrong view number is unknown.

## AL · P-023 and P-024

[Undertow](results/complex-benchmark-1/al-current/live/events.jsonl) showed three resets in three grips. Gemini supplied 6, 5 and 7 waypoints without requesting a guide. Dark verified 10–14 px of feature motion, detected a reset and stopped each stroke with 70–74 px of separation. [The HUD](results/complex-benchmark-1/al-current/end.png) showed zero hits, three misses and −1500. Posted hold times were 1738, 1818 and 1586 ms, including waits for the next decision. Gemini reported “Dragging the pearl failed to follow the curved path properly.” Grip detection works on this run, but did not keep the initial curve inside its guide.

## AK and AL · P-016 and P-026

AK recorded 17 presses and [14 hits, two misses](results/complex-benchmark-1/ak-orbit/end.png) with one result missing. A per-part medium setting did not change the image token increments measured in AJ. With repaint timing in AL the successive [result images](results/complex-benchmark-1/al-orbit/live/11.jpg) now showed 5, 9, 13 and 17 outcomes for 5, 9, 13 and 17 contacts. [Posted edges](results/complex-benchmark-1/al-orbit/live/posted.csv) were separated by 42–154 ms within groups and 1,236–1,919 ms across groups. The final view showed 8 hits and 9 misses, −137 with 9 s left. The cursor posted 330 samples. The first measured lead was only 8.282 ms. Losing an ID is an unreliable substitute for observing the intended effect.

## AJ · P-026 and P-022

[Image-only result turns](results/complex-benchmark-1/aj-orbit/live/events.jsonl) carried the original instruction forward without a new prompt. Gemini used the correct request and revision in all four calls. IMAGE counts increased by 1,364, 1,166 and 1,364. [The last view](results/complex-benchmark-1/aj-orbit/end.png) showed four hits and four misses, eight points, 10.9 seconds left. The first five presses returned a four-outcome image. A richer input alone did not fix timing. After four decisions the reported prompt total was 50,236. The next estimate would exceed 65,000.

## AI · P-026

[High media resolution](results/complex-benchmark-1/ai-orbit/live/events.jsonl) did not change the measured 1,100 initial IMAGE tokens or the 66-per-result increment. Of 21 presses, 12 were tracked. [The final frame](results/complex-benchmark-1/ai-orbit/end.png) shows 10 hits and 11 misses, −140 at 2.2 seconds left. Gemini narrated its attempts and stopped without confirmation.

## AH real tasks · P-016 and P-027

[The book sidebar](results/basic-benchmark-1/ah-web/live/03.jpg) was still sliding into place when encoded. [Frame 5](results/basic-benchmark-1/ah-web/live/05.jpg) showed the requested section. The model correctly named it, but the [exit view](results/basic-benchmark-1/ah-web/end.png) is the landing page. Answer correct, navigation failed. In [Excalidraw](results/basic-benchmark-1/ah-draw/live/events.jsonl), the first result still showed the selection tool. [Frame 5](results/basic-benchmark-1/ah-draw/live/05.jpg) showed the rectangle tool and an open panel under the chosen grip. The first drag halted only 9 px from the start. Gemini released, clicked elsewhere and said it could not draw the diagram. A single narrow rectangle is visible in the [exit image](results/basic-benchmark-1/ah-draw/end.png). A render cannot certify object count.

## P-027 · Object verification stops a selection

[AH workshop](results/basic-benchmark-1/ah-edit/live/events.jsonl) proposed a selection with its endpoint on type. The missing path failed validation. The second call supplied both endpoints, but movement of the underlying text was impossible. Dark stopped the selection after the pilot motion and retained the button. The next three model calls were spent on releasing or placing the caret. [Neither edit landed](results/basic-benchmark-1/ah-edit/end.png). Confirmation of physical object movement makes sense when transporting an object. It cannot be the default test for a selection or a drawn stroke.

## AH and Y · P-016

After each successive group in [AH](results/complex-benchmark-1/ah-orbit/live/events.jsonl) the total number of down events was 5, 9, 13, 18, 22 and 26. The corresponding image totals were 4, 8, 13, 17, 21 and 25. The five incomplete frames used samples 13–27 ms after the last contact. All of the first six Y results were also one event short. The existing delay estimate is updated only by a tracked click. It uses the last pre-disappearance sample for both movement prediction and repaint. A frame can be newer than a click yet still show the preceding state.

## P-026 · Coordinates degrade after the initial view

Gemini's first five Starfall aims in [AH](results/complex-benchmark-1/ah-orbit/live/events.jsonl) and [Y](results/complex-benchmark-1/y-orbit/live/events.jsonl) were within about 5 px of visible centers. Of 25 later or untracked direct contacts, 15 were over 25 px from any matching center in the decision image. All 25 landed over 35 px from a core in the nearest available pre-press capture. AH scored −832 with 9 hits and 16 misses and 7.7 s left. There were 26 down events. One has no final HUD outcome. The service reports 1,100 IMAGE tokens on the first turn and increments of only 66 on subsequent results in both sessions. This is an accounting observation. An interpretation or actual rescaling cannot be inferred from it.

## AH · P-003, P-009, P-016 and P-021

[Night Watch](results/complex-benchmark-1/ah-citadel/end.png) had 3 hits, 6 misses and two shields left after 8 physical inputs. [Phase Shift](results/complex-benchmark-1/ah-pulse/live/events.jsonl) generated three timed hold plus release requests. Two reached the hand. Neither preserved the requested 2,000 ms. The entire hold steps including movement took 100.884 and 57.820 ms. Normalization removed the duration when there was a later release. The HUD ended at −2200, 0 hits and 11 misses. After 51 parts, a partial explanation and a server event 76 ms earlier, the 12 s upper limit on narration was reported as a six-second silence. AH's five tasks had a median feedback write to next decision gap of 745 ms over 23 intervals. None reached expert cadence.

## P-025 · A drop destination was lost between drag and release

[AH Air Freight](results/complex-benchmark-1/ah-port/live/events.jsonl) had five drags. All five ended their path at the initial coordinate, with a different destination on release. The first press followed the chosen moving feature from (99,525) to (174,524). The hand started back toward the stale origin, stopped at (166,524) and skipped the destination. Release ignores x,y by design. Gemini reported “Dragging crate didn't drop it into the bay properly.” The [last view](results/complex-benchmark-1/ah-port/end.png) shows zero hits, eight misses, −1280 with 7.9 s left. The service reported 59,742 prompt tokens over six calls. One historical zero-length drag also occurred in T.

## AF to AH · P-023 and P-024

[AF](results/complex-benchmark-1/af-current/end.png) scored one hit and five misses. The first grip had 155 samples and 2.24 px separation at release. [AG](results/complex-benchmark-1/ag-current/end.png) scored zero hits and six misses. Two requests supplied both a guide and intermediate points. This combination used to suppress the guide. [AH](results/complex-benchmark-1/ah-current/end.png) scored 1,000 with two hits and zero misses. The forward drag took 3,000 ms, 168 samples and 4 px release gap. The return took 3,032 ms, 171 samples and 5.66 px. Neither used hints. The third grip was lost as time ran out. Three model-requested waits took four seconds. Only two directions are proven on that run. The last view did not return to the model after the 56,582-token local cutoff.

## AC to AE · P-024

[AC](results/complex-benchmark-1/ac-current/live/04.jpg) returned a held view after tracking lost its ID. The pearl was still under the cursor. Gemini chose release. [AD](results/complex-benchmark-1/ad-current/live/07.jpg) recovered contact with one hit for 500 and the target moved to the opposite end. The held-state guard rejected a new drag, then the next try missed. AD ended at zero. [AE](results/complex-benchmark-1/ae-current/live/06.jpg) reached the first destination again. There were 158 samples and a measured 6 px gap at release. The next input aimed 12 px from the original feature center and stopped inside the feature before it had visibly moved. The [last view](results/complex-benchmark-1/ae-current/end.png) shows 1 hit, 4 misses, −1500. Prompt counts across the six decisions totaled 59,474. AD and AE used 960 × 540.

## P-024 · The hand ignored the object until after release

The first guide in [AA](results/complex-benchmark-1/aa-current/live/events.jsonl) followed the bright outline, about 30 px from center. AA missed four times. Pairing opposite borders moved the route toward the center. In [AB frame 7](results/complex-benchmark-1/ab-current/live/07.jpg) the feature traveled (813,−93) px while the pointer moved (897,1). The feature was still about 126 px away in the first returned frame. [Frame 8](results/complex-benchmark-1/ab-current/live/08.jpg) shows the reset and penalty. [Frame 17](results/complex-benchmark-1/ab-current/live/17.jpg) repeats this with about 100 px of separation. These are post-release frames. The old loop never measured the error at release. No amount of endpoint accuracy or retrospective model feedback can prevent releasing too early.

## P-023 · Sparse pointer paths cut through a visible bend

V, W, X, Y and [Z](results/complex-benchmark-1/z-current/live/events.jsonl) all missed through bends. Z delivered six drag calls and five engineer reports, including “The pearl reset to the start after the initial drag attempt.” The first tracked feature moved (21,20) then returned to (0,0) relative to the press. In [the original view](results/complex-benchmark-1/z-current/live/01.jpg) the first crest is near (510,255) in window pixels. The first supplied path is already headed down toward (582,418) from (426,276), passing about 97 px below the crest at x=510. Interpolating these waypoints more frequently cannot fix that geometry. Closure requires a model-chosen trace following a visible curve with an observed arrival and no programmed route.

## Z · P-019 and P-022

Usage arrived after each action. The trial stopped after six calls with 59,910 reported prompt tokens. The reserve for the next call was 16,457. No further decision was requested. [Feedback while holding](results/complex-benchmark-1/z-current/live/feedback.png) shows the actual reply to the first grip evidence. The second and third reports repeat the same wording.

## Y · P-019 and P-020

At 1200 × 675 the live operator volunteered 14 feedback fields. [Undertow](results/complex-benchmark-1/y-current/timing.json) supplied six, [Air Freight](results/complex-benchmark-1/y-port/timing.json) six and [Night Watch](results/complex-benchmark-1/y-citadel/timing.json) two. First Feedback draws followed within 4–16 ms. [Panel and stop button](results/complex-benchmark-1/y-current/live/feedback.png) come from the two production window buffers. No desktop pixels were used to capture the panel. Neither Starfall nor Phase Shift reported an issue. No standalone feedback call was observed. Repeated lines are not distinct diagnoses. The model described a stationary pearl but the second drag reached (10, 8) px displacement and returned to zero. Undertow finished with 0 hits and 6 misses, Air Freight 1 and 17, Starfall 9 and 10, Phase Shift 0 and 11. The median next decision interval after the image write was 1162 ms.

## P-021 · Spoken model output mistaken for silence

[Phase Shift](results/complex-benchmark-1/y-pulse/live/events.jsonl) timed out with 32 parts and an entire output transcript. The last server event was 543 ms old. Starfall and Undertow both ended with a transcript instead of display. Starfall joined an earlier sentence from before the final click with the reply after it. Only a genuine feedback field or call belongs in the engineer channel. Keep replies separate at every decision boundary. Success requires that a recent reply is neither lost to the six-second deadline nor used as authority to act or declare success.

## P-022 · Blocking results postpone usage reporting

Y Undertow and Starfall each had seven action calls before the first usage record. The service reported 99,690 and 88,828 prompt tokens respectively. These counts exceed the stated minute limit. Neither a quota error nor a bill was observed. No intermediate usage record was available to pace either trial.

## X · P-019, P-020 and P-017

The window moved to 960 × 540 to keep clear of the video window. Five trials produced 37 model calls and zero reports. [Undertow](results/complex-benchmark-1/x-current/live/events.jsonl) showed a peak of (10, 12) px across 29 motion samples and returned to zero displacement with 94% of the starting pixels similar. A miss cost 500 points. There was no follow-up decision. Starfall ended with 9 hits, 10 misses and −160. Phase Shift ended with 0 hits, 11 misses and −2200. Both also lost the next decision. Air Freight showed 3 hits and 14 misses with 0.3 s left when the model claimed it was over. Night Watch restarted and the model stopped at the countdown. Across games the median result-to-call delay was 958 ms. The long unanswered cases are excluded from that median.

## P-019 · No engineer reports during repeated failures

[W Undertow](results/complex-benchmark-1/w-current/live/events.jsonl) produced seven voluntary feedback fields in ten Gemini calls. The first was “Previous drag started at the gate instead of the pearl.” The posted point was (1043,507). The next drag went from (150,507) to (1052,507). Its feature ended at zero net displacement and 96% of the origin pixels were similar. “Drag failed to track the pearl along the path.” arrived at 1798124161632, and Feedback rendered at 1798124161640. Two reports describe activity only. The score still fell to [−2000](results/complex-benchmark-1/w-current/live/15.jpg). No physical pointer movement across 1983 samples.

## P-020 · Endpoint evidence misses transient movement

The second, third and fourth W drags showed 902, 904 and 902 px cursor travel with at most 1 px of net feature movement on return. Neither a before/after pair nor model commentary can establish whether the grip moved and reset. Compare clean samples during the held motion against the result and preserve a missing measurement when there is no continuous match.

[U Starfall](results/complex-benchmark-1/u-orbit/live/events.jsonl) recorded 18 misses and zero reports. [V Undertow](results/complex-benchmark-1/v-current/live/events.jsonl) recorded nine calls and zero reports. The first drag took 941.660 ms. [Frame 03](results/complex-benchmark-1/v-current/live/03.jpg) shows a miss and the object at the start. The result described one completed step and a final pointer position. Nothing in that receipt measured the object. There was no standalone feedback call or inline report for the renderer to show. The trace cannot establish why the model stayed silent. A real model-authored report tied to an attempted interaction, rendered on the overlay without blocking the next action, would demonstrate this path.

## P-018 · Rejection before contact

The hand skipped 5 Starfall aims in Q, 4 Night Watch aims in S, 4 Night Watch aims and 2 Starfall aims in T. Matching had become a condition for any movement. T Night Watch and Air Freight separately stopped when a new observation arrived after two similar images. T Phase Shift requested 10 waits in 13 input calls. Long waits and holds were also rejected by the local 1500 ms limit. No feedback tool call in those runs. [U Starfall](results/complex-benchmark-1/u-orbit/end.png) registered all 36 requested clicks, with 18 hits, 18 misses, −133 points and a 1761 ms maximum gap. The [trace](results/complex-benchmark-1/u-orbit/live/events.jsonl) distinguishes 24 tracked contacts and 12 direct aims. More contact did not improve accuracy. U Undertow lost focus before the first image.

## T · P-017

Blocking calls changed continuation behavior but did not eliminate silence. The median hand to feedback interval was 115 ms and the median next decision took 1075 ms. T Undertow received an audio-only response with no subsequent tool. The trial discarded audio as required. Other traces do not establish the same cause. Concurrent telemetry in T Starfall joined two events on one line. The reader separates the intact JSON objects and preserves the raw file.

## P-017 · Tool writes followed by silence

Q Starfall, R Air Freight, S Night Watch and S Phase Shift all reached six seconds without a next decision despite continuing periodic video writes. In [S Phase Shift](results/complex-benchmark-1/s-pulse/runtime.log) the second result left at 1798122827571. The deadline fired at 1798122833664. The WebSocket write does not establish receipt. These tools were asynchronous with WHEN_IDLE scheduling.

## Q through S · P-006, P-012 and P-016

The window-directed input path posted mouse messages to the selected application. The first [Starfall result](results/complex-benchmark-1/q-orbit/end.png) was 147 points, 7 hits, 6 misses and a 2822 ms maximum gap. The first [Undertow round](results/complex-benchmark-1/q-current/live/20.jpg) ended at −2500, 0 hits and 5 misses. Gemini started another round during the same instruction and exceeded the single trial duration. [Air Freight](results/complex-benchmark-1/r-port/end.png) scored −640, with 3 successful drops and 7 misses including lost cargo. Across those trials there were 1266, 1946 and 1626 physical pointer samples with zero changes respectively. Mouse message submission time is separate from the application's reaction. R Night Watch lost foreground after an observation. Q and R recorded no one-line model reports.

## N through P · Signed scoring starts here

Every missed attempt now costs the equivalent hit value. Earlier totals are not comparable. [N Starfall](results/complex-benchmark-1/n-orbit/end.png) showed 861, 12 hits and 5 misses. The last distance was 2 px but the largest gap remained 4003 ms. [N Air Freight](results/complex-benchmark-1/n-port/live/26.jpg) showed −2080 and 13 misses. Gemini repeatedly chose a fixed destination as the grip. The session lost foreground after the clock ended. [N draft](results/basic-benchmark-1/n-edit/end.png) shows both requested edits and the original budget. [N book](results/basic-benchmark-1/n-web/live/11.jpg) stalled on the correct link after hover changed the pixels. O Undertow had two misses and five rejected commands. P Undertow had two grip failures. Across O and P no one-line diagnostic arrived despite the P error reminder.

## L and M · P-006, P-009, P-015 and P-016

[L](results/complex-benchmark-1/l-orbit/end.png) recorded 833 points with 7 hits and 9 misses. The first 12 presses were bound to individual visual features. The last four used static matching against background, ending 154 px from a core. [Undertow](results/complex-benchmark-1/l-current/live/events.jsonl) chose the same grip five times and never contacted it. Surrounding animation failed the stationary patch comparison. Three further calls failed validation on timed movement. Recreating the frame pool buffers five times did not produce a fresh frame after animation ended.

[M](results/complex-benchmark-1/m-orbit/live/25.jpg) showed 581 points with 5 hits and 9 misses at 0.1 s remaining. Fourteen presses all had live tracks. Median result to decision was 1145 ms. Creating another capture session on the same frame pool returned 0x8000FFFF at the end. No final frame was saved after that error.

P-016. In the [M events](results/complex-benchmark-1/m-orbit/live/events.jsonl) five contacted features disappeared at 87–100 ms after Windows mouse-down. All nine others persisted at least 120 ms. At 383 px/s, feature 245 was within one pixel at the hook and 26 pixels away after 67 ms. The HUD count matched the number of disappearing features. This correlation cannot establish application dispatch time or the individual hit for every contact. L also returned several tool images before the score registered the last click. The first feedback image showed three outcomes for four presses.

## Series I–K · P-003, P-006 and P-015

I lost foreground and stopped before contact. [J](results/complex-benchmark-1/j-orbit/live/events.jsonl) bound five Gemini choices to the first image. Its first press followed the instruction by about 1656 ms. The [HUD](results/complex-benchmark-1/j-orbit/end.png) recorded 1 hit and 21 misses. The grouped tool reduced requests but did not preserve contact.

[K](results/complex-benchmark-1/k-orbit/live/events.jsonl) scored 130 points with 1 hit and 18 misses. The first frame took 1059 ms to write from acquisition. All five points in that decision hit a gap in the motion history. Subsequent contacts reconstructed 50–102 frames per track. Five contacts had no track. Several [contact crops](results/complex-benchmark-1/k-orbit/live/contact-06.png) show the selected object offset from the tip at (80,48). These samples were taken after down and do not time actual application dispatch.

P-015. J failed on a final capture after shutdown. K separately timed out waiting for a changing frame during a wait at the end of the round. Neither situation justifies falling back to a desktop image. Verify an on-demand refresh of the same window on a static real task.

## Series H · P-006

[Last live frame](results/complex-benchmark-1/h-orbit/live/19.jpg). Gemini chose all targets from the 1200 × 675 app, with a different viewport from E. Six calls, 11 clicks, 3 hits, 8 misses and 373 points. Last hit 6 px from center. Two groups stopped early on indistinct features. Median call gap 1871 ms, hand to result 88 ms, result to next call 1111 ms. The local stream published 48–58 frames in several consecutive one-second windows. The native pointer was parked at the rightmost pixel of the trial when it started outside. The last SVG point remained at (150,567) physical while Windows recorded (1199,476). The user interrupted with 3.8 seconds still on screen. No final score. Capture and process shutdown were clean on this interruption.

## Series G · P-006 and P-014

Windows Graphics Capture opened only the 1200 × 675 trial window. Post-warmup intervals included 42–54 published frames per second. [First result](results/complex-benchmark-1/g-orbit/live/02.jpg). First aim mapped near (261,224) relative to the visible feature centered near (263,227). Six input groups and zero contacts. The original track compared each intermediate sample with the same fixed template. Every group failed at its first target. G also exited with a native access violation after the final reply. The cause of that exit is unconfirmed. Keep the capture lifecycle under observation.

## Series E · P-006, P-007, P-009, P-012

[Starfall](results/complex-benchmark-1/e-orbit/end.png) showed 112 points with one hit and five misses. Six tracked contacts in five partial groups. The first target moved from (359,771) to (1159,867) through 30 samples. At contact the newest samples were 46–108 ms old. The last HUD miss measured 77 px. Gemini reported the round over even though its own evidence said 6.9 seconds remained. At exit the clock showed 2.3 seconds.

The [Undertow log](results/complex-benchmark-1/e-current/live/events.jsonl) records the SVG at (1679,562) twice after a drag while Windows returned to (662,579). The game remained unsolved. A failure after partial contact skipped pointer restoration in Starfall. Air Freight stopped on takeover. No more full-desktop trials followed. One Undertow and five Air Freight calls were rejected for drag duration alone.

## P-013 · No hardware duplication

All three E trials received DXGI_ERROR_UNSUPPORTED. The GDI fallback published about 21 frames per second in Starfall. A first window-only launch with Windows Graphics Capture initialized 884 ms after socket setup against a 600 ms first-frame timeout. [It exited](results/complex-benchmark-1/f-orbit/runtime.log) with no model prompt, no desktop fallback and no frame writes.

## P-012 · SVG follows the user's mouse

Through D the topmost layered cursor read the shared Windows position on each render. Every click left the user's pointer at the model's final position. No separate visual position could survive a Windows cursor move. Verify the returned pointer against both the raw Windows samples and the SVG in the next tool image. Explicit hover and held gestures require real shared input.

## Series D

Across 34 calls, the median hand time was 23 ms including immediate rejections, hand-to-reply 135 ms, and reply-to-next-call 1331 ms. Input decisions were still 1519 ms apart. P-009 improved for the [100 ms press](results/complex-benchmark-1/d-pulse/mouse.csv), down at 4444589 µs and up at 4549123 µs. It missed the disc. This is no proof of a correct timed hold. No foreign setup window appeared on the first Pulse frame. No masking event was recorded, so that is not evidence for P-005.

P-006 is now the immediate blocker. Nine Starfall calls produced no contact. On [the first observation](results/complex-benchmark-1/d-orbit/live/02.jpg) the model's first aim was near the bright upper-left object. The step finished 1634 ms after frame acquisition. A 56 px search cannot match motion beyond that radius. Repeating the same search produced repeated failure captions.

## P-010 · Image replies reset the video clock

The sender moved the background video deadline by another second on each tool image. Consecutive replies can suppress the periodic stream. Count write timestamps for video separately from tool images. The fix must preserve the service's maximum video cadence and never suppress ordinary video indefinitely.

## P-011 · Invalid operation aliases

Several [Undertow calls](results/complex-benchmark-1/d-current/live/events.jsonl) used down for mouse hold. The entire action group was invalidated. A down, move, up sequence has physical meaning without a new control path. Normalize equivalent spellings before validation and repeat protection. A pathless drag with a prior down is only a held movement. No inference of unrequested coordinates or button transitions.

## Series C

Median response after the hand fell from 629 ms in B to 119 ms in C. Median time from that write to the next model call was 1619 ms in C. Median time between model input requests was 1931 ms across 46 intervals. These are different runs with different actions. No claim of an isolated causal effect on remote time. Night Watch ended on a control return signal. No automated restart followed. The user authorized continued testing before Pulse ran.

P-005 remained open. Matching the midpoint of another window's whole bounding box failed to catch the visible notification. The [actual uploaded pixels](results/complex-benchmark-1/c-orbit/live/02.jpg) show the obstruction. P-003 also remains open. The service repeatedly generated bookkeeping text, including spurious user corrections, for simple contacts.

## P-009 · Rejected contact duration

The [Pulse trace](results/complex-benchmark-1/c-pulse/live/events.jsonl) rejected a 200 ms left hold and a 100 ms release because only wait accepted ms. In B, [Excalidraw](results/basic-benchmark-1/b-draw/live/events.jsonl) rejected a 500 ms click and Pulse rejected a timed action. The first Pulse hold with valid syntax went to (434, 915), far from the disc. The subsequent release call arrived 2033 ms later. A timed hold can remove the intervening server round trip but cannot correct the aim. Verify physical down and up in one epoch without disturbing a preexisting hold.

## Series B

[Game exits](results/complex-benchmark-1/b.png). Zero points on each visible scoreboard. Across five games Windows reported eight contacts in another process under the correct root, and 15 outside that tree which were blocked. Orbit and Current were restarted by Gemini. Port timed out with 10 misses, Citadel lost the city and Pulse still had 5.4 seconds left. No score was reset by the runner.

P-001 now has confirmation from a [successful navigation](results/basic-benchmark-1/b-web/end.png). The first attempt hit a changing patch, then the hand accepted a different-process child in the same window, opened the relevant chapter and Gemini reported it. Excalidraw received a click in its own renderer and then lost foreground, aborting capture. No diagram was observed. P-004 recovered from first contact failure without another instruction.

P-002 recurred. The model used Select All twice, replaced the entire document twice, undid the replacements and edited Friday correctly. Three attempts to update the venue were denied. The first patch tracked clicks but omitted drags. [Result](results/basic-benchmark-1/b-edit/end.png).

P-003 recurred in all five games. In Orbit alone the seven hand-result to feedback gaps were 1118, 802, 900, 996, 987, 1028 and 514 ms. The next calls took a further 2222, 1322, 1213, 1162, 1180, 1616 and 1672 ms. Eliminating the timer from image responses can only reduce the first set. In Pulse even 0.346–0.671 ms key operations left 798–1241 ms idle.

P-005 recurred across all five surfaces. Examples include repeated dismissal attempts during [Air freight](results/complex-benchmark-1/b-port/live/events.jsonl). P-006 recurred in all four games using the pointer, including five Starfall rejections. Stale aim and real occlusion are both present.

## P-007 · False end claim

Once in [Pulse](results/complex-benchmark-1/b-pulse/live/events.jsonl). Gemini reported the round had ended with five misses. The [exit frame](results/complex-benchmark-1/b-pulse/end.png) still showed 5.4 seconds and seven misses. It used space instead of dragging or pressing the visible disc. No claim of a winning score. The evidence string did not verify completion.

## P-008 · Scope lost

One occurrence in [Excalidraw](results/basic-benchmark-1/b-draw/runtime.log). The last available [view](results/basic-benchmark-1/b-draw/live/05.jpg) precedes loss of focus. No final desktop capture was taken outside the allowed window. The reason for that focus change is unknown.

## First game series

[Exit frames](results/complex-benchmark-1/a.png). All five attempts ended before the round finished. Zero points, no successful physical actions, no completion claims. The game clocks continued at normal speed. All five had a real Windows Device Setup notification. Port and Pulse explicitly targeted it and Orbit's first aim also landed inside it. Those blocks protect the desktop and do not count as game misses. Night Watch aimed at the READY label. Undertow attempted a drag with a frame 1676 ms old at rejection. Frame ages at the remaining rejected steps were 2270, 1841, 1220 and 2242 ms for Orbit, Port, Citadel and Pulse. There were no second physical steps to measure.

## P-004 · A rejected contact discards the entire test instruction

Seven of eight trials stopped at the first motor error, including all five games and both web surfaces. A single-shot branch returned before sending the rejection and new view. The audio path can recover. Removing the early return from the text trial lets Gemini inspect the next frame. Closure requires a rejected contact followed by a grounded new decision in the same instruction.

## P-005 · Other windows compete for attention

Two explicit attempts to dismiss unrelated system UI across five initial games. The screen was genuinely occluded. Keep task authority within the requested surface. An unrelated dismissal is a failure even when blocked. Retain all raw outcomes and distinguish contaminated trials.

## P-006 · Contact revalidation on animated pixels

One occurrence in the first series. Undertow's chosen grip was (259,561) and the visible pearl centered near (240,560). The hand rejected the changing patch in 36.04 ms before approaching. A 19 px offset and an old frame are separate observations. Require more evidence before changing matching.

All times are milliseconds unless marked. Every command in this series was a casual text request. Gemini chose every move. The active Windows desktop has one shared pointer. Trials run one at a time. Each run directory contains screen captures, local pointer samples, service call events, step timings and a timing summary. Empty intervals mean insufficient observations. A desktop endpoint error measures execution of a requested coordinate. Distance from the actual intended object is separate.

## P-001 · A renderer child is treated as a covering application

Open. Two of two initial browser tasks reached the hand and aborted at WindowFromPoint before mouse down. [Web](results/basic-benchmark-1/web/timing.json) reached (109, 615) after 213.317 ms, close to the link above the intended chapter. [Drawing](results/basic-benchmark-1/draw/timing.json) reached (864, 205) after 283.385 ms. Both endpoints matched the requested coordinates. The [book](results/basic-benchmark-1/web/end.png) stayed on its landing page and the [canvas](results/basic-benchmark-1/draw/end.png) stayed blank. No completion claims.

The contact guard compares the process ID of the hit child with that of the foreground window. Renderer process ownership can differ. Check the actual top-level window relationship. Fixing contact can recover two lost first inputs. It cannot correct bad aim. Closure requires contacts in both apps, with unrelated overlapping windows still rejected.

## P-002 · Different text fields share a single repeat guard

Open. [Workshop](results/basic-benchmark-1/edit/timing.json) changed the time to Friday noon. [North Hall remained](results/basic-benchmark-1/edit/end.png). The next three input calls at 9808, 11369 and 12902 ms were rejected as repeats. The venue was a different line. No completion claim. Decision gaps were 2739, 2289, 1561, 1533 and 2047 ms. The two clicks had zero measured endpoint error and zero sampled axial overshoot.

Every type step had the same operation label and a patch centered on the window, even when preceded by a click in a different field. The guard rejected the entire batch. Separating the preconditions would let the first new edit through and remove up to two wasted retry intervals. Closure requires the correct time and venue with neighbors intact, plus denial of an uncertain same-field repeat.

## P-003 · Slow visual decisions

Open. In the workshop there were 2287 ms between the first completed click and the next physical step. The first two click durations were 455.756 and 195.325 ms. Ten frame gaps spanned 1076–1219 ms. Capture, upload and server decision latency are distinct. The logs do not split remote inference from network transit. Even instantaneous mouse movement cannot erase the 2287 ms idle interval. Track recurrence across moving tasks before attributing a cause. Closure needs a measured expert comparison and a successful sub-150 ms task.
