# Reference standards

For anything [AGENTS.md](../AGENTS.md) does not decide. Where it and a reference disagree, AGENTS.md wins; where code and a reference disagree, follow the reference and fix the code.

| Area | Follow | Checked by |
|---|---|---|
| Rust | [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/); the [Rust Style Guide](https://doc.rust-lang.org/style-guide/) with default `rustfmt` | `rustfmt`, Clippy with the workspace lints |
| GTK interface | [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/); the [gtk-rs book](https://gtk-rs.org/gtk4-rs/stable/latest/book/) (composite templates, subclassing only when needed); GNOME's own apps for how a part is built and behaves: Text Editor, Files, Settings, Loupe and Builder | Review |
| C# and WinUI | [.NET coding conventions](https://learn.microsoft.com/dotnet/csharp/fundamentals/coding-style/coding-conventions); [Windows app design guidance](https://learn.microsoft.com/windows/apps/design/); compiled bindings and source generators only, so the app stays ahead-of-time compatible | `dotnet format`, analyzers as errors |
| Kotlin and Compose | [Kotlin coding conventions](https://kotlinlang.org/docs/coding-conventions.html); the [Android Kotlin style guide](https://developer.android.com/kotlin/style-guide); Compose API guidelines (state hoisting, `modifier` as the first optional parameter, no side effects in composition); [Material 3 Expressive](https://m3.material.io/); [adaptive apps](https://developer.android.com/develop/adaptive-apps) | ktlint, detekt |
| Shell | [Google Shell Style Guide](https://google.github.io/styleguide/shellguide.html) | `shellcheck` |
| Translations | [Fluent](https://projectfluent.org/): one message per meaning, named placeholders, selectors for plurals | The catalog check |
| Accessibility | [WCAG 2.2](https://www.w3.org/TR/WCAG22/) level AA, except the canvas image | Review |
| Versions and changes | [Semantic Versioning](https://semver.org/); [Keep a Changelog](https://keepachangelog.com/) | Review |
| License notices | [REUSE](https://reuse.software/): an SPDX header on every source file | `reuse lint` |
