/* ═══════════════════════════════════════════════════════════════════════
 * RBTimer Desktop — bridge between the original app engine and the Tauri shell.
 *
 * The MAIN window keeps the untouched original engine and is the single
 * source of truth (it stays alive when hidden — close-to-tray).
 * This bridge:
 *   • forwards app bus events to the desktop shell / other windows  (rb:ev)
 *   • serves command requests from the mini panel                   (rb:cmd → rb:res)
 *   • exposes window.__RBDesktop for Rust-driven hotkeys & the heartbeat tick
 *
 * Graceful degradation: outside Tauri (plain browser) this file does nothing.
 * ═══════════════════════════════════════════════════════════════════════ */
(function () {
  'use strict';
  if (!window.__TAURI__) return; // running in a normal browser — nothing to do
  const T = window.__TAURI__;
  const ev = T.event;

  /* ---------- 1. forward app events to the shell & other windows ---------- */
  const FWD = [
    'timer:tick', 'timer:changed', 'timer:restored',
    'timer:completed', 'timer:stopped', 'timer:warning',
    'timer:stepStarted', 'timer:stepCompleted', 'timer:awaiting', 'timer:reset',
    'alarm:show', 'alarm:clear', 'alarm:toast',
    'settings:changed', 'data:changed',
  ];
  FWD.forEach(name => AppBus.on(name, payload => {
    try { ev.emit('rb:ev', { name, payload: payload ?? null }); } catch { /* noop */ }
  }));

  /* ---------- 2. command service (mini panel / tray / hotkeys) ---------- */
  function lists() {
    return {
      presets: State.presets,
      cycles: State.cycles,
      categories: State.categories,
      appSettings: { theme: State.settings.theme, digits: State.settings.digits },
      list: engine.listSnapshot(),
    };
  }

  function quickStart(a) {
    const r = engine.createStandalone({
      name: (a && a.name) || '',
      ms: Number(a && a.ms) || 0,
      categoryId: (a && a.categoryId) || null,
    });
    if (!r.ok) return r;
    const s = engine.start(r.id);
    return s.ok ? { ok: true, id: r.id } : s;
  }

  /** rebuild the LAST finished session from its real stored config and start it.
   *  Mode-aware: cycles come back as cycles, standalone as standalone — no guessing. */
  function restartLast() {
    let last = null;
    try {
      const hist = storage.read('sessions', []) || [];
      last = hist.length ? hist[hist.length - 1] : null;
    } catch { last = null; }
    if (!last || !last.id) return { ok: false, error: 'no_history' };
    let r;
    if (last.mode === 'cycle' && last.cy && Array.isArray(last.cy.steps)) {
      r = engine.createCycle({
        name: last.name || '',
        steps: last.cy.steps.map(x => ({ ...x })),
        repeats: last.cy.repeats,
        transitionDefault: last.cy.transitionDefault,
        categoryId: last.categoryId || null,
      });
    } else {
      r = engine.createStandalone({
        name: last.name || '',
        ms: last.plannedMs,
        categoryId: last.categoryId || null,
      });
    }
    if (!r.ok) return r;
    const s = engine.start(r.id);
    return s.ok ? { ok: true, id: r.id } : s;
  }

  /** stop the focused timer and immediately start an identical fresh one */
  function restartFocused() {
    const r = engine.reset();
    if (r.ok && r.create && r.create.ok && r.create.id) {
      const s = engine.start(r.create.id);
      return s.ok ? { ok: true, id: r.create.id } : s;
    }
    if (r.ok) return { ok: true };
    /* nothing active → rebuild from history */
    return restartLast();
  }

  /** shared toggle used by hotkey / tray / panel: pause↔resume↔start, confirm awaiting */
  function toggleRun() {
    const focus = engine.snapshot();
    if (focus && focus.id) {
      if (focus.status === 'awaiting') return engine.confirmNext();
      if (focus.status === 'running') return engine.pause();
      if (focus.status === 'paused') return engine.resume();
      if (focus.status === 'created') return engine.start(focus.id);
    }
    const p = (State.presets && State.presets[0]) || null;
    if (p) return quickStart({ name: p.name, ms: p.ms, categoryId: p.categoryId });
    return { ok: false, error: 'nothing_to_start' };
  }

  const OPS = {
    get_lists: () => lists(),
    get_snapshot: () => engine.listSnapshot(),
    quick_start: a => quickStart(a || {}),
    start_cycle: a => {
      const cy = State.cycles.find(c => c.id === (a && a.cycleId));
      if (!cy) return { ok: false, error: 'no_cycle' };
      const r = engine.createCycle({
        name: cy.name,
        steps: cy.steps.map(x => ({ ...x })),
        repeats: cy.repeats,
        transitionDefault: cy.transitionDefault,
        categoryId: cy.categoryId || null,
      });
      if (!r.ok) return r;
      const s = engine.start(r.id);
      return s.ok ? { ok: true, id: r.id } : s;
    },
    pause: a => engine.pause(a && a.id),
    resume: a => engine.resume(a && a.id),
    start: a => engine.start(a && a.id),
    stop: a => engine.stop(a && a.id),
    reset: a => engine.reset(a && a.id),
    restart: () => restartFocused(),
    toggle_run: () => toggleRun(),
    add_time: a => engine.addTime(Number(a && a.ms) || 0, a && a.id),
    reduce_time: a => engine.reduceTime(Number(a && a.ms) || 0, a && a.id),
    set_time: a => engine.setTime(Number(a && a.ms) || 0, a && a.id),
    skip_step: a => engine.skipStep(a && a.id),
    confirm_next: a => engine.confirmNext(a && a.id),
    lock: a => engine.lock(a && a.id),
    unlock: a => engine.unlock(a && a.id),
    rename: a => engine.rename(a && a.id, a && a.name),
    set_notes: a => engine.setNotes(a && a.text, a && a.id),
    set_focus: a => engine.setFocus(a && a.id),
    silence: () => alarm.silence(),
    alarm_stop: () => alarm.stop(),
    restart_last: () => restartLast(),
    snooze: a => alarm.snooze(Number(a && a.min) || 5),
  };

  ev.listen('rb:cmd', e => {
    const c = e.payload || {};
    const op = OPS[c.op];
    if (!op) { ev.emit('rb:res', { reqId: c.reqId, ok: false, error: 'unknown_op' }); return; }
    let data = null, ok = true, error = null;
    try { data = op(c.args || {}); } catch (err) { ok = false; error = String((err && err.message) || err); }
    try { ev.emit('rb:res', { reqId: c.reqId, ok, data, error }); } catch { /* noop */ }
  });

  /* ---------- 3. Rust-driven entry points ---------- */
  window.__RBDesktop = {
    /** global hotkeys & tray actions (called via webview eval from Rust) */
    hotkey(action) {
      try {
        switch (action) {
          case 'start_pause': return toggleRun();
          case 'restart':     return restartFocused();
          case 'reset':       return engine.reset();
          case 'silence':     return alarm.silence();
          case 'snooze':      return alarm.snooze(5);
          default:            return { ok: false, error: 'unknown_action' };
        }
      } catch (err) { console.error('[bridge]', err); }
    },
    /** heartbeat insurance tick — driven by Rust every second while something
     *  counts down, so alarm precision survives the most aggressive throttling */
    tick() {
      try { engine.tick(); if (alarm.driverTick) alarm.driverTick(); } catch { /* noop */ }
    },
  };

  try { ev.emit('rb:ready', {}); } catch { /* noop */ }
})();
