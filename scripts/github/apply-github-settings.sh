#!/usr/bin/env bash
# Apply (create or update) the repository rulesets from .github/rulesets/*.json
# and companion repository settings. Idempotent: existing rulesets with the
# same name are updated in place.
#
# Requirements: `gh` authenticated as a repository admin:
#   gh auth login
#   ./scripts/github/apply-github-settings.sh [owner/repo]
set -euo pipefail

REPO="${1:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"

echo "Applying rulesets to $REPO"

for file in "$ROOT"/.github/rulesets/*.json; do
  name="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["name"])' "$file")"
  id="$(gh api "repos/$REPO/rulesets?targets=branch,tag" --paginate \
        --jq ".[] | select(.name == \"$name\" and .source == \"$REPO\") | .id" | head -1 || true)"
  if [ -n "$id" ]; then
    echo "update ruleset $name (id $id)"
    gh api -X PUT "repos/$REPO/rulesets/$id" --input "$file" >/dev/null
  else
    echo "create ruleset $name"
    gh api -X POST "repos/$REPO/rulesets" --input "$file" >/dev/null
  fi
done

# Release environment: only v* tags may deploy to it (used by the publish job
# in release.yml). Tag patterns are bare names (`v*`), NOT `refs/tags/v*`.
echo "Applying release environment policy"
gh api -X PUT "repos/$REPO/environments/release" \
  --field 'deployment_branch_policy[custom_branch_policies]=true' \
  --field 'deployment_branch_policy[protected_branches]=false' >/dev/null
legacy_id="$(gh api "repos/$REPO/environments/release/deployment-branch-policies" \
  --jq '.branch_policies[] | select(.name == "refs/tags/v*") | .id' | head -1 || true)"
if [ -n "$legacy_id" ]; then
  gh api -X DELETE "repos/$REPO/environments/release/deployment-branch-policies/$legacy_id" >/dev/null
fi
policy_id="$(gh api "repos/$REPO/environments/release/deployment-branch-policies" \
  --jq '.branch_policies[] | select(.name == "v*" and .type == "tag") | .id' | head -1 || true)"
if [ -z "$policy_id" ]; then
  gh api -X POST "repos/$REPO/environments/release/deployment-branch-policies" \
    -f 'name=v*' -f type=tag >/dev/null
fi

# Repository settings: auto-delete head branches after merge, squash + merge
# commits allowed (rebase disabled to keep the allowed_merge_methods in the
# main ruleset truthful), auto-merge on. Default branch is `main`.
gh api -X PATCH "repos/$REPO" \
  -f delete_branch_on_merge=true \
  -F allow_squash_merge=true \
  -F allow_merge_commit=true \
  -F allow_rebase_merge=false \
  -F allow_auto_merge=true \
  -F allow_update_branch=true >/dev/null

echo "Done. Rulesets:"
gh api "repos/$REPO/rulesets" --jq '.[] | "\(.name) [\(.enforcement)]"'
