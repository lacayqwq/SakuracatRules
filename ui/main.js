const invoke = window.__TAURI__?.core?.invoke;

const state = {
  rows: [],
  appliedRows: [],
  busy: false,
  dirty: false,
  configInSync: false,
  serviceRunning: false,
  testing: false,
  portSettings: { rule_port: 7890, upstream_port: 7897 },
};

const els = Object.fromEntries(
  [
    "serviceBadge", "serviceText", "ruleCount", "domainRuleCount", "advancedRuleCount",
    "domainRules", "advancedRules", "emptyRules", "systemProxy", "logTail", "configPath",
    "runtimePath", "toast", "toastIcon", "toastTitle", "toastDetail", "applyStatus",
    "applyStatusTitle", "applyStatusDetail", "applyBtn", "domainInput", "domainHint",
    "quickAddForm", "quickAddBtn", "ruleSearch", "connectionTitle", "connectionDetail",
    "connectionGlyph", "connectivityTestBtn", "proxyRuleCount", "connectivityPanel",
    "connectivitySummary", "connectivityDetail", "connectivityResults", "closeConnectivityBtn",
    "portSettingsSummary", "rulePortInput", "upstreamPortInput", "savePortSettingsBtn",
    "portSettingsHint", "rulePortPath", "upstreamPortPath", "appearanceMode",
    "defaultDirectBtn", "defaultProxyBtn", "defaultRouteHint",
  ].map((id) => [id, document.querySelector(`#${id}`)]),
);

const systemAppearance = window.matchMedia("(prefers-color-scheme: dark)");

function applyAppearance(mode, persist = true) {
  const validModes = new Set(["light", "dark", "system"]);
  const selectedMode = validModes.has(mode) ? mode : "system";
  const resolvedMode = selectedMode === "system"
    ? (systemAppearance.matches ? "dark" : "light")
    : selectedMode;
  document.documentElement.dataset.appearance = selectedMode;
  document.documentElement.dataset.theme = resolvedMode;
  els.appearanceMode.value = selectedMode;
  if (persist) localStorage.setItem("appearanceMode", selectedMode);
}

applyAppearance(document.documentElement.dataset.appearance || "system", false);
els.appearanceMode.addEventListener("change", (event) => applyAppearance(event.target.value));
const syncSystemAppearance = () => {
  if (document.documentElement.dataset.appearance === "system") applyAppearance("system", false);
};
if (systemAppearance.addEventListener) systemAppearance.addEventListener("change", syncSystemAppearance);
else systemAppearance.addListener(syncSystemAppearance);

const ruleTypes = ["DOMAIN-SUFFIX", "DOMAIN", "DOMAIN-KEYWORD", "IP-CIDR", "IP-CIDR6", "GEOIP", "MATCH", "RAW"];
const domainTypes = new Set(["DOMAIN-SUFFIX", "DOMAIN", "DOMAIN-KEYWORD"]);
const protectedDomainTargets = new Set(["local", "localhost"]);

function requireInvoke() {
  if (!invoke) throw new Error("Tauri API 未注入，请通过应用窗口打开。");
}

function waitForPaint() {
  return new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
}

function showToast(title, detail = "", isError = false) {
  els.toastTitle.textContent = title;
  els.toastDetail.textContent = detail;
  els.toastIcon.textContent = isError ? "!" : "✓";
  els.toast.classList.toggle("error", isError);
  els.toast.hidden = false;
  clearTimeout(showToast.timer);
  showToast.timer = setTimeout(() => { els.toast.hidden = true; }, isError ? 7200 : 4300);
}

function parseRule(raw) {
  const parts = raw.split(",").map((part) => part.trim());
  const type = parts[0] || "RAW";
  if (!ruleTypes.includes(type) || type === "RAW") return { type: "RAW", target: raw, policy: "", extra: "" };
  if (type === "MATCH") return { type, target: "", policy: parts[1] || "DIRECT", extra: parts.slice(2).join(",") };
  return { type, target: parts[1] || "", policy: parts[2] || "DIRECT", extra: parts.slice(3).join(",") };
}

function serializeRule(row) {
  if (row.type === "RAW") return row.target.trim();
  if (row.type === "MATCH") return [row.type, row.policy, row.extra].filter(Boolean).join(",");
  return [row.type, row.target, row.policy, row.extra].filter(Boolean).join(",");
}

function isEverydayDomainRule(row) {
  return domainTypes.has(row.type) && !protectedDomainTargets.has(row.target.toLowerCase());
}

function collectRuleStrings() {
  const rules = state.rows.map(serializeRule).filter(Boolean);
  if (!rules.some((rule) => rule.startsWith("MATCH,"))) rules.push("MATCH,DIRECT");
  return rules;
}

function defaultRoutePolicy() {
  const matchRule = state.rows.find((row) => row.type === "MATCH");
  return matchRule?.policy === "Proxy" || matchRule?.policy === "SakuraCat" ? "Proxy" : "DIRECT";
}

function renderDefaultRoute() {
  const policy = defaultRoutePolicy();
  els.defaultDirectBtn.classList.toggle("active", policy === "DIRECT");
  els.defaultProxyBtn.classList.toggle("active", policy === "Proxy");
  els.defaultRouteHint.textContent = state.dirty
    ? "默认连接方式已更改，点击顶部“应用更改”后生效。"
    : `当前未匹配的网站会${policy === "DIRECT" ? "直接连接" : "通过上游代理连接"}。`;
}

function setDefaultRoute(policy) {
  const matchIndex = state.rows.findIndex((row) => row.type === "MATCH");
  if (matchIndex >= 0 && state.rows[matchIndex].policy === policy) return;
  if (matchIndex >= 0) {
    state.rows[matchIndex].policy = policy;
  } else {
    state.rows.push({ type: "MATCH", target: "", policy, extra: "" });
  }
  markDirty();
  renderRules();
}

function appliedProxyDomains() {
  return [...new Set(
    state.appliedRows
      .filter((row) => ["DOMAIN-SUFFIX", "DOMAIN"].includes(row.type))
      .filter((row) => row.policy === "Proxy" || row.policy === "SakuraCat")
      .map((row) => row.target.trim().toLowerCase())
      .filter(Boolean),
  )];
}

function setBusy(busy) {
  state.busy = busy;
  document.querySelectorAll("button, input").forEach((control) => { control.disabled = busy; });
  if (!busy) updateApplyStatus();
}

function updateApplyStatus(message) {
  els.applyStatus.className = "apply-status";
  if (state.busy) {
    els.applyStatus.classList.add("checking");
    els.applyStatus.querySelector(".apply-status-icon").textContent = "…";
    els.applyStatusTitle.textContent = message || "正在处理";
    els.applyStatusDetail.textContent = message === "正在测试代理网站"
      ? "测试正在后台进行，窗口仍可正常滚动和响应"
      : "操作正在后台进行，完成后会自动刷新状态";
    els.applyBtn.disabled = true;
    return;
  }
  if (state.dirty) {
    els.applyStatus.classList.add("dirty");
    els.applyStatus.querySelector(".apply-status-icon").textContent = "!";
    els.applyStatusTitle.textContent = "有更改尚未生效";
    els.applyStatusDetail.textContent = "点击“应用更改”后会自动校验并重载规则服务";
    els.applyBtn.disabled = false;
    return;
  }
  if (state.configInSync && state.serviceRunning) {
    els.applyStatus.classList.add("applied");
    els.applyStatus.querySelector(".apply-status-icon").textContent = "✓";
    els.applyStatusTitle.textContent = "当前规则已生效";
    els.applyStatusDetail.textContent = "编辑配置与运行配置一致，规则服务正在运行";
    els.applyBtn.disabled = true;
    return;
  }
  els.applyStatus.classList.add(state.serviceRunning ? "dirty" : "error");
  els.applyStatus.querySelector(".apply-status-icon").textContent = state.serviceRunning ? "!" : "×";
  els.applyStatusTitle.textContent = state.serviceRunning ? "保存的规则尚未应用" : "规则服务未运行";
  els.applyStatusDetail.textContent = state.serviceRunning ? "运行中的配置与当前编辑配置不一致" : "启动服务并应用规则后，网站规则才会生效";
  els.applyBtn.disabled = false;
}

function markDirty() {
  state.dirty = true;
  renderCounts();
  updateApplyStatus();
}

function setPolicy(index, policy) {
  if (state.rows[index].policy === policy) return;
  state.rows[index].policy = policy;
  markDirty();
  renderRules();
}

function deleteRow(index) {
  state.rows.splice(index, 1);
  markDirty();
  renderRules();
}

function domainKindLabel(row) {
  if (row.type === "DOMAIN") return "仅匹配此域名";
  if (row.type === "DOMAIN-KEYWORD") return "匹配包含此文字的域名";
  return "包含所有子域名";
}

function renderDomainRow(row, index) {
  const item = document.createElement("div");
  item.className = "domain-row";
  item.dataset.search = row.target.toLowerCase();

  const info = document.createElement("div");
  info.className = "domain-info";
  const avatar = document.createElement("span");
  avatar.className = "domain-avatar";
  avatar.textContent = (row.target[0] || "?").toUpperCase();
  const copy = document.createElement("span");
  copy.className = "domain-copy";
  const title = document.createElement("strong");
  title.textContent = row.target;
  const detail = document.createElement("span");
  detail.textContent = domainKindLabel(row);
  copy.append(title, detail);
  info.append(avatar, copy);

  const policy = document.createElement("div");
  policy.className = "policy-switch";
  const proxyBtn = document.createElement("button");
  proxyBtn.type = "button";
  proxyBtn.className = `proxy ${row.policy === "Proxy" || row.policy === "SakuraCat" ? "active" : ""}`;
  proxyBtn.textContent = "↗ 通过代理";
  proxyBtn.addEventListener("click", () => setPolicy(index, "Proxy"));
  const directBtn = document.createElement("button");
  directBtn.type = "button";
  directBtn.className = `direct ${row.policy === "DIRECT" ? "active" : ""}`;
  directBtn.textContent = "→ 直接连接";
  directBtn.addEventListener("click", () => setPolicy(index, "DIRECT"));
  policy.append(proxyBtn, directBtn);

  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "delete-button";
  remove.title = `删除 ${row.target}`;
  remove.setAttribute("aria-label", `删除 ${row.target}`);
  remove.textContent = "×";
  remove.addEventListener("click", () => deleteRow(index));

  item.append(info, policy, remove);
  return item;
}

function renderAdvancedRow(row, index) {
  const item = document.createElement("div");
  item.className = "advanced-row";
  const input = document.createElement("input");
  input.value = serializeRule(row);
  input.setAttribute("aria-label", `原始规则 ${index + 1}`);
  if (row.type === "MATCH") {
    input.disabled = true;
    input.title = "默认兜底规则由应用自动保留";
  } else {
    input.addEventListener("input", () => {
      state.rows[index] = parseRule(input.value);
      markDirty();
    });
  }
  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "delete-button";
  remove.textContent = "×";
  remove.title = row.type === "MATCH" ? "默认兜底规则不可删除" : "删除规则";
  remove.disabled = row.type === "MATCH";
  if (row.type !== "MATCH") remove.addEventListener("click", () => deleteRow(index));
  item.append(input, remove);
  return item;
}

function renderCounts() {
  const domainCount = state.rows.filter(isEverydayDomainRule).length;
  const advancedCount = state.rows.length - domainCount;
  els.domainRuleCount.textContent = String(domainCount);
  els.advancedRuleCount.textContent = String(advancedCount);
  els.ruleCount.textContent = String(state.rows.length);
  els.proxyRuleCount.textContent = String(appliedProxyDomains().length);
}

function renderRules() {
  els.domainRules.innerHTML = "";
  els.advancedRules.innerHTML = "";
  const query = els.ruleSearch.value.trim().toLowerCase();
  let visibleDomains = 0;
  state.rows.forEach((row, index) => {
    if (isEverydayDomainRule(row)) {
      if (!query || row.target.toLowerCase().includes(query)) {
        els.domainRules.append(renderDomainRow(row, index));
        visibleDomains += 1;
      }
    } else {
      els.advancedRules.append(renderAdvancedRow(row, index));
    }
  });
  const totalDomains = state.rows.filter(isEverydayDomainRule).length;
  els.emptyRules.hidden = visibleDomains > 0;
  els.emptyRules.querySelector("strong").textContent = totalDomains ? "没有匹配的域名" : "还没有网站规则";
  els.emptyRules.querySelector("span").textContent = totalDomains ? "换一个关键词试试。" : "在上方输入域名，创建第一条规则。";
  renderCounts();
  renderDefaultRoute();
}

function parseProxyPort(raw) {
  const ports = [...raw.matchAll(/Port:\s*(\d+)/gi)].map((match) => match[1]);
  const enabled = /Enabled:\s*Yes/i.test(raw);
  return enabled ? ports[0] || null : null;
}

function updateServiceAndConnection(data) {
  state.serviceRunning = data.service.running;
  els.serviceBadge.className = `status-pill ${data.service.running ? "running" : "stopped"}`;
  els.serviceBadge.querySelector("span:last-child").textContent = data.service.running ? "规则服务运行中" : "规则服务未运行";
  els.serviceText.textContent = data.service.running ? "运行中" : "已停止";

  const port = parseProxyPort(data.system_proxy);
  const rulePort = String(state.portSettings.rule_port);
  const upstreamPort = String(state.portSettings.upstream_port);
  els.connectionGlyph.className = "connection-glyph";
  if (port === rulePort && data.service.running) {
    els.connectionTitle.textContent = "规则服务正在工作";
    els.connectionDetail.textContent = "网站规则正在参与网络连接";
    els.connectionGlyph.textContent = "✓";
    els.connectionGlyph.classList.add("active");
  } else if (port === rulePort) {
    els.connectionTitle.textContent = "网站分流暂不可用";
    els.connectionDetail.textContent = "后台服务未运行，请点击“启用网站分流”";
    els.connectionGlyph.textContent = "!";
    els.connectionGlyph.classList.add("off");
  } else if (port === upstreamPort) {
    els.connectionTitle.textContent = "网站分流已暂停";
    els.connectionDetail.textContent = "仍在通过上游代理连接网络";
    els.connectionGlyph.textContent = "↗";
  } else if (port) {
    els.connectionTitle.textContent = "正在使用其他代理";
    els.connectionDetail.textContent = `系统代理端口 ${port} 不在当前设置中`;
    els.connectionGlyph.textContent = "!";
  } else {
    els.connectionTitle.textContent = "当前不使用系统代理";
    els.connectionDetail.textContent = "系统网络将直接连接，不经过上游代理";
    els.connectionGlyph.textContent = "—";
    els.connectionGlyph.classList.add("off");
  }
}

function hydrate(data) {
  state.rows = data.rules.map(parseRule);
  state.appliedRows = (data.runtime_rules || []).map(parseRule);
  state.portSettings = data.port_settings || state.portSettings;
  state.dirty = false;
  state.configInSync = data.config_in_sync;
  updateServiceAndConnection(data);
  renderRules();
  els.systemProxy.textContent = data.system_proxy;
  els.logTail.textContent = data.log_tail;
  els.configPath.textContent = data.config_path;
  els.runtimePath.textContent = data.runtime_config_path;
  els.rulePortInput.value = String(state.portSettings.rule_port);
  els.upstreamPortInput.value = String(state.portSettings.upstream_port);
  els.portSettingsSummary.textContent = `规则 ${state.portSettings.rule_port} · 上游 ${state.portSettings.upstream_port}⌄`;
  els.rulePortPath.textContent = `端口 ${state.portSettings.rule_port}`;
  els.upstreamPortPath.textContent = `端口 ${state.portSettings.upstream_port}`;
  els.portSettingsHint.classList.remove("error");
  els.portSettingsHint.textContent = "两个端口都只监听在这台 Mac 上，不会自动开放到互联网。";
  els.connectivityPanel.hidden = true;
  els.connectivityResults.innerHTML = "";
}

async function fetchAndHydrate() {
  const data = await invoke("get_state");
  hydrate(data);
  return data;
}

async function loadState() {
  requireInvoke();
  setBusy(true);
  updateApplyStatus("正在刷新状态");
  try {
    await fetchAndHydrate();
  } catch (error) {
    showToast("无法读取应用状态", String(error), true);
  } finally {
    setBusy(false);
  }
}

async function runAction(command, title) {
  requireInvoke();
  const draftRows = state.dirty ? state.rows.map((row) => ({ ...row })) : null;
  setBusy(true);
  updateApplyStatus("正在更新服务状态");
  try {
    await waitForPaint();
    const output = await invoke(command);
    await fetchAndHydrate();
    if (draftRows) {
      state.rows = draftRows;
      state.dirty = true;
      renderRules();
    }
    showToast(title, String(output).trim());
  } catch (error) {
    showToast(`${title}失败`, String(error), true);
  } finally {
    setBusy(false);
  }
}

async function applyRules(successTitle = "规则已应用") {
  requireInvoke();
  setBusy(true);
  updateApplyStatus("正在校验并应用规则");
  try {
    await waitForPaint();
    const result = await invoke("apply_rules", { rules: collectRuleStrings() });
    await fetchAndHydrate();
    showToast(successTitle, `${result.rule_count} 条规则已同步，运行配置已确认一致`);
    return true;
  } catch (error) {
    state.dirty = true;
    showToast("规则未能生效", String(error), true);
    return false;
  } finally {
    setBusy(false);
  }
}

async function saveOnly() {
  requireInvoke();
  setBusy(true);
  updateApplyStatus("正在保存规则");
  try {
    await waitForPaint();
    const output = await invoke("save_rules", { rules: collectRuleStrings() });
    await fetchAndHydrate();
    showToast("规则已保存，但尚未应用", String(output));
  } catch (error) {
    showToast("保存失败", String(error), true);
  } finally {
    setBusy(false);
  }
}

function normalizeDomain(input) {
  let value = input.trim().toLowerCase();
  value = value.replace(/^\*\./, "").replace(/^\.+|\.+$/g, "");
  if (!value) throw new Error("请输入网站域名");
  let hostname;
  try { hostname = new URL(value.includes("://") ? value : `http://${value}`).hostname; }
  catch { throw new Error("域名格式不正确，请输入类似 openai.com"); }
  if (value.includes("/") && !value.includes("://")) throw new Error("只需要输入域名，不要包含网页路径");
  if (!hostname || hostname.includes(" ") || (!hostname.includes(".") && hostname !== "localhost")) {
    throw new Error("域名格式不正确，请输入类似 openai.com");
  }
  return hostname.replace(/^\.+|\.+$/g, "");
}

async function addDomainAndApply(event) {
  event.preventDefault();
  const field = els.domainInput.closest("label");
  field.classList.remove("invalid");
  els.domainHint.textContent = "请勿输入 https:// 或网页路径";
  let domain;
  try {
    domain = normalizeDomain(els.domainInput.value);
  } catch (error) {
    field.classList.add("invalid");
    els.domainHint.textContent = error.message;
    els.domainInput.focus();
    return;
  }

  const policy = document.querySelector("input[name='newPolicy']:checked").value;
  const duplicateIndex = state.rows.findIndex((row) => isEverydayDomainRule(row) && row.target.toLowerCase() === domain);
  if (duplicateIndex >= 0) {
    state.rows[duplicateIndex].policy = policy;
  } else {
    const matchIndex = state.rows.findIndex((row) => row.type === "MATCH");
    const row = { type: "DOMAIN-SUFFIX", target: domain, policy, extra: "" };
    state.rows.splice(matchIndex >= 0 ? matchIndex : state.rows.length, 0, row);
  }
  markDirty();
  renderRules();
  const applied = await applyRules(`${domain} 已生效`);
  if (applied) {
    els.domainInput.value = "";
    els.domainInput.focus();
  }
}

function setConnectivityTesting(testing) {
  state.testing = testing;
  els.connectivityTestBtn.disabled = testing;
  els.connectivityTestBtn.classList.toggle("testing", testing);
  els.connectivityTestBtn.querySelector("span:nth-child(2)").textContent = testing ? "测试中…" : "测试代理网站";
}

function showConnectivityMessage(title, detail, isError = false) {
  els.connectivityPanel.hidden = false;
  els.connectivityPanel.classList.toggle("testing", !isError && state.testing);
  els.connectivitySummary.textContent = title;
  els.connectivityDetail.textContent = detail;
  els.connectivityResults.innerHTML = "";
  const placeholder = document.createElement("div");
  placeholder.className = "connectivity-placeholder";
  if (state.testing && !isError) {
    const spinner = document.createElement("span");
    spinner.className = "testing-spinner";
    placeholder.append(spinner);
  }
  const text = document.createElement("span");
  text.textContent = isError ? "请检查规则服务状态后重试。" : "正在同时访问各个域名，最长约 10 秒。";
  placeholder.append(text);
  els.connectivityResults.append(placeholder);
}

function renderConnectivityResults(results) {
  const succeeded = results.filter((result) => result.success).length;
  const failed = results.length - succeeded;
  els.connectivityPanel.hidden = false;
  els.connectivityPanel.classList.remove("testing");
  els.connectivitySummary.textContent = failed === 0
    ? `${succeeded} 个代理网站全部可连通`
    : `${succeeded}/${results.length} 可连通，${failed} 个需要检查`;
  const draftNote = state.dirty ? "测试的是上次已应用配置 · " : "";
  els.connectivityDetail.textContent = `${draftNote}经规则服务端口 ${state.portSettings.rule_port} · ${new Date().toLocaleTimeString("zh-CN", { hour12: false })}`;
  els.connectivityResults.innerHTML = "";

  results.forEach((result) => {
    const row = document.createElement("div");
    row.className = `connectivity-row ${result.success ? "success" : "failure"}`;

    const icon = document.createElement("span");
    icon.className = "connectivity-icon";
    icon.textContent = result.success ? "✓" : "×";

    const copy = document.createElement("span");
    copy.className = "connectivity-copy";
    const domain = document.createElement("strong");
    domain.textContent = result.domain;
    const detail = document.createElement("small");
    detail.textContent = result.success
      ? "已通过规则服务获得响应"
      : (result.error || "连接超时或代理未响应");
    copy.append(domain, detail);

    const meta = document.createElement("span");
    meta.className = "connectivity-meta";
    const code = document.createElement("span");
    code.className = "http-badge";
    code.textContent = result.http_code ? `HTTP ${result.http_code}` : "失败";
    const elapsed = document.createElement("span");
    elapsed.className = "elapsed";
    elapsed.textContent = `${result.elapsed_ms} ms`;
    meta.append(code, elapsed);

    row.append(icon, copy, meta);
    els.connectivityResults.append(row);
  });
}

async function savePortSettings() {
  requireInvoke();
  const rulePort = Number(els.rulePortInput.value);
  const upstreamPort = Number(els.upstreamPortInput.value);
  const validPort = (value) => Number.isInteger(value) && value >= 1024 && value <= 65535;

  els.portSettingsHint.classList.remove("error");
  if (!validPort(rulePort) || !validPort(upstreamPort)) {
    els.portSettingsHint.classList.add("error");
    els.portSettingsHint.textContent = "请输入 1024 到 65535 之间的完整端口数字。";
    return;
  }
  if (rulePort === upstreamPort) {
    els.portSettingsHint.classList.add("error");
    els.portSettingsHint.textContent = "两个端口不能相同，否则规则服务会把请求转回自己。";
    return;
  }

  setBusy(true);
  updateApplyStatus("正在应用新的端口设置");
  try {
    await waitForPaint();
    await invoke("save_port_settings", { rulePort, upstreamPort });
    await fetchAndHydrate();
    showToast("端口设置已生效", "规则服务已按新端口重启，当前系统代理也已同步检查。");
  } catch (error) {
    els.portSettingsHint.classList.add("error");
    els.portSettingsHint.textContent = String(error);
    showToast("端口设置未能生效", String(error), true);
  } finally {
    setBusy(false);
  }
}

async function testConnectivity() {
  requireInvoke();
  if (state.testing) return;
  const domains = appliedProxyDomains();
  if (!domains.length) {
    showConnectivityMessage("没有可测试的代理网站", "当前运行配置中没有“通过代理”的域名规则。", true);
    return;
  }

  setConnectivityTesting(true);
  setBusy(true);
  updateApplyStatus("正在测试代理网站");
  showConnectivityMessage(`正在测试 ${domains.length} 个代理网站`, `所有请求都会通过规则服务端口 ${state.portSettings.rule_port}`);
  try {
    await waitForPaint();
    const results = await invoke("test_proxy_domains", { domains });
    renderConnectivityResults(results);
  } catch (error) {
    showConnectivityMessage("连通性测试未完成", String(error), true);
    showToast("连通性测试失败", String(error), true);
  } finally {
    setConnectivityTesting(false);
    setBusy(false);
  }
}

document.querySelectorAll("input[name='newPolicy']").forEach((radio) => {
  radio.addEventListener("change", () => {
    document.querySelectorAll(".route-option").forEach((option) => option.classList.remove("selected"));
    radio.closest(".route-option").classList.add("selected");
  });
});

els.ruleSearch.addEventListener("input", renderRules);
els.connectivityTestBtn.addEventListener("click", testConnectivity);
els.closeConnectivityBtn.addEventListener("click", () => { els.connectivityPanel.hidden = true; });
els.savePortSettingsBtn.addEventListener("click", savePortSettings);
els.defaultDirectBtn.addEventListener("click", () => setDefaultRoute("DIRECT"));
els.defaultProxyBtn.addEventListener("click", () => setDefaultRoute("Proxy"));
els.quickAddForm.addEventListener("submit", addDomainAndApply);
els.applyBtn.addEventListener("click", () => applyRules());
document.querySelector("#refreshBtn").addEventListener("click", loadState);
document.querySelector("#refreshLogBtn").addEventListener("click", loadState);
document.querySelector("#saveBtn").addEventListener("click", saveOnly);
document.querySelector("#validateBtn").addEventListener("click", () => runAction("validate_config", "配置校验通过"));
document.querySelector("#startBtn").addEventListener("click", () => runAction("start_service", "后台规则服务已启动"));
document.querySelector("#stopBtn").addEventListener("click", () => runAction("stop_service", "后台规则服务已停止"));
document.querySelector("#setProxyBtn").addEventListener("click", () => runAction("set_system_proxy", "网站分流已启用"));
document.querySelector("#setUpstreamProxyBtn").addEventListener("click", () => runAction("set_upstream_proxy", "网站分流已暂停"));
document.querySelector("#disableProxyBtn").addEventListener("click", () => runAction("disable_system_proxy", "已改为不使用系统代理"));
document.querySelector("#addRawBtn").addEventListener("click", () => {
  const matchIndex = state.rows.findIndex((row) => row.type === "MATCH");
  state.rows.splice(matchIndex >= 0 ? matchIndex : state.rows.length, 0, { type: "RAW", target: "DOMAIN-SUFFIX,example.com,DIRECT", policy: "", extra: "" });
  markDirty();
  renderRules();
});

loadState();
