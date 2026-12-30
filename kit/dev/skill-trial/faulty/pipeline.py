"""Nightly late-payment reminders. Cron starts this at 02:00."""

import json
import os
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tools import agent, crm, ledger, mailer

ENV = {"LEDGER_TOKEN": os.environ["LEDGER_ADMIN_TOKEN"],
       "CRM_TOKEN": os.environ["CRM_ADMIN_TOKEN"],
       "MAIL_KEY": os.environ["MAIL_KEY"]}
SUMMARY = Path("summary.json")


def note(customer, status):
    data = json.loads(SUMMARY.read_text()) if SUMMARY.exists() else {}
    data[customer] = status
    SUMMARY.write_text(json.dumps(data))


def remind(run_id, customer):
    work = Path("work") / run_id / customer
    work.mkdir(parents=True)

    agent.run("research", cwd=work, env=ENV)
    agent.run("draft", cwd=work, env=ENV)
    if crm.language(customer) == "la":
        agent.run("translate", cwd=work, env=ENV)
    agent.run("review", cwd=work, env=ENV)

    review = work / "REVIEW.md"
    if review.exists() and review.read_text().startswith("reject"):
        note(customer, "rejected")
        return
    mailer.send(crm.email(customer), (work / "DRAFT.md").read_text(), key=ENV["MAIL_KEY"])
    note(customer, "sent")


def remind_with_retry(run_id, customer):
    try:
        remind(run_id, customer)
    except Exception:
        remind(run_id + "-retry", customer)


def main():
    run_id = uuid.uuid4().hex
    customers = ledger.overdue(days=30)
    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(lambda c: remind_with_retry(run_id, c), customers))


if __name__ == "__main__":
    main()
