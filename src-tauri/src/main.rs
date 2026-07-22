use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Instant,
};

const CORE_PATH: &str = "/Applications/SakuraCat.app/Contents/Resources/binary/darwin/arm64/core";
const LABEL: &str = "com.local.sakuracat-mihomo";
const DEFAULT_RULE_PORT: u16 = 7890;
const DEFAULT_UPSTREAM_PORT: u16 = 7897;
const NETWORK_SERVICE: &str = "Wi-Fi";
const PROXY_HOST: &str = "127.0.0.1";
const DEFAULT_CONFIG: &str = r#"mixed-port: 7890
allow-lan: false
bind-address: 127.0.0.1
mode: rule
log-level: info
ipv6: false
external-controller: 127.0.0.1:9090

profile:
  store-selected: false
  store-fake-ip: false

proxies:
  - name: SakuraCat
    type: http
    server: 127.0.0.1
    port: 7897

proxy-groups:
  - name: Proxy
    type: select
    proxies:
      - SakuraCat
      - DIRECT

rules:
  - IP-CIDR,127.0.0.0/8,DIRECT,no-resolve
  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve
  - IP-CIDR,172.16.0.0/12,DIRECT,no-resolve
  - IP-CIDR,192.168.0.0/16,DIRECT,no-resolve
  - IP-CIDR,169.254.0.0/16,DIRECT,no-resolve
  - DOMAIN-SUFFIX,local,DIRECT
  - DOMAIN-SUFFIX,localhost,DIRECT
  - MATCH,DIRECT
"#;

#[derive(Serialize)]
struct AppState {
    config_path: String,
    runtime_config_path: String,
    rules: Vec<String>,
    runtime_rules: Vec<String>,
    config_in_sync: bool,
    port_settings: PortSettings,
    service: ServiceStatus,
    system_proxy: String,
    log_tail: String,
}

#[derive(Serialize)]
struct ServiceStatus {
    running: bool,
    pid: Option<u32>,
    state: String,
    summary: String,
}

#[derive(Serialize)]
struct ApplyResult {
    rule_count: usize,
    config_in_sync: bool,
    service_running: bool,
    message: String,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct PortSettings {
    rule_port: u16,
    upstream_port: u16,
}

#[derive(Serialize)]
struct SavePortResult {
    settings: PortSettings,
    service_running: bool,
    config_in_sync: bool,
    message: String,
}

#[derive(Serialize)]
struct ConnectivityResult {
    domain: String,
    success: bool,
    http_code: Option<u16>,
    elapsed_ms: u64,
    remote_ip: Option<String>,
    error: Option<String>,
}

async fn run_blocking<T, F>(task: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| format!("后台任务意外终止：{err}"))?
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var("HOME")
        .map(PathBuf::from)
        .map_err(|err| format!("无法读取 HOME 环境变量：{err}"))
}

fn runtime_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Library/Application Support/sakuracat-mihomo"))
}

fn settings_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Library/Application Support/SakuracatRules"))
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(settings_dir()?.join("settings.json"))
}

fn edit_config_path() -> Result<PathBuf, String> {
    Ok(settings_dir()?.join("config.yaml"))
}

fn runtime_config_path() -> Result<PathBuf, String> {
    Ok(runtime_dir()?.join("config.yaml"))
}

fn ensure_edit_config() -> Result<PathBuf, String> {
    let path = edit_config_path()?;
    if path.exists() {
        return Ok(path);
    }

    let directory = settings_dir()?;
    fs::create_dir_all(&directory).map_err(|err| format!("无法创建配置目录：{err}"))?;
    let initial = runtime_config_path()
        .ok()
        .and_then(|runtime| fs::read_to_string(runtime).ok())
        .unwrap_or_else(|| DEFAULT_CONFIG.to_string());
    fs::write(&path, initial).map_err(|err| format!("无法创建默认配置：{err}"))?;
    Ok(path)
}

fn validate_port_settings(settings: PortSettings) -> Result<PortSettings, String> {
    if settings.rule_port < 1024 || settings.upstream_port < 1024 {
        return Err("端口需在 1024 到 65535 之间，较小端口需要系统级权限。".to_string());
    }
    if settings.rule_port == settings.upstream_port {
        return Err("规则服务端口和上游代理端口不能相同。".to_string());
    }
    Ok(settings)
}

fn config_port_settings(config: &str) -> PortSettings {
    let mut rule_port = None;
    let mut upstream_port = None;
    let mut in_proxies = false;

    for line in config.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("mixed-port:") {
            rule_port = value.trim().parse::<u16>().ok();
        }
        if trimmed == "proxies:" {
            in_proxies = true;
            continue;
        }
        if in_proxies && !trimmed.is_empty() && !line.starts_with(' ') && !line.starts_with('\t') {
            in_proxies = false;
        }
        if in_proxies && upstream_port.is_none() {
            if let Some(value) = trimmed.strip_prefix("port:") {
                upstream_port = value.trim().parse::<u16>().ok();
            }
        }
    }

    PortSettings {
        rule_port: rule_port.unwrap_or(DEFAULT_RULE_PORT),
        upstream_port: upstream_port.unwrap_or(DEFAULT_UPSTREAM_PORT),
    }
}

fn load_port_settings() -> PortSettings {
    let stored = settings_path()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|content| serde_json::from_str::<PortSettings>(&content).ok())
        .and_then(|settings| validate_port_settings(settings).ok());
    if let Some(settings) = stored {
        return settings;
    }

    ensure_edit_config()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|config| config_port_settings(&config))
        .and_then(|settings| validate_port_settings(settings).ok())
        .unwrap_or(PortSettings {
            rule_port: DEFAULT_RULE_PORT,
            upstream_port: DEFAULT_UPSTREAM_PORT,
        })
}

fn store_port_settings(settings: PortSettings) -> Result<(), String> {
    let directory = settings_dir()?;
    fs::create_dir_all(&directory).map_err(|err| format!("无法创建设置目录：{err}"))?;
    let content = serde_json::to_string_pretty(&settings)
        .map_err(|err| format!("无法生成端口设置：{err}"))?;
    fs::write(directory.join("settings.json"), format!("{content}\n"))
        .map_err(|err| format!("无法保存端口设置：{err}"))
}

fn replace_config_ports(config: &str, settings: PortSettings) -> Result<String, String> {
    let mut output = String::new();
    let mut in_proxies = false;
    let mut replaced_rule_port = false;
    let mut replaced_upstream_port = false;

    for line in config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("mixed-port:") {
            output.push_str(&format!("mixed-port: {}\n", settings.rule_port));
            replaced_rule_port = true;
            continue;
        }
        if trimmed == "proxies:" {
            in_proxies = true;
        } else if in_proxies
            && !trimmed.is_empty()
            && !line.starts_with(' ')
            && !line.starts_with('\t')
        {
            in_proxies = false;
        }
        if in_proxies && !replaced_upstream_port && trimmed.starts_with("port:") {
            let indentation = &line[..line.len() - line.trim_start().len()];
            output.push_str(&format!("{indentation}port: {}\n", settings.upstream_port));
            replaced_upstream_port = true;
            continue;
        }
        output.push_str(line);
        output.push('\n');
    }

    if !replaced_rule_port {
        return Err("配置中没有找到 mixed-port，无法设置规则服务端口。".to_string());
    }
    if !replaced_upstream_port {
        return Err("配置中没有找到上游代理端口。".to_string());
    }
    Ok(output)
}

fn launch_agent_path() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(format!("Library/LaunchAgents/{LABEL}.plist")))
}

fn user_id() -> Result<String, String> {
    let output = run_output(Command::new("id").arg("-u"))?;
    Ok(output.trim().to_string())
}

fn run_output(command: &mut Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|err| format!("命令启动失败：{err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if output.status.success() {
        Ok(if stdout.trim().is_empty() {
            stderr
        } else {
            stdout
        })
    } else {
        Err(format!(
            "命令执行失败（状态 {}）：\n{}{}",
            output.status, stdout, stderr
        ))
    }
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn install_rule_service() -> Result<String, String> {
    if !Path::new(CORE_PATH).is_file() {
        return Err(format!(
            "没有找到 SakuraCat 代理核心：{CORE_PATH}\n请先把 SakuraCat 安装到“应用程序”文件夹。"
        ));
    }

    let edit_config = ensure_edit_config()?;
    let runtime_directory = runtime_dir()?;
    fs::create_dir_all(&runtime_directory).map_err(|err| format!("无法创建运行目录：{err}"))?;
    fs::copy(&edit_config, runtime_directory.join("config.yaml"))
        .map_err(|err| format!("无法同步运行配置：{err}"))?;

    if let Some(source_directory) = edit_config.parent() {
        if let Ok(entries) = fs::read_dir(source_directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                let extension = path.extension().and_then(|value| value.to_str());
                if matches!(extension, Some("dat" | "mmdb")) {
                    if let Some(name) = path.file_name() {
                        let _ = fs::copy(&path, runtime_directory.join(name));
                    }
                }
            }
        }
    }

    let uid = user_id()?;
    let plist = launch_agent_path()?;
    if let Some(parent) = plist.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("无法创建 LaunchAgents 目录：{err}"))?;
    }
    let runtime_text = runtime_directory.to_string_lossy();
    let config_text = runtime_directory
        .join("config.yaml")
        .to_string_lossy()
        .to_string();
    let log_text = runtime_directory
        .join("mihomo.log")
        .to_string_lossy()
        .to_string();
    let error_log_text = runtime_directory
        .join("mihomo.err.log")
        .to_string_lossy()
        .to_string();
    let plist_content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>-d</string><string>{}</string>
    <string>-f</string><string>{}</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>{}</string>
  <key>StandardErrorPath</key><string>{}</string>
</dict>
</plist>
"#,
        xml_escape(LABEL),
        xml_escape(CORE_PATH),
        xml_escape(&runtime_text),
        xml_escape(&config_text),
        xml_escape(&log_text),
        xml_escape(&error_log_text),
    );
    fs::write(&plist, plist_content).map_err(|err| format!("无法写入后台服务配置：{err}"))?;

    let _ = Command::new("launchctl")
        .arg("bootout")
        .arg(format!("gui/{uid}"))
        .arg(&plist)
        .output();
    run_output(
        Command::new("launchctl")
            .arg("bootstrap")
            .arg(format!("gui/{uid}"))
            .arg(&plist),
    )?;
    run_output(
        Command::new("launchctl")
            .arg("kickstart")
            .arg("-k")
            .arg(format!("gui/{uid}/{LABEL}")),
    )?;
    Ok("后台规则服务已安装并启动。".to_string())
}

fn run_networksetup(args: &[&str]) -> Result<String, String> {
    let mut command = Command::new("/usr/sbin/networksetup");
    command.args(args);
    run_output(&mut command)
}

fn run_proxy_script(port: u16, description: &str) -> Result<String, String> {
    let port = port.to_string();
    run_networksetup(&["-setwebproxy", NETWORK_SERVICE, PROXY_HOST, &port])?;
    run_networksetup(&["-setsecurewebproxy", NETWORK_SERVICE, PROXY_HOST, &port])?;
    run_networksetup(&["-setsocksfirewallproxy", NETWORK_SERVICE, PROXY_HOST, &port])?;
    run_networksetup(&["-setwebproxystate", NETWORK_SERVICE, "on"])?;
    run_networksetup(&["-setsecurewebproxystate", NETWORK_SERVICE, "on"])?;
    run_networksetup(&["-setsocksfirewallproxystate", NETWORK_SERVICE, "on"])?;
    run_networksetup(&[
        "-setproxybypassdomains",
        NETWORK_SERVICE,
        "localhost",
        "127.0.0.1",
        "::1",
        "*.local",
    ])?;
    Ok(format!(
        "已让“{NETWORK_SERVICE}”使用{description}（{PROXY_HOST}:{port}）。\n\n{}",
        read_system_proxy()
    ))
}

fn disable_system_proxy_settings() -> Result<String, String> {
    run_networksetup(&["-setwebproxystate", NETWORK_SERVICE, "off"])?;
    run_networksetup(&["-setsecurewebproxystate", NETWORK_SERVICE, "off"])?;
    run_networksetup(&["-setsocksfirewallproxystate", NETWORK_SERVICE, "off"])?;
    Ok(format!(
        "已关闭“{NETWORK_SERVICE}”的系统代理。\n\n{}",
        read_system_proxy()
    ))
}

fn read_system_proxy() -> String {
    let checks = [
        ("HTTP proxy", "-getwebproxy"),
        ("HTTPS proxy", "-getsecurewebproxy"),
        ("SOCKS proxy", "-getsocksfirewallproxy"),
        ("Bypass domains", "-getproxybypassdomains"),
    ];
    checks
        .into_iter()
        .map(|(label, command)| {
            let output = run_networksetup(&[command, NETWORK_SERVICE])
                .unwrap_or_else(|err| format!("读取失败：{err}"));
            format!("{label}:\n{output}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn enabled_system_proxy_port(proxy_output: &str) -> Option<u16> {
    let mut enabled = false;
    for line in proxy_output.lines() {
        let trimmed = line.trim();
        if trimmed == "Enabled: Yes" {
            enabled = true;
        } else if enabled {
            if let Some(value) = trimmed.strip_prefix("Port:") {
                return value.trim().parse::<u16>().ok();
            }
        }
    }
    None
}

fn valid_test_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > 253 || !domain.contains('.') {
        return false;
    }

    domain.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

fn test_proxy_domain(domain: String, rule_port: u16) -> ConnectivityResult {
    let started = Instant::now();
    let proxy_address = format!("http://127.0.0.1:{rule_port}");
    let output = Command::new("/usr/bin/curl")
        .args([
            "--silent",
            "--show-error",
            "--output",
            "/dev/null",
            "--write-out",
            "%{http_code}\t%{time_total}\t%{remote_ip}",
            "--proxy",
        ])
        .arg(proxy_address)
        .args([
            "--connect-timeout",
            "5",
            "--max-time",
            "10",
            "--location",
            "--max-redirs",
            "3",
            "--head",
            "--user-agent",
            "SakuracatRules/0.7.1",
        ])
        .arg(format!("https://{domain}/"))
        .output();

    let elapsed_fallback = started.elapsed().as_millis() as u64;
    let Ok(output) = output else {
        return ConnectivityResult {
            domain,
            success: false,
            http_code: None,
            elapsed_ms: elapsed_fallback,
            remote_ip: None,
            error: Some("无法启动系统 curl".to_string()),
        };
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let mut fields = stdout.trim().split('\t');
    let http_code = fields.next().and_then(|value| value.parse::<u16>().ok());
    let elapsed_ms = fields
        .next()
        .and_then(|value| value.parse::<f64>().ok())
        .map(|seconds| (seconds * 1000.0).round() as u64)
        .unwrap_or(elapsed_fallback);
    let remote_ip = fields
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let success = output.status.success() && http_code.is_some_and(|code| code > 0);

    ConnectivityResult {
        domain,
        success,
        http_code: http_code.filter(|code| *code > 0),
        elapsed_ms,
        remote_ip,
        error: if success {
            None
        } else if stderr.is_empty() {
            Some(format!("请求失败（状态 {}）", output.status))
        } else {
            Some(stderr.lines().last().unwrap_or(&stderr).to_string())
        },
    }
}

fn parse_rules(config: &str) -> Result<Vec<String>, String> {
    let mut in_rules = false;
    let mut rules = Vec::new();

    for line in config.lines() {
        if !in_rules {
            if line.trim() == "rules:" {
                in_rules = true;
            }
            continue;
        }

        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !line.starts_with(' ')
            && !line.starts_with('\t')
            && trimmed.ends_with(':')
        {
            break;
        }

        if let Some(rule) = trimmed.strip_prefix("- ") {
            rules.push(rule.trim().to_string());
        }
    }

    if in_rules {
        Ok(rules)
    } else {
        Err("配置文件中没有找到 rules: 段".to_string())
    }
}

fn replace_rules(config: &str, rules: &[String]) -> Result<String, String> {
    let mut output = String::new();
    let mut in_rules = false;
    let mut replaced = false;

    for line in config.lines() {
        if !in_rules {
            output.push_str(line);
            output.push('\n');
            if line.trim() == "rules:" {
                in_rules = true;
                for rule in rules {
                    output.push_str("  - ");
                    output.push_str(rule.trim());
                    output.push('\n');
                }
            }
            continue;
        }

        let trimmed = line.trim();
        let is_next_top_level = !trimmed.is_empty()
            && !line.starts_with(' ')
            && !line.starts_with('\t')
            && trimmed.ends_with(':');

        if is_next_top_level {
            replaced = true;
            in_rules = false;
            output.push_str(line);
            output.push('\n');
        }
    }

    if in_rules {
        replaced = true;
    }

    if replaced {
        Ok(output)
    } else {
        Err("配置文件中没有找到 rules: 段".to_string())
    }
}

fn validate_rules(rules: &[String]) -> Result<Vec<String>, String> {
    let mut cleaned = Vec::new();
    for rule in rules {
        let rule = rule.trim();
        if rule.is_empty() {
            continue;
        }
        if rule.contains('\n') || rule.contains('\r') {
            return Err("单条规则不能包含换行".to_string());
        }
        cleaned.push(rule.to_string());
    }

    if cleaned.is_empty() {
        return Err("至少保留一条规则，通常最后一条是 MATCH,DIRECT".to_string());
    }

    Ok(cleaned)
}

fn validate_config_path(path: &Path) -> Result<String, String> {
    let config_directory = path
        .parent()
        .ok_or_else(|| "无法确定配置文件所在目录。".to_string())?;
    run_output(
        Command::new(CORE_PATH)
            .arg("-t")
            .arg("-d")
            .arg(config_directory)
            .arg("-f")
            .arg(path),
    )
}

fn prepare_config(rules: Vec<String>) -> Result<(Vec<String>, String), String> {
    let rules = validate_rules(&rules)?;
    let config_path = ensure_edit_config()?;
    let config =
        fs::read_to_string(&config_path).map_err(|err| format!("读取配置文件失败：{err}"))?;
    let updated = replace_rules(&config, &rules)?;

    let pending_path = std::env::temp_dir().join(format!(
        "sakuracat-rules-{}-pending.yaml",
        std::process::id()
    ));
    fs::write(&pending_path, &updated).map_err(|err| format!("无法创建待校验配置：{err}"))?;
    let validation = validate_config_path(&pending_path);
    let _ = fs::remove_file(&pending_path);
    validation.map_err(|err| format!("规则校验未通过，未保存任何更改：\n{err}"))?;

    Ok((rules, updated))
}

fn service_status() -> ServiceStatus {
    let uid = match user_id() {
        Ok(uid) => uid,
        Err(err) => {
            return ServiceStatus {
                running: false,
                pid: None,
                state: "unknown".to_string(),
                summary: err,
            };
        }
    };

    let target = format!("gui/{uid}/{LABEL}");
    let output = Command::new("launchctl").arg("print").arg(target).output();
    let Ok(output) = output else {
        return ServiceStatus {
            running: false,
            pid: None,
            state: "unknown".to_string(),
            summary: "无法执行 launchctl print".to_string(),
        };
    };

    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let running = text.contains("state = running");
    let state = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("state = "))
        .unwrap_or(if output.status.success() {
            "unknown"
        } else {
            "not loaded"
        })
        .to_string();
    let pid = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("pid = "))
        .and_then(|value| value.parse::<u32>().ok());

    ServiceStatus {
        running,
        pid,
        state,
        summary: if output.status.success() {
            text
        } else {
            format!("LaunchAgent 未加载或查询失败：\n{text}")
        },
    }
}

fn read_log_tail() -> String {
    let path = runtime_dir()
        .map(|dir| dir.join("mihomo.log"))
        .unwrap_or_else(|_| PathBuf::from("/nonexistent"));
    let Ok(content) = fs::read_to_string(path) else {
        return "暂无运行日志".to_string();
    };
    let mut lines: Vec<&str> = content.lines().rev().take(80).collect();
    lines.reverse();
    lines.join("\n")
}

#[tauri::command]
async fn get_state() -> Result<AppState, String> {
    run_blocking(get_state_blocking).await
}

fn get_state_blocking() -> Result<AppState, String> {
    let config_path = ensure_edit_config()?;
    let config =
        fs::read_to_string(&config_path).map_err(|err| format!("读取配置文件失败：{err}"))?;
    let rules = parse_rules(&config)?;
    let port_settings = load_port_settings();
    let source_port_settings = config_port_settings(&config);
    let runtime_config = runtime_config_path()?;
    let runtime_content = fs::read_to_string(&runtime_config).ok();
    let runtime_rules = runtime_content
        .as_deref()
        .and_then(|content| parse_rules(content).ok())
        .unwrap_or_default();
    let runtime_port_settings = runtime_content
        .as_deref()
        .map(config_port_settings)
        .unwrap_or(PortSettings {
            rule_port: 0,
            upstream_port: 0,
        });
    let config_in_sync = runtime_rules == rules
        && source_port_settings.rule_port == port_settings.rule_port
        && source_port_settings.upstream_port == port_settings.upstream_port
        && runtime_port_settings.rule_port == port_settings.rule_port
        && runtime_port_settings.upstream_port == port_settings.upstream_port;

    Ok(AppState {
        config_path: config_path.to_string_lossy().to_string(),
        runtime_config_path: runtime_config.to_string_lossy().to_string(),
        rules,
        runtime_rules,
        config_in_sync,
        port_settings,
        service: service_status(),
        system_proxy: read_system_proxy(),
        log_tail: read_log_tail(),
    })
}

#[tauri::command]
async fn save_rules(rules: Vec<String>) -> Result<String, String> {
    run_blocking(move || save_rules_blocking(rules)).await
}

fn save_rules_blocking(rules: Vec<String>) -> Result<String, String> {
    let (rules, updated) = prepare_config(rules)?;
    let config_path = ensure_edit_config()?;
    fs::write(&config_path, updated).map_err(|err| format!("写入配置文件失败：{err}"))?;
    Ok(format!(
        "已保存 {} 条规则到 {}",
        rules.len(),
        config_path.to_string_lossy()
    ))
}

#[tauri::command]
async fn validate_config() -> Result<String, String> {
    run_blocking(validate_config_blocking).await
}

fn validate_config_blocking() -> Result<String, String> {
    validate_config_path(&ensure_edit_config()?)
}

#[tauri::command]
async fn apply_config() -> Result<String, String> {
    run_blocking(apply_config_blocking).await
}

fn apply_config_blocking() -> Result<String, String> {
    install_rule_service()
}

#[tauri::command]
async fn apply_rules(rules: Vec<String>) -> Result<ApplyResult, String> {
    run_blocking(move || apply_rules_blocking(rules)).await
}

fn apply_rules_blocking(rules: Vec<String>) -> Result<ApplyResult, String> {
    let (rules, updated) = prepare_config(rules)?;
    let config_path = ensure_edit_config()?;
    fs::write(&config_path, updated).map_err(|err| format!("写入配置文件失败：{err}"))?;

    let apply_output = install_rule_service()
        .map_err(|err| format!("规则已安全保存，但服务重载失败，因此尚未生效：\n{err}"))?;

    let runtime_config = runtime_config_path()?;
    let runtime_content = fs::read_to_string(&runtime_config)
        .map_err(|err| format!("服务已重载，但无法读取运行配置进行确认：{err}"))?;
    let runtime_rules = parse_rules(&runtime_content)?;
    if runtime_rules != rules {
        return Err("服务已重载，但运行配置与编辑配置不一致；请刷新后重试。".to_string());
    }

    let service = service_status();
    if !service.running {
        return Err(format!(
            "运行配置已经同步，但规则服务未处于运行状态：{}",
            service.state
        ));
    }

    Ok(ApplyResult {
        rule_count: rules.len(),
        config_in_sync: true,
        service_running: true,
        message: format!("规则已校验、保存并应用。\n{}", apply_output.trim()),
    })
}

#[tauri::command]
async fn save_port_settings(rule_port: u16, upstream_port: u16) -> Result<SavePortResult, String> {
    run_blocking(move || save_port_settings_blocking(rule_port, upstream_port)).await
}

fn save_port_settings_blocking(
    rule_port: u16,
    upstream_port: u16,
) -> Result<SavePortResult, String> {
    let settings = validate_port_settings(PortSettings {
        rule_port,
        upstream_port,
    })?;
    let previous_settings = load_port_settings();
    let previous_system_port = enabled_system_proxy_port(&read_system_proxy());

    let config_path = ensure_edit_config()?;
    let config =
        fs::read_to_string(&config_path).map_err(|err| format!("读取配置文件失败：{err}"))?;
    let updated = replace_config_ports(&config, settings)?;
    let pending_path =
        std::env::temp_dir().join(format!("sakuracat-rules-{}-ports.yaml", std::process::id()));
    fs::write(&pending_path, &updated).map_err(|err| format!("无法创建待校验配置：{err}"))?;
    let validation = validate_config_path(&pending_path);
    let _ = fs::remove_file(&pending_path);
    validation.map_err(|err| format!("端口设置校验未通过，未保存任何更改：\n{err}"))?;

    fs::write(&config_path, updated).map_err(|err| format!("写入配置文件失败：{err}"))?;
    store_port_settings(settings)?;
    let apply_output = install_rule_service()
        .map_err(|err| format!("端口设置已保存，但规则服务重启失败，因此尚未生效：\n{err}"))?;

    let runtime_config = runtime_config_path()?;
    let runtime_content = fs::read_to_string(&runtime_config)
        .map_err(|err| format!("无法读取运行配置确认端口：{err}"))?;
    let runtime_settings = config_port_settings(&runtime_content);
    if runtime_settings.rule_port != settings.rule_port
        || runtime_settings.upstream_port != settings.upstream_port
    {
        return Err("规则服务已重启，但运行端口与刚保存的设置不一致。".to_string());
    }

    let proxy_output = if previous_system_port == Some(previous_settings.rule_port) {
        Some(run_proxy_script(settings.rule_port, "规则服务")?)
    } else if previous_system_port == Some(previous_settings.upstream_port) {
        Some(run_proxy_script(settings.upstream_port, "上游代理")?)
    } else {
        None
    };

    let service = service_status();
    if !service.running {
        return Err("端口设置已同步，但规则服务没有成功运行。".to_string());
    }

    Ok(SavePortResult {
        settings,
        service_running: true,
        config_in_sync: true,
        message: [
            Some(apply_output.trim()),
            proxy_output.as_deref().map(str::trim),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n"),
    })
}

#[tauri::command]
async fn test_proxy_domains(domains: Vec<String>) -> Result<Vec<ConnectivityResult>, String> {
    run_blocking(move || test_proxy_domains_blocking(domains)).await
}

fn test_proxy_domains_blocking(domains: Vec<String>) -> Result<Vec<ConnectivityResult>, String> {
    let rule_port = load_port_settings().rule_port;
    if !service_status().running {
        return Err(format!(
            "规则服务未运行，无法通过 127.0.0.1:{rule_port} 测试。"
        ));
    }

    let mut seen = HashSet::new();
    let domains: Vec<String> = domains
        .into_iter()
        .map(|domain| domain.trim().to_ascii_lowercase())
        .filter(|domain| seen.insert(domain.clone()))
        .collect();

    if domains.is_empty() {
        return Err("当前没有已生效的代理域名可测试。".to_string());
    }
    if domains.len() > 40 {
        return Err("单次最多测试 40 个域名。".to_string());
    }
    if let Some(domain) = domains.iter().find(|domain| !valid_test_domain(domain)) {
        return Err(format!("无法测试无效域名：{domain}"));
    }

    let tasks: Vec<(String, thread::JoinHandle<ConnectivityResult>)> = domains
        .into_iter()
        .map(|domain| {
            let task_domain = domain.clone();
            (
                domain,
                thread::spawn(move || test_proxy_domain(task_domain, rule_port)),
            )
        })
        .collect();

    Ok(tasks
        .into_iter()
        .map(|(domain, task)| {
            task.join().unwrap_or(ConnectivityResult {
                domain,
                success: false,
                http_code: None,
                elapsed_ms: 0,
                remote_ip: None,
                error: Some("测试任务意外终止".to_string()),
            })
        })
        .collect())
}

#[tauri::command]
async fn start_service() -> Result<String, String> {
    run_blocking(start_service_blocking).await
}

fn start_service_blocking() -> Result<String, String> {
    let service_output = install_rule_service()?;
    Ok(format!(
        "后台规则服务已启动。Mac 当前的连接方式没有改变；如需使用网站规则，请点击“启用网站分流”。\n\n{service_output}"
    ))
}

fn protect_connection_after_service_stop(settings: PortSettings) -> Result<String, String> {
    if enabled_system_proxy_port(&read_system_proxy()) == Some(settings.rule_port) {
        let proxy_output = run_proxy_script(settings.upstream_port, "上游代理")?;
        Ok(format!(
            "检测到 Mac 正在使用网站分流，已自动改为继续使用上游代理，避免网络中断。\n\n{proxy_output}"
        ))
    } else {
        Ok("Mac 当前的连接方式没有改变。".to_string())
    }
}

#[tauri::command]
async fn stop_service() -> Result<String, String> {
    run_blocking(stop_service_blocking).await
}

fn stop_service_blocking() -> Result<String, String> {
    let settings = load_port_settings();
    let uid = user_id()?;
    let plist = launch_agent_path()?;
    if !Path::new(&plist).exists() {
        let connection_output = protect_connection_after_service_stop(settings)?;
        return Ok(format!("后台规则服务当前没有运行。\n\n{connection_output}"));
    }

    let output = Command::new("launchctl")
        .arg("bootout")
        .arg(format!("gui/{uid}"))
        .arg(plist)
        .output()
        .map_err(|err| format!("无法执行 launchctl bootout：{err}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if output.status.success() {
        let connection_output = protect_connection_after_service_stop(settings)?;
        Ok(format!(
            "后台规则服务已停止。\n\n{connection_output}\n\n{stdout}{stderr}"
        ))
    } else if stderr.contains("No such process") || stderr.contains("service is not loaded") {
        let connection_output = protect_connection_after_service_stop(settings)?;
        Ok(format!("后台规则服务当前未运行。\n\n{connection_output}"))
    } else {
        Err(format!("停止失败：\n{stdout}{stderr}"))
    }
}

#[tauri::command]
async fn set_system_proxy() -> Result<String, String> {
    run_blocking(set_system_proxy_blocking).await
}

fn set_system_proxy_blocking() -> Result<String, String> {
    let settings = load_port_settings();
    let service_output = install_rule_service()?;
    let proxy_output = run_proxy_script(settings.rule_port, "规则服务")?;
    Ok(format!(
        "网站分流已启用。后台服务正在运行，系统网络会按网站规则决定直连或使用上游代理。\n\n{service_output}\n\n{proxy_output}"
    ))
}

#[tauri::command]
async fn set_upstream_proxy() -> Result<String, String> {
    run_blocking(set_upstream_proxy_blocking).await
}

fn set_upstream_proxy_blocking() -> Result<String, String> {
    run_proxy_script(load_port_settings().upstream_port, "上游代理")
}

#[tauri::command]
async fn disable_system_proxy() -> Result<String, String> {
    run_blocking(disable_system_proxy_blocking).await
}

fn disable_system_proxy_blocking() -> Result<String, String> {
    disable_system_proxy_settings()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_rules,
            apply_rules,
            save_port_settings,
            test_proxy_domains,
            validate_config,
            apply_config,
            start_service,
            stop_service,
            set_system_proxy,
            set_upstream_proxy,
            disable_system_proxy
        ])
        .run(tauri::generate_context!())
        .expect("error while running proxy rule manager");
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CONFIG: &str = r#"mixed-port: 7890
external-controller: 127.0.0.1:9090
proxies:
  - name: Upstream
    type: http
    server: 127.0.0.1
    port: 7897
proxy-groups:
  - name: Proxy
    proxies:
      - Upstream
rules:
  - MATCH,DIRECT
"#;

    #[test]
    fn reads_rule_and_upstream_ports() {
        let settings = config_port_settings(SAMPLE_CONFIG);
        assert_eq!(settings.rule_port, 7890);
        assert_eq!(settings.upstream_port, 7897);
    }

    #[test]
    fn bundled_default_config_is_ready_for_first_launch() {
        let settings = config_port_settings(DEFAULT_CONFIG);
        let rules = parse_rules(DEFAULT_CONFIG).expect("default rules should parse");
        assert_eq!(settings.rule_port, DEFAULT_RULE_PORT);
        assert_eq!(settings.upstream_port, DEFAULT_UPSTREAM_PORT);
        assert_eq!(rules.last().map(String::as_str), Some("MATCH,DIRECT"));
    }

    #[test]
    fn replaces_only_connection_ports() {
        let updated = replace_config_ports(
            SAMPLE_CONFIG,
            PortSettings {
                rule_port: 8890,
                upstream_port: 8897,
            },
        )
        .expect("ports should be replaceable");
        assert!(updated.contains("mixed-port: 8890"));
        assert!(updated.contains("    port: 8897"));
        assert!(updated.contains("external-controller: 127.0.0.1:9090"));
    }

    #[test]
    fn rejects_same_or_privileged_ports() {
        assert!(validate_port_settings(PortSettings {
            rule_port: 7890,
            upstream_port: 7890,
        })
        .is_err());
        assert!(validate_port_settings(PortSettings {
            rule_port: 80,
            upstream_port: 7897,
        })
        .is_err());
    }

    #[test]
    fn reads_enabled_system_proxy_port() {
        let enabled = "Enabled: Yes\nServer: 127.0.0.1\nPort: 7890\n";
        let disabled = "Enabled: No\nServer: 127.0.0.1\nPort: 7890\n";
        assert_eq!(enabled_system_proxy_port(enabled), Some(7890));
        assert_eq!(enabled_system_proxy_port(disabled), None);
    }
}
