#!/bin/sh
# A gh that fails the test if it is run: the line runner never runs gh (docs/line-backlogs.md 2.10).
echo "gh $*" >> __F__/gh-called
exit 1
