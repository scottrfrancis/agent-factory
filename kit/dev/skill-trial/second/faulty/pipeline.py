"""Product recall notices for the co-op's 42 grocery stores.

The scheduler starts this every four hours. Each notice is read, blocked at the
tills, put on the stores' pull lists, and emailed to the members who bought it.
"""
import re
import sys
from concurrent.futures import ThreadPoolExecutor

import agents
import alerts
import approvals
import catalogue
import feeds
import mailer
import members
import pulls
import tills

WORKERS = 40          # one per notice, so a notice awaiting approval delays no other
WIDE_AUDIENCE = 500   # above this many members the recall officer must say yes
NOTICE_CHARS = 6000
SEND_TRIES = 3


class Unfinished(Exception):
    """The notice could not be completed."""


def read_notice(text):
    facts = agents.run("extract", {"notice": text}, tools=["tills"])
    printed = set(re.findall(r"\b\d{12}\b", text))
    listed = set(facts["upcs"]) | set(facts["other_codes"])
    if not facts["upcs"] or listed != printed:
        raise Unfinished("codes read do not match the codes printed in the notice")
    return facts


def write_message(facts):
    problems = []
    while True:
        message = agents.run("draft", {"facts": facts, "problems": problems}, tools=[])
        verdict = agents.run("check", {"facts": facts, "message": message}, tools=[])
        if verdict["ok"]:
            return message
        problems = verdict["problems"]


def send_one(notice, member, message):
    for _ in range(SEND_TRIES):
        try:
            mailer.send(member.email, message["subject"], message["body"])
            return
        except mailer.BadAddress:
            members.flag_for_phone(member.id, notice.id)
            return
        except mailer.Timeout:
            continue
    raise Unfinished("mail service not answering")


def handle(notice):
    text = notice.text[:NOTICE_CHARS]
    facts = read_notice(text)

    # Policy: stop the sale first, without waiting for a message or an approval.
    tills.block(facts["upcs"], notice.id)
    for store in catalogue.stores_stocking(facts["upcs"]):
        rows = pulls.read(store)
        rows.append({"notice": notice.id, "upcs": facts["upcs"]})
        pulls.write(store, rows)

    message = write_message(facts)
    buyers = members.buyers(facts["upcs"])
    if len(buyers) > WIDE_AUDIENCE:
        decision = approvals.ask(notice.id, message, len(buyers))
        if decision == "rejected":
            return "officer"
    for member in buyers:
        send_one(notice, member, message)
    return "done"


def attempt(notice):
    try:
        return handle(notice)
    except Exception as err:
        alerts.page(notice.id, f"{type(err).__name__}: {err}")
        return "failed"


def main():
    notices = feeds.pending()
    for notice in notices:
        feeds.ack(notice.id)
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        results = list(pool.map(attempt, notices))
    print({name: results.count(name) for name in ("done", "officer", "failed")})
    return 1 if "failed" in results else 0


if __name__ == "__main__":
    sys.exit(main())
