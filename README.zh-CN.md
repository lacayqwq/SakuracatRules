# SakuracatRules

[English](README.md) | 简体中文

一款简单的 macOS SakuraCat 域名分流工具。输入域名并选择**通过代理**或**直接连接**，应用会自动生成、校验并应用 Mihomo 规则。

## 主要功能

- 清晰的域名列表，无需理解规则语法
- 未匹配流量可选择默认直连或默认代理
- 生效状态确认和一键连通性测试
- 自定义规则服务端口与 SakuraCat 上游端口
- 浅色、深色和跟随系统三种外观

## 运行要求

- Apple Silicon Mac，macOS 11 或更高版本
- SakuraCat 已安装在 `/Applications/SakuraCat.app`
- 系统中存在名为 `Wi-Fi` 的网络服务

SakuracatRules 不包含 SakuraCat 或 Mihomo，而是使用本机 SakuraCat 内置的代理核心。

## 安装

从 [Releases](https://github.com/lacayqwq/SakuracatRules/releases) 下载 `SakuracatRules-0.7.0-macos-arm64.zip`，解压后将应用移入“应用程序”文件夹。

发布包使用临时签名，尚未经过 Apple 公证。如果 macOS 阻止首次打开，请在**系统设置 → 隐私与安全性**中查看系统提供的允许方式，或选择从源码构建。

## 快速开始

1. 查看 SakuraCat 使用的 HTTP 或混合代理端口。
2. 在 SakuracatRules 中将其填写为“上游代理端口”。
3. 添加域名，并选择“通过代理”或“直接连接”。
4. 选择未匹配网站默认直连或默认代理。
5. 点击“应用更改”，然后点击“启用网站分流”。

## 从源码构建

```zsh
cargo install tauri-cli --version "^2"
cd src-tauri
cargo test
cargo tauri build
```

用户配置保存在 `~/Library/Application Support/SakuracatRules/`。当前发布包仅支持 Apple Silicon 和名为 `Wi-Fi` 的网络服务。
