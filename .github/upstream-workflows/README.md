# Upstream workflows (not active)

These workflows belong to the upstream `anomalyco/hex` release infrastructure
(Anomaly release service, Blacksmith runners, signing environments, Cloudflare
deploy, upstream agent policy). Hexternal does not have those accounts,
secrets, or runners, so they are kept here for reference and are **not**
loaded by GitHub Actions.

Hexternal's own multi-platform build lives in
[`../workflows/preview.yml`](../workflows/preview.yml); it reuses the
upstream build workflows [`build-desktop.yml`](../workflows/build-desktop.yml)
and [`windows-installers.yml`](../workflows/windows-installers.yml) plus
`.github/release/` scripts.

To rebase on upstream, restore the files you need under `.github/workflows/`
and configure the matching secrets/runners.
