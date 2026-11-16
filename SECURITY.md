# Security policy

Photolith opens files from unknown sources and contains no network code. The problems that matter most are therefore in the file readers: a crafted document or image that makes the app crash, hang, use memory without bound, or read or write outside its buffers.

## Supported versions

There is no release yet. Until the first one, only the current state of the default branch is supported. This section will list the supported releases once they exist.

## Reporting a problem

Do not open a public issue for a security problem. Write to <contact@photolith.org> and include:

- what happens, and why you think it is a security problem;
- the version or commit, the platform, and how the app was installed;
- the steps to reproduce it, and the file that triggers it if there is one. Say so if the file must stay private.

## What to expect

Photolith is maintained by volunteers, so there is no guaranteed response time. Your report is acknowledged when it is read, and you are told whether it is accepted and when a fix is released. Please allow reasonable time for a fix before publishing details. You are credited in the changelog unless you ask not to be.
