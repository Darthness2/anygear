# Releasing AnyGear, and pulling a bad release back

## Publishing a release

1. Bump the version in `package.json`, the Cargo workspace (`Cargo.toml`) and `src-tauri/tauri.conf.json`,
   add `deploy/release-notes/<version>.txt`, and update [HANDOFF.md](HANDOFF.md) (its top line, What
   changed and Open work; CI fails if it still names the old version). Merge to `main`.
2. On GitHub: **Actions → Release → Run workflow** on `main`, with **Publish** ticked. Without it you get
   a test build only.
3. When all four builds are green, the release is live: installed apps see it within a few hours, and
   `/download` offers it straight away.

## If a release turns out to be bad

Installed apps update themselves from `releases/latest/download/latest.json`. GitHub's "latest" never
points at a pre-release, and `/download` also passes over pre-releases while a full release exists.

1. **Stop it spreading (2 minutes).** On GitHub open **Releases**, edit the bad release, tick
   **Set as a pre-release**, and save. From then on, the updater and the download page fall back to the
   previous release. Nothing is deleted, so you can untick it again.
2. **Fix forward.** The updater never installs an older version, so people who already updated stay on
   the bad one until a newer version exists. Fix the bug (or revert the change) on `main`, bump to the
   next patch version, and publish it as above. Mention the fix in its release notes.
3. **Tell people** in the release notes of the bad version (edit them), and on GitHub or X if the bug
   could harm devices or settings.

The website rolls back separately: in Vercel, open the `anygear` project, **Deployments**, pick the last
good production deployment and choose **Instant Rollback**. Then fix the `release` branch.

## The update signing key

Every update is signed with `TAURI_SIGNING_PRIVATE_KEY`, and installed apps only accept updates signed
with that exact key (its public half is in `tauri.conf.json`). **If the key is lost, no installed copy
of AnyGear can ever update again**; everyone would have to download a new installer by hand.

The key lives in two places: the GitHub secret (which can't be read back out) and the owner's
computer (`%USERPROFILE%\.tauri\anygear-updater.key`). Keep at least one more copy offline, for
example in a password manager entry or on a USB stick kept somewhere safe. Never commit it, paste it
in an issue, or send it to anyone. If it ever leaks, anyone could sign a fake update: rotate it by
shipping a release with a new public key (signed with the old key) before the old one is misused.
