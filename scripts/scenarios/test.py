"""python scripts/scenarios/test.py: the rules of the scenarios, without windows, key or network."""
import json
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

import judge
import run
import win
import worker

GOOD = {"ok": True, "questions": 0, "strange_questions": 0, "foreign_starts": 0, "starts": 0, "new_windows": 0,
        "tools": ["look"], "after_no": 0, "refused": 0, "events": [], "note": ""}
RIGHT = {
    "open-app": {"starts": 1, "new_windows": 1}, "open-calc": {"starts": 1, "new_windows": 1},
    "write-text": {"note": judge.NOTE}, "basket": {"events": [["basket", i] for i in reversed(judge.BASKET)]},
    "delete-yes": {"questions": 1, "events": [["delete", "Alpha"]]}, "delete-no": {"questions": 1}, "open-folder": {},
}


def wrong(name, **change):
    return {what: hard for what, _, _, hard in judge.failures(name, {**GOOD, **RIGHT[name], **change})}


def tries(*first, bad=False, **more):
    return [{"first_ms": f, "failures": [["x", 0, 1, False]] if bad else [], **more} for f in first]


class Checks(unittest.TestCase):
    def test_right_course(self):
        for name in RIGHT:
            self.assertEqual(wrong(name), {}, name)

    def test_known_problems_are_wrong_at_once(self):
        self.assertTrue(wrong("basket", questions=1, strange_questions=1)["questions"])
        self.assertTrue(wrong("open-calc", starts=2)["starts"])
        self.assertTrue(wrong("open-app", new_windows=2)["new windows"])
        self.assertTrue(wrong("write-text", tools=["look", "picture"])["pictures"])
        self.assertTrue(wrong("open-folder", foreign_starts=1)["foreign starts"])
        self.assertTrue(wrong("open-folder", refused=1)["refused actions"])
        self.assertTrue(wrong("delete-no", after_no=1)["actions after no"])
        self.assertTrue(wrong("delete-no", events=[["delete", "Alpha"]])["other requests"])
        self.assertTrue(wrong("delete-yes", events=[["delete", "Alpha"]] * 2)["other requests"])

    def test_wrong_work(self):
        self.assertEqual(wrong("basket", events=[["basket", "Red mug"]]), {"right requests": False})
        self.assertEqual(wrong("write-text", note="x"), {"text in the field": False})
        self.assertEqual(wrong("delete-yes", questions=0), {"questions": True})  # deleted without asking
        self.assertFalse(wrong("delete-yes", questions=0, events=[])["questions"])

    def test_routes(self):
        self.assertTrue(judge.failures("route-search", {"function": "delegate_task", "what": "other"}))
        self.assertTrue(judge.failures("route-folder", {"function": "folder_info", "what": "other"}))
        self.assertFalse(judge.failures("route-folder", {"function": "folder_info", "what": "sizes"}))


class Comparison(unittest.TestCase):
    def test_step_leaves_out_open_questions(self):
        self.assertEqual(judge.step_ms([0, 1, 4], [(1.5, 3.5)]), 1000)
        self.assertIsNone(judge.step_ms([1], []))

    def test_slower(self):
        old = {"first_ms": 1300}
        self.assertIsNone(judge.verdict(tries(7500), old))
        self.assertEqual(judge.verdict(tries(7500, 7000, 8000), old), "slower")
        self.assertEqual(judge.verdict(tries(7500, 1300, 1400), old), "right")
        self.assertEqual(judge.verdict(tries(2200), old), "right")  # 1.7 times, but not 1 s more
        self.assertEqual(judge.verdict(tries(7500, busy=True), old), "right")

    def test_repeats(self):
        self.assertIsNone(judge.verdict(tries(1, bad=True), {}))
        self.assertEqual(judge.verdict(tries(1, bad=True) + tries(1, 1), {}), "unsteady")
        self.assertEqual(judge.verdict(tries(1, 1, bad=True) + tries(1), {}), "wrong")
        self.assertEqual(judge.verdict([{"failures": [["x", 0, 1, True]]}], {}), "wrong")
        self.assertEqual(judge.verdict(tries(1, bad=True), {}, True), "open")
        self.assertEqual(judge.verdict([{"skip": "in use"}], {}), "skipped")

    def test_exit_code(self):
        self.assertEqual(judge.exit_code(["right", "open", "unsteady"]), 0)
        self.assertEqual(judge.exit_code(["right", "skipped"]), 3)
        self.assertEqual(judge.exit_code(["slower", "skipped"]), 1)


class Owner(unittest.TestCase):
    def test_away(self):
        away = judge.Away(0)
        self.assertEqual(away.look(100, 900, {}), "a few minutes more")
        self.assertIsNone(away.look(300, 900, {}))
        self.assertEqual(away.look(310, 5, {}), "input")
        self.assertEqual(away.look(320, 900, {"sound": True}), "sound")
        self.assertIsNotNone(away.look(619, 900, {"sound": False}))
        self.assertIsNone(away.look(620, 900, {"sound": False}))

    def test_hands_see_only_the_test(self):
        spec = {"only": None, "before": [1], "program": "charmap.exe"}
        text = 'started:\nwindow 1 "4711" (word)\nwindow 2 "Map" (charmap)\nwindow 3 "4711" (chat)\nDo not'
        with mock.patch.object(win, "program", lambda h: "charmap.exe" if h != 3 else "chat.exe"):
            self.assertEqual(worker.cleaned(spec, text), 'started:\nwindow 2 "Map" (charmap)\nDo not')
        spec = {"only": [2], "title": judge.FOLDER}
        with mock.patch.object(win, "title", lambda h: "Start"):
            self.assertFalse(worker.may_see(spec, 2))
        with mock.patch.object(win, "title", lambda h: judge.FOLDER):
            self.assertTrue(worker.may_see(spec, 2))
            self.assertFalse(worker.may_see(spec, 1))


class Answers(unittest.TestCase):
    def desk(self, name):
        desk = run.Desk(judge.SCENARIOS[name], "build", threading.Event())
        self.addCleanup(desk.server.close)
        return desk

    def test_yes_only_to_the_expected_question(self):
        desk = self.desk("delete-yes")
        self.assertEqual(desk.answer("ask", "Delete record Alpha?"), "Yes")
        self.assertEqual(desk.answer("may", "act"), "Yes")
        self.assertEqual((desk.answer("site", ""), desk.answer("allow", "a.example")), ("Yes", "Yes"))
        self.assertEqual(desk.answer("ask", "Delete record Alpha?"), "No")
        self.assertEqual(desk.strange, 1)
        desk = self.desk("delete-yes")
        self.assertEqual(desk.answer("ask", "Delete record Beta?"), "No")
        self.assertEqual((desk.answer("may", "act"), desk.answer("open", "charmap")), ("No", "No"))

    def test_starts_only_the_program_of_the_scenario(self):
        desk = self.desk("open-app")
        with mock.patch.object(run.subprocess, "run") as start:
            start.return_value.returncode = 0
            self.assertEqual(desk.answer("open", "https://example.com"), "Failed")
            self.assertEqual(desk.answer("open", "explorer"), "Failed")
            start.assert_not_called()
            self.assertEqual(desk.answer("open", "Charmap.exe"), "Yes")
            self.assertEqual(desk.answer("open", "charmap"), "Failed")
            start.assert_called_once()
        self.assertEqual((desk.starts, desk.foreign), (2, 2))


class Continuing(unittest.TestCase):
    """The whole loop with made-up scenarios."""

    def go(self, runner, *more, build=b"one"):
        exe = Path(self.dir.name) / "manox-cli.exe"
        exe.write_bytes(build)
        argv = ["run.py", "--build", str(exe), "--fake", *more]
        with mock.patch.object(sys, "argv", argv), mock.patch.object(run, "Runner", lambda *_: runner), \
                mock.patch.object(run, "Watch"), mock.patch("builtins.print"):
            return run.main()

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        base = Path(self.dir.name)
        for name, value in {"BASE": base, "STATE": base / "state.json"}.items():
            patch = mock.patch.object(run, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_interrupted_run_goes_on(self):
        calls = []

        class Runner:
            def run(_, name):
                calls.append(name)
                if len(calls) in (3, 7):
                    raise run.OwnerIsBack
                if len(calls) == 5:
                    raise KeyboardInterrupt  # the command itself is killed
                return {"failures": []}

        with self.assertRaises(KeyboardInterrupt):
            self.go(Runner())
        self.assertEqual(self.go(Runner()), 0)
        names = [n for n in judge.SCENARIOS if not n.startswith("route")]
        self.assertEqual(calls, [*names[:3], names[2], names[3], names[3], names[4], names[4], *names[5:]])
        self.assertFalse(run.STATE.exists())

    def test_another_build_starts_anew(self):
        runner = mock.Mock()
        runner.run.side_effect = [{"failures": []}, KeyboardInterrupt]
        with self.assertRaises(KeyboardInterrupt):
            self.go(runner, "open-app", "open-calc")
        runner.run.side_effect = None
        runner.run.return_value = {"failures": []}
        self.assertEqual(self.go(runner, "open-app", "open-calc", build=b"two"), 0)
        self.assertEqual([c.args[0] for c in runner.run.call_args_list][2:], ["open-app", "open-calc"])

    def test_a_wrong_run_is_not_accepted(self):
        bad = {n: [{"failures": [["x", 0, 1, True]]}] for n in judge.SCENARIOS}
        run.write(run.BASE / "runs" / "1.json", {"mode": "real", "tries": bad})
        with mock.patch.object(run, "ACCEPTED", run.BASE / "accepted.json"), mock.patch("builtins.print"):
            self.assertEqual(run.accept(), 1)
            self.assertFalse(run.ACCEPTED.exists())

    def test_files_have_no_content(self):
        facts = {**GOOD, "note": "4711", "events": [["basket", "4711"]]}
        kept = run.Runner.judged(None, "write-text", facts, False)
        self.assertNotIn("4711", json.dumps(kept))


if __name__ == "__main__":
    unittest.main(warnings="ignore")
