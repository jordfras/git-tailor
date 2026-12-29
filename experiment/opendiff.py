"""Does `opendiff` return while FileMerge is still open (T288)?

Starts it with stdout as a terminal, as gt does, through a pipe, as git does
(`opendiff ... | cat`), and to /dev/null. Each time it notes when opendiff exits,
and when the pipe closes, while FileMerge is open and after it is closed.
"""

import os
import pathlib
import platform
import pty
import subprocess
import sys
import tempfile
import threading
import time

OPEN_SECONDS = 20
CLOSE_SECONDS = 15
APP = "FileMerge"
HERE = pathlib.Path(__file__).parent


def app_is_open():
    return subprocess.run(["pgrep", "-x", APP], stdout=subprocess.DEVNULL).returncode == 0


def close_app():
    subprocess.run(["pkill", "-x", APP])
    wait_until(lambda: not app_is_open(), 10)


def wait_until(condition, seconds):
    deadline = time.monotonic() + seconds
    while not condition() and time.monotonic() < deadline:
        time.sleep(0.1)
    return condition()


def screenshot(name):
    try:
        subprocess.run(["screencapture", "-x", str(HERE / f"{name}.png")], timeout=10)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"  no screenshot: {error}")


def drain(fd, log, on_end):
    """Collect what comes out of `fd` until every writer has closed it."""
    try:
        while data := os.read(fd, 4096):
            log.append(data)
    except OSError:
        pass
    on_end()


def try_stdout(kind):
    print(f"\n== stdout: {kind}", flush=True)
    close_app()
    folder = pathlib.Path(tempfile.mkdtemp())
    for name, line in [("base", "b"), ("local", "l"), ("remote", "r")]:
        (folder / name).write_text(f"start\n{line}\nend\n")
    (folder / "merged").write_text("start\n<<<<<<< o\nl\n=======\nr\n>>>>>>> t\nend\n")
    paths = [str(folder / name) for name in ("local", "remote", "base", "merged")]
    command = ["opendiff", paths[0], paths[1], "-ancestor", paths[2], "-merge", paths[3]]

    # Only stdout differs: the other two are a terminal, for gt and git alike.
    master, terminal = pty.openpty()
    stdout = {"terminal": terminal, "pipe": subprocess.PIPE, "null": subprocess.DEVNULL}[kind]
    log, ended = [], {}
    started = time.monotonic()
    elapsed = lambda: round(time.monotonic() - started, 1)
    process = subprocess.Popen(command, stdin=terminal, stdout=stdout, stderr=terminal)
    os.close(terminal)
    threading.Thread(target=drain, args=(master, log, lambda: None), daemon=True).start()
    if kind == "pipe":
        on_end = lambda: ended.setdefault("pipe", elapsed())
        threading.Thread(
            target=drain, args=(process.stdout.fileno(), log, on_end), daemon=True
        ).start()

    def finished():
        if process.poll() is not None:
            ended.setdefault("exit", elapsed())
        return "exit" in ended and (kind != "pipe" or "pipe" in ended)

    opened = False
    while elapsed() < OPEN_SECONDS:
        finished()
        if not opened and app_is_open():
            opened = True
            print(f"  {APP} open after {elapsed()}s", flush=True)
        time.sleep(0.1)
    screenshot(kind)
    still_open = app_is_open()
    while_open = dict(ended)

    closed_at = elapsed()
    close_app()
    wait_until(finished, CLOSE_SECONDS)
    if process.poll() is None:
        process.kill()

    print(f"  {APP} still open when closed after {closed_at}s: {still_open}")
    print(f"  opendiff exited after: {ended.get('exit', 'never')}s, status {process.poll()}")
    if kind == "pipe":
        print(f"  the pipe closed after: {ended.get('pipe', 'never')}s")
    print(f"  output: {b''.join(log).decode(errors='replace').strip()!r}", flush=True)

    if not (opened and still_open):
        return "inconclusive", f"{APP} did not stay open"
    last = "pipe" if kind == "pipe" else "exit"
    if last in while_open:
        return "does not wait", f"over after {while_open[last]}s with {APP} open"
    if last in ended:
        return "waits", f"over {round(ended[last] - closed_at, 1)}s after {APP} was closed"
    return "inconclusive", f"never over, even with {APP} closed"


def main():
    print(platform.platform(), platform.machine())
    for command in (["xcode-select", "-p"], ["which", "opendiff"]):
        subprocess.run(command)
    results = {kind: try_stdout(kind) for kind in ("terminal", "pipe", "null")}

    table = ["| stdout | verdict | details |", "|---|---|---|"]
    table += [f"| {kind} | {verdict} | {why} |" for kind, (verdict, why) in results.items()]
    print("\n" + "\n".join(table))
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a") as file:
            file.write("\n".join(table) + "\n")
    # A red job is easier to notice than a table saying nothing was learned.
    sys.exit(any(verdict == "inconclusive" for verdict, _ in results.values()))


main()
