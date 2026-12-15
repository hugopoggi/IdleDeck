const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const SVG_VOL_ON = '<svg class="ico" viewBox="0 0 24 24"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const SVG_VOL_OFF = '<svg class="ico" viewBox="0 0 24 24"><path d="M11 5 6 9H2v6h4l5 4V5z"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>';
const SVG_BELL_ON = '<svg class="ico" style="width:12px;height:12px" viewBox="0 0 24 24"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>';
const SVG_BELL_OFF = '<svg class="ico" style="width:12px;height:12px" viewBox="0 0 24 24"><path d="M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5"/><path d="M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/><line x1="2" y1="2" x2="22" y2="22"/></svg>';
const SVG_CLOSE = '<svg class="ico" style="width:11px;height:11px" viewBox="0 0 24 24"><path d="M18 6 6 18M6 6l12 12"/></svg>';

let allMuted = false;
let alertsOn = true;
let activeTabId = null;
let activeZoom = 1.0;
let currentState = null;
let openPanel = null;
let dumpTimer = null;

function formatMetric(n) {
  if (n === null || n === undefined) return '';
  if (n >= 1000000) return (n / 1000000).toFixed(1).replace(/\.0$/, '') + 'M';
  if (n >= 1000) return (n / 1000).toFixed(1).replace(/\.0$/, '') + 'k';
  return String(n);
}

function tocarSomAlerta() {
  try {
    const ctx = new AudioContext();
    const tocar = (freq, inicio, duracao) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.value = freq;
      gain.gain.setValueAtTime(0.16, ctx.currentTime + inicio);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + inicio + duracao);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(ctx.currentTime + inicio);
      osc.stop(ctx.currentTime + inicio + duracao);
    };
    tocar(880, 0, 0.14);
    tocar(1174.66, 0.16, 0.22);
  } catch (_) {}
}

listen('play-alert-sound', tocarSomAlerta);

listen('screen-dumped', ({ payload }) => {
  const btn = document.getElementById('btnDump');
  if (!btn) return;
  btn.textContent = 'Salvo em leitura_tela.txt';
  btn.title = payload;
  clearTimeout(dumpTimer);
  dumpTimer = setTimeout(() => {
    btn.textContent = 'Ler tela da aba ativa';
  }, 3500);
});

listen('tabs-updated', ({ payload }) => {
  currentState = payload;
  const { appVersion, tabs, activeTabId: actId, splitTabId, presets, alertsEnabled, onSecondDesktop, alertHistory } = payload;
  if (appVersion) {
    const verEl = document.getElementById('appVersionBadge');
    if (verEl) verEl.textContent = 'v' + appVersion;
  }
  alertsOn = alertsEnabled;
  activeTabId = actId || null;

  document.getElementById('lblAlertsStatus').textContent = alertsOn ? 'Alertas globais ativos' : 'Alertas globais pausados';
  document.getElementById('btnAlertToggle').textContent = alertsOn ? 'Pausar' : 'Retomar';

  const btnDesktop = document.getElementById('btnDesktop2');
  btnDesktop.classList.toggle('ativo', Boolean(onSecondDesktop));
  btnDesktop.title = onSecondDesktop ? 'Na 2ª Área de Trabalho (clique para voltar)' : 'Mover para 2ª Área de Trabalho';

  const count = (alertHistory || []).length;
  const badge = document.getElementById('logBadge');
  badge.textContent = count > 99 ? '99+' : String(count);
  badge.classList.toggle('visivel', count > 0);

  const list = document.getElementById('tabsList');
  list.innerHTML = '';

  tabs.forEach((tab) => {
    const el = document.createElement('div');
    el.className =
      'tab' +
      (tab.active ? ' active' : '') +
      (tab.inSplit ? ' split' : '') +
      (tab.hasAlert ? ' has-alert' : '') +
      (!tab.alertsEnabled ? ' alerts-off' : '');
    el.onclick = () => {
      if (openPanel === 'config') fecharPaineis();
      invoke('select_tab', { tabId: tab.id });
    };

    if (tab.hasAlert && tab.lastAlertText) {
      el.title = tab.lastAlertText + ' (clique na aba para limpar)';
    } else {
      el.title = tab.name;
    }

    const dot = document.createElement('span');
    dot.className = 'tab-dot';
    el.appendChild(dot);

    const bell = document.createElement('span');
    bell.className = 'tab-icon-btn ' + (tab.alertsEnabled ? 'bell-on' : 'bell-off');
    bell.innerHTML = tab.alertsEnabled ? SVG_BELL_ON : SVG_BELL_OFF;
    bell.title = tab.alertsEnabled ? 'Silenciar alertas desta aba' : 'Ativar alertas desta aba';
    bell.onclick = (e) => {
      e.stopPropagation();
      invoke('toggle_tab_alerts', { tabId: tab.id });
    };
    el.appendChild(bell);

    const label = document.createElement('span');
    label.textContent = tab.name + (tab.inSplit ? ' (2)' : '');
    el.appendChild(label);

    if (tab.liveMetric !== null && tab.liveMetric !== undefined) {
      const metric = document.createElement('span');
      metric.className = 'tab-metric';
      metric.textContent = formatMetric(tab.liveMetric);
      metric.title = 'Valor atual: ' + tab.liveMetric;
      el.appendChild(metric);
    }

    if (tabs.length > 1) {
      const close = document.createElement('span');
      close.className = 'tab-icon-btn';
      close.innerHTML = SVG_CLOSE;
      close.title = 'Fechar aba';
      close.onclick = (e) => {
        e.stopPropagation();
        invoke('close_tab', { tabId: tab.id });
      };
      el.appendChild(close);
    }

    list.appendChild(el);

    if (tab.active) {
      document.getElementById('urlInput').value = tab.url || '';
      const btnMuteTab = document.getElementById('btnMuteTab');
      btnMuteTab.innerHTML = tab.muted ? SVG_VOL_OFF : SVG_VOL_ON;
      btnMuteTab.classList.toggle('ativo', Boolean(tab.muted));
      activeZoom = tab.zoom || 1.0;
      document.getElementById('btnZoomVal').textContent = Math.round(activeZoom * 100) + '%';
    }
  });

  const presetsEl = document.getElementById('presetsList');
  presetsEl.innerHTML = '';
  (presets || []).forEach((p) => {
    const btn = document.createElement('button');
    btn.className = 'preset-chip';
    btn.textContent = '+ ' + p.name;
    btn.onclick = () => invoke('create_tab', { name: p.name, url: p.url });
    presetsEl.appendChild(btn);
  });

  document.getElementById('btnSplit').classList.toggle('ativo', Boolean(splitTabId));

  if (openPanel === 'log') {
    renderLogPanel();
  }
});

function alternarPainel(nome) {
  if (openPanel === nome) {
    fecharPaineis();
    return;
  }
  openPanel = nome;
  document.getElementById('panelConfig').classList.toggle('visivel', nome === 'config');
  document.getElementById('panelLog').classList.toggle('visivel', nome === 'log');
  document.getElementById('btnConfig').classList.toggle('ativo', nome === 'config');
  document.getElementById('btnLog').classList.toggle('ativo', nome === 'log');

  if (nome === 'log') {
    invoke('set_panel_open', { open: true, drawerWidth: 340 });
    renderLogPanel();
  } else {
    invoke('set_panel_open', { open: true, drawerWidth: 0 });
    renderConfigPanel();
  }
}

function fecharPaineis() {
  if (!openPanel) return;
  openPanel = null;
  document.getElementById('panelConfig').classList.remove('visivel');
  document.getElementById('panelLog').classList.remove('visivel');
  document.getElementById('btnConfig').classList.remove('ativo');
  document.getElementById('btnLog').classList.remove('ativo');
  invoke('set_panel_open', { open: false, drawerWidth: 0 });
}

function renderLogPanel() {
  const el = document.getElementById('logList');
  const items = (currentState && currentState.alertHistory) || [];
  if (!items.length) {
    el.innerHTML = '<div class="log-empty">Nenhum alerta registrado nesta sessão.</div>';
    return;
  }
  el.innerHTML = items.map((it) => {
    const hora = new Date(it.timestampMs).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    return `<div class="log-item">
      <div class="log-top">
        <span class="log-tab">${escapeHtml(it.tabName)}</span>
        <span class="log-time">${hora}</span>
      </div>
      <div class="log-msg"><strong>${escapeHtml(it.title)}:</strong> ${escapeHtml(it.message)}</div>
    </div>`;
  }).join('');
}

function renderConfigPanel() {
  if (!currentState) return;
  const a = currentState.alertsConfig || {};
  document.getElementById('cfgDiscord').value = a.discordWebhookUrl || '';
  document.getElementById('cfgTgToken').value = a.telegramBotToken || '';
  document.getElementById('cfgTgChat').value = a.telegramChatId || '';
  document.getElementById('cfgCooldown').value = a.cooldownMinutes ?? 5;
  document.getElementById('cfgAlertsEnabled').checked = a.enabled !== false;
  document.getElementById('cfgSound').checked = a.sound !== false;

  const presetsCont = document.getElementById('cfgPresetsContainer');
  presetsCont.innerHTML = '';
  (currentState.presets || []).forEach((p) => adicionarLinhaPreset(p.name, p.url));

  const cont = document.getElementById('cfgTabsContainer');
  cont.innerHTML = (currentState.tabs || []).map((t) => {
    const m = t.monitor || {};
    return `<div class="card" data-tab-id="${escapeHtml(t.id)}">
      <div class="card-header"><h3>Aba: ${escapeHtml(t.name)}</h3></div>
      <div class="grid-2">
        <div class="field"><label>Nome</label><input class="f-name" type="text" value="${escapeHtml(t.name)}" /></div>
        <div class="field"><label>URL</label><input class="f-url" type="text" value="${escapeHtml(t.url)}" /></div>
      </div>
      <div class="field">
        <label>Seletor CSS do contador (ex: Pokébolas)</label>
        <input class="f-selector" type="text" value="${escapeHtml(m.numericSelector || '')}" />
      </div>
      <div class="grid-3">
        <div class="field"><label>Avisar abaixo de</label><input class="f-threshold" type="number" value="${m.numericThreshold ?? 50}" /></div>
        <div class="field"><label>Rótulo do alerta</label><input class="f-label" type="text" value="${escapeHtml(m.numericLabel || 'Recurso acabando')}" /></div>
        <div class="field"><label>Detectar travamento (min)</label><input class="f-freeze" type="number" min="0" value="${m.freezeMinutes ?? 10}" /></div>
      </div>
      <div class="grid-2">
        <div class="field"><label>Palavras-chave de evento (vírgula)</label><input class="f-keywords" type="text" value="${escapeHtml((m.alertKeywords || []).join(', '))}" /></div>
        <div class="field"><label>Palavras de desconexão (vírgula)</label><input class="f-disc" type="text" value="${escapeHtml((m.disconnectKeywords || []).join(', '))}" /></div>
      </div>
      <div class="grid-3" style="align-items:end;">
        <div class="field"><label>Auto-reload agendado (horas, 0 = off)</label><input class="f-sched" type="number" min="0" value="${m.scheduledReloadHours ?? 0}" /></div>
        <div class="checks" style="grid-column: span 2; padding-bottom: 5px;">
          <label><input class="f-reload-disc" type="checkbox" ${m.autoReloadOnDisconnect ? 'checked' : ''} /> Recarregar ao desconectar</label>
          <label><input class="f-reload-freeze" type="checkbox" ${m.autoReloadOnFreeze ? 'checked' : ''} /> Recarregar ao travar</label>
        </div>
      </div>
    </div>`;
  }).join('');
}

function adicionarLinhaPreset(name = '', url = '') {
  const cont = document.getElementById('cfgPresetsContainer');
  const row = document.createElement('div');
  row.className = 'preset-row';
  row.innerHTML = `
    <input class="p-name" type="text" placeholder="Nome" value="${escapeHtml(name)}" />
    <input class="p-url" type="text" placeholder="https://..." value="${escapeHtml(url)}" />
    <button class="icon-only btn-danger" title="Remover" onclick="this.parentElement.remove()">${SVG_CLOSE}</button>
  `;
  cont.appendChild(row);
}

function salvarConfiguracoes() {
  const alerts = {
    enabled: document.getElementById('cfgAlertsEnabled').checked,
    sound: document.getElementById('cfgSound').checked,
    cooldownMinutes: parseInt(document.getElementById('cfgCooldown').value || '5', 10),
    discordWebhookUrl: document.getElementById('cfgDiscord').value.trim(),
    telegramBotToken: document.getElementById('cfgTgToken').value.trim(),
    telegramChatId: document.getElementById('cfgTgChat').value.trim()
  };

  const presetRows = document.querySelectorAll('#cfgPresetsContainer .preset-row');
  const presets = Array.from(presetRows)
    .map((row) => ({
      name: row.querySelector('.p-name').value.trim(),
      url: row.querySelector('.p-url').value.trim()
    }))
    .filter((p) => p.url);

  const existingTabs = (currentState && currentState.tabs) || [];
  const cards = document.querySelectorAll('#cfgTabsContainer .card');
  const tabs = Array.from(cards).map((card) => {
    const splitCsv = (v) => v.split(',').map((s) => s.trim()).filter(Boolean);
    const id = card.getAttribute('data-tab-id');
    const existing = existingTabs.find((t) => t.id === id);
    const checkIntervalMs = (existing && existing.monitor && existing.monitor.checkIntervalMs) || 5000;
    return {
      id,
      name: card.querySelector('.f-name').value.trim() || 'Jogo',
      url: card.querySelector('.f-url').value.trim(),
      monitor: {
        checkIntervalMs,
        freezeMinutes: parseInt(card.querySelector('.f-freeze').value || '10', 10),
        numericSelector: card.querySelector('.f-selector').value.trim(),
        numericThreshold: parseInt(card.querySelector('.f-threshold').value || '50', 10),
        numericLabel: card.querySelector('.f-label').value.trim() || 'Recurso acabando',
        alertKeywords: splitCsv(card.querySelector('.f-keywords').value),
        disconnectKeywords: splitCsv(card.querySelector('.f-disc').value),
        autoReloadOnDisconnect: card.querySelector('.f-reload-disc').checked,
        autoReloadOnFreeze: card.querySelector('.f-reload-freeze').checked,
        scheduledReloadHours: parseInt(card.querySelector('.f-sched').value || '0', 10)
      }
    };
  });

  invoke('save_app_settings', { payload: { alerts, presets, tabs } }).then(() => {
    fecharPaineis();
  });
}

function escapeHtml(str) {
  return String(str || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function ajustarZoom(delta) {
  if (!activeTabId) return;
  definirZoom(activeZoom + delta);
}

function definirZoom(val) {
  if (!activeTabId) return;
  invoke('set_tab_zoom', { tabId: activeTabId, zoom: val });
}

function lerTela() {
  const btn = document.getElementById('btnDump');
  if (btn) btn.textContent = 'Lendo...';
  invoke('dump_active_screen');
}

function navegar() {
  const url = document.getElementById('urlInput').value;
  invoke('navigate_active', { url });
}

function abrirFormNovaAba() {
  document.getElementById('normalTools').style.display = 'none';
  document.getElementById('newTabBar').style.display = 'flex';
  document.getElementById('newName').value = '';
  document.getElementById('newUrl').value = '';
  document.getElementById('newName').focus();
}

function fecharFormNovaAba() {
  document.getElementById('newTabBar').style.display = 'none';
  document.getElementById('normalTools').style.display = 'flex';
}

function confirmarNovaAba() {
  const name = document.getElementById('newName').value;
  const url = document.getElementById('newUrl').value;
  if (!url.trim()) return;
  invoke('create_tab', { name, url });
  fecharFormNovaAba();
}

function alternarMuteGeral() {
  allMuted = !allMuted;
  document.getElementById('btnMuteAll').classList.toggle('ativo', allMuted);
  invoke('toggle_mute_all', { mute: allMuted });
}

function alternarAlertas() {
  alertsOn = !alertsOn;
  invoke('toggle_alerts', { enabled: alertsOn });
}

function testarAlerta() {
  invoke('trigger_alert', {
    tabId: activeTabId,
    tabName: 'IDLEDECK',
    title: 'Teste de Alerta',
    message: 'Notificações configuradas e ativas.',
    force: true
  });
}

function ativarBlackout() {
  fecharPaineis();
  document.getElementById('blackout').classList.add('visivel');
  invoke('toggle_blackout', { active: true });
}

function desativarBlackout() {
  document.getElementById('blackout').classList.remove('visivel');
  invoke('toggle_blackout', { active: false });
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    if (document.getElementById('blackout').classList.contains('visivel')) {
      desativarBlackout();
    } else if (openPanel) {
      fecharPaineis();
    }
  }
});

window.addEventListener('DOMContentLoaded', () => {
  invoke('init_workspace');
});

function formatMem(mb) {
  if (!mb || mb <= 0) return '--';
  return mb >= 1024 ? (mb / 1024).toFixed(1) + ' GB' : mb + ' MB';
}

function atualizarMemoria() {
  invoke('get_memory_usage')
    .then((info) => {
      const el = document.getElementById('ramBadge');
      if (!el || !info) return;
      const appStr = formatMem(info.appMb);
      if (info.systemTotalMb > 0) {
        const usedGb = (info.systemUsedMb / 1024).toFixed(1);
        const totalGb = (info.systemTotalMb / 1024).toFixed(0);
        el.textContent = `${appStr} · PC ${info.systemPercent}%`;
        el.title = `IdleDeck + abas: ${appStr} | Sistema: ${usedGb} / ${totalGb} GB (${info.systemPercent}%)`;
      } else if (info.appMb > 0) {
        el.textContent = appStr;
      }
    })
    .catch(() => {});
}

window.addEventListener('DOMContentLoaded', () => {
  atualizarMemoria();
  setInterval(atualizarMemoria, 5000);
});
