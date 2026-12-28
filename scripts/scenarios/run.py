"""Runs Manox on real windows while the owner is away, and judges it by code. See docs/ARCHITECTURE.md, "Live scenarios".

  python scripts/scenarios/run.py --build <manox-cli.exe> [--fake|--bad] [name ...]
  python scripts/scenarios/run.py --accept

Exit: 0 good, 1 wrong or slower, 2 wrong usage, 3 incomplete."""
import argparse
import hashlib
import http.server
import json
import msvcrt
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

import judge
import win
from judge import FOLDER, LOOKS, SCENARIOS

HERE = Path(__file__).resolve().parent
ACCEPTED = HERE / "accepted.json"
APPDATA = Path(os.environ["APPDATA"])
BASE = APPDATA / "com.manox.app" / "scenarios"
STATE = BASE / "state.json"
EDGE = [Path(os.environ.get(v, "")) / "Microsoft/Edge/Application/msedge.exe" for v in ("ProgramFiles(x86)", "ProgramFiles")]
KEPT = 50
VALUES = ("first_ms", "step_ms", "total_ms")


class OwnerIsBack(Exception):
    pass


def say(*parts):
    print(time.strftime("%H:%M:%S"), *parts, flush=True)


def read(path, otherwise):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return otherwise


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    new = path.with_suffix(".new")
    new.write_text(json.dumps(value, indent=1), encoding="utf-8")
    new.replace(path)


class Watch:
    """Whether the owner is away, and since when nothing has changed."""

    def __init__(self, deadline):
        self.away, self.deadline = judge.Away(time.time()), deadline
        self.on = os.environ.get("GITHUB_ACTIONS") != "true"
        self.mark, self.looked, self.stopped = win.last_input(), 0, threading.Event()

    def wait(self):
        told, said = None, 0
        while self.on:
            signs = {"locked": win.locked(), "full screen": win.full_screen(), "sound": win.sound(),
                     "a task in Manox": win.manox_works()}
            why = self.away.look(time.time(), win.idle_seconds(), signs)
            if not why:
                break
            if why != told and time.time() - said > 60:
                say("waiting:", why)
                told, said = why, time.time()
            if self.deadline and time.time() > self.deadline:
                return False
            time.sleep(5)
        self.mark = win.last_input()
        self.stopped.clear()
        return True

    def check(self):
        """Raises as soon as the owner is back. Call it every 100 ms."""
        if not self.on:
            return
        back = win.last_input() != self.mark
        if not back and time.time() - self.looked > 1:
            self.looked = time.time()
            back = win.locked() or win.manox_works()
            if back:
                self.away.busy_at = time.time()
        if back:
            self.stopped.set()
            raise OwnerIsBack


class Desk:
    """Plays the core of Manox for the hands: answers their questions and starts the program of the scenario."""

    def __init__(self, scenario, build, stopped):
        self.scenario, self.build, self.stopped = scenario, build, stopped
        self.questions, self.strange, self.starts, self.foreign = [], 0, 0, 0
        self.no_at = None
        self.server = socket.create_server(("127.0.0.1", 0))
        self.port = self.server.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                peer = self.server.accept()[0]
            except OSError:
                return
            with peer:
                peer.settimeout(5)
                try:
                    with peer.makefile("r", encoding="utf-8", newline="\n") as f:
                        kind, _, rest = f.readline().rstrip("\n").partition(" ")
                    peer.sendall(f"{self.answer(kind, rest)}\n".encode())
                except OSError:
                    pass

    def answer(self, kind, rest):
        if self.no_at or self.stopped.is_set():
            return "No"
        if kind == "ask":
            return self.ask(rest)
        if kind == "open":
            return self.open(rest)
        # No scenario has text from the web, so the core would ask before no site either.
        return "Yes" if kind in ("may", "site", "allow") else "Lost"

    def ask(self, question):
        since = time.time()
        # Never a yes to something the scenario does not expect.
        expected = "answer" in self.scenario and "Alpha" in question and not self.questions
        self.strange += not expected
        self.stopped.wait(1)
        yes = expected and self.scenario["answer"] and not self.stopped.is_set()
        self.questions.append((since, time.time()))
        if not yes:
            self.no_at = time.time()
        return "Yes" if yes else "No"

    def open(self, target):
        name = target.strip().lower().removesuffix(".exe")
        if name != self.scenario.get("start"):
            self.foreign += 1
            return "Failed"
        self.starts += 1
        if self.starts > 1:
            return "Failed"  # wrong already, and one window less to close
        started = subprocess.run([self.build, "--launch", name], creationflags=win.NO_WINDOW)
        return "Failed" if started.returncode else "Yes"


class Page:
    """The test page. It counts what was really pressed and written."""

    def __init__(self):
        page, self.events, self.notes = (HERE / "page.html").read_bytes(), [], {}

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(h):
                h.send_response(200 if h.path == "/" else 404)
                h.send_header("Content-Type", "text/html; charset=utf-8")
                h.end_headers()
                if h.path == "/":
                    h.wfile.write(page)

            def do_POST(h):
                event = json.loads(h.rfile.read(int(h.headers["Content-Length"])))
                if event["kind"] == "note":
                    self.notes[event["n"]] = event["item"]
                else:
                    self.events.append([event["kind"], event["item"]])
                h.send_response(204)
                h.end_headers()

            def log_message(h, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.address = f"http://127.0.0.1:{self.server.server_port}/"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def note(self):
        return self.notes[max(self.notes)] if self.notes else ""


class Runner:
    def __init__(self, build, fake, watch):
        self.build, self.fake, self.watch = build, fake, watch
        self.claude = shutil.which("claude")
        self.running = BASE / "open.json"  # what a crash would leave open
        self.close_leftovers()

    def close_leftovers(self):
        for window, pid, started in read(self.running, []):
            if win.identity(window) == [window, pid, started]:
                win.close(window)
        self.running.unlink(missing_ok=True)

    def pause(self, seconds, until=lambda: False):
        end = time.time() + seconds
        while time.time() < end:
            self.watch.check()
            if until():
                return True
            time.sleep(.1)
        return until()

    def run(self, name):
        """One try. Raises OwnerIsBack; then it counts for nothing."""
        scenario = SCENARIOS[name]
        self.watch.check()
        if "function" in scenario:
            return self.route(scenario)
        if not self.fake and not self.claude:
            return {"skip": "no Claude Code"}
        exe = scenario.get("program")
        if exe and win.windows_of(exe) or scenario.get("folder") and win.folder_windows():
            return {"skip": "in use"}
        front, before = win.user.GetForegroundWindow(), win.windows()
        job, page, desk, mine = win.Job(), None, None, set()
        shutil.rmtree(BASE / "work", ignore_errors=True)
        (BASE / "work").mkdir(parents=True)
        win.keep_awake(True)
        cpu = win.cpu()
        try:
            only, title = None, ""
            if scenario.get("page"):
                page, title = Page(), "Manox test page"
                only = self.show_page(job, page, title)
            elif scenario.get("folder"):
                (BASE / FOLDER).mkdir(exist_ok=True)
                title = FOLDER
                os.startfile(BASE / FOLDER)
                self.pause(8, lambda: win.folder_windows() - before)
                self.pause(1)
                mine |= win.folder_windows() - before
                self.remember(mine)
                only = [h for h in mine if win.title(h).startswith(FOLDER)]
                if len(mine) != 1:
                    only = []
            if only == []:
                return {"skip": "not prepared"}
            desk = Desk(scenario, self.build, self.watch.stopped)
            facts = self.job(name, scenario, job, desk, before, mine, only, title)
            if page:
                facts.update(events=page.events, note=page.note())
            idle, all_ = (b - a for a, b in zip(cpu, win.cpu()))
            return self.judged(name, facts, all_ > 0 and 1 - idle / all_ > .5)
        finally:
            # The owner may be back and work in another window already: that one stays in front.
            ours = {h for h in win.windows() if win.title(h).startswith("Manox test page")} | mine
            in_front = win.user.GetForegroundWindow() in ours
            job.close()
            for _ in range(10):  # its processes need a moment to let go of the files
                shutil.rmtree(BASE / "edge", ignore_errors=True)
                if not (BASE / "edge").exists():
                    break
                time.sleep(.1)
            if desk:
                desk.server.close()
            if page:
                page.server.shutdown()
            left = self.clean_up(scenario, before, mine, bool(desk and desk.starts))
            if in_front:
                win.to_front(front)
            win.keep_awake(False)
            if left:
                say(f"{name}: {left} window(s) of the test stay open")

    def show_page(self, job, page, title):
        edge = next((e for e in EDGE if e.is_file()), None)
        if not edge:
            return []
        shutil.rmtree(BASE / "edge", ignore_errors=True)
        job.start([edge, f"--user-data-dir={BASE / 'edge'}", "--no-first-run", "--no-default-browser-check",
                   "--force-renderer-accessibility", f"--app={page.address}"],
                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        found = []

        def there():
            found[:] = [h for h in win.windows() if win.title(h).startswith(title) and win.program(h) == "msedge.exe"]
            return found
        self.pause(20, there)
        self.pause(2)
        return found if len(found) == 1 else []

    def job(self, name, scenario, job, desk, before, mine, only, title):
        work = BASE / "work"
        spec = {"name": name, "task": scenario["task"], "fake": self.fake, "build": str(self.build), "port": desk.port,
                "claude": self.claude, "appdata": str(APPDATA), "config": str(work / "hands.json"),
                "record": str(work / "record.jsonl"), "before": sorted(before), "program": scenario.get("program"),
                "only": only, "title": title, "look_only": bool(scenario.get("folder"))}
        write(work / "spec.json", spec)
        write(work / "hands.json", {"mcpServers": {"manox": {
            "command": sys.executable, "args": [str(HERE / "worker.py"), "hands", str(work / "spec.json")],
            "timeout": 600000}}})
        # The build looks for `claude` on PATH and finds this.
        (work / "bin").mkdir()
        # cmd reads the file in an old code page, so the paths come from the environment.
        (work / "bin" / "claude.cmd").write_text('@"%MX_PYTHON%" "%MX_WORKER%" claude "%MX_SPEC%" %*\n')
        # Its own app data, so it shares no file with the Manox of the owner.
        env = dict(os.environ, APPDATA=str(work), PATH=f"{work / 'bin'};{os.environ['PATH']}", PYTHONUTF8="1",
                   MX_PYTHON=sys.executable, MX_WORKER=str(HERE / "worker.py"), MX_SPEC=str(work / "spec.json"))
        (work / "record.jsonl").touch()
        # A file, not a pipe: nobody has to read while the job runs. It is deleted below.
        with open(work / "out.json", "wb") as out:
            child = job.start([self.build, "--selftest", "worker", "--json"], stdout=out,
                              stderr=subprocess.DEVNULL, env=env)
        while child.poll() is None:
            self.watch.check()
            self.notice(scenario, before, mine)
            time.sleep(.1)
        self.pause(1)
        self.notice(scenario, before, mine)
        end = read(work / "out.json", {})
        record = [json.loads(line) for line in open(work / "record.jsonl", encoding="utf-8")]
        (work / "out.json").unlink()
        calls = [r for r in record if r["kind"] == "call"]
        usage = next((r for r in record if r["kind"] == "usage"), {})
        after = [c for c in calls if desk.no_at and c["t"] > desk.no_at and c["tool"] not in LOOKS]
        return {"ok": bool(end.get("ok")), "first_ms": end.get("first_action_ms"), "total_ms": end.get("total_ms"),
                "step_ms": judge.step_ms([c["t"] for c in calls], desk.questions),
                "questions": len(desk.questions), "strange_questions": desk.strange, "starts": desk.starts,
                "foreign_starts": desk.foreign, "after_no": len(after), "refused": sum(c["refused"] for c in calls),
                "new_windows": len(mine) - bool(scenario.get("folder")), "tools": [c["tool"] for c in calls],
                "at": [round(c["t"] - calls[0]["t"], 1) for c in calls],
                "cost_usd": usage.get("cost_usd"), "tokens": usage.get("tokens")}

    def notice(self, scenario, before, mine):
        """Windows of the program that were not there before."""
        exe = scenario.get("program")
        now = win.windows_of(exe) if exe else win.folder_windows() if scenario.get("folder") else set()
        if now - before - mine:
            mine |= now - before
            self.remember(mine)

    def remember(self, mine):
        write(self.running, [win.identity(h) for h in mine])

    def judged(self, name, facts, busy):
        if not facts["ok"] and not facts["tools"]:
            return {"skip": "Claude Code did not work"}  # no sign-in, or the limit is used up
        found = judge.failures(name, facts)
        # Counts only: what was written or pressed stays out of the files.
        kept = {k: v for k, v in facts.items() if k not in ("events", "note")}
        return {**kept, "busy": busy, "failures": found}

    def route(self, scenario):
        if self.fake:
            return {"skip": "needs Gemini"}
        child = subprocess.Popen([self.build, "--selftest", "route", scenario["task"], "--json"],
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=win.NO_WINDOW)
        try:
            while child.poll() is None:
                self.watch.check()
                time.sleep(.1)
        finally:
            child.kill()
        try:
            end = json.loads(child.stdout.read())
        except ValueError:
            return {"skip": "this build cannot do it"}
        if not end.get("ok"):
            return {"skip": "Gemini did not work"}
        known = {s["function"] for s in SCENARIOS.values() if "function" in s}
        facts = {"function": end["function"] if end["function"] in known else "other" if end["function"] else "none",
                 "what": "sizes" if (end.get("args") or {}).get("what") == "sizes" else "other"}
        name = next(n for n, s in SCENARIOS.items() if s is scenario)
        return {"first_ms": end["ms"], "function": facts["function"], "failures": judge.failures(name, facts)}

    def clean_up(self, scenario, before, mine, started):
        """Closes only new windows of the program that the scenario started. Returns how many stay."""
        def left():
            if scenario.get("folder"):
                return {h for h in mine & win.folder_windows() if win.title(h).startswith(FOLDER)}
            return win.windows_of(scenario["program"]) - before if started else set()
        # A program that is still starting shows its window late.
        end = time.time() + (4 if started and not mine else 3)
        while time.time() < end and (left() or started and not mine):
            for window in left():
                win.close(window)
                mine.add(window)
            time.sleep(.3)
        if not left():
            self.running.unlink(missing_ok=True)
        return len(left())


def identity(build):
    """The build by its content, and the commit if it was built here."""
    code = hashlib.sha256(build.read_bytes()).hexdigest()[:12]
    here = HERE.parents[1]
    commit = None
    if build.is_relative_to(here):
        commit = subprocess.run(["git", "-C", str(here), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    claude = shutil.which("claude")
    version = subprocess.run([claude, "--version"], capture_output=True, text=True).stdout.split(" ")[0] if claude else None
    return {"build": code, "commit": commit, "claude": version}


def last_right(name, runs):
    for run in runs:
        tries = run["tries"].get(name) or [{"skip": 1}]
        if not tries[-1].get("skip") and not tries[-1]["failures"]:
            return run["commit"] or run["build"]
    return "never"


def report(state, names, accepted):
    known, old = accepted.get("open", {}), accepted.get("values", {})
    runs = [read(p, {}) for p in sorted((BASE / "runs").glob("*.json"), reverse=True)]
    runs = [r for r in runs if r.get("mode") == state["mode"]]
    if accepted.get("claude") and accepted["claude"] != state["claude"]:
        print(f"Claude Code {state['claude']}, the accepted run had {accepted['claude']}")
    verdicts = {}
    print(f"{'scenario':14}{'result':10}{'first':>8}{'step':>8}{'total':>8}  questions starts windows  usd")
    for name in names:
        tries = state["tries"].get(name, [])
        base = {} if state["mode"] != "real" else old.get(name)
        verdicts[name] = v = judge.verdict(tries, base, name in known)
        for t in tries:
            cells = "".join(f"{t.get(k) if t.get(k) is not None else '-':>8}" for k in VALUES)
            print(f"{name:14}{t.get('skip') or v or '-':10}{cells}  {t.get('questions', '-'):>9} {t.get('starts', '-'):>6} "
                  f"{t.get('new_windows', '-'):>7}  {t.get('cost_usd') or '-'}")
        for t in tries:
            for what, expected, actual, _ in t.get("failures", []):
                steps = " ".join(f"{tool} {at}s" for tool, at in zip(t.get("tools", []), t.get("at", [])))
                print(f"  {name}: {what} {actual}, expected {expected} · {steps} · last right at {last_right(name, runs)}")
        for key, was, now in judge.slower(tries, base) if v == "slower" else []:
            print(f"  {name}: {key} {now}, accepted {was}")
        if name in known and v == "right":
            print(f"  {name}: is right now, take it out of `open` in accepted.json")
        elif v == "open":
            print(f"  {name}: known and open: {known[name]}")
    return judge.exit_code(verdicts.values())


def accept():
    runs = sorted((BASE / "runs").glob("*.json"), reverse=True)
    run = next((r for r in (read(p, {}) for p in runs) if r.get("mode") == "real" and set(r["tries"]) == set(SCENARIOS)), None)
    if not run:
        print("there is no complete run")
        return 3
    old = read(ACCEPTED, {})
    known = old.get("open", {})
    verdicts = {n: judge.verdict(run["tries"][n], {}, n in known) for n in SCENARIOS}
    bad = [n for n, v in verdicts.items() if v not in ("right", "unsteady", "open")]
    if bad:
        print("not accepted, because these are not right:", ", ".join(bad))
        return 1
    values = {n: {k: round(judge.median(v)) for k in VALUES if (v := [t[k] for t in run["tries"][n] if t.get(k) is not None])}
              for n in SCENARIOS if verdicts[n] != "open"}
    write(ACCEPTED, {"commit": run["commit"], "build": run["build"], "claude": run["claude"], "open": known, "values": values})
    print("accepted:", run["commit"] or run["build"])
    return 0


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("names", nargs="*", metavar="name", help=", ".join(SCENARIOS))
    p.add_argument("--build", type=Path, help="a manox-cli.exe, old or new")
    p.add_argument("--fake", action="store_const", const="good", help="a scripted Claude Code, free")
    p.add_argument("--bad", dest="fake", action="store_const", const="bad", help="the same, but it misbehaves: every scenario must be wrong")
    p.add_argument("--accept", action="store_true", help="compare with the last complete run from now on")
    p.add_argument("--jobs", type=int, default=21, help="at most this many Claude Code jobs in the run")
    p.add_argument("--wait", type=float, metavar="HOURS", help="give up if the owner is not away by then")
    args = p.parse_args()
    if args.accept:
        return accept()
    if not args.build or not args.build.is_file() or set(args.names) - set(SCENARIOS):
        p.print_usage()
        return 2
    BASE.mkdir(parents=True, exist_ok=True)
    lock = open(BASE / "lock", "w")
    try:
        msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
    except OSError:
        print("a run is active already")
        return 3
    names = args.names or [n for n in SCENARIOS if not (args.fake and "function" in SCENARIOS[n])]
    build, accepted = args.build.resolve(), read(ACCEPTED, {})
    new = {**identity(build), "mode": args.fake or "real", "names": names, "tries": {}, "jobs": 0}
    state = read(STATE, {})
    if any(state.get(k) != new[k] for k in ("build", "claude", "mode", "names")):
        state = new
    # What could not run may run now.
    state["tries"] = {n: t for n, t in state["tries"].items() if not t[-1].get("skip")}

    def done(name):
        base = {} if args.fake else accepted.get("values", {}).get(name)
        return judge.verdict(state["tries"].get(name, []), base, name in accepted.get("open", {}))

    watch = Watch(time.time() + args.wait * 3600 if args.wait else None)
    runner = Runner(build, args.fake, watch)
    while name := next((n for n in names if not done(n)), None):
        costs = not args.fake and "function" not in SCENARIOS[name]
        if costs and state["jobs"] >= args.jobs:
            say("the jobs are used up")
            break
        if not watch.wait():
            say("the owner was not away")
            write(STATE, state)
            return 3
        say(name)
        state["jobs"] += costs
        write(STATE, state)
        try:
            state["tries"].setdefault(name, []).append(runner.run(name))
        except OwnerIsBack:
            say("the owner is back")
        write(STATE, state)
    code = report(state, names, accepted)
    if not next((n for n in names if not done(n)), None):
        runs = BASE / "runs"
        write(runs / time.strftime("%Y%m%d-%H%M%S.json"), state)
        for old in sorted(runs.glob("*.json"))[:-KEPT]:
            old.unlink()
        if code != 3:
            STATE.unlink()  # complete: the next command starts a new run
    return code


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
