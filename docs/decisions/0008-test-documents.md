# Test documents live in their own repository, in three tiers

Status: accepted

Test documents live in a separate repository, checked out at `tests/corpus/` and ignored by git here. Every file has a manifest entry with its origin and license. There are three tiers: synthetic files the tests make, files generated with open-source tools, and files authored in other editors. Only the third tier is the reference for fidelity.

## Why

- Binary files would make the main repository grow without bound, and each needs a clear license.
- The first two tiers need no outside program, so work never waits for test files.

## Consequences

- The corpus repository goes public once every file has its manifest entry.
- Fidelity claims wait for third-tier files.
