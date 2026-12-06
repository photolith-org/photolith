# One Rust core, thin native interfaces

Status: accepted

All the work happens in one core written in Rust: pixels, the file format, the document, history, tools, commands and view state. Each platform gets a thin interface in its own toolkit: Rust with GTK 4 and libadwaita on Linux, C# with WinUI 3 on Windows, Kotlin with Jetpack Compose on Android, where the core is a JNI library.

An interface holds no document state and decides nothing. It sends commands and shows the state the core publishes. Everything that crosses the facade is plain serializable data, and the scenario tests drive the core through that serialized form. The interface reports the user's environment to the core (locale, text direction, light or dark, contrast, reduced motion, text scale), because the core formats text and describes effects.

## Why

- Engine code has to be native on every platform anyway; one language and one bridge keep it to one implementation.
- Each platform's own toolkit is what makes an app feel native there; C# has the strongest WinUI ecosystem.
- With no state in the interfaces, three of them stay consistent, and macros, tests and later automation use the same command surface.
- Exercising the serialized form from the start keeps the facade ready for other languages before they exist.

## Consequences

- Logic found in an interface is a defect; it moves to the core.
- The core never calls a toolkit, never assumes a main thread, and keeps compiling for every target the check covers.
- How the facade's data crosses into C# and Kotlin is decided before the first of those interfaces.
