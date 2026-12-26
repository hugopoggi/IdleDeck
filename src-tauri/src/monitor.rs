use crate::config::TabMonitorConfig;

pub fn build_monitor_script(
    tab_id: &str,
    tab_name: &str,
    monitor: &TabMonitorConfig,
    cooldown_min: u64,
) -> String {
    let id_json = serde_json::to_string(tab_id).unwrap_or_else(|_| "\"tab\"".to_string());
    let name_json = serde_json::to_string(tab_name).unwrap_or_else(|_| "\"Jogo\"".to_string());
    let mon_json = serde_json::to_string(monitor).unwrap_or_else(|_| "{}".to_string());

    format!(
        r#"
(function() {{
  if (window.top !== window.self) return;
  window.__idleDeckMon = {mon_json};
  window.__idleDeckTabName = {name_json};
  window.__idleDeckCooldownMin = {cooldown_min};


  if (!window.__idleDeckAudioHooked) {{
    window.__idleDeckAudioHooked = true;
    window.__idleDeckMuted = false;
    const trackedMedia = new Set();
    const trackedContexts = new Set();

    const OrigAudio = window.Audio;
    if (OrigAudio) {{
      window.Audio = function(...args) {{
        const a = new OrigAudio(...args);
        trackedMedia.add(a);
        if (window.__idleDeckMuted) a.muted = true;
        return a;
      }};
      window.Audio.prototype = OrigAudio.prototype;
    }}

    const origPlay = HTMLMediaElement.prototype.play;
    if (origPlay) {{
      HTMLMediaElement.prototype.play = function(...args) {{
        trackedMedia.add(this);
        if (window.__idleDeckMuted) this.muted = true;
        return origPlay.apply(this, args);
      }};
    }}

    function patchAudioCtx(name) {{
      const Orig = window[name];
      if (!Orig) return;
      const Patched = function(...args) {{
        const ctx = new Orig(...args);
        trackedContexts.add(ctx);
        const origResume = ctx.resume.bind(ctx);
        ctx.__idleOrigResume = origResume;
        ctx.resume = function() {{
          if (window.__idleDeckMuted) return Promise.resolve();
          return origResume();
        }};
        if (window.__idleDeckMuted && ctx.state === 'running') {{
          ctx.suspend().catch(() => {{}});
        }}
        return ctx;
      }};
      Patched.prototype = Orig.prototype;
      window[name] = Patched;
    }}
    patchAudioCtx('AudioContext');
    patchAudioCtx('webkitAudioContext');

    window.__idleDeckSetMuted = function(muted) {{
      window.__idleDeckMuted = Boolean(muted);
      document.querySelectorAll('audio,video').forEach((el) => {{
        trackedMedia.add(el);
        el.muted = window.__idleDeckMuted;
      }});
      trackedMedia.forEach((el) => {{
        try {{ el.muted = window.__idleDeckMuted; }} catch (_) {{}}
      }});
      trackedContexts.forEach((ctx) => {{
        try {{
          if (window.__idleDeckMuted) {{
            if (ctx.state === 'running') ctx.suspend().catch(() => {{}});
          }} else {{
            if (ctx.state === 'suspended' && ctx.__idleOrigResume) {{
              ctx.__idleOrigResume().catch(() => {{}});
            }}
          }}
        }} catch (_) {{}}
      }});
    }};
  }}

  if (window.__idleDeckMonitorStarted) return;
  window.__idleDeckMonitorStarted = true;

  const TAB_ID = {id_json};
  const cooldowns = {{}};
  let lastSnapshot = '';
  let lastChange = Date.now();
  let lastMetric = null;
  let startedAt = Date.now();

  const titleQueue = [];
  let titleBusy = false;
  let savedTitle = document.title;

  function flushTitleQueue() {{
    if (titleBusy || titleQueue.length === 0) return;
    titleBusy = true;
    const item = titleQueue.shift();
    if (!document.title.startsWith('__IDLEDECK_')) {{
      savedTitle = document.title;
    }}
    document.title = item.prefix + JSON.stringify(item.obj);
    setTimeout(() => {{
      titleBusy = false;
      if (titleQueue.length > 0) {{
        flushTitleQueue();
      }} else if (document.title.startsWith('__IDLEDECK_')) {{
        document.title = savedTitle;
      }}
    }}, 80);
  }}

  function sendTitle(prefix, obj) {{
    titleQueue.push({{ prefix, obj }});
    flushTitleQueue();
  }}

  function sendAlert(key, title, message, cdMin) {{
    const now = Date.now();
    const limit = (cdMin || window.__idleDeckCooldownMin || 5) * 60 * 1000;
    if (cooldowns[key] && (now - cooldowns[key]) < limit) return false;
    cooldowns[key] = now;

    sendTitle('__IDLEDECK_ALERT__', {{
      tabId: TAB_ID,
      tabName: window.__idleDeckTabName || 'Jogo',
      title: title,
      message: message,
      force: false
    }});
    return true;
  }}

  setInterval(() => {{
    if (!document.body) return;
    const MON = window.__idleDeckMon || {{}};
    const text = document.body.innerText || '';

    if (MON.scheduledReloadHours && MON.scheduledReloadHours > 0) {{
      const elapsedHours = (Date.now() - startedAt) / 3600000;
      if (elapsedHours >= MON.scheduledReloadHours) {{
        startedAt = Date.now();
        location.reload();
        return;
      }}
    }}

    if (MON.numericSelector) {{
      try {{
        const el = document.querySelector(MON.numericSelector);
        if (el) {{
          const digits = (el.textContent || '').replace(/[.,]/g, '').match(/\d+/);
          if (digits) {{
            const val = parseInt(digits[0], 10);
            if (val !== lastMetric) {{
              lastMetric = val;
              sendTitle('__IDLEDECK_METRIC__', {{ tabId: TAB_ID, value: val }});
            }}
            if (val <= (MON.numericThreshold ?? 50)) {{
              sendAlert(
                'numeric',
                MON.numericLabel || 'Recurso acabando',
                'Restam apenas ' + val + ' unidades.',
                window.__idleDeckCooldownMin
              );
            }}
          }}
        }}
      }} catch (_) {{}}
    }}

    const textLower = text.toLowerCase();

    if (Array.isArray(MON.alertKeywords)) {{
      const found = MON.alertKeywords.find((kw) => kw && textLower.includes(kw.toLowerCase()));
      if (found) {{
        sendAlert('keyword', 'Evento detectado', 'Encontrado "' + found + '" na tela.', 2);
      }}
    }}

    if (Array.isArray(MON.disconnectKeywords)) {{
      const disc = MON.disconnectKeywords.find((kw) => kw && textLower.includes(kw.toLowerCase()));
      if (disc) {{
        const fired = sendAlert('disconnect', 'Sessão desconectada', 'Detectado "' + disc + '" na aba.', 2);
        if (fired && MON.autoReloadOnDisconnect) {{
          setTimeout(() => location.reload(), 3000);
        }}
      }}
    }}

    if (MON.freezeMinutes && MON.freezeMinutes > 0) {{
      if (text !== lastSnapshot) {{
        lastSnapshot = text;
        lastChange = Date.now();
      }} else {{
        const idleMin = (Date.now() - lastChange) / 60000;
        if (idleMin >= MON.freezeMinutes) {{
          const fired = sendAlert(
            'freeze',
            'Aba aparentemente congelada',
            'Nenhuma atualização nos últimos ' + MON.freezeMinutes + ' minutos.',
            MON.freezeMinutes
          );
          if (fired && MON.autoReloadOnFreeze) {{
            lastChange = Date.now();
            setTimeout(() => location.reload(), 3000);
          }}
        }}
      }}
    }}
  }}, 5000);
}})();
"#,
        id_json = id_json,
        name_json = name_json,
        mon_json = mon_json,
        cooldown_min = cooldown_min
    )
}

pub fn build_screen_dump_script(tab_name: &str) -> String {
    let name_json = serde_json::to_string(tab_name).unwrap_or_else(|_| "\"Aba\"".to_string());

    format!(
        r#"
(function() {{
  function sendViaTitle(payloadObj) {{
    const prev = document.title;
    const raw = JSON.stringify(payloadObj);
    const CHUNK = 3500;
    const parts = [];
    for (let i = 0; i < raw.length; i += CHUNK) {{
      parts.push(raw.slice(i, i + CHUNK));
    }}

    document.title = '__IDLEDECK_DUMP_START__';
    let idx = 0;
    function next() {{
      if (idx < parts.length) {{
        document.title = '__IDLEDECK_DUMP_CHUNK__' + parts[idx];
        idx++;
        setTimeout(next, 25);
      }} else {{
        document.title = '__IDLEDECK_DUMP_END__';
        setTimeout(() => {{ document.title = prev; }}, 50);
      }}
    }}
    setTimeout(next, 25);
  }}

  try {{
    const tabName = {name_json};
    const fullText = (document.body && document.body.innerText) ? document.body.innerText : '';

    function getCssSelector(el) {{
      if (!el || el.nodeType !== 1) return '';
      if (el.id) return '#' + CSS.escape(el.id);
      const parts = [];
      let cur = el;
      let depth = 0;
      while (cur && cur.nodeType === 1 && cur !== document.body && depth < 5) {{
        let part = cur.tagName.toLowerCase();
        if (cur.id) {{
          parts.unshift('#' + CSS.escape(cur.id));
          break;
        }}
        if (cur.className && typeof cur.className === 'string') {{
          const cls = cur.className.trim().split(/\s+/).filter(c => c && !c.includes(':') && !c.includes('[')).slice(0, 2);
          if (cls.length) part += '.' + cls.map(c => CSS.escape(c)).join('.');
        }}
        const parent = cur.parentElement;
        if (parent) {{
          const siblings = Array.from(parent.children).filter(s => s.tagName === cur.tagName);
          if (siblings.length > 1) {{
            part += ':nth-of-type(' + (siblings.indexOf(cur) + 1) + ')';
          }}
        }}
        parts.unshift(part);
        cur = parent;
        depth++;
      }}
      return parts.join(' > ');
    }}

    const items = [];
    const seen = new Set();
    const all = document.querySelectorAll('span, div, p, b, strong, small, td, li, button, label');
    for (const el of all) {{
      if (el.children.length > 2) continue;
      const txt = (el.textContent || '').trim().replace(/\s+/g, ' ');
      if (!txt || txt.length > 60 || !/\d/.test(txt)) continue;
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) continue;
      const sel = getCssSelector(el);
      const key = sel + '|' + txt;
      if (seen.has(key)) continue;
      seen.add(key);
      items.push(txt + '   --->   ' + sel);
      if (items.length >= 150) break;
    }}

    sendViaTitle({{
      tabName: tabName,
      fullText: fullText,
      numericElements: items
    }});
  }} catch (e) {{
    sendViaTitle({{
      tabName: 'ERRO',
      fullText: String(e),
      numericElements: []
    }});
  }}
}})();
"#,
        name_json = name_json
    )
}

pub fn build_element_picker_script(tab_id: &str) -> String {
    let id_json = serde_json::to_string(tab_id).unwrap_or_else(|_| "\"tab\"".to_string());
    format!(
        r#"
(function() {{
  if (typeof window.__idleDeckStopPicker === 'function') {{
    window.__idleDeckStopPicker();
  }}

  const TAB_ID = {id_json};
  let savedTitle = document.title;

  function sendPickerTitle(prefix, obj) {{
    if (!document.title.startsWith('__IDLEDECK_')) {{
      savedTitle = document.title;
    }}
    document.title = prefix + JSON.stringify(obj);
    setTimeout(() => {{
      if (document.title.startsWith('__IDLEDECK_')) {{
        document.title = savedTitle;
      }}
    }}, 80);
  }}

  const highlight = document.createElement('div');
  highlight.setAttribute('data-idledeck-picker', '1');
  highlight.style.cssText = [
    'position:fixed',
    'pointer-events:none',
    'z-index:2147483646',
    'border:2px solid #38bdf8',
    'background:rgba(56,189,248,0.14)',
    'border-radius:4px',
    'box-sizing:border-box',
    'display:none'
  ].join(';');

  const tooltip = document.createElement('div');
  tooltip.setAttribute('data-idledeck-picker', '1');
  tooltip.style.cssText = [
    'position:fixed',
    'pointer-events:none',
    'z-index:2147483647',
    'background:#0f172a',
    'color:#f8fafc',
    'border:1px solid #38bdf8',
    'border-radius:6px',
    'padding:4px 8px',
    'font:600 11px/1.3 "Segoe UI",system-ui,sans-serif',
    'box-shadow:0 4px 12px rgba(0,0,0,0.45)',
    'max-width:280px',
    'white-space:nowrap',
    'overflow:hidden',
    'text-overflow:ellipsis',
    'display:none'
  ].join(';');

  document.documentElement.appendChild(highlight);
  document.documentElement.appendChild(tooltip);

  function parseNumeric(txt) {{
    const digits = (txt || '').replace(/[.,]/g, '').match(/\d+/);
    return digits ? parseInt(digits[0], 10) : null;
  }}

  function isUnique(sel, target) {{
    try {{
      const list = document.querySelectorAll(sel);
      return list.length === 1 && list[0] === target;
    }} catch (_) {{
      return false;
    }}
  }}

  function buildUniqueSelector(el) {{
    if (!el || el.nodeType !== 1) return '';
    if (el.id) {{
      const idSel = '#' + CSS.escape(el.id);
      if (isUnique(idSel, el)) return idSel;
    }}
    const testId = el.getAttribute('data-testid');
    if (testId) {{
      const testSel = '[data-testid="' + testId.replace(/"/g, '\\"') + '"]';
      if (isUnique(testSel, el)) return testSel;
    }}

    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== document.body && cur !== document.documentElement && depth < 10) {{
      let part = cur.tagName.toLowerCase();
      if (cur.id) {{
        const idSel = '#' + CSS.escape(cur.id);
        parts.unshift(idSel);
        const full = parts.join(' > ');
        if (isUnique(full, el)) return full;
        break;
      }}

      if (cur.className && typeof cur.className === 'string') {{
        const cls = cur.className
          .trim()
          .split(/\s+/)
          .filter((c) => c && !/[:\[\]\/!@]/.test(c))
          .slice(0, 2);
        if (cls.length) {{
          part += '.' + cls.map((c) => CSS.escape(c)).join('.');
        }}
      }}

      const parent = cur.parentElement;
      if (parent) {{
        const sameTag = Array.from(parent.children).filter((s) => s.tagName === cur.tagName);
        if (sameTag.length > 1) {{
          const idx = sameTag.indexOf(cur) + 1;
          part += ':nth-of-type(' + idx + ')';
        }}
      }}

      parts.unshift(part);
      const candidate = parts.join(' > ');
      if (isUnique(candidate, el)) return candidate;
      cur = parent;
      depth++;
    }}

    return parts.join(' > ');
  }}

  function isOverlay(el) {{
    return !el || (el.hasAttribute && el.hasAttribute('data-idledeck-picker'));
  }}

  function onMove(e) {{
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (isOverlay(el) || el === document.documentElement || el === document.body) {{
      highlight.style.display = 'none';
      tooltip.style.display = 'none';
      return;
    }}
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    highlight.style.left = rect.left + 'px';
    highlight.style.top = rect.top + 'px';
    highlight.style.width = rect.width + 'px';
    highlight.style.height = rect.height + 'px';
    highlight.style.display = 'block';

    const rawText = (el.textContent || '').trim().replace(/\s+/g, ' ');
    const shortText = rawText.length > 28 ? rawText.slice(0, 28) + '...' : rawText;
    const num = parseNumeric(rawText);
    tooltip.textContent = num !== null
      ? shortText + '  →  valor: ' + num
      : (shortText || el.tagName.toLowerCase()) + '  →  sem número';

    const tipX = Math.min(Math.max(8, e.clientX + 12), window.innerWidth - 290);
    const tipY = rect.top > 34 ? rect.top - 28 : Math.min(rect.bottom + 6, window.innerHeight - 30);
    tooltip.style.left = tipX + 'px';
    tooltip.style.top = tipY + 'px';
    tooltip.style.display = 'block';
  }}

  function blockEvent(e) {{
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
  }}

  function onClick(e) {{
    if (e.button !== 0) return;
    blockEvent(e);
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (isOverlay(el) || el === document.documentElement || el === document.body) return;

    const selector = buildUniqueSelector(el);
    const sampleText = (el.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 80);
    const numericValue = parseNumeric(sampleText);

    cleanup();
    sendPickerTitle('__IDLEDECK_PICKED__', {{
      tabId: TAB_ID,
      selector: selector,
      sampleText: sampleText,
      numericValue: numericValue
    }});
  }}

  function onKeyDown(e) {{
    if (e.key === 'Escape') {{
      blockEvent(e);
      cleanup();
      sendPickerTitle('__IDLEDECK_PICK_CANCEL__', {{ tabId: TAB_ID }});
    }}
  }}

  const events = [
    ['mousemove', onMove],
    ['mousedown', blockEvent],
    ['pointerdown', blockEvent],
    ['mouseup', blockEvent],
    ['pointerup', blockEvent],
    ['click', onClick],
    ['keydown', onKeyDown]
  ];

  function cleanup() {{
    for (const [name, fn] of events) {{
      window.removeEventListener(name, fn, true);
    }}
    highlight.remove();
    tooltip.remove();
    if (window.__idleDeckStopPicker === cleanup) {{
      delete window.__idleDeckStopPicker;
    }}
  }}

  for (const [name, fn] of events) {{
    window.addEventListener(name, fn, true);
  }}
  window.__idleDeckStopPicker = cleanup;
}})();
"#,
        id_json = id_json
    )
}

pub fn build_stop_picker_script() -> &'static str {
    "if (window.__idleDeckStopPicker) { window.__idleDeckStopPicker(); }"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_script_embeds_tab_id_and_protocol_prefix() {
        let script = build_element_picker_script("tab-\"alpha\"");
        assert!(script.contains(r#"const TAB_ID = "tab-\"alpha\"";"#));
        assert!(script.contains("__IDLEDECK_PICKED__"));
        assert!(script.contains("__IDLEDECK_PICK_CANCEL__"));
        assert!(build_stop_picker_script().contains("__idleDeckStopPicker"));
    }
}
