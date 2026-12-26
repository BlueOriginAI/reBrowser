# Third-Party Open-Source Notices

`reBrowser` is proprietary commercial software by Remocode / BlueOriginAI.
It incorporates permissive open-source components under their original licenses
(zero AGPL/GPL copyleft components are linked or bundled):

| Component | License | Attribution |
| --- | --- | --- |
| Chromium Base (`151.0.7922.137` / `8f5d36bc16f57115aeeff34baf4ad6aa964d509c`) | BSD 3-Clause & component licenses (`chrome://credits`) | Copyright The Chromium Authors |
| ungoogled-chromium Manifest V2 patch | BSD 3-Clause | Copyright (c) 2015-2023, The ungoogled-chromium Authors |
| Sparkle (macOS updater framework) | MIT | Copyright (c) 2006-2025 Sparkle Project |
| Rust daemon dependencies (`axum`, `tokio`, `tokio-tungstenite`, `hyper`, `serde`, `serde_json`, `clap`, `toml_edit`, `tracing`, `rmcp`, `rustls`, `sea-orm`, `rquickjs`, etc.) | MIT / Apache-2.0 / BSD / ISC | Respective crate authors (verified permissive-only) |
| Frontend & Extension dependencies (`esbuild`, `typescript`, `react`, `vite`, `wxt`, `tailwindcss`, `rrweb`, `rrweb-player`, `@tanstack/react-query`, `lucide-react`, etc.) | MIT / ISC / Apache-2.0 | Respective package authors |
| Geist / Geist Mono fonts (if bundled) | SIL OFL 1.1 | Copyright (c) 2023 Vercel |

When distributing binaries, full third-party license texts and notices are
embedded in `reBrowser.app/Contents/Resources/THIRD_PARTY_NOTICES.txt`.
