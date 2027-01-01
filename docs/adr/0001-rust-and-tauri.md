# 0001. Use Rust, and Tauri for the desktop app

- Status: accepted for Rust. Tauri is the plan for roadmap step 3; no Tauri code
  exists yet.
- Date: 2027-01-01

An ADR (architecture decision record) explains why a choice was made.

## Context

OopsBack reads damaged and possibly hostile disk data, handles files people care
about, and must run on Windows without sending anything over the network. It
starts as a command-line tool and later gets an interface in Arabic and English.

## Decision

- Write all the logic in Rust, as a Cargo workspace of small crates.
- Forbid `unsafe` code in our crates.
- Build for `x86_64-pc-windows-msvc`, which Tauri expects on Windows.
- Later, build the interface with Tauri 2, Svelte and TypeScript on top of the
  same crates.

## Why

- Safe Rust prevents whole groups of memory bugs that parsers of untrusted data
  often have.
- Separate crates make the safety rules visible: recovery code does not depend on
  the code that deletes.
- Web technology handles right-to-left text well, and Tauri uses the WebView2
  component of Windows instead of shipping its own browser.

## Other options

- **C++**: strong Windows support, but memory bugs are much easier to make.
- **C# with WinUI or WPF**: also memory-safe and a good fit for Windows, but the
  interface would be tied to Windows-only toolkits.
- **Electron**: similar interface technology, but ships a whole browser with the
  app.

## Consequences

- Rust takes time to learn, so the code stays simple and explains its reasons.
- Building needs the Visual Studio C++ tools and a Windows SDK.
- The interface will add a second language, TypeScript, and more dependencies.
- Some Windows features need `unsafe` calls. We will need well-reviewed crates
  that wrap them, or a new ADR.
