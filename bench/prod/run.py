import argparse
import ctypes as c
import ctypes.wintypes as wt
import json
import math
import os
import shutil
import subprocess as sp
import threading
import time
import uuid
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
USER = c.WinDLL("user32")
USER.SetProcessDpiAwarenessContext(c.c_void_p(-4))
USER.GetForegroundWindow.restype = wt.HWND
CLOCK = time.monotonic
PIPE = r"\\.\pipe\dark.microphone.v1"


def compile_observer():
    fw = Path(os.environ["WINDIR"]) / "Microsoft.NET/Framework64/v4.0.30319"
    out = ROOT / "target/prod/Observe.exe"
    out.parent.mkdir(exist_ok=True, parents=True)
    refs = ["UIAutomationClient", "UIAutomationTypes", "WindowsBase"]
    sp.run([fw / "csc.exe", "/nologo", "/platform:x64", "/out:" + str(out),
            "/r:System.Web.Extensions.dll", *["/r:" + str(fw / "WPF" / (r + ".dll")) for r in refs],
            Path(__file__).with_name("Observe.cs")], check=True)
    return out


def wait_for(condition, seconds, failure):
    until = CLOCK() + seconds
    while CLOCK() < until:
        result = condition()
        if result:
            return result
        time.sleep(.05)
    raise RuntimeError(failure)


def save(path, data):
    path.write_text(json.dumps(data, indent=2), encoding="utf8")


def owner(h):
    p = wt.DWORD()
    USER.GetWindowThreadProcessId(wt.HWND(h), c.byref(p))
    return p.value


def bounds(h):
    r = wt.RECT()
    if not USER.GetWindowRect(wt.HWND(h), c.byref(r)):
        raise RuntimeError("Target lost")
    return [r.left, r.top, r.right, r.bottom]


def candidates(pids, title=None, excluded=()):
    found = []
    @c.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def inspect(h, _):
        if h not in excluded and owner(h) in pids:
            if title is None:
                found.append(h)
                return True
            if not USER.IsWindowVisible(wt.HWND(h)):
                return True
            text = c.create_unicode_buffer(1024)
            USER.GetWindowTextW(wt.HWND(h), text, len(text))
            if text.value and title in text.value:
                found.append(h)
        return True
    USER.EnumWindows(inspect, 0)
    return found


def app_pids(name):
    raw = sp.check_output(["tasklist.exe", "/fo", "csv", "/nh", "/fi", "IMAGENAME eq " + name],
                          timeout=5, creationflags=sp.CREATE_NO_WINDOW)
    return {int(s.split(b'","')[1]) for s in raw.splitlines() if s.lower().startswith(b'"' + name.lower().encode() + b'"')}


def start_app(args, folder, width, height):
    if args.app == "chrome":
        path = next(Path(os.environ[k]) / "Google/Chrome/Application/chrome.exe" for k in
                    ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA")
                    if (Path(os.environ[k]) / "Google/Chrome/Application/chrome.exe").exists())
        app = sp.Popen([path, "--user-data-dir=" + str(folder / "profile"), "--no-first-run",
                        "--no-default-browser-check", "--disable-sync", "--disable-background-mode",
                        "--mute-audio", "--window-size=%d,%d" % (width, height),
                        "--window-position=0,0", "--new-window", args.url])
        return app, lambda: candidates({app.pid}, "")
    system=Path(os.environ["WINDIR"])/"System32"
    executable=ROOT/"target/prod/ClassicNotepad.exe"
    shutil.copyfile(system/"notepad.exe",executable)
    for resource in system.glob("??-??/notepad.exe.mui"):
        local=executable.parent/resource.parent.name
        local.mkdir(exist_ok=True)
        shutil.copyfile(resource,local/(executable.name+".mui"))
    doc = folder / ("draft-" + uuid.uuid4().hex[:8] + ".txt")
    doc.touch()
    app = sp.Popen([executable, doc])
    return app, lambda: candidates({app.pid}, doc.stem)


def place(h, width, height):
    target = wt.HWND(h)
    USER.ShowWindow(target, 9)
    if not USER.SetWindowPos(target, 0, 0, 0, width, height, 0x0040):
        raise RuntimeError("Could not position target")
    if USER.GetForegroundWindow()!=h:
        local=c.windll.kernel32.GetCurrentThreadId()
        active=USER.GetWindowThreadProcessId(wt.HWND(USER.GetForegroundWindow()),None)
        linked=active and local!=active and USER.AttachThreadInput(local,active,True)
        try:
            USER.BringWindowToTop(target)
            USER.SetForegroundWindow(target)
        finally:
            if linked:
                USER.AttachThreadInput(local,active,False)
    wait_for(lambda: USER.GetForegroundWindow() == h, 4, "Target not foreground")
    x, y, right, bottom = bounds(h)
    if x < 0 or y < 0 or right > width or bottom > height:
        raise RuntimeError("Outside left trial area")


def strips(folder):
    files = sorted((folder / "frames").glob("*.png"))
    if not files:
        return
    selected = [files[round(i * (len(files)-1)/max(1,min(len(files),12)-1))] for i in range(min(len(files),12))]
    board = Image.new("RGB", (4*420, 382*math.ceil(len(selected)/4)), "white")
    draw = ImageDraw.Draw(board)
    for i, path in enumerate(selected):
        x, y = (i%4)*420, (i//4)*382
        with Image.open(path) as f:
            f.thumbnail((416,354))
            board.paste(f, (x,y))
        draw.text((x+4,y+355), "%d ms" % (int(path.stem)-int(files[0].stem)), fill="black")
    board.save(folder / "strip.png")


def held():
    return [k for k in [1,2,4,16,17,18,27,91,92] if USER.GetAsyncKeyState(k) & 0x8000]


def interrupt(h, pid):
    class Keyboard(c.Structure):
        _fields_ = [("vk",wt.WORD),("scan",wt.WORD),("flags",wt.DWORD),("time",wt.DWORD),("extra",c.c_size_t)]
    class Input(c.Structure):
        _fields_ = [("type",wt.DWORD),("key",Keyboard),("pad",c.c_byte * 8)]
    for _ in range(2):
        if USER.GetForegroundWindow() != h or owner(h) != pid or held():
            raise RuntimeError("Unsafe to interrupt")
        def press(flags):
            event = Input(1, Keyboard(27,0,flags,0,0))
            if USER.SendInput(1,c.byref(event),c.sizeof(event)) != 1:
                raise RuntimeError("Escape injection failed")
        press(0)
        try:
            time.sleep(.06)
        finally:
            press(2)
        time.sleep(.06)


def pump(audio, errors):
    try:
        def connect():
            try:
                return open(PIPE, "wb", buffering=0)
            except FileNotFoundError:
                return None
        with wait_for(connect, 28, "No microphone pipe") as pipe:
            pipe.write(audio.read_bytes())
    except Exception as e:
        errors.append(str(e))


def cursor(stop, path, result, h):
    start = CLOCK()
    n, max_delta, losses = 0,0,0
    first = None
    with path.open("w") as out:
        out.write("ms,x,y,foreground,held\n")
        while not stop.is_set():
            p = wt.POINT()
            if not USER.GetCursorPos(c.byref(p)):
                result["cursorError"] = True
                break
            first = first or (p.x,p.y)
            max_delta = max(max_delta, math.dist(first,(p.x,p.y)))
            active = int(USER.GetForegroundWindow() == h)
            losses += 1-active
            n += 1
            out.write("%d,%d,%d,%d,%s\n" % (round((CLOCK()-start)*1000),p.x,p.y,active," ".join(map(str,held()))))
            stop.wait(.003)
    result.update(samples=n, maxDelta=max_delta, lostForegroundSamples=losses)


def observe(args, folder, helper, h, pid, limit, result):
    cmd = [helper, str(h), str(pid), str(limit)]
    capture = sp.Popen(cmd+["capture"],cwd=folder,creationflags=sp.CREATE_NO_WINDOW)
    dark = None
    stop = threading.Event()
    poller = threading.Thread(target=cursor,args=(stop,folder/"cursor.csv",result,h))
    try:
        wait_for(lambda:(folder/"ready").exists(),8,"No capture")
        original = bounds(h)
        if USER.GetForegroundWindow()!=h or owner(h)!=pid or held():
            raise RuntimeError("Unsafe trial onset")
        env={k:v for k,v in os.environ.items() if not k.upper().startswith("DARK_")}
        mode = ["--text",args.text] if args.text else ["--pipe"]
        live=folder/"live"
        poller.start()
        start=CLOCK()
        result["startMs"]=time.time_ns()//1000000
        errors=[]
        dark=sp.Popen([ROOT/"dark.exe",*mode,"--trace",live],cwd=ROOT,env=env,creationflags=sp.CREATE_NO_WINDOW)
        if args.audio:
            threading.Thread(target=pump,args=(args.audio,errors),daemon=True).start()
        while dark.poll() is None:
            if CLOCK()-start>args.timeout or capture.poll() is not None or owner(h)!=pid or bounds(h)!=original:
                raise RuntimeError("Trial timeout, capture failure or target changed")
            if errors:
                raise RuntimeError(errors[0])
            if USER.GetForegroundWindow()!=h:
                raise RuntimeError("Lost foreground")
            if args.interrupt and "interruptMs" not in result and (live/"events.jsonl").is_file():
                if '"event":"step"' in (live/"events.jsonl").read_text(encoding="utf8"):
                    result["interruptMs"]=time.time_ns()//1000000
                    interrupt(h,pid)
            time.sleep(.025)
        result.update(exit=dark.returncode,elapsedMs=round((CLOCK()-start)*1000),heldAfter=held(),audioErrors=errors)
    finally:
        if dark and dark.poll() is None:
            if USER.GetForegroundWindow()==h and not held():
                try:
                    interrupt(h,pid)
                    dark.wait(timeout=3)
                except Exception:
                    pass
            if dark.poll() is None:
                dark.kill()
                dark.wait(timeout=3)
        stop.set()
        if poller.ident:
            poller.join(2)
        (folder/"stop").touch()
        try:
            result["captureExit"]=capture.wait(timeout=5)
        except sp.TimeoutExpired:
            capture.kill()
            result["captureExit"]=-1
        try:
            result["uiaExit"]=sp.run(cmd+["read"],cwd=folder,timeout=12,creationflags=sp.CREATE_NO_WINDOW).returncode
        except sp.TimeoutExpired:
            result["uiaExit"]=-1
        strips(folder)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("app",choices=["chrome","notepad"])
    parser.add_argument("--url")
    parser.add_argument("--wait",type=float,default=4)
    parser.add_argument("--timeout",type=int,default=180)
    parser.add_argument("--interrupt",action="store_true")
    inputs=parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--text")
    inputs.add_argument("--audio",type=Path)
    args=parser.parse_args()
    if args.app=="chrome" and not (args.url or "").startswith("https://"):
        parser.error("Chrome requires --url https://...")
    if args.audio and not args.audio.is_file():
        parser.error("Missing PCM")
    if app_pids("dark.exe"):
        parser.error("Dark already running")
    helper=compile_observer()
    folder=ROOT/"results/prod"/(args.app+"-"+str(uuid.uuid4()))
    folder.mkdir(parents=True)
    print(folder,flush=True)
    width=min(960,USER.GetSystemMetrics(0)//2)
    height=min(940,USER.GetSystemMetrics(1)-80)
    result=dict(app=args.app,goal=args.text,url=args.url,interruption=args.interrupt)
    app,find=start_app(args,folder,width,height)
    h=None
    try:
        h=wait_for(find,15,"No independent window")[0]
        pid=owner(h)
        result.update(hwnd=h,pid=pid)
        place(h,width,height)
        time.sleep(args.wait)
        place(h,width,height)
        result.update(bounds=bounds(h))
        observe(args,folder,helper,h,pid,width,result)
    except Exception as e:
        result["observerError"]=str(e)
        raise
    finally:
        if h and owner(h)==result.get("pid"):
            USER.PostMessageW(wt.HWND(h),16,0,0)
        if args.app=="chrome":
            try:
                app.wait(timeout=4)
            except sp.TimeoutExpired:
                app.terminate()
        save(folder/"observer.json",result)
        print(json.dumps(result),flush=True)
    if any(result.get(k) for k in ("heldAfter","captureExit","uiaExit","audioErrors","cursorError")) or not result.get("samples"):
        raise SystemExit("Observer incomplete")
    if args.interrupt:
        if "interruptMs" not in result:
            raise SystemExit("Interrupt missed")
    elif result["exit"]!=0:
        raise SystemExit("Dark failed")


if __name__=="__main__":
    main()
