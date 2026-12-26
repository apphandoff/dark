# dark v1.0

dark is a computer use agent for Windows. **I do the thinking. I tell dark what to do, step by step, and it uses my computer for me.** It should feel like replacing my mouse and keyboard with my voice.

## build only this

1. **See and hear.** Stream the current screen and mic to Gemini 4 Live over one WebSocket. Keep video flowing while dark acts and while I’m quiet. Include the cursor. After each instruction, show the model the resulting screen and listen for my next step.
2. **Point and act.** Draw `assets/cursor.svg` on a transparent, click-through overlay. Keep its tip on the actual input point. Use Windows input and accessibility APIs for focus, targeting and synthetic mouse and keyboard input. Send synthetic HID reports through a [virtual HID source](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-). The existing [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) path injects OS events only.
3. **Give me the full controls.** Move, hover, left/right/middle click, double-click, press, hold, release, drag, resize, select, draw, scroll both ways, type, use shortcuts and switch apps. I can say “hold here”, “move left” and “let go” as separate instructions.
4. **Yield instantly.** Listen to [hardware input](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input) throughout the session. On the first physical mouse movement, click, wheel or keypress, cancel pending actions, release only what dark holds and let my input through. No movement threshold. Exclude dark’s virtual device and ignore injected events (`LLMHF_INJECTED`, `LLKHF_INJECTED`) for takeover. Keep double Esc.
5. **Stay silent.** Discard audio replies. Show short replies as dark on the overlay. No TTS, playback or confirmation popups.

Apply $brutal-engineering. Reuse the existing Rust code where useful. No overengineering, code comments, app recipes, clipboard tricks, file edits or shell shortcuts to perform tasks. Leave `.env`, `DeskDive/`, `phase0/` and the cursor asset untouched. Defer speed, autonomy and everything in `..\full-goal.md`.

## one quick live check

Wire `DARK_MIC=pipe` to the existing named pipe. Build release. If free access or the offline speech WAV is missing, report the blocker and stop before launch.

One launch, one free Gemini 4 Live session, one spoken instruction in a disposable, non-sensitive foreground app. Feed the WAV silently as raw 16 kHz mono signed 16-bit little-endian PCM. Never open the mic or speakers. On EOF, signal end of speech. Stop on result, error or 30 seconds from launch, including pipe connection time. Release held input and close the session on every exit. No retries, paid calls or other testing.

Show “please stop working for a sec, dark is working” before taking the screen and “u can continue binge watching” when releasing it, even on failure. Report the actual result and stop.
