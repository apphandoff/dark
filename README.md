# dark 1.0

Run **dark.exe** on an interactive Windows x64 desktop. Keep **.env** beside it with your GEMINI_API_KEY, and leave DARK_MIC, DARK_TEXT and DARK_TRACE unset. Use a project with verified free access. Dark cannot check billing. Close sensitive windows first. All displays and live microphone audio go to Gemini 4 Live.

Wait for **Listening** below the blue character. Dark starts the microphone after sending a desktop image. A successful upload gives no confirmation that the model interpreted the frame. Audio streams at 16 kHz mono. Windows Graphics Capture supplies local motion samples. A continuous Live video stream sends up to one JPEG per second during replies, input and silence. A separate decision image accompanies each tool result that needs another choice. Only background video adapts to upload speed. Decision images retain their original size up to a 1280-pixel long edge. A requested close-up uses clean native pixels with an explicit desktop rectangle. Captions and controls are excluded. Dark discards model audio.

Give one spoken request at a time. A request can be one gesture or a goal with several steps. For example, say “hover over that icon”, “hold the left button”, “move down a little”, then “release”. Or ask for a calculation and let dark choose the intermediate steps. Watch the actual app. The model can misread the screen.

Gemini can group related inputs, request detail, or ask for another view. Dark returns a new image with each decision that needs one. It keeps streaming during actions. Each decision image carries a single view ID. Dark associates it with the current request and screen revision. A periodic video frame does not authorize a new action. Progress reports cannot authorize repeating an uncertain effect. A simple gesture can finish locally. A release alone bypasses a stale view. The foreground and geometry must still match before new contact. Dark follows distinct features across capture frames. A lost target in a moving click group is skipped. Literal strokes keep the chosen coordinates. A drag can follow a single visible guide between the model’s endpoints. Weak guides fall back to its supplied path. The hand compares grip pixels during movement with the post-action view. Feature motion and pointer motion are separate measurements. Neither proves success.

Dark shows a finished answer once. It discards the audio and keeps partial transcriptions off the overlay. A model reply is a claim about the screen. Check the app itself. The **Feedback** pill briefly indicates a voluntary diagnostic report. Its text goes to the bounded log under **model-feedback**.

After six seconds with no decision, dark can send one newer image if the screen changed after input, the foreground still matches and there are no holds. This retires the old view without repeating the input. Active output has a bounded extension. Interrupt with a correction or take over at any time.

- Move, click, scroll or press a physical key to take over. Dark cancels pending input and releases its holds.
- Click the square in the pill or press Esc twice within 400 ms to exit.
- After a disconnect, check the app and give a fresh instruction. Dark releases its holds and reconnects with backoff. It keeps available input transcripts or the original text instruction, model observations, open questions and possible contact in memory. Local target pixels help block repeats. Changed pixels alone cannot confirm the intended outcome. If the speech stream breaks, it discards the incomplete turn and waits for quiet on the new connection. Words the model never reported may need repeating. It tries to resume from an idle checkpoint. Starting physical input discards the checkpoint until a new idle one arrives. Dark never replays queued inputs. Authentication errors can advance to the next configured key. Quota or setup errors stop retries.
- Check **%LOCALAPPDATA%\dark\dark.log** for handshake and setup timing, close codes, capture and upload timing, speech boundaries, tool calls, input routes, cursor positions, step durations and post-action frame numbers. The log omits audio, screenshots and typed text. Timestamps are Unix milliseconds. The log resets after about 128 KiB.

## Windows input

Untimed moves with a free pointer go directly to the selected point. Held moves, timed moves and strokes follow a path. When a tracked target disappears, dark skips independent lost clicks and stops dependent actions for a new view.

In the step log, `rx_pointer_us` and `rx_down_us` count microseconds from receipt of a complete tool message to the first successful native pointer submission and first press in that step. A missing edge has no timing. Later steps include earlier work in the same batch. These numbers exclude Gemini computation, transit to dark, application handling and display refresh.

Dark uses tagged SendInput events without a driver. An existing compatible VMulti device enables absolute mouse HID reports on a single display and keyboard reports if supported. Multi-display mouse input, horizontal scrolling and Unicode injection use Windows events. Dark installs no driver. Windows can block input into elevated apps or secure desktops.

The supplied SVG follows the physical input point. Mouse contact and keyboard focus are shared with you on both routes. Windows may also show the foreground app’s native cursor. Dark leaves system cursor settings alone.

## Build

Run **.\build.ps1** with stable Rust for x86_64-pc-windows-msvc and MSVC Build Tools. Cargo builds **src/main.rs** and the script copies the release executable here.

## Single pipe session

Set **DARK_MIC=pipe** only for the child process. One local writer supplies headerless mono 16 kHz signed PCM16 little-endian at speech pace to **\\.\pipe\dark.microphone.v1**. Close the writer to flush the final partial frame and signal audioStreamEnd. No microphone fallback, speaker playback, second writer or reconnect. Startup, input and cleanup share a 30-second limit.

## Single text session

The isolated trial launcher in **bench/run.ps1** uses a disposable window and sends one lowercase instruction with its initial image. It sets DARK_TEXT, DARK_TRACE, DARK_TRACE_PID and DARK_TRACE_HWND together. Windows Graphics Capture targets that one window with no desktop fallback. A scoped SVG pointer sends mouse messages to the target child without moving the physical pointer. Application support varies. Keyboard input still requires foreground focus. Five quick physical clicks take over in this test setup. Double Esc and Stop also work.

The trial stores instruction text, window images, raw calls, timings and model reports locally in the selected results directory. **live/feedback.png**, when present, is the first settled feedback panel and stop button from the production drawing buffers. The trial discards audio and distinguishes model narration, engineer feedback and final display. It checks reported prompt counts before continuation and stops before the next estimate crosses 65,000. This local estimate cannot check billing or account-wide rate limits. No microphone, playback or reconnect is used.
