"""Exercise the real user timer on a disposable CI runner, with no downloads."""
import ctypes
import datetime
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time

if os.environ.get("GITHUB_ACTIONS") != "true":
    raise SystemExit("This test is for disposable GitHub Actions runners only")

windows = sys.platform == "win32"
exe = Path(sys.argv[1]).resolve(strict=True)


def check_window(env):
    with subprocess.Popen([exe], env=env) as app:
        try:
            user = ctypes.windll.user32
            user.FindWindowW.restype = ctypes.c_void_p
            user.SendMessageW.restype = ctypes.c_void_p
            for _ in range(150):
                assert app.poll() is None, "Picker exited on startup"
                hwnd = ctypes.c_void_p(user.FindWindowW(None, "Wallpapers"))
                pid = ctypes.c_uint()
                if hwnd and user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid)) and pid.value == app.pid:
                    if any(user.SendMessageW(hwnd, 0x7F, size, 0) for size in [0, 1, 2]):
                        print("Running Windows picker returned a window icon", flush=True)
                        # A diagnostic observation on the hosted runner, never a performance gate.
                        time.sleep(15)
                        subprocess.run(["powershell.exe", "-NoProfile", "-Command",
                                        f"Get-Process -Id {app.pid} | Select-Object WorkingSet64,PeakWorkingSet64,PrivateMemorySize64 | ConvertTo-Json"],
                                       check=True, timeout=30)
                        return
                time.sleep(0.1)
            raise AssertionError("No picker window with icon")
        finally:
            app.terminate()
            app.wait(timeout=10)


with tempfile.TemporaryDirectory() as profile:
    home = Path(profile)
    data = home / "test data"
    state = data / "BingWallpapers"
    env = dict(os.environ, HOME=profile, LOCALAPPDATA=str(data), XDG_DATA_HOME=str(data),
               XDG_CONFIG_HOME=str(home / "config"), GSETTINGS_BACKEND="memory")
    ticket = state / "next-wake.json"

    def run(*args):
        result = subprocess.run([exe, *args], env=env, timeout=30, capture_output=True)
        if result.returncode and (state / "last-error.txt").exists():
            print((state / "last-error.txt").read_text(encoding="utf-8"), flush=True)
        result.check_returncode()
        assert not (state / "task.pid").exists()

    def registered(token):
        if windows:
            digest = hashlib.sha256(str(state).encode()).digest()
            task = f"Wallpapers-{int.from_bytes(digest[:8], 'little'):x}"
            return subprocess.run(["schtasks", "/Query", "/TN", task],
                                  capture_output=True).returncode == 0
        return subprocess.run(["systemctl", "--user", "is-active", "--quiet",
                               f"wallpapers-{token}.timer"]).returncode == 0

    if windows:
        import winreg
        # The disable command deletes the app's Run value. Expect a clean account.
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run") as key:
                winreg.QueryValueEx(key, "BingWallpapersDaily")
        except FileNotFoundError:
            pass  # A clean runner can lack the entire Run key.
        else:
            raise AssertionError("Existing login entry")
        print("All sources", flush=True)
        check_window(env)
        solo = home / "single-source"
        (solo / "BingWallpapers").mkdir(parents=True)
        (solo / "BingWallpapers/preferences.json").write_text(json.dumps(
            dict(Feeds={"loc": True}, Resolution="highest", Folder=str(home / "pictures"))))
        print("Single source", flush=True)
        check_window(dict(env, LOCALAPPDATA=str(solo)))
    run("--background")
    assert not ticket.exists()
    state.mkdir(parents=True, exist_ok=True)
    plan = state / "daily.json"
    day = datetime.date.today().isoformat()
    plan.write_text(json.dumps(dict(Enabled=True, Folder=profile, Since=day)))
    (state / "service-v2.json").write_text(json.dumps(dict(
        checked=int(time.time()), sync_day=day, revision=plan.stat().st_mtime_ns)))
    try:
        run("--background")
        first = json.loads(ticket.read_text())["token"]
        assert registered(first)
        print("Sign-in command registered an OS alarm", flush=True)
        run("--toggle-pause")
        assert not ticket.exists() and not registered(first)
        run("--toggle-pause")
        second = json.loads(ticket.read_text())["token"]
        assert first != second and registered(second)
        run("--wake", str(first))
        assert json.loads(ticket.read_text())["token"] == second
        print("Pause, resume and rejection of stale wake passed", flush=True)
        if not windows:
            # systemd-run forwards our private XDG profile to the real callback.
            for _ in range(80):
                time.sleep(0.25)
                if json.loads(ticket.read_text())["token"] != second:
                    break
            successor = json.loads(ticket.read_text())["token"]
            assert successor != second and registered(successor)
            print("Real systemd callback fired and rearmed", flush=True)
            second = successor
        # A bound, non-listening local port refuses CONNECT immediately.
        # Discard inherited proxy configuration in this child environment.
        for key in list(env):
            if key.lower() in {"https_proxy","http_proxy","all_proxy","no_proxy"}:
                del env[key]
        with socket.socket() as refused:
            refused.bind(("127.0.0.1",0))
            env["HTTPS_PROXY"] = f"http://127.0.0.1:{refused.getsockname()[1]}"
            plan.write_text(json.dumps(dict(Enabled=True, Folder=profile, Since=day,
                                            Quality="highest", Feeds={"loc": True})))
            (state / "service-v2.json").unlink(missing_ok=True)
            run("--job")
            report = json.loads((state / "service-v2.json").read_text())
            assert report["retry_sync"] and not list(home.glob("*.jpg")), report
            successor = json.loads(ticket.read_text())
            second = successor["token"]
            assert registered(second) and successor["at"] <= report["checked"] + 3600
            print("Offline download armed a retry and exited", flush=True)
    finally:
        run("--disable")
    assert not ticket.exists() and not plan.exists() and not registered(second)
    print("Disable removed the OS alarm", flush=True)
