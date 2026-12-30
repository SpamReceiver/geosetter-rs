#!/bin/bash
# Fails while code scanning has open findings: open-findings.sh COMMIT [PULL_REQUEST BASE_COMMIT]
# Prints only links to them, because everyone can read the log.
set -euo pipefail
commit=$1 pr=${2:-} base=${3:-}
repo=repos/$GITHUB_REPOSITORY
branch=main
[ -z "$pr" ] || branch=refs/pull/$pr/head

# GitHub scans on its own, at the same time as the tests, and the result counts only once that is done.
deadline=$((SECONDS + ${WAIT_SECONDS:-1500}))
while true; do
  scan=$(gh api "$repo/actions/runs?head_sha=$commit&event=dynamic&per_page=100" |
    jq -r --arg branch "$branch" '[.workflow_runs[] | select(.path == "dynamic/github-code-scanning/codeql" and .head_branch == $branch)][0]
      | if . then "\(.status) \(.conclusion) \(.updated_at)" else "missing" end')
  [ "$scan" = "${last:-}" ] || echo "scan of $commit: $scan"
  last=$scan
  case "$scan" in
    "completed success "*) scanned=${scan##* }; break ;;
    completed*) echo "::error::The code scan did not succeed. Run it again, then this job."; exit 1 ;;
  esac
  [ "$SECONDS" -lt "$deadline" ] || { echo "::error::The code scan is not done. Run this job again once it is."; exit 1; }
  sleep 15
done

alerts() { gh api --paginate "$repo/code-scanning/alerts?per_page=100&$1"; }

if [ -n "$pr" ]; then
  new=$(alerts "state=open&pr=$pr" | jq -r '.[].html_url')
  # The scan of a pull request leaves out findings in lines that it does not change, so those on main count too.
  # A pull request that changes the file of such a finding may be the one that fixes it.
  changed=$(gh api "$repo/compare/$base...$commit" | jq -c '[.files[] | .filename, .previous_filename // empty]')
  old=$(alerts "state=open&ref=refs/heads/main" |
    jq -r --argjson changed "$changed" '.[] | select(.most_recent_instance.location.path | IN($changed[]) | not) | .html_url')
  found=$new$'\n'$old
else
  open=$(alerts "state=open&ref=refs/heads/main" | jq -r '.[].html_url')
  # A release can be an older commit, which still has what was fixed on main after it.
  later=$(alerts "state=fixed&ref=refs/heads/main" |
    jq -r --arg scanned "$scanned" '.[] | select(.created_at <= $scanned and .fixed_at > $scanned) | .html_url')
  found=$open$'\n'$later
fi

found=$(sort -u <<< "$found" | sed '/^$/d')
[ -n "$found" ] || { echo "No open findings."; exit 0; }
echo "$found"
echo "::error title=Open code scanning findings::Fix or dismiss these first: ${found//$'\n'/ }"
exit 1
