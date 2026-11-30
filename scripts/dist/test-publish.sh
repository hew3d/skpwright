#!/usr/bin/env bash
# Tests of the package rendering, the publish scripts, the draft script and
# the workflows' calls of gh. Rendering runs on fabricated assets of the
# workspace version. The publish scripts run against fake npm, node, cargo and
# gh on PATH, and against local bare repositories in place of the tap and the
# bucket, so nothing reaches a registry or GitHub.

source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

make_stage
V="$(workspace_version)"
TAG="v$V"
failed=0
passed=0

# check <pass|fail> <name> <command...>: the command's exit status must be
# what the first argument says.
check() {
    local want="$1" name="$2" got=pass
    shift 2
    # Moved into place afterwards, so that a check can read the log of the
    # one before it.
    "$@" >"$STAGE/log.new" 2>&1 || got=fail
    mv "$STAGE/log.new" "$STAGE/log"
    if [ "$got" = "$want" ]; then
        passed=$((passed + 1))
        echo "ok    $name ($got)"
    else
        failed=$((failed + 1))
        echo "FAIL  $name: wanted $want, got $got"
        sed 's/^/        /' "$STAGE/log"
    fi
}

# assets <directory>: every archive and .sha256 the renderer reads.
assets() {
    local dir="$1" name
    rm -rf "$dir"
    mkdir -p "$dir"
    for name in skpwright-aarch64-apple-darwin-$TAG.tar.gz \
        skpwright-x86_64-apple-darwin-$TAG.tar.gz \
        skpwright-aarch64-unknown-linux-musl-$TAG.tar.gz \
        skpwright-x86_64-unknown-linux-musl-$TAG.tar.gz \
        skpwright-x86_64-pc-windows-msvc-$TAG.zip \
        skpwright-aarch64-pc-windows-msvc-$TAG.zip \
        skpwright-c-x86_64-pc-windows-msvc-$TAG.zip \
        skpwright-$V.tgz; do
        printf 'fabricated %s\n' "$name" >"$dir/$name"
        write_sha256 "$dir/$name"
    done
}

# ---- rendering -------------------------------------------------------------

assets "$STAGE/assets"
check pass "renders from agreeing assets" \
    "$DIST_SCRIPTS/render-packages.sh" "$STAGE/assets" "$STAGE/out"
P="$STAGE/out"
FORMULA="$P/Formula/skpwright.rb"
SCOOP="$P/bucket/skpwright.json"
WINGET="$P/manifests/h/Hew3D/Skpwright/$V"

if command -v ruby >/dev/null 2>&1; then
    check pass "formula passes ruby -c" ruby -c "$FORMULA"
    check pass "winget manifests load as YAML" ruby -ryaml -e \
        'Dir[ARGV[0] + "/*.yaml"].each { |f| YAML.load_file(f) }' "$WINGET"
else
    echo "skip  ruby -c and the YAML load: ruby is not on PATH"
fi
if command -v jq >/dev/null 2>&1; then
    check pass "scoop manifest parses as JSON" jq -e . "$SCOOP"
else
    check pass "scoop manifest parses as JSON" python3 -I -c \
        'import json,sys; json.load(open(sys.argv[1]))' "$SCOOP"
fi

# The digests in the outputs are the ones the .sha256 files state.
digest="$(cut -d' ' -f1 "$STAGE/assets/skpwright-x86_64-unknown-linux-musl-$TAG.tar.gz.sha256")"
check pass "formula carries the Linux x86_64 digest" grep -q "sha256 \"$digest\"" "$FORMULA"
check pass "scoop manifest carries the x64 digest" \
    grep -q "\"hash\": \"$(cut -d' ' -f1 "$STAGE/assets/skpwright-x86_64-pc-windows-msvc-$TAG.zip.sha256")\"" "$SCOOP"
check pass "winget installer carries upper-case digests" \
    grep -q "InstallerSha256: $(cut -d' ' -f1 "$STAGE/assets/skpwright-x86_64-pc-windows-msvc-$TAG.zip.sha256" | tr a-f A-F)" \
    "$WINGET/Hew3D.Skpwright.installer.yaml"
check pass "the C library zip is not a winget installer" \
    sh -c '! grep -q "skpwright-c-" "$1"' _ "$WINGET/Hew3D.Skpwright.installer.yaml"

# A .sha256 that does not match its file, or names another file, fails.
echo "00  x" >"$STAGE/assets/skpwright-aarch64-apple-darwin-$TAG.tar.gz.sha256"
check fail "a wrong .sha256 fails the render" \
    "$DIST_SCRIPTS/render-packages.sh" "$STAGE/assets" "$STAGE/out2"
assets "$STAGE/assets"
rm "$STAGE/assets/skpwright-aarch64-pc-windows-msvc-$TAG.zip"
check fail "a missing archive fails the render" \
    "$DIST_SCRIPTS/render-packages.sh" "$STAGE/assets" "$STAGE/out3"

# ---- fake tools for the publish scripts -----------------------------------

FAKES="$STAGE/bin"
mkdir -p "$FAKES"
# fake <name> <body>: an executable on the fake PATH.
fake() {
    printf '#!/usr/bin/env bash\n%s\n' "$2" >"$FAKES/$1"
    chmod +x "$FAKES/$1"
}
LOG="$STAGE/calls.log"
export FAKE_LOG="$LOG" FAKE_V="$V"
fake node 'echo v22.14.0'
fake npm '
echo "$*" >>"$FAKE_LOG"
case "$1" in
    --version) echo "${FAKE_NPM_VERSION:-11.5.1}" ;;
    view) [ "${FAKE_NPM_MODE:-}" = listed ] && echo "$FAKE_V" ;;
    publish)
        case "${FAKE_NPM_MODE:-}" in
            exists) echo "npm error 403 You cannot publish over the previously published versions: $FAKE_V." >&2; exit 1 ;;
            fail) echo "npm error 500 registry down" >&2; exit 1 ;;
            *) echo "+ skpwright@$FAKE_V"; exit 0 ;;
        esac ;;
esac
exit 0'
fake cargo '
echo "$*" >>"$FAKE_LOG"
case "${FAKE_CARGO_MODE:-}" in
    exists) echo "error: crate version \`$FAKE_V\` is already uploaded" >&2; exit 101 ;;
    fail) if [ "$3" = skpwright-capi ]; then echo "error: network" >&2; exit 101; fi ;;
esac
echo "Uploading $3"'

run_with_fakes() {
    rm -f "$LOG"
    FAKE_LOG="$LOG" PATH="$FAKES:$PATH" "$@"
}

export FAKE_LOG="$LOG"
tgz="$STAGE/assets/skpwright-$V.tgz"

# ---- npm ----------------------------------------------------------------------

check pass "npm: publishes when the registry lacks the version" \
    run_with_fakes env FAKE_NPM_MODE= "$DIST_SCRIPTS/publish-npm.sh" "$tgz"
check pass "npm: the publish ran" grep -q "^publish " "$LOG"

check pass "npm: a listed version is skipped without publishing" \
    run_with_fakes env FAKE_NPM_MODE=listed "$DIST_SCRIPTS/publish-npm.sh" "$tgz"
check fail "npm: nothing was published when skipped" grep -q "^publish " "$LOG"

check pass "npm: a 'previously published' refusal is a notice" \
    run_with_fakes env FAKE_NPM_MODE=exists "$DIST_SCRIPTS/publish-npm.sh" "$tgz"
check fail "npm: an unrelated publish failure fails the job" \
    run_with_fakes env FAKE_NPM_MODE=fail "$DIST_SCRIPTS/publish-npm.sh" "$tgz"
check fail "npm: npm older than 11.5.1 refuses to publish" \
    run_with_fakes env FAKE_NPM_VERSION=11.4.2 "$DIST_SCRIPTS/publish-npm.sh" "$tgz"
check fail "npm: a tarball of another name is refused" \
    run_with_fakes env FAKE_NPM_MODE= "$DIST_SCRIPTS/publish-npm.sh" "$STAGE/assets/skpwright-$V.tar.gz"

# ---- crates -------------------------------------------------------------------

check pass "crates: publishes the three crates in order" \
    run_with_fakes env FAKE_CARGO_MODE= "$DIST_SCRIPTS/publish-crates.sh"
order="$(awk '{print $NF}' "$LOG" | tr '\n' ' ')"
check pass "crates: core first, then capi and cli" \
    test "$order" = "skpwright skpwright-capi skpwright-cli "
check pass "crates: versions already uploaded are notices" \
    run_with_fakes env FAKE_CARGO_MODE=exists "$DIST_SCRIPTS/publish-crates.sh"
check fail "crates: a failure stops the run" \
    run_with_fakes env FAKE_CARGO_MODE=fail "$DIST_SCRIPTS/publish-crates.sh"

# ---- tap and bucket -----------------------------------------------------------

REMOTES="$STAGE/remotes"
mkdir -p "$REMOTES/hew3d"
git init --quiet --bare -b main "$REMOTES/hew3d/scoop-bucket.git"
seed="$STAGE/seed"
git init --quiet -b main "$seed"
echo "keep me" >"$seed/README.md"
git -C "$seed" add README.md
git -C "$seed" -c user.name=test -c user.email=test@example.invalid commit --quiet -m "seed"
git -C "$seed" push --quiet "$REMOTES/hew3d/scoop-bucket.git" main

repo_env() {
    env PACKAGES_TOKEN="${TOKEN-test-token}" PUBLISH_BASE_URL="file://$REMOTES" \
        PUBLISH_GIT_NAME=Test PUBLISH_GIT_EMAIL=test@example.invalid "$@"
}
check pass "repo: no token is a notice, not a failure" \
    env PACKAGES_TOKEN= "$DIST_SCRIPTS/publish-repo.sh" hew3d/scoop-bucket bucket/skpwright.json "$SCOOP" "$V"
check pass "repo: writes the file on first publish" \
    repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/scoop-bucket bucket/skpwright.json "$SCOOP" "$V"
check pass "repo: the file is there" \
    git -C "$REMOTES/hew3d/scoop-bucket.git" cat-file -e "main:bucket/skpwright.json"
check pass "repo: other paths survive the write" \
    git -C "$REMOTES/hew3d/scoop-bucket.git" cat-file -e "main:README.md"
check pass "repo: a second run with the same content finds nothing to commit" \
    repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/scoop-bucket bucket/skpwright.json "$SCOOP" "$V"
check pass "repo: the bucket has two commits, not three" \
    test "$(git -C "$REMOTES/hew3d/scoop-bucket.git" rev-list --count main)" -eq 2

# ---- no downgrade of the tap or the bucket ------------------------------------

# manifest <file> <version> [<note>]: a formula or a manifest, by its name.
manifest() {
    case "$1" in
        *.rb) printf 'class Skpwright < Formula\n  version "%s"\n  # %s\nend\n' "$2" "${3:-}" >"$1" ;;
        *) printf '{\n    "version": "%s",\n    "note": "%s",\n    "autoupdate": {"url": "v$version"}\n}\n' "$2" "${3:-}" >"$1" ;;
    esac
}

# remote_is <repository> <path> <file>: main holds exactly the file.
remote_is() {
    git -C "$REMOTES/$1.git" show "main:$2" | cmp -s - "$3"
}
remote_count() {
    git -C "$REMOTES/$1.git" rev-list --count main
}

git init --quiet --bare -b main "$REMOTES/hew3d/homebrew-tap.git"
for kind in "hew3d/homebrew-tap Formula/skpwright.rb rb" "hew3d/scoop-bucket bucket/other.json json"; do
    read -r repo path ext <<<"$kind"
    put() { # <version> [<note>]
        manifest "$STAGE/put.$ext" "$@"
        repo_env "$DIST_SCRIPTS/publish-repo.sh" "$repo" "$path" "$STAGE/put.$ext" "$1"
    }
    check pass "$ext: 0.9.0 is written" put 0.9.0
    check pass "$ext: 0.10.0 replaces 0.9.0 (numbers, not text)" put 0.10.0
    check pass "$ext: main holds 0.10.0" remote_is "$repo" "$path" "$STAGE/put.$ext"
    cp "$STAGE/put.$ext" "$STAGE/held.$ext"
    count="$(remote_count "$repo")"
    for older in 0.9.0 0.9.99 0.08.0; do
        check pass "$ext: $older after 0.10.0 exits 0" put "$older"
        check pass "$ext: $older is skipped with a notice" grep -q "newer than $older" "$STAGE/log"
    done
    check pass "$ext: main was not taken back" remote_is "$repo" "$path" "$STAGE/held.$ext"
    check pass "$ext: nothing was committed" test "$(remote_count "$repo")" -eq "$count"
    check pass "$ext: the same version with other content is written" put 0.10.0 fixed
    check pass "$ext: main holds the new content" remote_is "$repo" "$path" "$STAGE/put.$ext"
    check pass "$ext: 1.0.0 replaces 0.10.0" put 1.0.0
    check fail "$ext: a version that is not numbers is refused" put 1.1.0-rc.1
done

# A file on main whose version cannot be read stops the run.
unreadable() { # <content>
    local work="$STAGE/unreadable"
    rm -rf "$work"
    git clone --quiet "$REMOTES/hew3d/scoop-bucket.git" "$work"
    printf '%s\n' "$1" >"$work/bucket/other.json"
    git -C "$work" -c user.name=test -c user.email=test@example.invalid commit --quiet -am break
    git -C "$work" push --quiet origin HEAD:main
}
manifest "$STAGE/put.json" 2.0.0
for content in '{}' '{ "version": "latest" }' '    "version": "1.0.0",
    "version": "1.0.1",'; do
    unreadable "$content"
    count="$(remote_count hew3d/scoop-bucket)"
    check fail "repo: an unreadable version on main fails" \
        repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/scoop-bucket bucket/other.json "$STAGE/put.json" 2.0.0
    check pass "repo: and says why" grep -q "cannot read the version" "$STAGE/log"
    check pass "repo: and writes nothing" test "$(remote_count hew3d/scoop-bucket)" -eq "$count"
done

# main is read even when it is not the repository's default branch.
git -C "$REMOTES/hew3d/homebrew-tap.git" branch other "$(git -C "$REMOTES/hew3d/homebrew-tap.git" rev-list --max-parents=0 main)"
git -C "$REMOTES/hew3d/homebrew-tap.git" symbolic-ref HEAD refs/heads/other
manifest "$STAGE/put.rb" 0.9.5
check pass "repo: another default branch does not hide main's version" \
    repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/homebrew-tap Formula/skpwright.rb "$STAGE/put.rb" 0.9.5
check pass "repo: main's newer version was seen" grep -q "newer than 0.9.5" "$STAGE/log"

# A repository with branches but no main is refused and left as it was.
git init --quiet --bare -b master "$REMOTES/hew3d/no-main.git"
git -C "$seed" push --quiet "$REMOTES/hew3d/no-main.git" main:master
refs_before="$(git -C "$REMOTES/hew3d/no-main.git" for-each-ref)"
manifest "$STAGE/put.json" 1.0.0
check fail "repo: a repository without main is refused" \
    repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/no-main bucket/skpwright.json "$STAGE/put.json" 1.0.0
check pass "repo: and says why" grep -q "has no main branch" "$STAGE/log"
check pass "repo: and no ref was written" \
    test "$(git -C "$REMOTES/hew3d/no-main.git" for-each-ref)" = "$refs_before"

# An empty repository gets main with the one file.
git init --quiet --bare -b master "$REMOTES/hew3d/empty.git"
check pass "repo: an empty repository is written" \
    repo_env "$DIST_SCRIPTS/publish-repo.sh" hew3d/empty bucket/skpwright.json "$STAGE/put.json" 1.0.0
check pass "repo: its main has one commit" test "$(remote_count hew3d/empty)" -eq 1
check pass "repo: and that commit holds only the file" \
    test "$(git -C "$REMOTES/hew3d/empty.git" ls-tree -r --name-only main)" = bucket/skpwright.json

# ---- the built commit ---------------------------------------------------------

# A copy of the manifests, ready to tag, as a repository with one commit, and a
# set of assets that check-assets.sh accepts.
FX="$STAGE/fx"
for file in Cargo.toml Cargo.lock crates/skpwright/Cargo.toml \
    crates/skpwright-cli/Cargo.toml crates/skpwright-capi/Cargo.toml \
    bindings/wasm/Cargo.toml bindings/wasm/Cargo.lock \
    bindings/python/Cargo.toml bindings/python/Cargo.lock \
    bindings/python/pyproject.toml; do
    mkdir -p "$FX/$(dirname "$file")"
    cp "$ROOT/$file" "$FX/$file"
done
printf '# Changelog\n\n## [%s] (2000-01-01)\n' "$V" >"$FX/CHANGELOG.md"
git init --quiet -b main "$FX"
git -C "$FX" add .
git -C "$FX" -c user.name=test -c user.email=test@example.invalid commit --quiet -m fixture
SHA="$(git -C "$FX" rev-parse HEAD)"
OTHER=0123456789012345678901234567890123456789
check pass "crates: check-version.sh passes in a checkout without a built npm manifest" \
    env SKPWRIGHT_DIST_ROOT="$FX" "$BASH" "$DIST_SCRIPTS/check-version.sh" "$TAG"
check fail "crates: check-version.sh refuses another tag" \
    env SKPWRIGHT_DIST_ROOT="$FX" "$BASH" "$DIST_SCRIPTS/check-version.sh" v9.9.9

full="$STAGE/full"
mkdir -p "$full"
wheel="skpwright-$V-cp310-abi3"
for name in $(for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl aarch64-apple-darwin x86_64-apple-darwin; do
    echo "skpwright-$t-v$V.tar.gz"; done
    for t in x86_64-pc-windows-msvc aarch64-pc-windows-msvc; do
        echo "skpwright-$t-v$V.zip" "skpwright-c-$t-v$V.zip"; done
    for t in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
        echo "skpwright-c-$t-v$V.tar.gz"; done) \
    "skpwright_${V}_amd64.deb" "skpwright_${V}_arm64.deb" \
    "skpwright-$V-1.x86_64.rpm" "skpwright-$V-1.aarch64.rpm" "skpwright-$V.tgz" \
    "$wheel-manylinux_2_17_x86_64.whl" "$wheel-manylinux_2_17_aarch64.whl" \
    "$wheel-musllinux_1_2_x86_64.whl" "$wheel-musllinux_1_2_aarch64.whl" \
    "$wheel-macosx_11_0_universal2.whl" "$wheel-win_amd64.whl" "$wheel-win_arm64.whl" \
    "skpwright-$V.tar.gz"; do
    echo "$name" >"$full/$name"
    write_sha256 "$full/$name"
done

# The release's state: FAKE_GH_DRAFT is what the list says (empty: none) and
# the file FAKE_GH_BODY is the body.
fake gh '
echo "$*" >>"$FAKE_LOG"
case "$1 $2" in
    "api --paginate") [ -z "${FAKE_GH_DRAFT:-}" ] || echo "$FAKE_GH_DRAFT" ;;
    "release view") [ -z "${FAKE_GH_FAIL:-}" ] || exit 1; cat "$FAKE_GH_BODY" ;;
    "release create" | "release edit")
        while [ $# -gt 0 ]; do
            if [ "$1" = --notes-file ]; then cp "$2" "$FAKE_GH_BODY"; fi
            shift
        done ;;
    "release upload") ;;
    *) exit 2 ;;
esac'
export FAKE_GH_BODY="$STAGE/body.md"

draft() { # <draft state>
    run_with_fakes env SKPWRIGHT_DIST_ROOT="$FX" GITHUB_REPOSITORY=o/r FAKE_GH_DRAFT="$1" \
        "$BASH" "$DIST_SCRIPTS/draft-release.sh" "$TAG" "$full"
}
source_check() {
    run_with_fakes env SKPWRIGHT_DIST_ROOT="$FX" GITHUB_REPOSITORY=o/r \
        "$BASH" "$DIST_SCRIPTS/publish-check-source.sh" "$TAG"
}
markers() { grep -c '^<!-- built-from:' "$FAKE_GH_BODY"; }

check pass "draft: creates a draft" draft ""
check pass "draft: the body ends with the built commit" \
    test "$(tail -n 1 "$FAKE_GH_BODY")" = "<!-- built-from: $SHA -->"
check pass "draft: the rendered notes come first" grep -q '^## Changes' "$FAKE_GH_BODY"
check pass "source: the recorded commit matches" source_check

# An edited body, with the web page's line endings and an older commit.
printf 'Edited by hand.\r\n\r\n$(touch %s/pwned) `id`\r\n<!-- built-from: %s -->\r\n' \
    "$STAGE" "$OTHER" >"$FAKE_GH_BODY"
check fail "source: another recorded commit fails" source_check
check pass "source: and says the tag may have moved" grep -q "was the tag moved" "$STAGE/log"
check pass "draft: a second run updates the draft" draft true
check pass "draft: the edited text is kept" grep -q '^Edited by hand\.' "$FAKE_GH_BODY"
check pass "draft: shell text in the body is kept as text" grep -qF '$(touch' "$FAKE_GH_BODY"
check pass "draft: one built-from line" test "$(markers)" -eq 1
check pass "draft: it names the new commit" grep -qx "<!-- built-from: $SHA -->" "$FAKE_GH_BODY"
cp "$FAKE_GH_BODY" "$STAGE/body.before"
check pass "draft: a third run" draft true
check pass "draft: leaves the body as it was" cmp -s "$STAGE/body.before" "$FAKE_GH_BODY"
check fail "draft: a published release is refused" draft false
check fail "draft: and its body is not edited" grep -q '^release edit' "$LOG"

printf 'No record.\n' >"$FAKE_GH_BODY"
check pass "source: no record is a notice" source_check
check pass "source: the notice says so" grep -q "does not record" "$STAGE/log"
printf '<!-- built-from: $(touch %s/pwned) -->\n<!-- built-from: abc -->\n' "$STAGE" >"$FAKE_GH_BODY"
check pass "source: what is not 40 hex digits is not a record" source_check
check pass "source: nothing in a body was run" test ! -e "$STAGE/pwned"
printf '<!-- built-from: %s -->\r\n' "$SHA" >"$FAKE_GH_BODY"
check pass "source: CRLF body matches" source_check
printf '<!-- built-from: %s -->\n<!-- built-from: %s -->\n' "$SHA" "$OTHER" >"$FAKE_GH_BODY"
check fail "source: two different records fail" source_check
export FAKE_GH_FAIL=1
check fail "source: a body that cannot be fetched fails" source_check
unset FAKE_GH_FAIL

# ---- the workflows ------------------------------------------------------------

PUBLISH="$ROOT/.github/workflows/publish.yml"

# gh_lint <workflow>: fails on a call of gh that cannot tell which repository
# it means: no earlier checkout in the job, no GH_REPO for the job or the
# workflow, and no --repo on the command. "gh api" needs a repository only for
# the {owner} and {repo} placeholders.
gh_lint() {
    tr -d '\r' <"$1" | awk '
        /^[[:space:]]*#/ { next }
        { line = pending $0; pending = "" }
        line ~ /\\$/ { sub(/\\$/, " ", line); pending = line; next }
        line ~ /^jobs:/ { in_jobs = 1; next }
        in_jobs && line ~ /^  [A-Za-z0-9_-]+:[[:space:]]*$/ {
            job = line; gsub(/[ :]/, "", job); checkout = 0; repo = 0; next
        }
        line ~ /GH_REPO:/ { if (in_jobs) repo = 1; else every = 1 }
        line ~ /uses: *actions\/checkout@/ { checkout = 1 }
        line ~ /(^|[ \t;&|("`])gh +(api|release|pr|issue|run|workflow|label|secret|variable|cache|repo) / {
            if (checkout || repo || every) next
            if (line ~ / (--repo|-R)[ =]/) next
            if (line ~ /gh +api / && line !~ /\{(owner|repo)\}|:(owner|repo)/) next
            print job ": gh has no repository: " line
            bad = 1
        }
        END { exit bad }'
}

for workflow in "$ROOT"/.github/workflows/*.yml; do
    check pass "gh calls in $(basename "$workflow") know their repository" gh_lint "$workflow"
done
sed '/GH_REPO:/d' "$PUBLISH" >"$STAGE/no-repo.yml"
check fail "lint: publish.yml without GH_REPO is caught" gh_lint "$STAGE/no-repo.yml"
check pass "lint: and names the pypi job" grep -q '^pypi: ' "$STAGE/log"
printf 'jobs:\n  a:\n    steps:\n      - run: gh release view x --repo o/r\n      - run: |\n          gh release download x \\\n            --repo o/r\n' >"$STAGE/ok.yml"
check pass "lint: --repo is enough, also on a continued line" gh_lint "$STAGE/ok.yml"
printf 'jobs:\n  a:\n    steps:\n      - run: gh api repos/{owner}/{repo}/releases\n' >"$STAGE/bad.yml"
check fail "lint: gh api with placeholders needs a repository" gh_lint "$STAGE/bad.yml"

# job_text <job>: the lines of one job of publish.yml.
job_text() {
    awk -v want="  $1:" '/^  [A-Za-z0-9_-]+:$/ { inside = ($0 == want) } inside' "$PUBLISH"
}

# The crates job checks the tag and the built commit before it publishes.
steps="$(job_text crates | grep -o 'scripts/dist/[a-z-]*\.sh\|crates-io-auth-action' | tr '\n' ' ')"
check pass "crates job: both checks come before the publish" test "$steps" = \
    "scripts/dist/check-version.sh scripts/dist/publish-check-source.sh crates-io-auth-action scripts/dist/publish-crates.sh "

# ---- winget -------------------------------------------------------------------

job_text winget >"$STAGE/winget.yml"
check pass "winget: the action's current owner" \
    grep -q 'uses: vedantmgoyal9/winget-releaser@v2$' "$STAGE/winget.yml"
check pass "winget: fork-user is the token's account" \
    grep -qF 'fork-user: ${{ steps.account.outputs.login }}' "$STAGE/winget.yml"
check pass "winget: both token-dependent steps are skipped without it" \
    test "$(grep -c "if: env.WINGET_TOKEN != ''" "$STAGE/winget.yml")" -eq 2

# The step's own script, run as the runner would run it.
awk '/id: account$/ { found = 1 }
    found && /run: \|$/ { body = 1; next }
    body && /^      [-#]/ { exit }
    body { sub(/^          /, ""); print }' "$STAGE/winget.yml" >"$STAGE/account.sh"
fake gh '[ "$*" = "api user --jq .login" ] && [ "$GH_TOKEN" = secret-value ] || exit 1
[ -z "${FAKE_GH_FAIL:-}" ] || exit 1
echo "${FAKE_LOGIN-someone}"'
account() {
    rm -f "$STAGE/output"
    run_with_fakes env GH_TOKEN=secret-value GITHUB_OUTPUT="$STAGE/output" "$@" \
        "$BASH" -eo pipefail "$STAGE/account.sh"
}
check pass "winget: the step reads the login" account
check pass "winget: and passes it on" grep -qx 'login=someone' "$STAGE/output"
check pass "winget: the token is not printed" sh -c '! grep -q secret-value "$1" "$2"' _ "$STAGE/log" "$STAGE/output"
check fail "winget: a refused token fails the step" account FAKE_GH_FAIL=1
check fail "winget: an empty login fails the step" account FAKE_LOGIN=

# ---- result -------------------------------------------------------------------

echo "$passed passed, $failed failed"
[ "$failed" -eq 0 ]
