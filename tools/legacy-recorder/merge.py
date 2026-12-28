"""
merge.py OUT QUESTIONS... -- NAME[@MACOS]=DIR[,DIR...]...

Puts the recorder's results for every release into the directory OUT. NAME is a release as spec/foundation/nspredicate/apple-answers/ names it (10.6.8-10K549), and a DIR has the results.ndjson and info.txt of a run there; several are runs of different questions. QUESTIONS are .ndjson files with questions, or a directory that this made before, to add releases or questions to it. It keeps its questions and answers, but where a release was asked a question again the new answer replaces the old one. Another recorder than the one before has to ask a release all of its questions again, so that all of its answers are from the same one.

The name of an iOS release is that and its build, and MACOS is the macOS release with the same Foundation, which the library behaves as in the tests: "iOS 17.5-21F79@14.8.7-23J520". It isn't compared with info.txt, since a simulator has the version of its Mac there.

releases.json has the releases, by Foundation's version: name, that version, the architecture, the recorder, and as for the macOS release that an iOS one stands for. The questions are in a file for each kind, which is the first word of their id, and the probes in one for each topic, which is the second. A line is a question, with what the recorder answered:

  {"id": "eval:12", "request": {...}, "result": {"10.4.11": true, "10.10.5": false}, "text": {"10.4.11": "..."}, ...}

Each kind of answer (result, value, raises, parse, refused, missing, crash, text, tree, substituted, equal, which recorder.m describes) has the first release that gave an answer, and then only the ones where it changed. null is for no answer of that kind from there on. A question that some releases weren't asked has them as not_asked. A question whether two predicates are equal has the other one's format as equal_to, or the request has its view as other or its format as other_format, and is answered both ways round: [a isEqual: b, b isEqual: a]. A constant only has its class if that says more than its family does: most are private classes of Foundation, which have other names from release to release. Memory addresses are written as 0x, and the number after a parse error's function name is left out: both change from run to run.

Run with python3 -I.
"""
import glob
import json
import os
import re
import sys

KINDS = ["result", "value", "raises", "parse", "refused", "missing", "crash", "text", "tree", "substituted", "equal"]
# the bytes of a data are written like an address, and stay
ADDRESS = re.compile(r"(?<!bytes = )0x[0-9a-f]{6,16}")
# "Unable to parse function name 'f' into supported selector (1234)", and an object's pointer in decimal
SELECTOR = re.compile(r"(into supported selector) \(\d+\)")
# the classes of constants that print or count in their own way
OWN_CLASS = re.compile("NSDecimalNumber$|^NSCalendarDate$")
HALF_OF_A_PAIR = re.compile("[\ud800-\udfff]")


def dumps(value, **how):
    """JSON with every character as it is, except for half of a surrogate pair, which UTF-8 doesn't have."""
    return HALF_OF_A_PAIR.sub(lambda half: "\\u%04x" % ord(half[0]), json.dumps(value, ensure_ascii=False, **how))


def short(name):
    """10.6.8 for 10.6.8-10K549."""
    return name.split("-")[0]


def info(path):
    with open(path, encoding="utf-8") as f:
        return dict(line.rstrip("\n").split("=", 1) for line in f if "=" in line)


def version(release):
    return [int(n) for n in release["foundation"].split(".")]


def without_classes(answer):
    """The answer without the classes of constants that only say what their family does."""
    if isinstance(answer, list):
        return [without_classes(a) for a in answer]
    if not isinstance(answer, dict):
        return answer
    # a dictionary that was recorded can have keys with these names, but no text for them
    family, name = answer.get("family"), answer.get("class")
    leave_out = isinstance(family, str) and isinstance(name, str) and family != "other" and not OWN_CLASS.search(name)
    return {k: without_classes(v) for k, v in answer.items() if k != "class" or not leave_out}


def written(answer):
    # the same answers of many releases are one text in memory
    return sys.intern(dumps(without_classes(answer), sort_keys=True))


def file_of(question):
    """The file that a question is in."""
    words = re.split("[.:]", question["id"])
    return "/".join(words[:2] if words[0] == "probe" else words[:1]) + ".ndjson"


def earlier(path, releases, answers):
    """Reads a directory that this made, and gives its questions."""
    with open(os.path.join(path, "releases.json"), encoding="utf-8") as f:
        there = json.load(f)
    releases.update((release["name"], release) for release in there)
    names = [release["name"] for release in there]
    for file in sorted(glob.glob(os.path.join(glob.escape(path), "**", "*.ndjson"), recursive=True)):
        with open(file, encoding="utf-8") as f:
            for line in f:
                question = json.loads(line)
                not_asked = question.pop("not_asked", [])
                of = answers.setdefault(question["id"], {})
                of.update((name, {}) for name in names if short(name) not in not_asked)
                for kind in KINDS:
                    changes, answer = question.pop(kind, {}), None
                    for name in names:
                        if short(name) in changes:
                            answer = changes[short(name)]
                            answer = None if answer is None else written(answer)
                        if answer is not None:
                            of[name][kind] = answer
                yield question


def asked(path):
    with open(path, encoding="utf-8") as f:
        for line in f:
            question = json.loads(line)
            # the answers are "equal"
            if "equal" in question:
                question["equal_to"] = question.pop("equal")
            question["request"] = json.loads(question["request"])
            yield {k: question[k] for k in ("id", "request", "equal_to") if k in question}


def line_of(question, of, order):
    """A question and what each release answered, as a line."""
    not_asked = [short(name) for name in order if name not in of]
    if not_asked:
        question["not_asked"] = not_asked
    members = ["%s: %s" % (dumps(k), dumps(v)) for k, v in question.items()]
    for kind in KINDS:
        changes, before = [], "null"
        for name in order:
            answer = of.get(name, {}).get(kind, "null")
            if answer != before:
                changes.append("%s: %s" % (dumps(short(name)), answer))
            before = answer
        if changes:
            members.append("%s: {%s}" % (dumps(kind), ", ".join(changes)))
    return "{%s}\n" % ", ".join(members)


def main():
    sys.setrecursionlimit(100000)
    split = sys.argv.index("--")
    out, given, runs = sys.argv[1], sys.argv[2:split], [a.split("=", 1) for a in sys.argv[split + 1 :]]
    releases, answers, questions = {}, {}, []
    for path in given:
        questions.extend(earlier(path, releases, answers) if os.path.isdir(path) else asked(path))
    if len({q["id"] for q in questions}) != len(questions):
        raise ValueError("two questions have the same id")
    for name, dirs in runs:
        dirs = dirs.split(",")
        name, _, macos = name.partition("@")
        about = info(dirs[0] + "/info.txt")
        if not macos and about["product_version"] + "-" + about["product_build"] != name:
            raise ValueError("%s was recorded on %s" % (name, about["product_version"]))
        before = releases.get(name)
        old = {i for i, of in answers.items() if name in of}
        releases[name] = {"name": name, **({"as": macos} if macos else {}), "foundation": about["foundation"], "arch": about["arch"], "recorder": dirs[0].rsplit("/out-", 1)[-1]}
        for d in dirs:
            # an unpaired surrogate comes as the bytes it would have
            with open(d + "/results.ndjson", encoding="utf-8", errors="surrogateescape") as f:
                for line in f:
                    answer = json.loads(SELECTOR.sub(r"\1", ADDRESS.sub("0x", line)))
                    answers.setdefault(answer["id"], {})[name] = {kind: written(answer[kind]) for kind in KINDS if kind in answer}
                    old.discard(answer["id"])
        if before and old and before["recorder"] != releases[name]["recorder"]:
            raise ValueError("%s has %d answers from the recorder %s, which %s didn't ask again" % (name, len(old), before["recorder"], releases[name]["recorder"]))
    order = sorted(releases, key=lambda name: version(releases[name]))
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "releases.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write("[\n  %s\n]\n" % ",\n  ".join(dumps(releases[name]) for name in order))
    files = {}
    for question in questions:
        if question["id"] in answers:
            files.setdefault(file_of(question), []).append(question)
    for file, of_file in files.items():
        os.makedirs(os.path.dirname(os.path.join(out, file)), exist_ok=True)
        with open(os.path.join(out, file), "w", encoding="utf-8", newline="\n") as f:
            for question in of_file:
                f.write(line_of(question, answers.pop(question["id"]), order))
    if answers:
        raise ValueError("answers to questions that aren't there: %s" % list(answers)[:5])
    print("%d questions, %d releases" % (sum(map(len, files.values())), len(order)))


if __name__ == "__main__":
    main()
