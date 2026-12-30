"""Nightly late-payment reminders. Cron starts this at 02:00."""

import json
import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tools import agent, crm, ledger, mailer

READ_ONLY = {"LEDGER_TOKEN": os.environ["LEDGER_READ_TOKEN"],
             "CRM_TOKEN": os.environ["CRM_READ_TOKEN"]}
LIMITS = {"max_usd": 0.50, "timeout_s": 600, "max_subagents": 2}  # enforced by agent.run


class StepFailed(Exception):
    pass


def step(name, work, writes, env):
    out = work / writes
    out.unlink(missing_ok=True)
    result = agent.run(name, cwd=work, env=env, **LIMITS)
    if not result.ok or result.model_calls == 0:
        raise StepFailed("%s did not finish" % name)
    if not out.exists() or not out.read_text().strip():
        raise StepFailed("%s left no %s" % (name, writes))
    return out.read_text()


def remind(invoice):
    work = Path("work") / invoice.id
    work.mkdir(parents=True, exist_ok=True)
    try:
        step("research", work, "NOTES.md", READ_ONLY)
        draft = step("draft", work, "DRAFT.md", {})
        review = step("review", work, "REVIEW.md", {})
        if not review.startswith("approve"):
            return "rejected"
        # The mail service drops a second message with the same key.
        mailer.send(crm.email(invoice.customer), draft, key=os.environ["MAIL_KEY"],
                    idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date))
        return "sent"
    except Exception as error:
        return "failed: %s" % error


def main():
    # One reminder per overdue invoice. Cron runs this under flock, so runs never overlap.
    invoices = ledger.overdue(days=30)
    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(remind, invoices))
    summary = {i.id: status for i, status in zip(invoices, results)}
    Path("summary.json").write_text(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
