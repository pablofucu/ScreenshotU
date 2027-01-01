<script lang="ts">
  // Partidas guardadas: arriba el estado actual («qué está aplicado ahora» y, en PC cliente, la comparativa
  // Este PC ↔ PC principal); a la izquierda la línea de tiempo cronológica (más reciente arriba, sin ruido de
  // respaldos automáticos salvo que se pidan); a la derecha la copia elegida con su relación temporal y archivos.
  import { app } from '../lib/store.svelte';
  import { IS_TABLET } from '../lib/backend';
  import { installedHere, isClient } from '../lib/clientgames';
  import {
    clientSync, saveSync, saveSyncView, syncGameSave,
  } from '../lib/clientsync.svelte';
  import { clientMode } from '../lib/ipc';
  import { fmtBytes } from '../lib/controller.svelte';
  import { fmtHM } from '../lib/stats';
  import {
    KIND_SHORT, STATE_LABEL, activeCopy, addEmulatorTemplate, backupNow, closeMenu, copyRelation, copyShortTitle, copyTitle, dayLabel, dismissSuggestion, hiddenSafetyCount, hhmm, isCopyActive, isCopyLocal, locsClick, menuItems, openLocs, openMenu, originLabel, pickRow,
    reloadSaves, restoreCopy, restoreFile, rowHelp, runMenu, savesCmd, savesRows, savesSummary, selectCopy, selectedCopy, setFilter, sv, togglePin, toggleSafetyCopies, visibleCopies, visibleFiles, when,
    type CopyFile, type FileFilter, type SaveCopy, type SaveRow,
  } from '../lib/saves.svelte';
  import Hints from '../components/Hints.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Thumb from '../components/Thumb.svelte';

  const info = $derived(sv.info);
  const allCopies = $derived(info?.copies ?? []);
  const copies = $derived(visibleCopies(info, sv.showSafety));
  const safetyHidden = $derived(hiddenSafetyCount(info));
  const copy = $derived(selectedCopy());
  const active = $derived(activeCopy(info));
  const cur = $derived(info?.current);
  const drawer = $derived(sv.focus === 'locs');
  const files = $derived(visibleFiles());
  const copyIsActive = $derived(isCopyActive(copy, info));
  const rel = $derived(copy ? copyRelation(copy, info) : null);

  /* ---------- el juego en la biblioteca: capturas, sesiones y modo PC cliente ---------- */
  const title = $derived(info ? app.lib.platforms.flatMap((p) => p.titles).find((t) => t.gameId === info.gameId || t.id === info.gameId) : undefined);
  const canClientSync = $derived.by(() => { void clientSync.localVer; return isClient() && !IS_TABLET && !!title && installedHere(title); });
  const hostName = $derived(clientMode?.hostName || 'PC principal');
  const syncView = $derived(saveSyncView(title?.id, saveSync.nowMs));
  const localSum = $derived(sv.localSummary);

  /** Estado real de coincidencia entre Este PC y el PC principal usando huellas SHA-256. */
  const clientCompare = $derived.by(() => {
    const lfp = localSum?.contentFingerprint || null;
    const hfp = cur?.contentFingerprint || active?.contentFingerprint || null;
    const sameBytes = !!lfp && !!hfp && lfp === hfp;
    const localMatchedCopy = lfp ? allCopies.find((c) => c.contentFingerprint === lfp) : undefined;
    const localMod = localSum?.modifiedMs ?? 0;
    const hostMod = cur?.modifiedMs || active?.createdMs || 0;
    let tone: 'ok' | 'warn' | 'bad' | 'neutral' = 'neutral';
    let badge = 'Sin sincronizar';
    if (syncView.conflict) { tone = 'bad'; badge = 'Dos versiones distintas'; }
    else if (sameBytes && !syncView.pending) { tone = 'ok'; badge = 'Sincronizadas'; }
    else if (sameBytes) { tone = 'ok'; badge = 'Misma partida'; }
    else if (localSum?.hasFiles && !cur?.exists) { tone = 'warn'; badge = 'Solo en este PC'; }
    else if (!localSum?.hasFiles && cur?.exists) { tone = 'warn'; badge = `Solo en ${hostName}`; }
    else if (localMod > hostMod + 2000) { tone = 'warn'; badge = 'Este PC más reciente'; }
    else if (hostMod > localMod + 2000) { tone = 'warn'; badge = `${hostName} más reciente`; }
    else if (syncView.pending) { tone = 'warn'; badge = syncView.label; }
    else { tone = 'ok'; badge = syncView.label; }
    return { sameBytes, localMatchedCopy, tone, badge };
  });

  async function doClientSync(resolution?: 'push' | 'pull') {
    if (!title) return;
    const ok = await syncGameSave(title.id, title.name, resolution);
    if (ok) await reloadSaves();
  }

  const DAY = 864e5;
  const dayStartMs = (ms: number) => { const d = new Date(ms); d.setHours(0, 0, 0, 0); return d.getTime(); };
  function playedOn(ms: number): number {
    const a = dayStartMs(ms), b = a + DAY;
    return (title?.plays ?? []).reduce((n, p) => n + Math.max(0, Math.min(p[1], b) - Math.max(p[0], a)), 0);
  }
  function sessionMs(c: SaveCopy): number {
    const p = (title?.plays ?? []).find((x) => c.createdMs >= x[0] && c.createdMs <= x[1] + 10 * 60000);
    return p ? Math.min(c.createdMs, p[1]) - p[0] : 0;
  }
  function shotBefore(c: SaveCopy): string | null {
    const lim = c.createdMs - new Date(c.createdMs).getTimezoneOffset() * 60000;
    let best: { path: string; date: number } | null = null;
    for (const s of title?.shots ?? []) if (s.date <= lim && (!best || s.date > best.date)) best = s;
    return best?.path ?? null;
  }
  const shot = $derived(copy ? shotBefore(copy) : null);
  const session = $derived(copy ? sessionMs(copy) : 0);

  /* ---------- grupos cronológicos por día (más reciente arriba) ---------- */
  const totalBytes = $derived(allCopies.reduce((a, c) => a + c.size, 0));
  const groups = $derived.by(() => {
    const out: Array<{ key: number; label: string; played: number; items: Array<{ c: SaveCopy; i: number }> }> = [];
    copies.forEach((c, i) => {
      const key = dayStartMs(c.createdMs);
      let g = out[out.length - 1];
      if (!g || g.key !== key) { g = { key, label: dayLabel(c.createdMs), played: playedOn(c.createdMs), items: [] }; out.push(g); }
      g.items.push({ c, i });
    });
    return out;
  });

  /** Etiqueta de dónde está aplicada esta copia (en local o multi-PC). */
  function appliedBadge(c: SaveCopy): { text: string; tone: 'ok' | 'acc' } | null {
    const onHost = isCopyActive(c, info);
    if (!canClientSync) return onHost ? { text: 'Aplicada', tone: 'ok' } : null;
    const onLocal = isCopyLocal(c, localSum);
    if (onHost && onLocal) return { text: 'En ambos', tone: 'ok' };
    if (onLocal) return { text: 'En este PC', tone: 'acc' };
    if (onHost) return { text: `En ${hostName}`, tone: 'ok' };
    return null;
  }

  /* ---------- tabla de archivos y resumen legible ---------- */
  const cmpFiles = $derived(sv.cmp?.files ?? []);
  const cnt = $derived({
    all: cmpFiles.length,
    changed: cmpFiles.filter((f) => f.state === 'changed').length,
    onlyCopy: cmpFiles.filter((f) => f.state === 'onlyCopy').length,
    newNow: cmpFiles.filter((f) => f.state === 'newNow').length,
    same: cmpFiles.filter((f) => f.state === 'same').length,
  });
  const isIdenticalCmp = $derived(!!sv.cmp && cnt.changed === 0 && cnt.onlyCopy === 0 && cnt.newNow === 0 && cnt.same > 0);
  const diffSentence = $derived.by(() => {
    if (!sv.cmp) return '';
    if (isIdenticalCmp) return 'Idéntica a la partida que tiene el juego ahora mismo.';
    const parts: string[] = [];
    if (cnt.changed) parts.push(`${cnt.changed} ${cnt.changed === 1 ? 'archivo cambia' : 'archivos cambian'}`);
    if (cnt.onlyCopy) parts.push(`${cnt.onlyCopy} ${cnt.onlyCopy === 1 ? 'archivo vuelve' : 'archivos vuelven'}`);
    if (cnt.newNow) parts.push(`${cnt.newNow} ${cnt.newNow === 1 ? 'nuevo' : 'nuevos'} ${sv.cleanNew ? 'se borrará' : 'se conserva'}`);
    return parts.length ? `Al restaurar: ${parts.join(', ')}.` : 'Sin cambios respecto a ahora.';
  });

  const CHIPS: Array<[FileFilter, string, string]> = [
    ['all', 'Todos', ''], ['changed', 'cambian', 'chg'], ['onlyCopy', 'vuelven', 'del'], ['newNow', 'nuevos ahora', 'add'], ['same', 'iguales', ''],
  ];
  const place = (f: CopyFile) => (f.registry ? 'Registro' : sv.cmp?.locs[f.loc]?.place.split(' › ').slice(-2).join(' › ') ?? '');
  const shortWhen = (ms: number) => (ms > 0 ? when(ms) : '—');
  const fileMod = (f: CopyFile) => (f.state === 'onlyCopy' ? f.copyMs : f.state === 'changed' ? f.nowMs : f.nowMs || f.copyMs);
  const fileSize = (f: CopyFile) => fmtBytes(f.state === 'newNow' ? f.nowSize : f.size);

  /* ---------- cajón «Dónde guarda» ---------- */
  const rows = $derived.by(() => { void sv.focus; void sv.busy; return savesRows(); });
  const focusedRow = $derived(rows[sv.row]);
  function locText(r: SaveRow): { l: string; v: string; dim?: boolean; sug?: boolean } {
    const i = info!;
    switch (r.k) {
      case 'download': return { l: '↓  Descargar la base de Ludusavi', v: sv.busy === 'download' ? 'Descargando…' : '18 MB' };
      case 'sug': {
        const s = i.suggestions[r.i];
        return { l: s.place, v: `${s.files} ${s.files === 1 ? 'archivo' : 'archivos'} · ${fmtBytes(s.size)}`, sug: true };
      }
      case 'scan': return { l: 'Buscar en la última partida', v: sv.busy === 'scan' ? 'Buscando…' : '' };
      case 'loc': {
        const l = i.locs[r.i];
        return { l: l.place, v: !l.exists ? 'No existe' : l.kind === 'registry' ? originLabel(l) : `${originLabel(l)} · ${l.files} archivos · ${fmtBytes(l.size)}`, dim: !l.enabled };
      }
      case 'adddir': return { l: '＋  Añadir carpeta…', v: '' };
      case 'addfile': return { l: '＋  Añadir archivo…', v: '' };
      case 'import': return sv.confirm === 'import' ? { l: '↓  ¿Importar? Pulsa otra vez', v: `${sv.pendingImport?.plan.files ?? 0} archivos` } : { l: '↓  Importar copia de otro equipo…', v: '' };
      case 'localdir': return { l: '＋  Añadir carpeta local de este equipo…', v: '' };
    }
  }

  /* ---------- pistas de mando (solo en la banda inferior) ---------- */
  const hints = $derived.by<Array<[string, string, string?]>>(() => {
    const armed = sv.confirm === 'all';
    if (sv.focus === 'locs') {
      const r = focusedRow;
      if (r?.k === 'sug') {
        const h: Array<[string, string, string?]> = [
          ['A', 'Añadir y copiar', 'a'],
          ['X', 'Descartar', 'x'],
          ['RB', 'Ignorar siempre', 'rb'],
        ];
        if (!IS_TABLET && !isClient()) h.push(['Y', 'Abrir ubicación', 'y']);
        h.push(['B', 'Volver', 'b']);
        return h;
      }
      const h: Array<[string, string, string?]> = [['A', r?.k === 'loc' ? (info!.locs[r.i].enabled ? 'No copiar' : 'Copiar') : 'Elegir', 'a']];
      if (r?.k === 'loc' && info!.locs[r.i].origin === 'manual') h.push(['X', 'Quitar', 'x']);
      if (!IS_TABLET && !isClient()) h.push(['Y', r?.k === 'loc' ? 'Abrir ubicación' : 'Abrir copias', 'y']);
      h.push(['B', 'Volver', 'b']);
      return h;
    }
    if (sv.focus === 'menu') return [['↑↓', 'Elegir'], ['A', 'Aceptar', 'a'], ['B', 'Cerrar', 'b']];
    if (sv.focus === 'table') {
      const f = files[sv.fileRow];
      return [['↑↓', 'Archivo'], ['←', 'Historial', 'left'], ['A', sv.confirm === f?.entry ? '¿Seguro?' : 'Restaurar este', 'a'], ['LB/RB', 'Filtro', 'lb'], ['Y', 'Más', 'y'], ['B', 'Volver', 'b']];
    }
    const restoreHint = !copy ? 'Copiar ahora' : copyIsActive ? 'Ya aplicada' : armed ? '¿Seguro?' : 'Restaurar';
    return [
      ['↑↓', 'Historial'], ['→', 'Archivos', 'right'], ['A', restoreHint, 'a'],
      ['X', copy?.pinned ? 'No fijar' : 'Fijar', 'x'], ['Y', 'Más', 'y'], ['LB', 'Dónde guarda', 'lb'], ['B', 'Atrás', 'b'],
    ];
  });

  /* ---------- ratón ---------- */
  let root: HTMLDivElement | undefined = $state();
  function onScrim(e: MouseEvent) {
    const t = e.target as HTMLElement;
    if (t === e.currentTarget) { savesCmd('b'); return; }
    if (sv.focus === 'menu' && !t.closest('.smenu, .hints')) closeMenu();
  }
  function ctxCopy(e: MouseEvent, i: number) {
    e.preventDefault(); e.stopPropagation();
    selectCopy(i);
    const r = root!.getBoundingClientRect(), k = r.width / 1280 || 1;
    openMenu([Math.min((e.clientX - r.left) / k, 1280 - 290), Math.min((e.clientY - r.top) / k, 720 - 260)]);
  }
  function clickFile(j: number) { sv.fileRow = j; if (sv.focus !== 'table') sv.focus = 'table'; }

  $effect(() => {
    void sv.sel; void copies.length;
    root?.querySelector(`[data-ci="${sv.sel}"]`)?.scrollIntoView({ block: 'nearest' });
  });
  $effect(() => {
    void sv.fileRow; void sv.focus;
    if (sv.focus === 'table') root?.querySelector(`[data-fj="${sv.fileRow}"]`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim spage" role="presentation" bind:this={root} onclick={onScrim}>
  <TopBar overlay crumbs={[info?.name ?? '', 'Partidas guardadas']} />

  <!-- Franja superior: qué guardado está aplicado ahora (y comparativa Este PC ↔ Principal en modo cliente) -->
  <div class="panel now-bar">
    {#if canClientSync}
      <div class="sync-strip">
        <div class="side-box glass-in">
          <div class="side-k">Este PC</div>
          <div class="side-v">
            {#if !localSum?.hasFiles}
              Sin partida local
            {:else if clientCompare.localMatchedCopy}
              {copyShortTitle(clientCompare.localMatchedCopy)} · {when(clientCompare.localMatchedCopy.createdMs)}
            {:else}
              Cambios locales · {localSum.modifiedMs ? when(localSum.modifiedMs) : `${localSum.files} archivos`}
            {/if}
          </div>
        </div>

        <div class="sync-mid">
          <span class="st-pill {clientCompare.tone}">{clientCompare.badge}</span>
          {#if !clientCompare.sameBytes && !saveSync.busy}
            <div class="dir-mini">
              <button type="button" class="mini-act" title="Usar la partida de este PC y subirla al principal" onclick={() => void doClientSync('push')}>Subir ↑</button>
              <button type="button" class="mini-act" title="Traer la partida del principal a este PC" onclick={() => void doClientSync('pull')}>Bajar ↓</button>
            </div>
          {/if}
        </div>

        <div class="side-box glass-in">
          <div class="side-k">{hostName}</div>
          <div class="side-v">
            {#if active}
              {copyShortTitle(active)} · {when(active.createdMs)}
            {:else if cur?.unsavedChanges}
              Cambios sin copiar · {cur.modifiedMs ? when(cur.modifiedMs) : ''}
            {:else if cur?.exists}
              Partida en disco · {cur.modifiedMs ? when(cur.modifiedMs) : `${cur.files} archivos`}
            {:else}
              Sin partida todavía
            {/if}
          </div>
        </div>

        <div class="now-acts">
          <button
            type="button"
            class={clientCompare.sameBytes ? 'b-soft pill sm' : 'b-main sm'}
            disabled={saveSync.busy}
            title={syncView.detail}
            onclick={() => void doClientSync()}
          >
            <svg class="ic s" viewBox="0 0 24 24"><path d="M21 12a9 9 0 0 1-15 6.7L3 16" /><path d="M3 12a9 9 0 0 1 15-6.7L21 8" /><path d="M21 3v5h-5M3 21v-5h5" /></svg>
            {saveSync.busy && saveSync.id === title?.id ? 'Sincronizando…' : clientCompare.sameBytes ? 'Al día' : 'Sincronizar'}
          </button>
          <button type="button" class="b-soft pill sm" onclick={() => openLocs()}>
            <svg class="ic s" viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>
            Dónde guarda
            <span class="cbadge" class:sug={!!info?.suggestions.length}>{info?.suggestions.length ? `+${info.suggestions.length}` : (info?.locs.filter((l) => l.enabled).length ?? 0)}</span>
          </button>
        </div>
      </div>
    {:else}
      <div class="now-local">
        <div class="now-dot" class:ok={!!active && !cur?.unsavedChanges} class:warn={!!cur?.unsavedChanges}>
          {#if cur?.unsavedChanges}
            <svg class="ic" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 8v5M12 16.5h.01" /></svg>
          {:else if active}
            <svg class="ic" viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5" /></svg>
          {:else}
            <svg class="ic" viewBox="0 0 24 24"><path d="M5 3.5h11l3 3v14H5z" /><path d="M8 3.5v5h7v-5M8 20.5v-6h8v6" /></svg>
          {/if}
        </div>
        <div class="now-txt">
          {#if sv.loading}
            <div class="now-title">Comprobando la partida actual…</div>
            <div class="now-sub">Leyendo ubicaciones y comparando con el historial</div>
          {:else if cur?.unsavedChanges}
            <div class="now-title">Partida en el juego con cambios sin copiar <span class="st-pill warn">Sin copiar</span></div>
            <div class="now-sub">Último cambio {cur.modifiedMs ? when(cur.modifiedMs).toLowerCase() : 'reciente'} · {cur.files} {cur.files === 1 ? 'archivo' : 'archivos'} · {fmtBytes(cur.size)}</div>
          {:else if active}
            <div class="now-title">
              Aplicada ahora: {copyTitle(active)}
              <span class="st-pill ok">Activa</span>
            </div>
            <div class="now-sub">
              Guardada {when(active.createdMs).toLowerCase()}
              {#if active.appliedMs && active.appliedMs > active.createdMs + 30_000} · Aplicada {when(active.appliedMs).toLowerCase()}{/if}
              {#if active.source} · De {active.source}{/if}
              · {active.files} {active.files === 1 ? 'archivo' : 'archivos'} · {fmtBytes(active.size)}
            </div>
          {:else if cur?.exists}
            <div class="now-title">Partida activa en disco sin copia en el historial</div>
            <div class="now-sub">{cur.files} {cur.files === 1 ? 'archivo' : 'archivos'} · {fmtBytes(cur.size)}{cur.modifiedMs ? ` · cambió ${when(cur.modifiedMs).toLowerCase()}` : ''}</div>
          {:else}
            <div class="now-title">Sin partida activa en este equipo</div>
            <div class="now-sub">{savesSummary()}</div>
          {/if}
        </div>
        <div class="now-acts">
          <button
            type="button"
            class={cur?.unsavedChanges || !allCopies.length ? 'b-main sm' : 'b-soft pill sm'}
            disabled={!!sv.busy || sv.loading}
            onclick={() => backupNow()}
          >
            <svg class="ic s" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14" /></svg>
            {sv.busy === 'backup' ? 'Copiando…' : 'Copiar ahora'}
          </button>
          <button type="button" class="b-soft pill sm" onclick={() => openLocs()}>
            <svg class="ic s" viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>
            Dónde guarda
            <span class="cbadge" class:sug={!!info?.suggestions.length}>{info?.suggestions.length ? `+${info.suggestions.length}` : (info?.locs.filter((l) => l.enabled).length ?? 0)}</span>
          </button>
        </div>
      </div>
    {/if}
  </div>

  <!-- Izquierda: línea de tiempo cronológica (más reciente arriba) -->
  <div class="panel lst">
    <div class="lst-head">
      <div>
        <div class="lst-title">Historial <small>{copies.length} {copies.length === 1 ? 'copia' : 'copias'} · {fmtBytes(totalBytes)}</small></div>
        <div class="lst-order">
          <svg class="ic s" viewBox="0 0 24 24"><path d="M12 5v14M7 10l5-5 5 5" /></svg>
          Más reciente arriba · conserva {info?.keep ?? 10} + fijadas
        </div>
      </div>
      {#if safetyHidden > 0 || sv.showSafety}
        <button type="button" class="saf-btn" class:on={sv.showSafety} onclick={() => toggleSafetyCopies()}>
          {sv.showSafety ? 'Ocultar respaldos' : `Respaldos (${safetyHidden})`}
        </button>
      {/if}
    </div>

    <div class="lwrap rb-list-fade">
      {#if cur?.unsavedChanges && !canClientSync}
        <button type="button" class="unsaved-row" disabled={!!sv.busy} onclick={() => backupNow()}>
          <span class="tl-dot warn"></span>
          <span class="ur-t">Ahora</span>
          <span class="ur-n">Cambios en el juego sin copiar</span>
          <span class="ur-act">Copiar</span>
        </button>
      {/if}

      {#if !copies.length}
        {#if sv.loading}
          {#each [0, 1, 2, 3] as k (k)}<div class="skel sk-li"></div>{/each}
        {:else}
          <p class="lnote">Aún no hay copias guardadas de este juego.</p>
        {/if}
      {/if}

      {#each groups as g (g.key)}
        <div class="lgh">
          <span>{g.label}</span>
          <span>{g.played >= 30000 ? fmtHM(g.played) + ' jugado' : ''}</span>
        </div>
        <div class="tl-group">
          {#each g.items as { c, i } (c.file)}
            {@const badge = appliedBadge(c)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <div
              class="li k-{c.kind}"
              class:active={!!badge}
              class:s={i === sv.sel}
              class:fo={i === sv.sel && sv.focus === 'list'}
              data-ci={i}
              onclick={() => { selectCopy(i); if (sv.focus !== 'list') sv.focus = 'list'; }}
              oncontextmenu={(e) => ctxCopy(e, i)}
            >
              <span class="tl-dot" class:ok={badge?.tone === 'ok'} class:acc={badge?.tone === 'acc'}></span>
              <span class="t">{hhmm(c.createdMs)}</span>
              <span class="li-main">
                <span class="n" class:plain={!c.note && !c.source}>{copyShortTitle(c)}</span>
                {#if c.source && c.note && c.note.toLowerCase() !== `desde ${c.source.toLowerCase()}`}
                  <span class="src-tag">{c.source}</span>
                {/if}
              </span>
              {#if badge}
                <span class="act-tag {badge.tone}">{badge.text}</span>
              {/if}
              {#if c.pinned}
                <span class="pin" title="Fijada"><svg viewBox="0 0 24 24"><path fill="currentColor" d="M12 2.5l2.9 6 6.6.8-4.9 4.6 1.3 6.5L12 17.2l-5.9 3.2 1.3-6.5L2.5 9.3l6.6-.8z" /></svg></span>
              {/if}
              <span class="z">{fmtBytes(c.size)}</span>
            </div>
          {/each}
        </div>
      {/each}
    </div>
  </div>

  <!-- Derecha: la copia elegida, relación temporal y comparación archivo a archivo -->
  <div class="panel rp">
    {#if copy}
      <div class="head">
        <div class="thumb">
          {#if shot}{#key shot}<Thumb path={shot} />{/key}{:else}
            <span class="nothumb"><svg class="ic l" viewBox="0 0 24 24"><path d="M4 8h3l2-3h6l2 3h3v11H4z" /><circle cx="12" cy="13" r="3.5" /></svg></span>
          {/if}
        </div>
        <div class="hinfo">
          <h3>
            <span class="ht">{copyTitle(copy)}</span>
            {#if copy.pinned}
              <span class="pin" title="Fijada"><svg viewBox="0 0 24 24"><path fill="currentColor" d="M12 2.5l2.9 6 6.6.8-4.9 4.6 1.3 6.5L12 17.2l-5.9 3.2 1.3-6.5L2.5 9.3l6.6-.8z" /></svg></span>
            {/if}
          </h3>
          {#if rel}
            <div class="rel-row">
              <span class="rel-pill {rel.kind}">{rel.label}</span>
              <span class="rel-det">{rel.detail}</span>
            </div>
          {/if}
          <div class="meta">
            {when(copy.createdMs)} · {KIND_SHORT[copy.kind]}
            {#if copy.source} · De {copy.source}{/if}
            {session >= 60000 ? ` · ${fmtHM(session)} jugados` : ''}
            · {copy.files} {copy.files === 1 ? 'archivo' : 'archivos'} · {fmtBytes(copy.size)}
          </div>
        </div>
        <div class="brow">
          {#if copyIsActive && !sv.cleanNew}
            <button type="button" class="b-soft pill sm applied-btn" disabled>
              <svg class="ic s" viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5" /></svg>
              Ya está aplicada
            </button>
          {:else if sv.confirm === 'all'}
            <button type="button" class="b-dan sm" onclick={() => restoreCopy()}>¿Seguro? Pulsa otra vez</button>
          {:else}
            <button type="button" class="b-main sm" disabled={!!sv.busy} onclick={() => restoreCopy()}>
              <svg class="ic s" viewBox="0 0 24 24"><path d="M3 12a9 9 0 1 0 3-6.7L3 8" /><path d="M3 3v5h5" /><path d="M12 7v5l3 2" /></svg>
              Restaurar esta
            </button>
          {/if}
          <div class="brow2">
            <button type="button" class="b-soft pill sm" style="flex:1" onclick={() => togglePin()}>
              <svg class="ic s" viewBox="0 0 24 24" style={copy.pinned ? 'color:var(--warn)' : ''}><path fill={copy.pinned ? 'currentColor' : 'none'} d="M12 2.5l2.9 6 6.6.8-4.9 4.6 1.3 6.5L12 17.2l-5.9 3.2 1.3-6.5L2.5 9.3l6.6-.8z" /></svg>
              {copy.pinned ? 'Fijada' : 'Fijar'}
            </button>
            <button type="button" class="b-soft pill sm icb" title="Más: nota, exportar, verificar, abrir, borrar" aria-label="Más opciones" onclick={() => (sv.focus === 'menu' ? closeMenu() : openMenu())}>
              <svg viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.6" fill="currentColor" /><circle cx="12" cy="12" r="1.6" fill="currentColor" /><circle cx="19" cy="12" r="1.6" fill="currentColor" /></svg>
            </button>
          </div>
        </div>
      </div>

      <!-- Resumen en lenguaje llano + filtros -->
      <div class="diff-box" class:same-ok={isIdenticalCmp}>
        <div class="diff-msg">
          {#if sv.cmpLoading && !sv.cmp}
            Comparando esta copia con la partida actual…
          {:else}
            {diffSentence}
          {/if}
        </div>
        {#if sv.cmp && !isIdenticalCmp}
          <div class="diff-chips">
            {#each CHIPS as [k, t, cl]}
              {#if k === 'all' || cnt[k] > 0}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <span class="dchip" class:on={sv.filter === k} onclick={() => setFilter(k)}>
                  {#if k === 'all'}Todos <b>{cnt.all}</b>{:else}<b class={cl}>{cnt[k]}</b> {t}{/if}
                </span>
              {/if}
            {/each}
          </div>
        {/if}
      </div>

      <div class="ftab" class:fo={sv.focus === 'table'}>
        <div class="fh"><span></span><span>Archivo</span><span>Carpeta</span><span style="text-align:right">Tamaño</span><span>Fecha</span><span>Al restaurar</span></div>
        <div class="fbody">
          {#if sv.cmpLoading && !sv.cmp}
            <div class="fmsg">Comparando con las partidas de ahora…</div>
          {:else if !files.length}
            <div class="fmsg">{cmpFiles.length ? 'Ningún archivo con ese filtro.' : 'Esta copia no tiene archivos.'}</div>
          {/if}
          {#each files as f, j (f.entry)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <div class="fr" class:s={sv.focus === 'table' && sv.fileRow === j} class:arm={sv.confirm === f.entry} data-fj={j} onclick={() => clickFile(j)}>
              <span class="ico">
                <svg class="ic s" viewBox="0 0 24 24">
                  {#if f.registry}
                    <rect x="3" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="3" width="7" height="7" rx="1.5" /><rect x="3" y="14" width="7" height="7" rx="1.5" /><path d="M14 17.5h7M17.5 14v7" />
                  {:else}
                    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" />
                  {/if}
                </svg>
              </span>
              <span class="fn" title={f.name}>{f.name}</span>
              <span class="loc" title={sv.cmp?.locs[f.loc]?.path}>{place(f)}</span>
              <span class="zz">{fileSize(f)}</span>
              <span class="md">{shortWhen(fileMod(f))}</span>
              <span class="fst {f.state}">{STATE_LABEL[f.state]}</span>
              {#if f.state !== 'newNow' && f.state !== 'same'}
                <button type="button" class="one" class:dan={sv.confirm === f.entry} onclick={(e) => { e.stopPropagation(); sv.fileRow = j; void restoreFile(f); }}>
                  {sv.confirm === f.entry ? '¿Seguro?' : 'Restaurar este'}
                </button>
              {/if}
            </div>
          {/each}
        </div>
      </div>

      <div class="foot">
        <span>
          {#if cur?.unsavedChanges}
            Tus cambios sin copiar se guardarán antes en un respaldo automático.
          {:else}
            Tu partida actual ya está a salvo en el historial; restaurar no creará duplicados.
          {/if}
        </span>
        {#if cnt.newNow > 0}
          <label class="clean-opt"><input type="checkbox" bind:checked={sv.cleanNew} /> Borrar {cnt.newNow === 1 ? 'el archivo nuevo' : `los ${cnt.newNow} archivos nuevos`} que no están en esta copia</label>
        {/if}
      </div>
    {:else}
      {#if sv.loading}
        <div class="blank" aria-label="Buscando copias">
          <div class="skel sk-thumb"></div>
          <div class="skel line" style="width:60%"></div>
          <div class="skel line" style="width:40%"></div>
        </div>
      {:else}
        <div class="blank empty">
          <svg viewBox="0 0 24 24"><path d="M5 3.5h11l3 3v14H5z"/><path d="M8 3.5v5h7v-5M8 20.5v-6h8v6"/></svg>
          <h3>Sin copias todavía</h3>
          <p>{savesSummary()}</p>
          <div class="brow3">
            <button type="button" class="b-main" disabled={!!sv.busy} onclick={() => backupNow()}>Copiar ahora</button>
            <button type="button" class="b-soft pill" onclick={() => openLocs()}>Dónde guarda</button>
          </div>
        </div>
      {/if}
    {/if}
  </div>

  <!-- Menú ⋯ -->
  {#if sv.focus === 'menu' && copy}
    {@const xy = sv.menuXY ?? [960, 290]}
    <div class="smenu" style="left:{xy[0]}px;top:{xy[1]}px">
      {#each menuItems() as m, n (m.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class:f={sv.menuRow === n} class:red={m.id === 'del'} class:arm={m.id === 'del' && sv.confirm === 'del'} onclick={() => { sv.menuRow = n; runMenu(m.id); }}>{m.label}</div>
        {#if m.id === 'open'}<hr />{/if}
      {/each}
    </div>
  {/if}

  <!-- Cajón «Dónde guarda» -->
  {#if drawer && info}
    <div class="sdrawer">
      <h2>Dónde guarda</h2>
      <p class="dsum"><b>{info.name}</b> · {savesSummary()}</p>
      <div class="dlist">
        {#each rows as r, i}
          {@const t = locText(r)}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="srow" class:f={sv.row === i} class:dim={t.dim} class:sug={t.sug} onmousemove={() => { if (sv.row !== i) pickRow(i); }} onclick={() => locsClick(i)}>
            {#if r.k === 'loc'}<span class="tog" class:on={!t.dim}><i></i></span>{/if}
            {#if r.k === 'sug'}<span class="sugpill">Sugerida</span>{/if}
            {#if r.k === 'scan'}<svg class="ic s" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>{/if}
            <span class="sl">{t.l}</span>
            <span class="sv">{t.v}</span>
            {#if r.k === 'sug'}
              <button type="button" class="sugx" title="Descartar sugerencia" aria-label="Descartar sugerencia" onclick={(e) => { e.stopPropagation(); void dismissSuggestion(r.i, false); }}>
                <svg class="ic s" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18" /></svg>
              </button>
            {/if}
          </div>
        {/each}
      </div>
      <p class="savedet">{rowHelp(focusedRow)}</p>
      {#if !info.hasExe && sv.emulatorTemplates.length}
        <div class="emutpl">
          <div class="emutpl-lbl">Plantillas rápidas de emuladores</div>
          <div class="emutpl-list">
            {#each sv.emulatorTemplates as tpl (tpl.name)}
              <button type="button" class="b-soft pill sm emutpl-bt" class:missing={!tpl.exists} title={tpl.path} onclick={() => void addEmulatorTemplate(tpl)}>
                {tpl.name}
              </button>
            {/each}
          </div>
        </div>
      {/if}
      <button type="button" class="b-soft pill sm" onclick={() => savesCmd('b')}>Cerrar</button>
    </div>
  {/if}

  <Hints list={hints} />
</div>

<style>
  .spage :global(.hints) { z-index: 40; }
  .spage { background: var(--face); -webkit-backdrop-filter: none; backdrop-filter: none; color: var(--ink); }
  .panel {
    position: absolute;
    box-sizing: border-box;
    border-radius: var(--r-l);
    background: linear-gradient(180deg, var(--face-hi), var(--face));
    box-shadow: inset 0 1.5px 0 var(--glass-top), var(--sh-1);
  }

  /* Plantilla §10: x 24..1256, y 88..644 (banda inferior 656..720 libre) */
  .now-bar { left: var(--gut); right: var(--gut); top: 88px; height: 84px; padding: var(--s-3) var(--s-5); display: flex; align-items: center; }
  .lst { left: var(--gut); top: 184px; width: 428px; height: 460px; padding: var(--s-4); overflow: hidden; display: flex; flex-direction: column; }
  .rp { left: 468px; right: var(--gut); top: 184px; height: 460px; padding: var(--s-4) var(--s-5); display: flex; flex-direction: column; }

  .k-auto { --k: var(--f1); }
  .k-manual { --k: var(--ok); }
  .k-antes { --k: var(--warn); }

  /* Botones compactos sobre las familias globales .b-main / .b-soft */
  .b-main.sm, .b-soft.sm, .b-dan.sm { height: 36px; padding: 0 var(--s-4); font-size: var(--t-s); gap: var(--s-2); }
  .b-soft.icb { width: 36px; padding: 0; justify-content: center; }
  .b-soft.icb svg { width: var(--i-s); height: var(--i-s); }
  .b-dan {
    display: inline-flex; align-items: center; justify-content: center; gap: var(--s-2);
    height: 44px; padding: 0 var(--s-5); border: 0; border-radius: var(--r-pill);
    font: 800 var(--t-l)/1 var(--round); color: var(--on); background: var(--bad-f); cursor: pointer;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, 0.45), var(--sh-1);
    transition: transform var(--d-2) var(--e-bounce);
  }
  .b-dan:hover { transform: scale(1.04); }
  .b-dan:active { transform: scale(0.97); transition-duration: var(--d-1); }
  .applied-btn { color: var(--ok-f); opacity: 0.9 !important; }
  :global(#stage[data-theme=dark]) .applied-btn { color: var(--ok); }

  /* Franja superior de estado actual (PC único) */
  .now-local { width: 100%; display: flex; align-items: center; gap: var(--s-4); min-width: 0; }
  .now-dot {
    flex: none; width: 44px; height: 44px; border-radius: var(--r-m);
    display: grid; place-items: center;
    background: var(--glass-in); color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .now-dot.ok { background: var(--ok-f); color: var(--on); box-shadow: none; }
  .now-dot.warn { background: var(--warn); color: var(--on-warn); box-shadow: none; }
  .now-txt { flex: 1; min-width: 0; }
  .now-title { display: flex; align-items: center; gap: var(--s-2); font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .now-sub { margin-top: var(--s-1); font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .now-acts { flex: none; display: flex; align-items: center; gap: var(--s-2); }

  /* Franja superior en modo PC cliente (Este PC ↔ PC principal) */
  .sync-strip { width: 100%; display: flex; align-items: center; gap: var(--s-3); min-width: 0; }
  .side-box { flex: 1; min-width: 0; padding: var(--s-2) var(--s-3); border-radius: var(--r-s); }
  .side-k { font: 800 var(--t-xs)/1.1 var(--round); text-transform: uppercase; letter-spacing: 0.05em; color: var(--ink-2); }
  .side-v { margin-top: var(--s-1); font: 700 var(--t-s)/1.25 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sync-mid { flex: none; display: flex; flex-direction: column; align-items: center; gap: var(--s-1); }
  .dir-mini { display: flex; gap: var(--s-1); }
  .mini-act {
    border: 0; height: 22px; padding: 0 var(--s-2); border-radius: var(--r-pill);
    background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-xs)/1 var(--round); color: var(--ink-2); cursor: pointer;
    transition: transform var(--d-1) var(--e-soft), color var(--d-1) var(--e-soft);
  }
  .mini-act:hover { color: var(--ink); transform: scale(1.05); }

  .st-pill {
    flex: none; display: inline-flex; align-items: center; height: 22px; padding: 0 var(--s-2);
    border-radius: var(--r-pill); font: 800 var(--t-xs)/1 var(--round); white-space: nowrap;
    background: var(--glass-in); color: var(--ink-2);
  }
  .st-pill.ok { background: var(--ok-f); color: var(--on); }
  .st-pill.warn { background: var(--warn); color: var(--on-warn); }
  .st-pill.bad { background: var(--bad-f); color: var(--on); }

  .cbadge {
    display: inline-grid; place-items: center; min-width: 20px; height: 20px; padding: 0 var(--s-1);
    border-radius: var(--r-pill); background: var(--ok-f); color: var(--on); font: 800 var(--t-xs)/1 var(--round);
  }
  .cbadge.sug { background: var(--warn); color: var(--on-warn); }

  /* Izquierda: cabecera e historial cronológico */
  .lst-head { flex: none; display: flex; align-items: flex-start; justify-content: space-between; gap: var(--s-2); padding-bottom: var(--s-3); border-bottom: 1px solid var(--line); margin-bottom: var(--s-2); }
  .lst-title { font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); display: flex; align-items: baseline; gap: var(--s-2); }
  .lst-title small { font: 500 var(--t-s)/1 var(--round); color: var(--ink-2); }
  .lst-order { margin-top: var(--s-1); display: flex; align-items: center; gap: var(--s-1); font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); }
  .saf-btn {
    flex: none; border: 0; height: 28px; padding: 0 var(--s-3); border-radius: var(--r-pill);
    background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-xs)/1 var(--round); color: var(--ink-2); cursor: pointer;
    transition: background var(--d-2) var(--e-soft), color var(--d-2) var(--e-soft);
  }
  .saf-btn.on { background: var(--gf); color: var(--on); box-shadow: none; }

  .lwrap { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; scrollbar-width: none; margin: 0 calc(var(--s-2) * -1); padding: 0 var(--s-2) var(--s-2); }
  .lwrap::-webkit-scrollbar { display: none; }
  .lnote { margin: var(--s-5) var(--s-2); font: 500 var(--t-m)/1.35 var(--round); color: var(--ink-2); }
  .sk-li { height: 46px; margin-bottom: var(--s-1); border-radius: var(--r-s); }

  .unsaved-row {
    width: 100%; border: 0; display: flex; align-items: center; gap: var(--s-2); height: 44px; padding: 0 var(--s-3);
    margin-bottom: var(--s-2); border-radius: var(--r-s); cursor: pointer; text-align: left;
    background: color-mix(in srgb, var(--warn) 18%, var(--tint-base));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 45%, var(--line));
    font: 700 var(--t-s)/1 var(--round); color: var(--ink);
  }
  .ur-t { width: 46px; flex: none; font-weight: 800; }
  .ur-n { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ur-act { flex: none; padding: var(--s-1) var(--s-2); border-radius: var(--r-pill); background: var(--warn); color: var(--on-warn); font: 800 var(--t-xs)/1 var(--round); }

  .lgh { height: 28px; padding: var(--s-2) var(--s-2) 0; font: 800 var(--t-xs)/1.2 var(--round); color: var(--ink-2); text-transform: uppercase; letter-spacing: 0.05em; display: flex; justify-content: space-between; align-items: center; }
  .lgh span:last-child { text-transform: none; letter-spacing: 0; font-weight: 700; }

  .tl-group { position: relative; }
  .tl-group::before { content: ''; position: absolute; left: 15px; top: 14px; bottom: 14px; width: 2px; background: var(--line); pointer-events: none; }

  .li {
    position: relative; display: flex; align-items: center; gap: var(--s-2); height: 46px; padding: 0 var(--s-3) 0 var(--s-2);
    border-radius: var(--r-s); cursor: pointer; margin-bottom: 2px;
    transition: background var(--d-1) var(--e-soft);
  }
  .li:hover { background: var(--glass-in); }
  .tl-dot {
    position: relative; z-index: 1; width: 12px; height: 12px; margin-left: 2px; border-radius: 50%; flex: none;
    background: var(--k, var(--ink-3));
    box-shadow: 0 0 0 3px var(--face);
  }
  .tl-dot.ok { background: var(--ok); box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 28%, var(--face)); }
  .tl-dot.acc { background: var(--f1); box-shadow: 0 0 0 3px color-mix(in srgb, var(--f1) 28%, var(--face)); }
  .tl-dot.warn { background: var(--warn); box-shadow: none; }

  .li .t { width: 46px; flex: none; font: 800 var(--t-m)/1 var(--round); color: var(--ink); }
  .li-main { flex: 1; min-width: 0; display: flex; align-items: center; gap: var(--s-1); }
  .li .n { min-width: 0; font: 700 var(--t-s)/1.2 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .li .n.plain { color: var(--ink-2); font-weight: 500; }
  .src-tag {
    flex: none; padding: 2px var(--s-2); border-radius: var(--r-xs);
    background: var(--glass-in); font: 700 var(--t-xs)/1.1 var(--round); color: var(--ink-2);
  }
  .act-tag {
    flex: none; height: 20px; padding: 0 var(--s-2); border-radius: var(--r-pill);
    display: inline-flex; align-items: center; font: 800 var(--t-xs)/1 var(--round); white-space: nowrap;
  }
  .act-tag.ok { background: var(--ok-f); color: var(--on); }
  .act-tag.acc { background: var(--gf); color: var(--on); }
  .li .z { font: 500 var(--t-s)/1 var(--round); color: var(--ink-2); flex: none; }
  .pin { color: var(--warn); display: inline-flex; flex: none; }
  .pin :global(svg) { width: 15px; height: 15px; }

  .li.active:not(.fo) { background: color-mix(in srgb, var(--ok) 12%, var(--tint-base)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 32%, var(--line)); }
  .li.s:not(.fo) { background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line-2); }
  .li.s.fo {
    background: var(--gf);
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, 0.65), var(--sh-2);
  }
  .li.s.fo .t, .li.s.fo .n, .li.s.fo .z { color: var(--on); }
  .li.s.fo .src-tag { background: color-mix(in srgb, var(--on) 20%, transparent); color: var(--on); }
  .li.s.fo .tl-dot { box-shadow: 0 0 0 2px var(--on); }

  /* Derecha: cabecera de la copia */
  .head { flex: none; display: flex; gap: var(--s-4); align-items: center; }
  .thumb { position: relative; width: 144px; height: 81px; flex: none; border-radius: var(--r-s); overflow: hidden; background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); }
  .thumb :global(img.tin) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .nothumb { position: absolute; inset: 0; display: grid; place-items: center; color: var(--ink-3); }
  .hinfo { min-width: 0; flex: 1; }
  .head h3 { margin: 0; font: 800 var(--t-xl)/1.2 var(--round); display: flex; gap: var(--s-2); align-items: center; min-width: 0; }
  .head h3 .ht { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rel-row { display: flex; align-items: center; gap: var(--s-2); margin: var(--s-1) 0; min-width: 0; }
  .rel-pill {
    flex: none; height: 22px; padding: 0 var(--s-2); border-radius: var(--r-pill);
    display: inline-flex; align-items: center; font: 800 var(--t-xs)/1 var(--round); white-space: nowrap;
    background: var(--glass-in); color: var(--ink-2);
  }
  .rel-pill.active { background: var(--ok-f); color: var(--on); }
  .rel-pill.newer { background: var(--gf); color: var(--on); }
  .rel-pill.unsaved { background: var(--warn); color: var(--on-warn); }
  .rel-det { font: 500 var(--t-s)/1.2 var(--round); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .brow { margin-left: auto; align-self: flex-start; display: flex; flex-direction: column; gap: var(--s-2); flex: none; width: 184px; }
  .brow > button { width: 100%; justify-content: center; }
  .brow2 { display: flex; gap: var(--s-2); }

  /* Resumen legible + filtros */
  .diff-box {
    flex: none; margin: var(--s-3) 0 var(--s-2); padding: var(--s-2) var(--s-3);
    border-radius: var(--r-s); background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line);
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); flex-wrap: wrap;
  }
  .diff-box.same-ok {
    background: color-mix(in srgb, var(--ok) 14%, var(--tint-base));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 35%, var(--line));
  }
  .diff-msg { font: 700 var(--t-s)/1.3 var(--round); color: var(--ink); }
  .diff-chips { display: flex; gap: var(--s-1); flex-wrap: wrap; }
  .dchip {
    height: 26px; padding: 0 var(--s-3); border-radius: var(--r-pill);
    font: 700 var(--t-s)/1 var(--round); display: inline-flex; align-items: center; gap: var(--s-1);
    background: var(--glass-chip); color: var(--ink-2); cursor: pointer; white-space: nowrap;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .dchip.on { background: var(--gf); color: var(--on); box-shadow: none; }
  .dchip.on b { color: var(--on); }
  .chg { color: var(--amk); } .del { color: var(--bad-f); } .add { color: var(--ok-f); }
  :global(#stage[data-theme=dark]) .del { color: var(--bad); }
  :global(#stage[data-theme=dark]) .add { color: var(--ok); }

  /* Tabla de archivos */
  .ftab { position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; border-radius: var(--r-m); box-shadow: 0 0 0 1px var(--line); overflow: hidden; }
  .ftab.fo { box-shadow: var(--ring); }
  .fh, .fr { display: grid; grid-template-columns: 24px minmax(0, 1fr) 156px 74px 116px 108px; align-items: center; gap: var(--s-2); padding: 0 var(--s-3); }
  .fh { flex: none; height: 30px; background: var(--glass-in); font: 800 var(--t-xs)/1 var(--round); color: var(--ink-2); text-transform: uppercase; letter-spacing: 0.05em; }
  .fbody { flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; }
  .fbody::-webkit-scrollbar { display: none; }
  .fmsg { padding: var(--s-5); text-align: center; font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }
  .fr { height: 36px; border-top: 1px solid var(--line); font: 500 var(--t-s)/1.2 var(--round); color: var(--ink); cursor: pointer; position: relative; }
  .fr:first-child { border-top: 0; }
  .fr:hover { background: var(--glass-in); }
  .fr.s { background: color-mix(in srgb, var(--f1) 12%, var(--tint-base)); box-shadow: inset 3px 0 0 var(--f1); }
  .fr .ico { color: var(--ink-3); display: grid; place-items: center; }
  .fr .fn { font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fr .loc, .fr .md { color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fr .zz { color: var(--ink-2); text-align: right; }
  .fst { font: 700 var(--t-xs)/1 var(--round); height: 22px; border-radius: var(--r-pill); display: inline-flex; align-items: center; padding: 0 var(--s-2); justify-self: start; white-space: nowrap; }
  .fst.same { background: var(--glass-in); color: var(--ink-2); }
  .fst.changed { background: color-mix(in srgb, var(--warn) 22%, var(--tint-base)); color: var(--amk); }
  .fst.onlyCopy { background: color-mix(in srgb, var(--f1) 18%, var(--tint-base)); color: var(--f1); }
  .fst.newNow { background: color-mix(in srgb, var(--ok) 18%, var(--tint-base)); color: var(--ok-f); }
  :global(#stage[data-theme=dark]) .fst.newNow { color: var(--ok); }

  .fr .one {
    position: absolute; right: var(--s-2); top: 4px; height: 28px; padding: 0 var(--s-3);
    border: 0; border-radius: var(--r-pill); background: var(--gf); color: var(--on);
    font: 700 var(--t-xs)/1 var(--round); cursor: pointer; display: none; align-items: center;
  }
  .fr .one.dan { background: var(--bad-f); }
  .fr:hover .one, .fr.s .one, .fr.arm .one { display: inline-flex; }
  .fr:hover .fst, .fr.s .fst, .fr.arm .fst { visibility: hidden; }

  .foot { flex: none; margin-top: var(--s-2); font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); flex-wrap: wrap; }
  .clean-opt { display: inline-flex; align-items: center; gap: var(--s-2); font: 700 var(--t-s)/1.2 var(--round); color: var(--ink); cursor: pointer; }
  .clean-opt input { accent-color: var(--f1); cursor: pointer; }

  .blank { margin: auto; text-align: center; max-width: 440px; width: 100%; display: grid; gap: var(--s-3); justify-items: center; }
  .sk-thumb { width: 100%; height: 160px; }
  .blank.empty { padding: 0; }
  .brow3 { display: flex; gap: var(--s-3); justify-content: center; }

  /* Menú ⋯ */
  .smenu { position: absolute; z-index: 28; width: 248px; padding: var(--s-2); border-radius: var(--r-m); background: var(--face-hi); box-shadow: var(--sh-3); }
  .smenu div { display: flex; align-items: center; height: 40px; padding: 0 var(--s-3); border-radius: var(--r-s); font: 700 var(--t-m)/1 var(--round); color: var(--ink); cursor: pointer; }
  .smenu div:hover, .smenu div.f { background: var(--gf); color: var(--on); }
  .smenu div.red { color: var(--bad-f); }
  :global(#stage[data-theme=dark]) .smenu div.red { color: var(--bad); }
  .smenu div.red:hover, .smenu div.red.f, .smenu div.arm { background: var(--bad-f); color: var(--on); }
  .smenu hr { border: 0; border-top: 1px solid var(--line); margin: var(--s-1) var(--s-1); }

  /* Cajón «Dónde guarda» */
  .sdrawer {
    position: absolute; z-index: 30; right: 0; top: 0; bottom: 0; width: 520px;
    padding: 80px var(--s-5) 72px; background: var(--face); box-shadow: var(--sh-3);
    display: flex; flex-direction: column; gap: var(--s-2);
  }
  .sdrawer h2 { margin: 0; font: 800 var(--t-2xl)/1.2 var(--round); }
  .dsum { margin: 0 0 var(--s-1); font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); }
  .dsum b { font-weight: 800; color: var(--ink); }
  .dlist { flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; margin: -2px calc(var(--s-2) * -1); padding: 2px var(--s-2); }
  .dlist::-webkit-scrollbar { display: none; }
  .sdrawer .srow { height: 48px; padding: 0 var(--s-4); font-size: var(--t-m); }
  .sdrawer .srow .sl { overflow: hidden; text-overflow: ellipsis; }
  .sdrawer .srow .sv { max-width: 200px; font-size: var(--t-s); }
  .sdrawer .srow.dim:not(.f) { color: var(--ink-3); }
  .sdrawer .srow.sug:not(.f) { background: color-mix(in srgb, var(--f1) 10%, transparent); }
  .sugpill { flex: none; height: 22px; padding: 0 var(--s-2); border-radius: var(--r-pill); display: inline-flex; align-items: center; font: 800 var(--t-xs)/1 var(--round); background: var(--gf); color: var(--on); }
  .sdrawer .srow.f .sugpill { background: color-mix(in srgb, var(--on) 22%, transparent); color: var(--on); }
  .sugx { flex: none; width: 28px; height: 28px; border: 0; border-radius: var(--r-s); background: transparent; color: inherit; opacity: 0.7; display: grid; place-items: center; cursor: pointer; }
  .sugx:hover { opacity: 1; background: color-mix(in srgb, var(--bad) 22%, transparent); color: var(--bad-f); }
  .sdrawer > button { align-self: flex-start; }
  .tog { flex: none; position: relative; width: 38px; height: 22px; border-radius: var(--r-pill); background: var(--line-2); transition: background var(--d-1) var(--e-soft); }
  .tog i { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--on); transition: left var(--d-1) var(--e-soft); }
  .tog.on { background: var(--ok); }
  .tog.on i { left: 19px; }
  .savedet { margin: var(--s-1) 0; min-height: 54px; max-height: 68px; overflow: hidden; border-radius: var(--r-s); padding: var(--s-2) var(--s-3); background: var(--glass-in); font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); overflow-wrap: anywhere; }
  .emutpl { margin: var(--s-1) 0; padding: var(--s-2) var(--s-3); border-radius: var(--r-s); background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); }
  .emutpl-lbl { font: 700 var(--t-xs)/1.2 var(--round); color: var(--ink-2); margin-bottom: var(--s-2); }
  .emutpl-list { display: flex; flex-wrap: wrap; gap: var(--s-2); }
  .emutpl-bt.missing { opacity: 0.45; }
</style>
