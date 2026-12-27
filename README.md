# dark

Build with **.\build.ps1** on Windows x64 using stable Rust, the x86_64-pc-windows-msvc target and MSVC Build Tools. Run **.\build.ps1 check --locked** and **.\build.ps1 test --locked** for local checks.

Keep **.env** beside **dark.exe** with a GEMINI_API_KEY for a project with Gemini 4 Live access. Dark uses the first configured key and cannot check billing. Leave DARK_MIC, DARK_TEXT, DARK_TRACE and DARK_CDP_WS unset for normal use.

## Voice

Launch dark, wait for **Listening**, activate the window you want it to work in and speak one request. The foreground window at detected speech onset is the target for that job. Leave it open, visible and at the same size and position. Use a different window for your own work. Click Stop or press Esc twice within 400 ms to exit. A new speech onset cancels pending work. Check the application before retrying interrupted actions.

The microphone streams to Gemini on a separate connection. Dark sends the task and the selected window’s accessibility data to the operator. A live video feed sends the selected window on first observation and on visual changes. A blinking caret alone does not trigger a frame. Avoid sensitive content. Model speech is discarded. An independent model session checks the final observation before dark reports completion. That check can make mistakes.

Normal Windows targets use UI Automation patterns and background window messages. For a dedicated Chromium host, set DARK_CDP_WS to its loopback page WebSocket and DARK_TARGET_PID and DARK_TARGET_HWND to the matching host process and window in decimal. This pins the voice session to that window. Supply only a trusted, matching page and window, as dark cannot authenticate their association. Some controls reject background input. Dark stops on unresolved failures and has no system mouse or keyboard injection fallback. A target application can still change focus itself.

## Isolated trials

Run **.\bench\v2\run.ps1 -Prepare** to prepare the pinned TodoMVC files and WebView2 observer. The harness expects the WebView2 assemblies and x64 loader under target\drawing, PowerShell 7, Node, MSVC dumpbin, Python with NumPy and OpenCV, Python 3.11 for the isolated RapidOCR environment, and Microsoft x64 cdb.exe at DARK_CDB or target/v2/debugger/amd64/cdb.exe. The debugger watches cursor-mutating calls in the child process.

Use **-ProfileUIA** to measure accessibility reads, **-Stage todo** for the structured task and **-Stage canvas** for Excalidraw. Leave the pointer and keyboard idle during measurements. The harness uses a disposable left-side WebView2 window, the unchanged foreground window, and a loopback CDP endpoint for that one page. It provides a single text goal to the same operator loop without opening the microphone. It never attaches to an existing Chrome profile.

Local results under **results\v2** can contain task text, captured window images, browser profiles, input events and raw model usage counters. Keep them private. Runtime diagnostic messages go to **%LOCALAPPDATA%\dark\dark.log**.
