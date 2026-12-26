const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const SVG_VOL_ON = '<svg class="ico" viewBox="0 0 24 24"><path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const SVG_VOL_OFF = '<svg class="ico" viewBox="0 0 24 24"><path d="M11 5 6 9H2v6h4l5 4V5z"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>';
const SVG_BELL_ON = '<svg class="ico" style="width:12px;height:12px" viewBox="0 0 24 24"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>';
const SVG_BELL_OFF = '<svg class="ico" style="width:12px;height:12px" viewBox="0 0 24 24"><path d="M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5"/><path d="M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/><line x1="2" y1="2" x2="22" y2="22"/></svg>';
const SVG_CLOSE = '<svg class="ico" style="width:11px;height:11px" viewBox="0 0 24 24"><path d="M18 6 6 18M6 6l12 12"/></svg>';
const SVG_EYE_OPEN = '<svg class="ico" viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
const SVG_EYE_OFF = '<svg class="ico" viewBox="0 0 24 24"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></svg>';
const SVG_CHEVRON = '<svg class="ico card-chevron" viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg>';

let allMuted = false;
let alertsOn = true;
let activeTabId = null;
let activeZoom = 1.0;
let currentState = null;
let openPanel = null;
let dumpTimer = null;
let toastTimer = null;
let lastSeenAlertTs = 0;
let draggedTabId = null;
let actionTabId = null;
let pendingExternalUrl = '';
let availableUpdateVersion = null;
let updatingNow = false;
let pickerReturnToConfig = false;

function showToast(message, kind = 'info') {
  const el = document.getElementById('toast');
  if (!el || !message) return;
  el.textContent = message;
  el.className = 'toast visivel' + (kind === 'error' ? ' error' : kind === 'success' ? ' success' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    el.classList.remove('visivel');
  }, 2800);
}

function invokeSafe(cmd, args, successMsg) {
  return invoke(cmd, args)
    .then((res) => {
      if (successMsg) showToast(successMsg, 'success');
      return res;
    })
    .catch((err) => {
      showToast(String(err || 'Erro ao executar comando'), 'error');
    });
}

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

listen('toast', ({ payload }) => {
  if (payload && payload.message) {
    showToast(payload.message, payload.kind || 'info');
  }
});

listen('shortcut-action', ({ payload }) => {
  if (payload === 'new-tab') {
    abrirFormNovaAba();
  } else if (payload === 'toggle-config') {
    alternarPainel('config');
  } else if (payload === 'close-panels') {
    fecharPaineis();
  }
});

listen('external-url', ({ payload }) => {
  if (payload && payload.url) {
    abrirBarraUrlExterna(payload.url, payload.tabName);
  }
});

listen('update-progress', ({ payload }) => {
  const btn = document.getElementById('btnUpdate');
  if (!btn || !payload) return;
  if (payload.stage === 'installing') {
    btn.textContent = 'Instalando...';
  } else if (typeof payload.percent === 'number') {
    btn.textContent = `Baixando ${payload.percent}%`;
  } else {
    btn.textContent = 'Baixando...';
  }
});

listen('picker-result', ({ payload }) => {
  const bar = document.getElementById('pickerBar');
  if (bar) bar.classList.remove('visivel');
  if (payload && payload.numericValue !== null && payload.numericValue !== undefined) {
    showToast(`Seletor salvo! Valor lido: ${payload.numericValue}`, 'success');
  } else {
    showToast('Seletor salvo (nenhum número encontrado ainda)', 'success');
  }
  if (pickerReturnToConfig) {
    pickerReturnToConfig = false;
    alternarPainel('config');
  }
});

listen('picker-cancelled', () => {
  const bar = document.getElementById('pickerBar');
  if (bar) bar.classList.remove('visivel');
  if (pickerReturnToConfig) {
    pickerReturnToConfig = false;
    alternarPainel('config');
  }
});

listen('screen-dumped', ({ payload }) => {
  const btn = document.getElementById('btnDump');
  if (!btn) return;
  btn.textContent = 'Salvo em leitura_tela.txt';
  btn.title = payload;
  showToast('Tela salva em leitura_tela.txt', 'success');
  clearTimeout(dumpTimer);
  dumpTimer = setTimeout(() => {
    btn.textContent = 'Ler tela da aba ativa';
  }, 3500);
});

function updateUnreadBadge() {
  const items = (currentState && currentState.alertHistory) || [];
  if (openPanel === 'log' && items.length > 0) {
    lastSeenAlertTs = Math.max(lastSeenAlertTs, items[0].timestampMs || 0);
  }
  const unread = items.filter((it) => (it.timestampMs || 0) > lastSeenAlertTs).length;
  const badge = document.getElementById('logBadge');
  badge.textContent = unread > 99 ? '99+' : String(unread);
  badge.classList.toggle('visivel', unread > 0);
}

listen('tabs-updated', ({ payload }) => {
  currentState = payload;
  const {
    appVersion,
    tabs,
    activeTabId: actId,
    splitTabId,
    presets,
    alertsEnabled,
    onSecondDesktop,
    compactMode,
    canReopenTab,
  } = payload;

  if (appVersion) {
    const verEl = document.getElementById('appVersionBadge');
    if (verEl) verEl.textContent = 'v' + appVersion;
  }

  alertsOn = alertsEnabled;
  activeTabId = actId || null;

  document.body.classList.toggle('compact', Boolean(compactMode));
  const btnCompact = document.getElementById('btnCompact');
  if (btnCompact) btnCompact.classList.toggle('ativo', Boolean(compactMode));

  const btnReopen = document.getElementById('btnReopenTab');
  if (btnReopen) btnReopen.style.display = canReopenTab ? 'inline-flex' : 'none';

  document.getElementById('lblAlertsStatus').textContent = alertsOn ? 'Alertas globais ativos' : 'Alertas globais pausados';
  document.getElementById('btnAlertToggle').textContent = alertsOn ? 'Pausar' : 'Retomar';

  const btnDesktop = document.getElementById('btnDesktop2');
  btnDesktop.classList.toggle('ativo', Boolean(onSecondDesktop));
  btnDesktop.title = onSecondDesktop ? 'Na 2ª Área de Trabalho (clique para voltar)' : 'Mover para 2ª Área de Trabalho';

  updateUnreadBadge();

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
    el.setAttribute('data-tab-id', tab.id);
    el.draggable = true;

    el.onclick = (e) => {
      if (e.altKey) {
        invokeSafe('set_split_tab', { tabId: tab.id });
        return;
      }
      if (openPanel === 'config') fecharPaineis();
      invokeSafe('select_tab', { tabId: tab.id });
    };

    el.oncontextmenu = (e) => {
      e.preventDefault();
      abrirAcaoAba(tab);
    };

    el.ondragstart = (e) => {
      draggedTabId = tab.id;
      el.classList.add('dragging');
      if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
    };
    el.ondragover = (e) => {
      if (!draggedTabId || draggedTabId === tab.id) return;
      e.preventDefault();
      el.classList.add('drag-over');
    };
    el.ondragleave = () => {
      el.classList.remove('drag-over');
    };
    el.ondrop = (e) => {
      e.preventDefault();
      el.classList.remove('drag-over');
      if (!draggedTabId || draggedTabId === tab.id) return;
      const ids = tabs.map((t) => t.id);
      const fromIdx = ids.indexOf(draggedTabId);
      const toIdx = ids.indexOf(tab.id);
      if (fromIdx === -1 || toIdx === -1) return;
      ids.splice(fromIdx, 1);
      ids.splice(toIdx, 0, draggedTabId);
      invokeSafe('reorder_tabs', { tabIds: ids });
    };
    el.ondragend = () => {
      draggedTabId = null;
      list.querySelectorAll('.tab').forEach((n) => n.classList.remove('dragging', 'drag-over'));
    };

    if (tab.hasAlert && tab.lastAlertText) {
      el.title = tab.lastAlertText + ' (clique na aba para limpar)';
    } else {
      el.title = `${tab.name} — Alt+Clique: dividir tela | Duplo clique: renomear | Botão direito: ações`;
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
      invokeSafe('toggle_tab_alerts', { tabId: tab.id });
    };
    el.appendChild(bell);

    const label = document.createElement('span');
    label.textContent = tab.name + (tab.inSplit ? ' (2)' : '');
    label.ondblclick = (e) => {
      e.stopPropagation();
      iniciarRenomearAba(tab, label);
    };
    el.appendChild(label);

    if (tab.liveMetric !== null && tab.liveMetric !== undefined) {
      const metric = document.createElement('span');
      let metricCls = 'tab-metric';
      const mon = tab.monitor || {};
      if (mon.numericSelector && typeof mon.numericThreshold === 'number') {
        if (tab.liveMetric <= mon.numericThreshold) {
          metricCls += ' metric-danger';
        } else if (tab.liveMetric <= mon.numericThreshold * 1.25) {
          metricCls += ' metric-warn';
        }
      }
      metric.className = metricCls;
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
        fecharAba(tab.id);
      };
      el.appendChild(close);
    }

    list.appendChild(el);

    if (tab.active) {
      document.getElementById('urlInput').value = tab.url || '';
      const btnMuteTab = document.getElementById('btnMuteTab');
      btnMuteTab.innerHTML = tab.muted ? SVG_VOL_OFF : SVG_VOL_ON;
      btnMuteTab.classList.toggle('ativo', Boolean(tab.muted));
      const btnFill = document.getElementById('btnFillLogin');
      if (btnFill) {
        btnFill.classList.toggle('ativo', Boolean(tab.hasCredentials));
        btnFill.title = tab.hasCredentials
          ? `Preencher login (${tab.savedUsername || 'salvo'}) — Ctrl+L`
          : 'Nenhuma credencial salva (configure em Configurações)';
      }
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
    btn.onclick = () => invokeSafe('create_tab', { name: p.name, url: p.url });
    presetsEl.appendChild(btn);
  });

  document.getElementById('btnSplit').classList.toggle('ativo', Boolean(splitTabId));

  if (openPanel === 'log') {
    renderLogPanel();
  }
});

function iniciarRenomearAba(tab, labelEl) {
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'tab-rename-input';
  input.value = tab.name;

  let finished = false;
  const finish = (commit) => {
    if (finished) return;
    finished = true;
    const nextName = input.value.trim();
    if (commit && nextName && nextName !== tab.name) {
      invokeSafe('rename_tab', { tabId: tab.id, name: nextName }, 'Aba renomeada');
    } else {
      labelEl.textContent = tab.name + (tab.inSplit ? ' (2)' : '');
      if (input.parentNode) input.replaceWith(labelEl);
    }
  };

  input.onclick = (e) => e.stopPropagation();
  input.onkeydown = (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      finish(false);
    }
  };
  input.onblur = () => finish(true);

  labelEl.replaceWith(input);
  input.focus();
  input.select();
}

function abrirAcaoAba(tab) {
  actionTabId = tab.id;
  document.getElementById('tabActionTitle').textContent = tab.name;
  document.getElementById('tabActionBar').classList.add('visivel');
}

function fecharAcaoAba() {
  actionTabId = null;
  document.getElementById('tabActionBar').classList.remove('visivel');
}

function abrirBarraUrlExterna(url, tabName) {
  pendingExternalUrl = url;
  const labelEl = document.getElementById('externalUrlLabel');
  if (labelEl) {
    labelEl.textContent = tabName ? `Link (${tabName}):` : 'Link externo:';
  }
  const input = document.getElementById('externalUrlInput');
  if (input) input.value = url;
  const bar = document.getElementById('externalUrlBar');
  if (bar) bar.classList.add('visivel');
}

function fecharUrlExterna() {
  pendingExternalUrl = '';
  const bar = document.getElementById('externalUrlBar');
  if (bar) bar.classList.remove('visivel');
}

function copiarUrlExterna() {
  if (!pendingExternalUrl) return;
  const url = pendingExternalUrl;
  const done = () => {
    showToast('URL copiada! Cole no seu navegador', 'success');
    fecharUrlExterna();
  };
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(url).then(done).catch(() => {
      const input = document.getElementById('externalUrlInput');
      if (input) {
        input.focus();
        input.select();
        document.execCommand('copy');
      }
      done();
    });
  } else {
    const input = document.getElementById('externalUrlInput');
    if (input) {
      input.focus();
      input.select();
      document.execCommand('copy');
    }
    done();
  }
}

function abrirUrlExterna() {
  if (!pendingExternalUrl) return;
  const url = pendingExternalUrl;
  invokeSafe('open_external_url', { url }, 'Abrindo no navegador padrão');
  fecharUrlExterna();
}

function executarAcaoAba(acao) {
  const id = actionTabId;
  fecharAcaoAba();
  if (!id) return;

  if (acao === 'rename') {
    const tab = currentState && currentState.tabs.find((t) => t.id === id);
    const tabEl = document.querySelector(`.tab[data-tab-id="${CSS.escape(id)}"]`);
    const labelEl = tabEl && tabEl.querySelector('span:not(.tab-dot):not(.tab-icon-btn):not(.tab-metric)');
    if (tab && labelEl) iniciarRenomearAba(tab, labelEl);
  } else if (acao === 'fill-login') {
    invokeSafe('fill_tab_login', { tabId: id }, 'Login preenchido — pressione Enter');
  } else if (acao === 'pick-selector') {
    iniciarSeletorVisual(id, false);
  } else if (acao === 'reload') {
    invokeSafe('reload_tab', { tabId: id }, 'Recarregando aba');
  } else if (acao === 'split') {
    invokeSafe('set_split_tab', { tabId: id });
  } else if (acao === 'mute') {
    invokeSafe('toggle_mute_tab', { tabId: id });
  } else if (acao === 'close') {
    fecharAba(id);
  }
}

function fecharAba(tabId) {
  if (!currentState || (currentState.tabs || []).length <= 1) {
    showToast('Mantenha pelo menos 1 aba aberta', 'error');
    return;
  }
  invokeSafe('close_tab', { tabId }, 'Aba fechada — Ctrl+Shift+T para reabrir');
}

function reabrirAbaFechada() {
  invokeSafe('reopen_closed_tab', {}, 'Aba reaberta');
}

function alternarModoCompacto() {
  invokeSafe('toggle_compact_mode', {});
}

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
    const items = (currentState && currentState.alertHistory) || [];
    lastSeenAlertTs = Math.max(lastSeenAlertTs, items[0]?.timestampMs || Date.now());
    updateUnreadBadge();
    invokeSafe('set_panel_open', { open: true, drawerWidth: 340 });
    renderLogPanel();
  } else {
    invokeSafe('set_panel_open', { open: true, drawerWidth: 0 });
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
  invokeSafe('set_panel_open', { open: false, drawerWidth: 0 });
}

function selecionarAbaPorLog(tabId, tabName) {
  const tabs = (currentState && currentState.tabs) || [];
  const target =
    (tabId && tabs.find((t) => t.id === tabId)) ||
    tabs.find((t) => t.name === tabName);
  if (!target) {
    showToast('Esta aba não está mais aberta', 'error');
    return;
  }
  invokeSafe('select_tab', { tabId: target.id });
}

function renderLogPanel() {
  const el = document.getElementById('logList');
  const items = (currentState && currentState.alertHistory) || [];
  if (!items.length) {
    el.innerHTML = '<div class="log-empty">Nenhum alerta registrado nesta sessão.</div>';
    return;
  }
  el.innerHTML = items
    .map((it, idx) => {
      const hora = new Date(it.timestampMs).toLocaleTimeString('pt-BR', {
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      });
      return `<div class="log-item clickable" data-log-idx="${idx}" title="Clique para ir até a aba">
        <div class="log-top">
          <span class="log-tab">${escapeHtml(it.tabName)}</span>
          <span class="log-time">${hora}</span>
        </div>
        <div class="log-msg"><strong>${escapeHtml(it.title)}:</strong> ${escapeHtml(it.message)}</div>
      </div>`;
    })
    .join('');

  el.querySelectorAll('.log-item.clickable').forEach((node) => {
    node.onclick = () => {
      const idx = parseInt(node.getAttribute('data-log-idx'), 10);
      const item = items[idx];
      if (item) selecionarAbaPorLog(item.tabId, item.tabName);
    };
  });
}

function toggleSecret(inputId, btn) {
  const inp = document.getElementById(inputId);
  if (!inp) return;
  const showing = inp.type === 'text';
  inp.type = showing ? 'password' : 'text';
  if (btn) btn.innerHTML = showing ? SVG_EYE_OPEN : SVG_EYE_OFF;
}

function iniciarSeletorVisual(tabId, returnToConfig = false) {
  pickerReturnToConfig = Boolean(returnToConfig);
  fecharPaineis();
  invoke('start_element_picker', { tabId })
    .then((tabName) => {
      const label = document.getElementById('pickerLabel');
      if (label) {
        label.textContent = `Modo Seleção (${tabName}): passe o mouse e clique no número desejado`;
      }
      const bar = document.getElementById('pickerBar');
      if (bar) bar.classList.add('visivel');
    })
    .catch((err) => {
      pickerReturnToConfig = false;
      showToast(String(err || 'Erro ao iniciar seletor visual'), 'error');
    });
}

function cancelarSeletorVisual() {
  const bar = document.getElementById('pickerBar');
  if (bar) bar.classList.remove('visivel');
  invoke('cancel_element_picker').catch(() => {});
  if (pickerReturnToConfig) {
    pickerReturnToConfig = false;
    alternarPainel('config');
  }
}

function preencherLoginAtivo() {
  if (!activeTabId) return;
  invokeSafe('fill_tab_login', { tabId: activeTabId }, 'Login preenchido — pressione Enter');
}

function salvarCredenciaisAba(btn) {
  const card = btn.closest('.card[data-tab-id]');
  if (!card) return;
  const tabId = card.getAttribute('data-tab-id');
  const userEl = card.querySelector('.f-cred-user');
  const passEl = card.querySelector('.f-cred-pass');
  const username = (userEl && userEl.value.trim()) || '';
  const password = (passEl && passEl.value) || '';
  if (!username || !password) {
    showToast('Preencha usuário e senha para salvar no Cofre', 'error');
    return;
  }
  invoke('save_tab_credentials', { tabId, username, password })
    .then(() => {
      if (passEl) passEl.value = '';
      showToast('Credenciais salvas no Cofre do Windows', 'success');
      if (openPanel === 'config') {
        setTimeout(() => renderConfigPanel(), 80);
      }
    })
    .catch((err) => showToast(String(err || 'Erro ao salvar credenciais'), 'error'));
}

function removerCredenciaisAba(btn) {
  const card = btn.closest('.card[data-tab-id]');
  if (!card) return;
  const tabId = card.getAttribute('data-tab-id');
  invoke('delete_tab_credentials', { tabId })
    .then(() => {
      showToast('Credenciais removidas do Cofre', 'info');
      if (openPanel === 'config') {
        setTimeout(() => renderConfigPanel(), 80);
      }
    })
    .catch((err) => showToast(String(err || 'Erro ao remover credenciais'), 'error'));
}

function toggleCardAccordion(headerEl) {
  const card = headerEl.closest('.card-collapsible');
  if (card) card.classList.toggle('collapsed');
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

  const tabs = currentState.tabs || [];
  const collapseOthers = tabs.length > 2;

  const cont = document.getElementById('cfgTabsContainer');
  cont.innerHTML = tabs
    .map((t) => {
      const m = t.monitor || {};
      const intervalSec = Math.max(1, Math.round((m.checkIntervalMs || 5000) / 1000));
      const isCollapsed = collapseOthers && !t.active;
      return `<div class="card card-collapsible${isCollapsed ? ' collapsed' : ''}" data-tab-id="${escapeHtml(t.id)}">
        <div class="card-header" onclick="toggleCardAccordion(this)">
          <h3>Aba: ${escapeHtml(t.name)}</h3>
          ${SVG_CHEVRON}
        </div>
        <div class="card-body">
          <div class="grid-2">
            <div class="field"><label>Nome</label><input class="f-name" type="text" value="${escapeHtml(t.name)}" /></div>
            <div class="field"><label>URL</label><input class="f-url" type="text" value="${escapeHtml(t.url)}" /></div>
          </div>
          <div class="grid-2">
            <div class="field">
              <label>Seletor CSS do contador (ex: Pokébolas)</label>
              <div class="selector-row">
                <input class="f-selector" type="text" value="${escapeHtml(m.numericSelector || '')}" />
                <button type="button" class="btn-outline" title="Apontar e clicar no número dentro da aba" onclick="iniciarSeletorVisual('${escapeHtml(t.id)}', true)">Escolher na tela</button>
              </div>
            </div>
            <div class="field">
              <label>Intervalo de checagem (seg)</label>
              <input class="f-interval" type="number" min="1" value="${intervalSec}" />
            </div>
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
          <div class="vault-box">
            <div class="vault-head">
              <span>Login Seguro (Cofre do Windows)</span>
              <span class="vault-status${t.hasCredentials ? ' saved' : ''}">${t.hasCredentials ? `Salvo: ${escapeHtml(t.savedUsername || 'sim')}` : 'Nenhuma credencial salva'}</span>
            </div>
            <div class="grid-2">
              <div class="field"><label>Usuário / E-mail</label><input class="f-cred-user" type="text" value="${escapeHtml(t.savedUsername || '')}" placeholder="usuario@exemplo.com" /></div>
              <div class="field"><label>Senha (salva apenas no Cofre do Windows)</label><input class="f-cred-pass" type="password" value="" placeholder="Digite a senha para salvar..." /></div>
            </div>
            <div class="vault-actions">
              <button type="button" class="btn-outline" onclick="salvarCredenciaisAba(this)">Salvar no Cofre</button>
              ${t.hasCredentials ? '<button type="button" class="btn-danger" onclick="removerCredenciaisAba(this)">Remover</button>' : ''}
            </div>
          </div>
        </div>
      </div>`;
    })
    .join('');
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
    telegramChatId: document.getElementById('cfgTgChat').value.trim(),
  };

  const presetRows = document.querySelectorAll('#cfgPresetsContainer .preset-row');
  const presets = Array.from(presetRows)
    .map((row) => ({
      name: row.querySelector('.p-name').value.trim(),
      url: row.querySelector('.p-url').value.trim(),
    }))
    .filter((p) => p.url);

  const cards = document.querySelectorAll('#cfgTabsContainer .card');
  const tabs = Array.from(cards).map((card) => {
    const splitCsv = (v) => v.split(',').map((s) => s.trim()).filter(Boolean);
    const id = card.getAttribute('data-tab-id');
    const intervalSec = Math.max(1, parseInt(card.querySelector('.f-interval').value || '5', 10));
    return {
      id,
      name: card.querySelector('.f-name').value.trim() || 'Jogo',
      url: card.querySelector('.f-url').value.trim(),
      monitor: {
        checkIntervalMs: intervalSec * 1000,
        freezeMinutes: parseInt(card.querySelector('.f-freeze').value || '10', 10),
        numericSelector: card.querySelector('.f-selector').value.trim(),
        numericThreshold: parseInt(card.querySelector('.f-threshold').value || '50', 10),
        numericLabel: card.querySelector('.f-label').value.trim() || 'Recurso acabando',
        alertKeywords: splitCsv(card.querySelector('.f-keywords').value),
        disconnectKeywords: splitCsv(card.querySelector('.f-disc').value),
        autoReloadOnDisconnect: card.querySelector('.f-reload-disc').checked,
        autoReloadOnFreeze: card.querySelector('.f-reload-freeze').checked,
        scheduledReloadHours: parseInt(card.querySelector('.f-sched').value || '0', 10),
      },
    };
  });

  invokeSafe('save_app_settings', { payload: { alerts, presets, tabs } }, 'Configurações salvas').then(() => {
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
  invokeSafe('set_tab_zoom', { tabId: activeTabId, zoom: val });
}

function lerTela() {
  const btn = document.getElementById('btnDump');
  if (btn) btn.textContent = 'Lendo...';
  invokeSafe('dump_active_screen');
}

function navegar() {
  const url = document.getElementById('urlInput').value;
  invokeSafe('navigate_active', { url });
}

function abrirFormNovaAba() {
  if (document.body.classList.contains('compact')) {
    alternarModoCompacto();
  }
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
  invokeSafe('create_tab', { name, url });
  fecharFormNovaAba();
}

function alternarMuteGeral() {
  allMuted = !allMuted;
  document.getElementById('btnMuteAll').classList.toggle('ativo', allMuted);
  invokeSafe('toggle_mute_all', { mute: allMuted }, allMuted ? 'Todas as abas mutadas' : 'Áudio restaurado');
}

function alternarAlertas() {
  alertsOn = !alertsOn;
  invokeSafe('toggle_alerts', { enabled: alertsOn });
}

function testarAlerta() {
  invokeSafe('trigger_alert', {
    tabId: activeTabId,
    tabName: 'IDLEDECK',
    title: 'Teste de Alerta',
    message: 'Notificações configuradas e ativas.',
    force: true,
  });
}

function ativarBlackout() {
  fecharPaineis();
  document.getElementById('blackout').classList.add('visivel');
  invokeSafe('toggle_blackout', { active: true });
}

function desativarBlackout() {
  document.getElementById('blackout').classList.remove('visivel');
  invokeSafe('toggle_blackout', { active: false });
}

window.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    if (document.getElementById('blackout').classList.contains('visivel')) {
      desativarBlackout();
    } else if (document.getElementById('pickerBar').classList.contains('visivel')) {
      cancelarSeletorVisual();
    } else if (document.getElementById('externalUrlBar').classList.contains('visivel')) {
      fecharUrlExterna();
    } else if (document.getElementById('tabActionBar').classList.contains('visivel')) {
      fecharAcaoAba();
    } else if (document.getElementById('newTabBar').style.display === 'flex') {
      fecharFormNovaAba();
    } else if (openPanel) {
      fecharPaineis();
    }
  }
});

window.addEventListener('DOMContentLoaded', () => {
  invokeSafe('init_workspace');
  setTimeout(() => verificarAtualizacoes(true), 4000);
});

function verificarAtualizacoes(silent = true) {
  const btnCheck = document.getElementById('btnCheckUpdate');
  if (!silent && btnCheck) {
    btnCheck.disabled = true;
    btnCheck.textContent = 'Verificando...';
  }

  invoke('check_for_update')
    .then((res) => {
      if (res && res.available && res.version) {
        availableUpdateVersion = res.version;
        const btnUpdate = document.getElementById('btnUpdate');
        if (btnUpdate) {
          btnUpdate.textContent = `Atualizar v${res.version}`;
          btnUpdate.style.display = 'inline-flex';
        }
        if (!silent) {
          showToast(`Nova versão disponível: v${res.version}`, 'success');
        }
      } else if (!silent) {
        showToast('Você já está na versão mais recente', 'info');
      }
    })
    .catch((err) => {
      if (!silent) {
        showToast(String(err || 'Erro ao verificar atualizações'), 'error');
      }
    })
    .finally(() => {
      if (!silent && btnCheck) {
        btnCheck.disabled = false;
        btnCheck.textContent = 'Verificar atualizações';
      }
    });
}

function instalarAtualizacao() {
  if (updatingNow) return;
  updatingNow = true;
  const btnUpdate = document.getElementById('btnUpdate');
  if (btnUpdate) {
    btnUpdate.disabled = true;
    btnUpdate.textContent = 'Baixando...';
  }

  invoke('install_update').catch((err) => {
    updatingNow = false;
    if (btnUpdate) {
      btnUpdate.disabled = false;
      btnUpdate.textContent = availableUpdateVersion ? `Atualizar v${availableUpdateVersion}` : 'Atualizar';
    }
    showToast(String(err || 'Erro ao instalar atualização'), 'error');
  });
}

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
