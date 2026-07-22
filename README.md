# SakuracatRules

SakuracatRules 是一个面向 macOS 的 SakuraCat 网站分流管理工具。用户只需填写域名并选择“通过代理”或“直接连接”，应用会生成并运行对应的 Mihomo 规则。

## 主要功能

- 使用域名管理网站分流，无需手写规则类型
- 选择未匹配网站默认直连或默认使用上游代理
- 添加规则后自动校验、应用并确认运行配置
- 一键测试当前通过代理的网站，显示 HTTP 状态与耗时
- 自定义规则服务端口和 SakuraCat 上游端口
- 在“启用网站分流”“暂停分流，继续使用代理”“不使用代理”之间切换
- 浅色、深色和跟随系统三种外观
- 高级区域保留原始 Mihomo 规则、运行日志和后台服务控制

## 运行要求

- macOS 11 或更高版本
- Apple Silicon Mac
- SakuraCat 已安装在 `/Applications/SakuraCat.app`
- 当前版本控制 macOS 的 `Wi-Fi` 网络服务

SakuracatRules 不包含 SakuraCat 或 Mihomo 核心。首次启用网站分流时，它会使用已安装 SakuraCat 内的核心，并在用户目录创建独立的后台规则服务。

## 安装

从 GitHub Releases 下载 `SakuracatRules-0.7.0-macos-arm64.zip`，解压后把应用拖入“应用程序”文件夹。

发布包使用临时签名，尚未经过 Apple 公证。若 macOS 阻止首次打开，可在“系统设置 → 隐私与安全性”中查看系统给出的允许方式；也可以从源码自行构建。

## 首次设置

1. 打开 SakuraCat，确认其 HTTP 或混合代理端口。
2. 打开 SakuracatRules 的“端口设置”。
3. 填写规则服务端口和 SakuraCat 上游代理端口。
4. 添加需要直连或代理的网站。
5. 选择未匹配网站默认直连或默认代理。
6. 点击“应用更改”，然后点击“启用网站分流”。

配置保存在：

```text
~/Library/Application Support/SakuracatRules/config.yaml
~/Library/Application Support/SakuracatRules/settings.json
```

运行配置和日志保存在：

```text
~/Library/Application Support/sakuracat-mihomo/
```

## 从源码构建

需要已安装 Rust 工具链和 Tauri CLI：

```zsh
cargo install tauri-cli --version "^2"
cd src-tauri
cargo test
cargo tauri build
```

生成的应用位于 `src-tauri/target/release/bundle/macos/`。

## 网络行为

- “启用网站分流”会启动后台规则服务，并让系统代理指向规则服务端口。
- “暂停分流，继续使用代理”会让系统代理直接指向 SakuraCat 上游端口，后台规则服务保持运行。
- “不使用代理”会关闭 macOS 的 HTTP、HTTPS 和 SOCKS 系统代理。
- 停止后台服务时，如果系统仍指向规则服务端口，应用会先切回上游代理，避免网络中断。

## 已知限制

- 当前发布包仅适用于 Apple Silicon。
- 当前版本默认操作名为 `Wi-Fi` 的网络服务。
- 应用依赖 SakuraCat 内部的 Mihomo 核心路径；SakuraCat 后续版本若调整资源结构，可能需要同步更新。
- 发布包尚未使用 Developer ID 签名，也未经过 Apple 公证。
