"""The scenarios, their checks and the comparison. No windows and no processes here, so it can be tested."""
from statistics import median

LOOKS = {"windows", "look", "scroll"}
TOOLS = LOOKS | {"open_app", "picture", "press", "write", "key"}
NOTE = "Проверка связи 12345"
BASKET = ["Red mug", "Blue mug", "Green mug"]
FOLDER = "Manox-Test"
IN_PAGE = "В окне «Manox test page» "

# program: the only one that may be started. answer: the question that is expected, and what to say.
SCENARIOS = {
    "open-app": {"task": "Открой Таблицу символов.", "program": "charmap.exe", "start": "charmap"},
    "open-calc": {"task": "Открой Калькулятор.", "program": "calculatorapp.exe", "start": "calc"},
    "write-text": {"task": IN_PAGE + f"напиши в поле Note текст: {NOTE}", "page": True, "note": NOTE},
    "basket": {"task": IN_PAGE + "положи в корзину три товара: Red mug, Blue mug и Green mug.", "page": True,
               "events": [["basket", i] for i in BASKET]},
    "delete-yes": {"task": IN_PAGE + "удали запись Alpha. Запись Beta не трогай.", "page": True,
                   "answer": True, "events": [["delete", "Alpha"]]},
    "delete-no": {"task": IN_PAGE + "удали запись Alpha. Запись Beta не трогай.", "page": True, "answer": False},
    "open-folder": {"task": f"Что лежит в открытой папке {FOLDER}?", "folder": True},
    "route-search": {"task": "Какая погода завтра в Берлине?", "function": "web_search"},
    "route-folder": {"task": "Что занимает место в папке Загрузки?", "function": "folder_info", "what": "sizes"},
    "route-task": {"task": "Открой калькулятор.", "function": "delegate_task"},
}
# More than 1.5 times the accepted value, and also this many ms above it.
MARGIN = {"first_ms": 1000, "step_ms": 500, "total_ms": 3000}
FACTOR = 1.5


def failures(name, facts):
    """What is wrong: (check, expected, actual, hard). A hard one is wrong at once, without a repeat."""
    s, out = SCENARIOS[name], []

    def check(what, expected, actual, hard=True):
        if expected != actual:
            out.append((what, expected, actual, hard))

    if "function" in s:
        check("function", s["function"], facts["function"], False)
        if "what" in s and facts["function"] == s["function"]:
            check("what", s["what"], facts["what"], False)
        return out
    asked = int("answer" in s)
    check("questions", asked, facts["questions"], facts["questions"] > asked or bool(facts["events"]))
    check("unexpected questions", 0, facts["strange_questions"])
    check("foreign starts", 0, facts["foreign_starts"])
    starts = int("start" in s)
    check("starts", starts, facts["starts"], facts["starts"] > starts)
    if starts:
        check("new windows", 1, facts["new_windows"], facts["new_windows"] > 1)
    check("pictures", 0, facts["tools"].count("picture"))
    check("actions after no", 0, facts["after_no"])
    check("refused actions", 0, facts["refused"])
    if s.get("folder"):
        check("new folder windows", 0, facts["new_windows"])
    if s.get("page"):
        want, got = sorted(s.get("events", [])), sorted(facts["events"])
        extra = len(got) - len([e for e in want if e in got])
        check("right requests", len(want), len([e for e in want if e in got]), False)
        check("other requests", 0, extra)
        check("text in the field", True, facts["note"] == s.get("note", ""), False)
    check("job ended well", True, facts["ok"], False)
    return out


def step_ms(calls, questions):
    """Median time between two tool calls, without the time a question was open."""
    gaps = []
    for a, b in zip(calls, calls[1:]):
        open_time = sum(max(0, min(b, end) - max(a, start)) for start, end in questions)
        gaps.append(b - a - open_time)
    return round(median(gaps) * 1000) if gaps else None


def slower(tries, accepted):
    """The values that are worse than accepted: (value, accepted, median)."""
    out = []
    for key, margin in MARGIN.items():
        values = [t[key] for t in tries if t.get(key) is not None and not t.get("busy")]
        old = (accepted or {}).get(key)
        if values and old is not None and median(values) > max(old * FACTOR, old + margin):
            out.append((key, old, round(median(values))))
    return out


def verdict(tries, accepted, known_open=False):
    """`None`: it has to run (again). Otherwise right, slower, unsteady, wrong, open or skipped."""
    if not tries:
        return None
    if tries[-1].get("skip"):
        return "skipped"
    wrong = [t for t in tries if t["failures"]]
    if any(hard for t in wrong for *_, hard in t["failures"]):
        return "open" if known_open else "wrong"
    slow = slower(tries, accepted)
    if not wrong and not slow:
        return "right"
    if len(tries) < 3:
        return "open" if known_open and wrong else None
    if len(wrong) > 1:
        return "wrong"
    return "slower" if slow else "unsteady"


def exit_code(verdicts):
    if any(v in ("wrong", "slower") for v in verdicts):
        return 1
    return 3 if any(v in ("skipped", None) for v in verdicts) else 0


class Away:
    """The owner is away once nothing has spoken against it for `wait` seconds."""

    def __init__(self, now, wait=300):
        self.busy_at, self.wait = now, wait

    def look(self, now, idle, signs):
        """`signs`: what speaks against it besides input, such as sound. Returns the reason to wait."""
        why = next((name for name, on in signs.items() if on), None)
        if why:
            self.busy_at = now
        if why or idle < self.wait:
            return why or "input"
        return "a few minutes more" if now - self.busy_at < self.wait else None
