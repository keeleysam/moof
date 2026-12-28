#!/usr/bin/env python3
"""Ask this Mac's Installer to compare versions, and write its answers to spec/installerjs/versions.json: `python3 -I tools/record-installerjs-versions.py [SEED]`.

The questions go in the script of a small package, which `installer` runs when it is asked for the package's choices, and the answers come back in its log. Nothing is installed.
"""

import json
import os
import random
import re
import subprocess
import sys
import tempfile
import uuid

ODD = ["", "0", "1", "1.", "1..", "..", ".", ".0", ".00", ".1", "1.0", "1.00", "1.0.0", "1.0.0.", "1..0", "01.1", "1.1", "1.10", "1.a", "1.a.0", "1.0a", "1.0b1", "1.0b2", "1a", "1a0", "1-1", "-1", " 1", "1 ", "1_1", "A", "a", "é", "e\u0301", "ß", "z", "٣", "🍎", "10.9", "10.10", "18446744073709551616", "18446744073709551617"]

DISTRIBUTION = """<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2"><title>t</title><options customize="always" require-scripts="false"/><script>
var pairs = %s;
function ask() {
  var answers = "";
  for (var i = 0; i &lt; pairs.length; i++) answers += "-0+".charAt(system.compareVersions(pairs[i][0], pairs[i][1]) + 1);
  for (var j = 0; j &lt; answers.length; j += 500) system.log("%s " + (1000000 + j) + " " + answers.substr(j, 500));
  return true;
}
</script><choices-outline><line choice="c"/></choices-outline><choice id="c" title="c" start_selected="ask()" description="d"><pkg-ref id="t.t"/></choice><pkg-ref id="t.t" version="1">c.pkg</pkg-ref></installer-gui-script>"""


def ask(pairs):
    name = f"versions-{uuid.uuid4()}"
    log = open("/var/log/install.log", encoding="utf-8", errors="replace")
    log.seek(0, os.SEEK_END)
    with tempfile.TemporaryDirectory() as d:

        def run(*args):
            return subprocess.run(args, cwd=d, check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8").stdout

        os.mkdir(os.path.join(d, "root"))
        with open(os.path.join(d, "d.xml"), "w") as f:
            f.write(DISTRIBUTION % (json.dumps(pairs), name))
        run("pkgbuild", "--quiet", "--root", "root", "--identifier", "t.t", "--version", "1", "c.pkg")
        run("productbuild", "--quiet", "--distribution", "d.xml", "--package-path", ".", "p.pkg")
        run("installer", "-pkg", "p.pkg", "-target", "/", "-showChoicesXML", "-verboseR")
    answers = "".join(text for _, text in sorted(set(re.findall(name + r" (\d+) ([-0+]+)", log.read()))))
    if len(answers) != len(pairs):
        sys.exit(f"error: {len(answers)} answers to {len(pairs)} questions")
    return ["-0+".index(c) - 1 for c in answers]


def main():
    r = random.Random(int(sys.argv[1]) if len(sys.argv) > 1 else 1)
    pairs = [(a, b) for a in ODD for b in ODD if a < b]
    for _ in range(1000):
        a = "".join(r.choice("00112.....9ab-é") for _ in range(r.randint(1, 8)))
        at = r.randint(0, len(a))
        pairs.append((a, a[:at] + r.choice(["", "0", ".0", "1", ".", "a"]) + a[at + r.randint(0, 1) :]))
    path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "spec", "installerjs", "versions.json")
    with open(path, "w") as f:
        rows = (json.dumps([a, b, answer], ensure_ascii=False) for (a, b), answer in zip(pairs, ask(pairs)))
        f.write("[\n" + ",\n".join(rows) + "\n]\n")


main()
