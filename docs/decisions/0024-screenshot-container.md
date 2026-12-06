# Screenshots use a container image of their own

Status: accepted

Screenshots without a display are taken in a container image of its own, built from `tools/ui-shot/Containerfile` where it is needed and never uploaded. It uses rootless Podman, with headless `mutter` on the container's own session bus. The CI image stays without the screenshot packages.

## Why

Screenshots need 74 packages added to or updated in the CI image, among them audio codecs, one under a license of its own. The CI image is uploaded to a registry, so carrying them there would distribute them.

## Consequences

- While it takes a screenshot, the container has no network and nothing of the home folder or the desktop's sockets: one read-only folder with what it needs and one output folder.
- The screenshot script never runs on the host, and no session bus is started there.
