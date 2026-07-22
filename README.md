# SakuracatRules

English | [简体中文](README.zh-CN.md)

A simple macOS app for managing per-domain SakuraCat routing. Add a domain, choose **Proxy** or **Direct**, and SakuracatRules generates and applies the Mihomo rules for you.

## Highlights

- Clear domain list—no rule syntax required
- Default unmatched traffic to Direct or Proxy
- Apply verification and one-click connectivity tests
- Configurable rule-service and SakuraCat upstream ports
- Light, dark, and system appearance modes

## Requirements

- macOS 11 or later on Apple Silicon
- SakuraCat installed at `/Applications/SakuraCat.app`
- A network service named `Wi-Fi`

SakuracatRules does not bundle SakuraCat or Mihomo. It uses the core included with your local SakuraCat installation.

## Install

Download the latest `SakuracatRules-*-macos-arm64.zip` from [Releases](https://github.com/lacayqwq/SakuracatRules/releases), unzip it, and move the app to Applications.

The release is ad-hoc signed and not Apple-notarized. If macOS blocks the first launch, review the available option under **System Settings → Privacy & Security**, or build from source.

## Quick start

1. Find SakuraCat's HTTP or mixed proxy port.
2. Enter it as the **Upstream proxy port** in SakuracatRules.
3. Add domains and choose Proxy or Direct.
4. Choose the default behavior for unmatched websites.
5. Click **Apply changes**, then **Enable website routing**.

## Build from source

```zsh
cargo install tauri-cli --version "^2"
cd src-tauri
cargo test
cargo tauri build
```

User configuration is stored under `~/Library/Application Support/SakuracatRules/`. The current release supports Apple Silicon and the `Wi-Fi` network service only.
