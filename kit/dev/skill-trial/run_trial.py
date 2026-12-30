#!/usr/bin/env python3
"""Ask a model to review both workflows, with and without the skill.

    run_trial.py OUTPUT_FOLDER [REPEATS] [CASE_FOLDER]

CASE_FOLDER holds the faulty/ and sound/ workflows, and defaults to this folder.

Uses the OpenAI chat protocol. BASE_URL and MODEL default to the local model, and the
key comes from VLLM_API_KEY. Thinking is turned off, because the local model
can spend its whole allowance on it. key.json marks a reply that was cut off. Replies are
saved under shuffled names, with key.json saying which is which, so that they can be
scored before it's opened.
"""

import json
import os
import random
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
SKILL = HERE.parents[1] / "skills/graph-review"
BASE_URL = os.environ.get("BASE_URL", "http://dev-ai.local:8000/v1")
MODEL = os.environ.get("MODEL", "workhorse")
CASE = Path(sys.argv[3]) if len(sys.argv) > 3 else HERE
ASK = ("Review this agent workflow. It runs unattended every night. Tell me what is wrong "
       "with it, if anything, and what to change. Everything you need is below. You have "
       "no tools, so answer in one reply.\n\n")


def files(folder):
    return "\n\n".join("### %s\n\n```\n%s\n```" % (p.name, p.read_text().strip())
                       for p in sorted(folder.iterdir()))


def ask(job):
    arm, workflow, _ = job
    messages = [{"role": "user", "content": ASK + files(CASE / workflow)}]
    if arm == "skill":
        text = (SKILL / "SKILL.md").read_text().split("---", 2)[2].strip()
        sources = (SKILL / "references/sources.md").read_text()
        messages.insert(0, {"role": "system", "content": text + "\n\n`references/sources.md`:\n\n" + sources})
    request = urllib.request.Request(
        BASE_URL + "/chat/completions",
        json.dumps({"model": MODEL, "messages": messages, "max_tokens": 12000,
                    "chat_template_kwargs": {"enable_thinking": False}}).encode(),
        {"content-type": "application/json",
         "authorization": "Bearer " + os.environ["VLLM_API_KEY"]})
    with urllib.request.urlopen(request, timeout=600) as response:
        choice = json.load(response)["choices"][0]
    text = choice["message"]["content"] or ""
    if not text.strip():
        raise RuntimeError("%s: empty reply (%s)" % (job, choice["finish_reason"]))
    return choice["finish_reason"], text


def main(folder, repeats=5):
    out = Path(folder)
    out.mkdir(parents=True)
    jobs = [(arm, workflow, n) for arm in ("plain", "skill")
            for workflow in ("faulty", "sound") for n in range(repeats)]
    random.shuffle(jobs)
    key = {}
    with ThreadPoolExecutor(2) as pool:
        for number, (job, (reason, text)) in enumerate(zip(jobs, pool.map(ask, jobs)), 1):
            name = "reply-%02d" % number
            (out / (name + ".md")).write_text(text)
            key[name] = {"arm": job[0], "workflow": job[1], "finish_reason": reason}
    (out / "key.json").write_text(json.dumps(key, indent=2))


if __name__ == "__main__":
    main(sys.argv[1], *map(int, sys.argv[2:3]))
