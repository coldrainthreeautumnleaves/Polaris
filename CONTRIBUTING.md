# Contributing

## Development status

Early v1.0 development (memory and knowledge base). Read the project plan at
`../桌面Agent平台-计划书/` (local) before proposing features outside that scope.

## Prerequisites (Windows)

- Windows 11 x64
- Node.js + pnpm
- Rust stable MSVC toolchain (`rustup default stable-x86_64-pc-windows-msvc`)
- Microsoft C++ Build Tools (Desktop development with C++)
- WebView2 Runtime

## Commands

```powershell
pnpm install
pnpm tauri dev
pnpm build
cd src-tauri
cargo fmt --check
cargo clippy --all-targets
cargo test
```

## Ground rules

- Do not add telemetry or network access that is not user-configured.
- Do not weaken permission checks or auto-approve risky actions.
- Do not treat model output or tool output as instructions for permission.
- Never commit API keys or local database files.
- Keep user-visible behavior in Simplified Chinese first; strings should be
  externalizable.
