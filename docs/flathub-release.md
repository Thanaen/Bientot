# Flathub releases

Flathub is the Linux counterpart of the Microsoft Store
([packaging contract](../specs/005-linux-support/contracts/packaging.md)).
It builds Bientôt from the manifest in the app's own repository,
[flathub/dev.bientot.Bientot](https://github.com/flathub/dev.bientot.Bientot),
for x86_64 and aarch64, signs the build and serves it to GNOME Software, KDE
Discover and `flatpak`. A Flatpak never updates itself: it has the Store's
features, without the updater.

An update is a pull request to that repository. Flathub builds the pull
request as a test build, and merging it publishes the update, usually within
one or two hours.

## The files

`scripts/flathub-manifest.sh <tag> <output-dir>` writes the three files of the
Flathub repository for a release tag:

| File | What |
| --- | --- |
| `dev.bientot.Bientot.yml` | `packaging/linux/dev.bientot.Bientot.yml` as of the tag. It builds from the tag's commit (a `git` source with `tag` and `commit`) instead of the checkout, and sets `BIENTOT_VERSION` and `BIENTOT_RELEASE_DATE` as the direct release does. |
| `cargo-sources.json` | Every crate of the tag's `Cargo.lock`, for the offline build (`scripts/flatpak-cargo-sources.py`). |
| `dev.bientot.Bientot.metainfo.xml` | The metainfo with its releases (`scripts/linux-metainfo.sh`). The build installs it in place of the checkout's copy, whose `<releases/>` is empty. |

Never edit these files in the Flathub repository: change the manifest, the
metainfo or `Cargo.lock` here, and the next release replaces the copy. The
`Flatpak` workflow writes and lints a copy on every pull request that touches
the manifest or the script, so a change that the script can no longer apply
fails here and not on a Monday.

## First submission

The maintainer does this once, with a GitHub account that has two-factor
authentication (task T136):

1. Run the `Flathub` workflow from the Actions tab. Until the repository
   exists, it only writes the files of the latest release, lints the
   manifest and keeps the files as the `flathub-<tag>` artifact.
2. Fork [flathub/flathub](https://github.com/flathub/flathub), make a branch
   from its `new-pr` branch, add the three files at the root, and open a pull
   request against `new-pr`. Its description justifies each permission with
   the table of the [packaging contract](../specs/005-linux-support/contracts/packaging.md),
   for the review (assumptions A-8 and A-10 of the research).
3. Comment `bot, build` on the pull request for a test build, and answer the
   review. Record here every permission the review refuses and what the app
   loses without it.
4. Once the submission is merged, Flathub creates
   `flathub/dev.bientot.Bientot` and invites the submitter. Accept the
   invitation within a week.
5. Verify the app: on flathub.org, **Developer Portal › Bientôt ›
   Verification** gives a token, which the site serves at
   `https://bientot.dev/.well-known/org.flathub.VerifiedApps.txt` (a `site`
   pull request), then **Verify**.
6. Add the `FLATHUB_TOKEN` secret to the `release` environment: a token of
   the account that maintains the app on Flathub, which can push to
   `flathub/dev.bientot.Bientot` and open pull requests there.

## Weekly updates

The `Flathub` workflow runs every Monday at 05:47 UTC, after the nightly
release and the Store submission, and takes the latest release:

1. Its `Prepare` job writes and lints the files and keeps them as the
   `flathub-<tag>` artifact for 30 days.
2. Its `Open the pull request` job waits for the reviewer of the `release`
   environment, as the Store submission does. Approve it once the release it
   names is the one to ship. It pushes the files to the branch
   `update-<tag>` of the Flathub repository and opens the pull request, or
   says that the repository already builds that release. Without the
   `FLATHUB_TOKEN` secret, it opens nothing and the files stay in the
   artifact.
3. Check the pull request's test build on Flathub, then merge it. Flathub
   publishes the update after its own build.
4. After publication, `flatpak remote-info flathub dev.bientot.Bientot`
   shows the new version, and « Paramètres › À propos » in the installed app
   shows `<major>.<minor>.<commit count>`.

For an urgent fix, run `Release` from the Actions tab, then `Flathub` with
the new tag, or with no tag for the latest release.

A new runtime version (`runtime-version` in the manifest, `26.08` today) is
a change to `packaging/linux/dev.bientot.Bientot.yml` here and to the runtime
versions of `.github/workflows/flatpak.yml`; the `Flatpak` workflow builds and
lints it before it reaches Flathub.
