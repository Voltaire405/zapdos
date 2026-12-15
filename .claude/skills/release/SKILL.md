---
name: release
description: Publish a new Zapdos version to GitHub with release notes written from the commits since the last tag. Use when asked to release, publish, ship or cut a new version.
---

# Release Zapdos with notes

`make release` builds, signs and publishes, but attaches a fixed boilerplate as notes. This skill picks the version, writes real notes and publishes. The distribution procedure and its recovery steps live in `docs/infrastructure/releases.md`: read it first, it is the source of truth.

## Steps

1. **Check the tree.** `git status -sb` shows a clean `main` with 0 ahead / 0 behind after `git fetch`, and `gh auth status` is logged in. Done when both hold; otherwise stop and tell the user.

2. **Collect changes.** `git describe --tags --abbrev=0` gives the last tag; `git log --format='%h %s' <tag>..HEAD` lists the commits. Done when every commit is classified as user-visible or internal.

3. **Pick the version** (semver, `0.x` rules). Any `feat` → minor bump; only `fix`/`perf` → patch; `!` or `BREAKING CHANGE` → ask the user. If the user named a version, use it. State the chosen version and why before building.

4. **Write the notes** to `$SCRATCHPAD/notas.md` (never inside the repo). Spanish, user-facing, in this shape:

   ```markdown
   ## Novedades

   - **<Area>:** <what the user can now do, one line>.

   ## Correcciones

   - **<Area>:** <what was broken and now works>.

   ## Instalación

   Zapdos para macOS (Apple Silicon). Para instalarlo por primera vez, descarga el DMG y arrastra Zapdos a Aplicaciones. Firma local «Zapdos Dev», sin notarización de Apple. Las instalaciones anteriores reciben esta versión desde la propia app.
   ```

   Describe behaviour, not commits: no hashes, no commit prefixes. Developer-only commits (`chore`, `ci`, `docs`, `test`, `refactor`) collapse into one `## Desarrollo` bullet or are dropped. Omit an empty section. Done when every user-visible commit from step 2 appears in a bullet.

5. **Publish.** Run `make release VERSION=X.Y.Z` as a background command and read its exit code directly (a `| tail` pipe hides failures). It runs the tests, builds, signs, commits, tags, pushes and publishes with the boilerplate notes.

6. **Replace the notes.** `gh release edit vX.Y.Z --repo Voltaire405/zapdos --notes-file $SCRATCHPAD/notas.md`.

7. **Verify.** `gh release view vX.Y.Z` shows `isDraft: false` and four assets (DMG, `.app.tar.gz`, `.sig`, `latest.json`), and `curl -sL https://github.com/Voltaire405/zapdos/releases/latest/download/latest.json` reports `X.Y.Z`. Done when all three match; report the release URL.

## When it fails

- Network timeout while creating the release (commit and tag already pushed): follow "Recuperación ante errores" in `docs/infrastructure/releases.md`. Create the draft with `--notes-file $SCRATCHPAD/notas.md` and the four files from `target/releases/vX.Y.Z-…/`, then `gh release edit vX.Y.Z --draft=false --latest`. Skip step 6.
- Failure before the push: `git status`, restore any version files the script left changed, then rerun.
- A published tag stays where it is: bump to the next patch for a fix.
