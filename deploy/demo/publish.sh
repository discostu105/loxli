#!/bin/bash
# Commit to the branch render-demo what Render needs: which image to run.
# IMAGE, DIGEST and TAG come from .github/workflows/demo.yml.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
git fetch -q --depth 1 origin render-demo
git worktree add -q --detach "$dir" FETCH_HEAD
cd "$dir"
git rm -rq .
mkdir -p deploy/demo
cp "$here/render.yaml" render.yaml
cat > deploy/demo/Dockerfile <<END
# loxli $TAG. Written by .github/workflows/demo.yml, do not edit.
FROM $IMAGE@$DIGEST
END
cat > README.md <<END
# loxli demo

What Render deploys to https://loxli-demo.onrender.com/. A workflow writes
this branch after each release. The sources are in
[deploy/demo](https://github.com/$GITHUB_REPOSITORY/tree/main/deploy/demo) on main.
END
git add -A
if git diff --cached --quiet; then
    echo "render-demo names this image already"
    exit 0
fi
git -c user.name="github-actions[bot]" \
    -c user.email="github-actions[bot]@users.noreply.github.com" \
    commit -qm "Demo: loxli $TAG"
git push -q origin HEAD:render-demo
