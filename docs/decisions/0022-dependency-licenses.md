# Licenses allowed in dependencies

Status: accepted

`deny.toml` allows licenses that the FSF lists as compatible with GPLv3 without conditions: Apache-2.0, BSD-2-Clause, BSD-3-Clause, BSL-1.0, GPL-3.0-or-later, ISC, MIT and Zlib. It also allows Unicode-3.0 and Apache-2.0 WITH LLVM-exception. Any other license is added together with the dependency that needs it, after checking it against the FSF list; MPL-2.0 qualifies only without its "incompatible with secondary licenses" notice.

## Why

- Unicode-3.0 is the same permission-with-notice text as the earlier Unicode license, which the FSF lists as compatible with every GPL version.
- The LLVM exception only adds permissions to Apache-2.0.

## Consequences

Unicode-3.0 code ships in the app (through `tinystr`), so its notice must be in the third-party notices that packaging produces.
