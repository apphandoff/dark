# dark · what gets in the way of the next good decision?

> “Drag the photo under the heading. A little left. There. Keep listening while I explain what goes underneath.”

That one request contains most of the hard part of an hour’s work. The heading can move. “There” refers to an instant that has already passed. The next sentence might be dictation, a correction, or both. A hand may still be holding the mouse when the connection dies.

**The smallest useful win is one move that leaves dark ready to make the next right choice.** A hundred moves just give small mistakes more chances to matter.

```text
My words   ────────── “a little left” ───────── “there” ───── “write this down”
My screen  ────────── layout shifts ─────────── snaps into place ──────────────
Gemini     chooses the photo and destination                 decides what follows
Laptop     grips ───── follows the edge ─────── stops ────── remembers the result
My hand    can take over at any point
```

**Start with the second decision.** Could dark see something new, choose the next move from it and still hear me change my mind? [Where to put the next hour](#where-to-put-the-next-hour) shows how to tell. Use the entries below to identify one broken link at a time.

| What goes wrong? | Read first |
|---|---|
| “I said stop. Why is it still moving?” | [The right moment](#give-gemini-the-right-moment) · speech, video and interruptions |
| “It found the right thing and still missed.” | [The hand](#keep-the-hand-useful-between-decisions) · aim, contact and coordinated motion |
| “I already told it this.” | [The job](#keep-the-work-alive-when-a-turn-ends) · corrections, notes and recovery |

**What we know.** Camera and Excalidraw work slowly by the owner’s account. The [older offline runs](../../Music/dark/results/runs.jsonl) also show real control. One rectangle spanned three separate input requests. Across successful `board-*` runs, the scripted inputs requested 64 pauses totaling 5.798 seconds within 21.347 seconds of action time. Those numbers describe the script. They cannot tell us how long Gemini took. See [the six findings](mistakes.md) for the build snapshot.

**Reading key.** *Code* describes a path in the December 22 build. *Risk* describes a way it could fail. *Later* protects an ability we want to grow into. The last line of each entry gives the behavior to aim for. Choose the implementation freely.

---

## Give Gemini the right moment

The question to start with is **“Could Gemini have known the right answer from what arrived in time?”** If two different screens would have produced the same evidence, a better prompt cannot tell them apart.

```text
I click a menu → it opens → an item moves under the cursor → a tooltip covers it
Local view        can see these changes as they happen
Live video        gets a limited number of chances to show the useful one
Gemini            needs the choice and its context, while they still apply
```

**Biggest assumption.** The next decision actually uses the newer picture. A frame count and a clean upload can both look perfect while the answer still describes the old menu. The revealing case is a choice nobody could know before opening it.

### 01 · “Frame sent” leaves two questions open · Code

`button up → new picture leaves dark → tool reply leaves dark → Gemini chooses`

The app might still be painting. The network may have accepted the picture. Gemini may still act on older context. The sender records a frame leaving. It cannot establish that the menu finished painting or the model read it. [Live input streams can arrive out of order](https://aistudio.google.com/api-reference/live#BidiGenerateContentRealtimeInput).

**→ Tie the next decision to something only the new view could reveal.**

### 02 · The screen kept updating but the request kept its first view · Code

`I start speaking on view A → B and C stream in → Gemini acts → Rust checks A`

[A request remembers a view](../../Music/dark/src/main.rs#L241). Ordinary uploads refresh the session’s screen. The request’s own view advances at [tool feedback](../../Music/dark/src/main.rs#L383). Gemini may be answering from a different picture than the one Rust checks. Blindly switching to C can misplace a point chosen on A.

**→ Keep a way to identify the view used for aiming, then compare its target with the scene now.**

### 03 · The most useful frame can arrive just too early · Code

`empty menu frame sent → results appear a moment later → next video slot is nearly a second away`

The [sender](../../Music/dark/src/main.rs#L141) checks which action a capture follows. Finishing an action changes that requirement but does not move the next slot earlier. An upload just before a click can spend the best opportunity on the old screen.

**→ Keep watching locally and spend each permitted upload on the most useful current view.**

### 04 · The latest frame can forget the only clue · Risk

`small error appears → error fades → page looks exactly as it did before`

A policy that keeps only the newest image is excellent for pointing. It loses an explanation that flashed between uploads. The [Live video limit](https://aistudio.google.com/docs/live-api/capabilities#send-video) is one frame per second. A local observer can still notice the brief event.

**→ Keep one relevant passing clue beside the current view and label it as past.**

### 05 · “Look again” can return the same blur · Code

`two tiny icons → desktop shrinks → icons look alike → another full view looks alike`

The [current capture](../../Music/dark/src/overlay.rs#L583) scales the entire desktop to 1280 pixels on the long edge, sometimes 960. More monitors share that width. Waiting helps a loading page. It adds no detail to a settled icon.

**→ Let the next look trade some background for sharp original pixels around the choice.**

### 06 · The picture and the hand disagree about a pixel · Code

`sharp close-up → right character → rounded full-screen coordinates → neighboring character`

The [absolute pointing grid](../../Music/dark/src/motor.rs#L29) offers 1,001 positions per axis. Across 3,840 pixels its horizontal steps average 3.84 pixels. Relative pixel moves already exist. A better picture alone cannot make every physical point addressable in one absolute move.

**→ Keep the exact path from the chosen detail back to the physical tip.**

### 07 · The cursor can hide what it is trying to show · Code

`capture the screen → read the pointer later → paint the arrow over a tiny handle`

The [video compositor](../../Music/dark/src/overlay.rs#L617) adds the SVG when visible. During motion, that sample and the desktop can refer to different instants. A cursor can also cover the very mark used to check its position.

**→ Keep clean pixels for aiming and show the tip where it was when that view was taken.**

### 08 · A good microphone can still lose “don’t” · Code

`image starts uploading → “don’t move it” queues behind it → the oldest sound expires`

The writer prioritizes audio between sends. Its active send can still take much longer than the live audio backlog permits. The dangerous case is a recognizable sentence missing its first word.

**→ Leave room for speech before sending a big frame and treat broken speech as incomplete.**

### 09 · A long instruction can expire while I’m speaking · Code

`speech begins → I explain a layout for 18 seconds → request can expire before my sentence ends`

The [watchdog](../../Music/dark/src/main.rs#L364) allows 15 seconds with no pending call. Its clock starts with the request and is reset at [speech end](../../Music/dark/src/main.rs#L511). It can count my own words as time spent waiting for an answer.

**→ Start the answer clock when an answer is due. Keep listening while I’m talking.**

### 10 · Hearing my correction and stopping the old move are separate · Code

`I interrupt → local microphone detects speech → network is busy → old motion continues`

After the first server speech-start event, [local onset](../../Music/dark/src/main.rs#L431) alone no longer interrupts the active request. Waiting for the server can let a drag overshoot. Releasing on every cough can drop an object in the wrong place.

**→ Pause motion locally on a likely correction. Resolve whether to continue or release as the words arrive.**

### 11 · “There” means where it was when I said it · Risk

`cursor moves → I say “there” → cursor advances → decision returns`

Using the position at reply time bakes network delay into the aim. The [voice event](https://aistudio.google.com/api-reference/live#VoiceActivity) can carry an offset in the audio stream. A sentence boundary alone cannot locate every word. Missing sound also breaks a naive time match.

**→ Relate speech to recent screen and hand positions, and keep timing uncertainty visible.**

### 12 · A green Listening pill can hide half a failure · Code

`microphone produces samples → pill says Listening → no useful response arrives`

Audio capture, delivery, current video and a usable decision can fail independently. The [overlay](../../Music/dark/src/overlay.rs#L445) also ties microphone animation to a single status word. It can look deaf while the mic is working.

**→ Keep the mic visibly responsive during work and name the specific missing signal when it stalls.**

### 13 · “Gemini is slow” is too broad to fix · Risk

`last spoken word → speech ends → first decision → first movement → app reacts → next decision`

The hand might start promptly and spend the next second waiting to see a menu. Or the first decision might arrive late. Adding the durations of work that overlaps gives the wrong answer, too.

**→ Find the longest gap that actually held up the next useful move. Leave unexplained time unattributed.**

---

## Keep the hand useful between decisions

> “Move it a little to the left until those two edges line up.”

Gemini has already done the hard thinking when it picks the two edges. Asking it for 40 tiny moves wastes that decision. Sending one long drag assumes the page will stand still. Give the laptop the one thing to watch and the point at which to stop.

```text
Gemini picks the object, reference edge and intended alignment
     ↓
Grip → move a little → did the object follow?
                         ├─ gap remains → adjust and move a little more
                         ├─ aligned → stop, release if requested, look again
                         └─ lost it → stop advancing and return the new view
```

**Biggest assumption.** The laptop can see a reliable sign of progress while contact is held. Some apps show only an outline or nothing until release. Without a reliable sign, keep the movement bounded and give Gemini the uncertainty. A precise pointer and a moving object are two different measurements.

**The demanding case for later.** Imagine holding a key, steering a moving view, hearing “slower”, adjusting direction and releasing at just the right moment. A canvas, a timeline and a game all need parts of that ability. If a new choice needs meaning faster than the model can see and decide, that remains a real limit. Build the ability to steer an already understood movement now. Leave game support and app-specific behavior out of this pass.

### 14 · “Move left ten pixels” and “align these” have different endings · Code

`button up → wait for video → ask for another model reply → close even a simple nudge`

The [current instructions](../../Music/dark/src/main.rs#L36) end each request through display. A nudge has a measurable pointer destination. A layout request has a visible relationship between objects. Making both wait for the same answer wastes time. Closing both on delivery hides failures.

**→ Finish each move on the cheapest evidence that actually answers what I asked.**

### 15 · One request can contain both obvious and unknowable steps · Code

`open menu → guess where the third item will be → click it → see the menu too late`

[Up to 32 actions](../../Music/dark/src/motor.rs#L250) can run in a group. A keyboard chord belongs together. Selecting an item that has yet to appear depends on new information. Even two steps can be too many.

**→ Keep going while the next move is known. Look again at the first decision that needs new evidence.**

### 16 · A loading screen can eat the whole conversation · Risk

`open panel → observe spinner → ask again → same spinner → ask again`

A model call cannot make loading finish. A fixed sleep loses time on fast machines and guesses wrong on slow ones. The useful fact is that the awaited control appeared, failed or still has not appeared.

**→ Let the laptop wait for the relevant change, with a deadline and an open ear.**

### 17 · A coordinate outlives the thing that occupied it · Code

`row A under tip → list sorts inside the same window → row B under tip → click`

The [current view check](../../Music/dark/src/main.rs#L75) watches the desktop and foreground bounds. Even an up-to-date window rectangle cannot tell identical row buttons apart. A hover can open a menu during the approach itself.

**→ Recheck the intended target and its neighbors at contact. Follow a unique match or ask for a fresh look.**

### 18 · A useful accessibility hint can pull the aim off target · Code

`aim at the resize corner → identify the panel → use its clickable point → land inside the panel`

For a named target, [the hand can replace the point](../../Music/dark/src/motor.rs#L367) with a clickable location. A good place to activate a control may be useless for grabbing its edge, selecting text or setting a slider.

**→ Use accessibility to check identity and focus. Preserve the exact grip point when position matters.**

### 19 · A smooth pointer can leave the object behind · Code

`grip → replay a path at fixed speed → pointer arrives → object snaps elsewhere`

The [motion routine](../../Music/dark/src/motor.rs#L122) checks the final cursor position. The thing being moved may lag, snap to a grid, resist until a threshold, or start scrolling the page. Correcting by pointer distance alone can make the miss worse.

**→ Steer from the remaining visible gap on the object. Check where it settles after release.**

### 20 · A stroke has a shape and a rhythm · Code

`dense path → app falls behind → more points pile up → corners disappear`

A straight trip across blank space and a tight curve need different treatment. Ordinary travel can take up to 360 ms here. Strokes use a fixed distance-based pace. A constant speed says little about whether the ink keeps up.

**→ Travel freely in open space. Spend precision at contact, corners and changes in the visible stroke.**

### 21 · Scrolling moves the thing you’re trying to find · Risk

`scroll a long page → heading passes between uploads → scroll again → overshoot`

The same wheel motion can move different distances in a nested pane and the surrounding page. A moving scrollbar elsewhere is poor evidence. The last screen already contains a clue to which content moved.

**→ Follow the intended pane, keep a little overlap and slow down as the landmark approaches.**

### 22 · Keyboard focus can stay constant through a wrong selection · Code

`miss the start of a selection → correct editor stays focused → type into the wrong span`

The [typing guard](../../Music/dark/src/motor.rs#L332) now checks the focused control. A caret and a selected range can occupy the same control. The same distinction matters for selected files, canvas objects and spreadsheet cells.

**→ Verify which thing is selected before a move that replaces or removes it.**

### 23 · A failed focus request can look like a successful step · Code

`ask for focus → the control reports false → the next step types`

[Focus can return a normal result containing false](../../Music/dark/src/motor.rs#L372). The group checks whether the step returned an error. If the foreground stayed the same, the next step can start with the wrong field still selected and then faithfully check that wrong field.

**→ If the next input needs focus, continue only when the intended control actually has it.**

### 24 · A key can mean a character, a shortcut or a sustained force · Code

`type “w”   ≠   tap W   ≠   hold W while steering`

The hand already distinguishes text, presses and holds. Its [ordered steps](../../Music/dark/src/motor.rs#L277) can keep a key down across a drag, but changing that key halfway through one long path must wait for a step boundary. This matters when drawing, panning and using modifiers together.

**→ Let keys and buttons change during motion without losing contact or waiting on a round trip.**

### 25 · Relative motion is more than adding to the desktop position · Later

`app keeps pointer centered → dark adds 40 pixels → app recenters → arrival check fails`

[Today’s relative nudge](../../Music/dark/src/motor.rs#L349) becomes an absolute destination. Some drawing views, 3D tools and games consume [relative movement](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawmouse) while the visible cursor stays fixed. The thing to watch then is the scene.

**→ Support both “land here” and “keep turning this much”. Judge each by what actually moves.**

### 26 · A second arrow is easy. A second contact is hard. · Code

`two visible pointers → one shared input point → the user’s pointer moves too`

The [SVG](../../Music/dark/src/overlay.rs#L380) follows Windows. A [virtual input source](../../Music/dark/src/native.rs#L127) can identify whose events arrived. That alone does not give an ordinary app two independent drags. Some apps also reject synthetic events or run at [a different privilege level](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput).

**→ Tell the truth about shared control, independent aim and supported contact. Never fake independence with a return trip.**

### 27 · A held button can survive the wrong event · Risk

`hold → move → next step loses focus → remaining steps skipped → planned release disappears`

A deliberate “hold until I say release” has to survive a turn. A temporary grip used only for a planned sequence has a different lifetime. [Stopping a group early](../../Music/dark/src/motor.rs#L260) can skip a later release. An interruption can also arrive after a hold succeeded but while its feedback is pending.

**→ Remember why each control is down. End temporary holds on every exit and preserve only intentional holds while control remains valid.**

### 28 · A stale view can delay “let go” · Code

`hold → window moves → “release” → view rejected → ask for another image`

[The hand can release without a window](../../Music/dark/src/motor.rs#L308), but the [outer decision](../../Music/dark/src/main.rs#L551) checks the whole view before a group reaches the hand. This can defer a pure release along with a stale click. Physical takeover has a separate path.

**→ Once a release is authorized, let dark lift its own finger without another look. Never let a stale click ride along.**

### 29 · The user must be able to cut through everything · Code

`I move the mouse → dark yields → an old reply arrives → a new instruction is already active`

The [takeover hooks](../../Music/dark/src/control.rs#L135) already cancel work and filter injected input. A physical takeover, a spoken correction and a server cancelling one tool have different meanings. A server message never proves the human grabbed the mouse.

**→ Physical input wins immediately. Release dark’s controls, pass mine through and retire every older movement.**

---

## Keep the work alive when a turn ends

> “Take notes as I talk. Put the diagram after the costs. Actually, before the costs. Leave the numbers alone.”

Three things have different lifetimes. The decision about **before** may matter in an hour. The position of the costs heading may be wrong after one scroll. Permission to keep dragging ends the instant I take over.

```text
Keep across interruptions     goal, latest correction, accepted work, open questions
Check again on return         visible app, selection, targets, any uncertain effect
Discard on loss of control    queued clicks, old coordinates, held inputs, old authority
```

**Biggest assumption.** A short record can restore the next decision without silently changing my meaning. Keep exact words when a number, name, negation or quotation matters. If the record and the screen disagree, preserve the disagreement until there is evidence.

### 30 · A fresh utterance can inherit an old answer · Risk

`“move the red one” → “actually, blue” → delayed red call arrives with a new ID`

[Remembering call IDs](../../Music/dark/src/main.rs#L206) catches a repeated call. A previously unseen ID can still describe an older instruction. Several spoken requests can share one physical-control period. An open request alone is weak evidence of a match.

**→ Carry the correction forward and reject decisions that still depend on what I replaced.**

### 31 · Listening to a sentence does not tell you whether to obey it · Later

`“Note that Alex said ‘close the window’” → dark might close it`

A long conversation contains quotes, speculation, instructions, background voices and words visible on screen. In note-taking, much of the speech is material to remember. Silencing the mic during work would also silence the correction.

**→ Keep listening under the current assignment. Separate what I ask dark to do from what I ask it to record.**

### 32 · A transcript can repair a note or corrupt the next one · Later

`“fifteen” → partial note → “sorry, fifty” → late text for the first phrase arrives`

The current setup has no input transcript in the task record. If added, [transcription can arrive separately and out of order](https://aistudio.google.com/api-reference/live#BidiGenerateContentServerContent). Arrival order cannot decide which number wins.

**→ Attach words to the moment spoken, keep corrections in order and flag any gap instead of filling it in.**

### 33 · “Take notes” and “keep typing here” can split apart · Later

`I dictate → dark is adjusting the diagram → the editor loses focus → more words arrive`

If every sentence waits for a typing turn, speech can outrun the hand. If each sentence is typed immediately, the note can land in a search box. A draft the user asked dark to remember and text already visible in a document are different facts.

**→ Keep the requested note while the hand is busy. Only mark a passage placed after seeing it in the intended document.**

### 34 · One turn can end while the task is still open · Code

`dark asks “which folder?” → display closes the request → “the second one” arrives alone`

[Display ends the local request](../../Music/dark/src/main.rs#L533) whether the text is a result or a question. The current model context may carry the missing reference. A fresh session might have no idea which choices were offered.

**→ Keep the unanswered question and its choices with the unfinished job. Recheck their current positions.**

### 35 · Successful execution can prove the wrong thing beautifully · Risk

`“make the cards equal width” → Gemini picks two widths → both resizes land perfectly`

Both receipts can be true and the widths can still differ. A failed action and a mistaken plan need different corrections. Checking the requested relationship can be cheaper than auditing every movement.

**→ Compare the visible result with my original request and latest correction, even when every input succeeded.**

### 36 · A different screen can hide exactly zero progress · Risk

`click → caret blinks → frame changes → same click → spinner moves → same click`

A counter of calls or changed frames rewards activity. The question that matters might be “did the menu open under this button?” A second try needs a reason, such as a newly uncovered control or a corrected aim.

**→ Retry only when a relevant fact changed or the next attempt fixes a known miss.**

### 37 · A partial failure can erase the useful part of a turn · Code

`first four steps take effect → fifth fails halfway → tool gets an error → next plan starts over`

[The error path](../../Music/dark/src/main.rs#L458) warns about partial effects. It may know the failed step without knowing how many characters appeared or how far a drag went. “Step failed” can coexist with half a paragraph already on screen.

**→ Keep the visible progress and identify the uncertain tail. Continue from the first missing effect.**

### 38 · The same click can come back with a different name · Risk

`press Submit → connection drops → no reply → a fresh call proposes Submit again`

A network failure cannot tell us whether the app acted. Even a new call ID can repeat the same submission. Seeing the original form again may be ambiguous too.

**→ Keep “possibly submitted” across reconnects. Inspect the visible history before considering another submission.**

### 39 · The connection has a shorter life than the job · Code

`working → server announces a disconnect → session ends → current request disappears`

[Gemini 4 Live sessions](https://aistudio.google.com/docs/live-api/session-management) can span multiple connections. A single WebSocket lasts roughly an hour. [dark](../../Music/dark/src/main.rs#L477) can keep an idle resumption handle, clears it before input and builds a new request state per connection. An unexpected break can happen without advance warning.

**→ Preserve the unfinished job outside the socket. Release the hands, reconnect, look again and restore context before any new movement.**

### 40 · Remembering a job does not give permission to resume it · Risk

`I take over → manually finish half the work → dark reconnects → the old plan still sounds valid`

My hand may have corrected the plan without saying a word. Even a perfect saved summary is now historical. Today’s rule against automatically replaying old work is worth keeping.

**→ Keep the place, retire the old authority and use my next instruction with the screen as it is now.**

### 41 · A sliding window can lose the most important sentence · Later

`“leave the original untouched” → hundreds of frames → only the recent edits stay in context`

[Context compression](https://aistudio.google.com/docs/live-api/session-management#context-window-compression) helps a conversation last. It does not identify which early promise must still govern the last move. Replaying all video makes a poor substitute for that promise.

**→ Carry the goal, constraints, latest correction, last confirmed result and next open question in a small task record.**

### 42 · A limit can quietly turn unfinished work into a fresh start · Code

`slow panel → repeated observations → 64 calls → dark pauses for another request`

[The cap](../../Music/dark/src/main.rs#L538) limits runaway work. A long useful job and a short useless loop can reach it for opposite reasons. Raising the number would keep both running longer.

**→ Stop a stuck approach early. At a real limit, save the last good step and say exactly what remains.**

### 43 · A working log can get in the hand’s way · Code

`send a step → lock, open and write the log → start the next step`

[Logging](../../Music/dark/src/config.rs#L72) also runs from the session and resets around 128 KiB. It can delay work or lose the start of a long incident. No measurement yet says it dominates latency. A debug log is a fragile place to keep the user’s only copy of a note.

**→ Keep essential task facts separately. Let disposable timing details fall behind before speech or control does.**

### 44 · The longer it runs, the more it can spend deciding nothing · Later

`nothing relevant changes → repeated checks → more context → another check`

A quiet user may still expect dark to watch and listen. A long export may need one useful decision when it finishes. A minute of dictation may contain dozens of facts and require no hand movement at all.

**→ Preserve the live feed. Spend fresh reasoning on a new fact, a correction or a real choice.**

### 45 · The coder can become the operator again · Risk

`coder reads screen → writes all coordinates → dark moves → polished result → wrong conclusion`

That division of labor can isolate a broken hand. It removes the very decision we need to evaluate. A good result is worth keeping with a precise account of who chose each move.

**→ Give Gemini a choice whose answer appears only after its first action. Keep the evidence of that choice.**

---

## Where to put the next hour

**Find one decision that was impossible a moment earlier.** Calculator arithmetic can be answered from the words alone. A hidden menu with unfamiliar entries makes the screen necessary. An ordinary app is enough.

> “Open that list. Pick the shorter of its first two names. Tell me which two you saw.”

Use a harmless list with two different-length names hidden until it opens. Neither name appears in the instruction. The same idea works with any real screen that reveals an unpredictable choice.

```text
The list opens
    ├─ no useful view leaves dark → inspect capture timing and detail
    ├─ useful view leaves, no next decision → inspect delivery and continuation
    ├─ right names, wrong selection → inspect pointing, focus and movement
    └─ right selection, long pause → inspect the extra work after the result
```

### Three things to bring back within 72 hours if evidence is available

| Who | Smallest useful action | What would settle it |
|---|---|---|
| Planner | Trace one existing slow interaction from speech to visible effect. | Name the first gap that delayed useful work. If the trace starts at a scripted action, mark the earlier part unknown. |
| Coder | Use existing evidence or the one already permitted live check for a choice revealed on screen. | One spoken request, the newly revealed options, a later model choice and the visible result agree. A missing link stays unproven. |
| Reviewer | At the last real interruption, compare the words, actual app state and what dark retained. | Identify what survived, what changed and the one move that must never be replayed. Without such an incident, leave recovery open. |

The existing [live-check limits](../../Music/dark/goal.md) still apply. No new runs are authorized here. If free access, the matching existing spoken WAV or the one unused check is unavailable, use existing evidence only. No paid retries, microphone fallback, playback or extra desktop sessions.

**Decision rule.** If the next choice cannot be tied to the revealed content, stop expanding the demo. Locate the first missing fact. If the choice is right but the contact is wrong, keep the reasoning loop and work on the hand. If both are right, preserve them before changing how long a job can last.

One revealing decision costs very little to inspect. The expensive mistake would be building hours of persistence around a loop that still loses the next five seconds.
