# dark · six mistakes to remember

**22 December 2026 · release built at 8:28 PM IST**  
The owner reports that Camera and Excalidraw work, slowly. Keep that progress. The saved drawing also shows what the hands could do with someone else supplying the moves. Its timings tell us about those moves alone.

## Keep the change that gave Gemini its next decision

An earlier instruction said to call input once. Rust also used up the spoken request on that call. Even a perfect first move could leave dark stranded in a newly opened menu.

```text
You ask once
    ↓
Gemini chooses a short action
    ↓
dark acts and sends a newer desktop frame
    ↓
Gemini gets the result
    ├─ input     → do the next part
    ├─ observe   → have another look
    └─ display   → answer, ask or finish
```

[The instructions](../../Music/dark/src/main.rs#L36) and [the runtime](../../Music/dark/src/main.rs#L383) now allow that second decision. A successful socket write still leaves one question open. **What did Gemini actually use to make it?**

Below, “today” describes code in this build. “Better” describes the behavior we want. Each example is a way to tell the difference.

## A · “Let go” should end on the button coming up

**Today**

```text
“Let go” → button up → wait for the next video slot
         → upload frame → wake Gemini → display("") → close request
```

The physical release can happen early. The extra work comes afterwards. The same path handles “tell me which folder opened”, where the answer really does depend on another look. The pill can say Checking throughout the remaining rounds, even while the mic still receives audio. Working and Holding can override the label.

**Better**

```text
What did I ask for?
    ├─ “Release the button” → hand reports up → ready for my next words
    └─ “Did the file move?” → look at the destination → answer from evidence
                         Video and speech keep flowing on both paths.
```

A gesture can finish locally when delivery and the requested physical state are known. Leave uncertain effects open. If release fails, say so. Keep the next frame going either way. Deleting the word Checking would save no time.

**Tell the difference.** I can say “now move left” as the button comes up. A late empty reply from the first request cannot swallow the second.

[Request instructions and scheduling](../../Music/dark/src/main.rs#L36) · [Status](../../Music/dark/src/main.rs#L331) · [Overlay](../../Music/dark/src/overlay.rs#L445) · [Completion](../../Music/dark/src/main.rs#L529)

## B · A picture can make dark miss the word “stop”

**Today**

```text
Writer chooses   tool replies → speech → video
A frame starts   [──────────── image still uploading ────────────]
I speak                    “stop” → audio waits → old sound may drop
```

Priority helps when the writer chooses its **next** message. It cannot recall bytes already sent. A write can wait up to eight seconds. Live audio older than 640 ms can be discarded, and a full queue can lose sound sooner. An earlier log recorded a video timeout and later sample loss on a different connection. It does not establish a single cause or a failure in this build.

**Better**

```text
I start correcting dark → pause the old movement here on the laptop
                         → give my words room on the connection
Screen changes          → keep the latest useful view locally
                         → send a picture sized for the link we have now
```

Decide how much picture the link can afford **before** starting a large send. Keep enough video to see what matters. If speech breaks, mark the gap and retire the interrupted instruction. Never join the two halves into a confident command.

**Tell the difference.** A slow upload can delay understanding “the other one”. It must never keep the old drag moving past a local stop or physical takeover.

[Writer](../../Music/dark/src/main.rs#L116) · [Audio loss](../../Music/dark/src/main.rs#L411) · [Write deadline](../../Music/dark/src/transport.rs#L164)

## C · The smallest thing on screen can be the entire task

**Today**

```text
All displays → one scaled picture → JPEG → Gemini
                  1280 px at quality 80
        slow link → 960 px at quality 65
```

Those are caps on the longest side of the whole desktop. On a 3840-pixel-wide desktop a 12-pixel mark can become four pixels, then three. “Look again” can return the same three pixels. A second look helps with loading. It cannot restore missing detail.

**Better**

```text
Desktop pixels ┬─ whole view → which window and which row?
               └─ sharp local detail → which icon in that row?
                              ↓
                 one known point on the real desktop
```

Keep the original detail available near the current target. When needed, spend part of the next allowed video frame on that detail and preserve enough surroundings to place it. A close-up needs a clear origin and scale. Enlarging the earlier JPEG just enlarges the blur.

**Tell the difference.** Two neighboring toolbar buttons differ by a tiny mark. Another look makes the mark legible and either view lands on the same physical button.

[Capture and encoding](../../Music/dark/src/overlay.rs#L583) · [Size changes](../../Music/dark/src/main.rs#L178) · [Live video limit](https://aistudio.google.com/docs/live-api/capabilities#send-video)

## D · The same window can contain a completely different target

**Today**

```text
Gemini sees row 4 → the list sorts → same window, size and position
                                      ↓
                         old coordinates still pass
```

The foreground check is valuable. dark also checks for a focus change while typing. Neither answers “is that still the row I meant?” A named control can get an accessibility check, but a point on a canvas usually has no name.

**Better**

```text
Decide on a row → keep the row and its surroundings in view
                              ↓ just before contact
           ┌─ same target, moved a little → adjust the aim
           ├─ unrelated animation        → carry on
           └─ covered or two matches     → show Gemini the ambiguity
```

Tie the intended point to the view that motivated it. Track only what the next move depends on. If the row moved, preserve the offset inside it. A moving clock elsewhere should cost nothing. If evidence runs out, stop the stale part of the move.

**Tell the difference.** Sort two rows with identical trash icons. dark follows the named row or pauses before contact. A blinking caret in another pane changes nothing.

[View check](../../Music/dark/src/main.rs#L75) · [Action group](../../Music/dark/src/motor.rs#L255) · [Point and focus checks](../../Music/dark/src/motor.rs#L333)

## E · A separate drawing of a cursor still shares the mouse

**Today**

```text
dark moves the Windows pointer ──→ app receives input there
                   └────────────→ SVG follows that same position
```

The overlay really uses the supplied SVG. The logged route used Windows input events. The optional virtual device changes where input originates. This code still reads one cursor position to aim, draw and check arrival. It does not give two people independent mouse contact or separate keyboard focus.

**Better**

```text
dark chooses an aim point → SVG shows exactly that point
    ├─ app supports a genuinely separate action → keep my pointer still
    └─ app needs the shared mouse → use only the agreed shared control
My physical input → yield immediately → release only dark’s holds
```

Keep aim, actual contact and my physical pointer distinct. An independent aim can be useful before contact. Claim independent interaction only for a route that preserves my pointer throughout the real gesture. If independence is required and unavailable, leave the gesture unperformed and say why. Returning my mouse afterwards still counts as moving it.

**Tell the difference.** Watch the whole drag. Did the object move? Did my Windows pointer stay still the entire time? A yes to the first alone demonstrates shared control at best.

[SVG](../../Music/dark/src/canvas.rs#L70) · [Cursor position](../../Music/dark/src/desktop.rs#L39) · [Overlay](../../Music/dark/src/overlay.rs#L380) · [Input route](../../Music/dark/src/native.rs#L127) · [Windows input events](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) · [Device identity](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input)

## F · A demo needs an ending. A working build needs a way back.

**Today**

```text
Someone writes the moves → dark draws → real exported diagram
                                ↓
             helper app + WebView2 files + npm tree remain
Next edit → no Git checkpoint here to recover the working version
```

The shipped command-line runner is gone. At review, [the drawing workspace](../../Music/dark/target/drawing/) still held Board.exe, the SDK, dependencies and actions. Board.exe was running from there. The project directory was outside a Git work tree. These are upkeep risks. There is no evidence those files caused the live latency.

**Better**

```text
Before editing → preserve the working source and identify its binary
After a check  → keep the outcome, who chose the moves and what failed
               → release the helper and retire disposable setup
Next edit      → compare against a known, recoverable version
```

Keep the [drawing](../../Music/dark/results/dark-architecture.png) and [run record](../../Music/dark/results/runs.jsonl) with their origin. Leave secrets and private captures out of version history. Protect anyone’s open work before closing helpers. A diagram proves motor control when the moves were supplied. Evidence for visual reasoning needs a choice that depended on something revealed during the task.

**Tell the difference.** A fresh engineer can recover the working source, identify who chose each move and run the product without the demo host.

[Startup](../../Music/dark/src/main.rs#L665) · [Release instructions](../../Music/dark/README.md) · [What to investigate next](bottleneck.md)
