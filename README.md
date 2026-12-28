# dark

Build with **.\build.ps1** on Windows x64 using stable Rust, the x86_64-pc-windows-msvc target and MSVC Build Tools. Run **.\build.ps1 check --locked** and **.\build.ps1 test --locked** for local checks.

Keep **.env** beside **dark.exe** with Gemini 4 Live credentials under GEMINI_API_* or GEMINI_LIVE_*. Dark reads unique configured keys. It rotates on predicted capacity pressure or a quota response. Keys in one project can share a provider limit. Dark cannot determine billing. Only configure credentials you intend it to use.

## Desktop use

Double-click dark.exe, wait for Listening, activate the target and speak. Speech onset retires previous work and binds the foreground window. Leave it open, visible and stationary. To stop, click Stop or press Esc twice within 400 ms. Check interrupted work before trying again.

For a single text request use `dark.exe --text "your request"` from a launcher that leaves your target in front. Starting it directly in an active terminal targets that terminal. For one spoken request use `dark.exe --pipe` and write mono signed little-endian 16 kHz 16-bit audio to the local named pipe `\\.\pipe\dark.microphone.v1`, then close the writer. No test environment variables are needed.

Dark sends speech, target accessibility data and change-gated window video to Gemini. Avoid sensitive windows. It tries UI Automation and background window messages first. A learned failure on two unchanged background dispatches can enable real Windows input for that executable, window class and action. This can temporarily change focus or move the system cursor. The fallback attempts to restore both and stops if it detects interference. Windows can refuse focus or input. An independent session checks the final observed state. It cannot prove hidden side effects.

## Diagnostics

`--trace <new-directory>` saves local events and operator packets, including text, tool calls, usage and window imagery. Voice audio is excluded. Treat the directory as private. Operational logs go to `%LOCALAPPDATA%\dark\dark.log`.

The observer under `bench/prod` uses a disposable Chrome profile without browser debugging, or a separate copy of the Windows classic Notepad binary to avoid reusing existing tabs. It needs Windows PowerShell tooling, .NET Framework, Python and Pillow. It places the chosen application on the left and requires an idle test desktop. Results go to `results/prod`. Inspect the frame strip, raw frames, UIA output and any saved file alongside `python -B bench/prod/audit.py <result-directory>`. Trace checks alone do not score task success.
