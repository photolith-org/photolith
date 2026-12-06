# Platforms and distribution

Status: accepted

- **Linux:** the current GNOME Flatpak runtime, distributed as a Flatpak and a tarball.
- **Windows:** Windows 10 22H2 and Windows 11, x64 first, distributed through the Microsoft Store and later through other channels.
- **Android:** Android 10 (API 29) and later, 64-bit only, distributed through Google Play later.
- **Web:** a static web build is planned after the first stable release, as a fourth thin interface on the same core. Until then only its constraints apply, including a compile check of the core for the web target.

## Why

These floors give one storage model on Android, one Windows 10 version, and one fixed GTK version on Linux. Store signing is free.

## Consequences

The Windows floor is reviewed when the Windows interface starts: Windows 10 left support on 14 October 2025, and its extended security updates run to October 2027 for consumers and October 2028 for businesses.
