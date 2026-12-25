import type { Achievement, AchievementSummary, AchievementsOverview, WeekAch, GameDetection, AddReport, AudioOutput, Backend, BackupResult, GameStatsDb, GameStatus, RestorePreview, StartupNotice, BackendEvent, Config, DirScan, HiddenEntry, ImportReport, Library, MagpieMode, MagpieStatus, StreamAppStatus, MoveReport, TrashReport, RemoteInfo, PairedDevice, PairRequestInfo, PairTicketInfo, ApolloWebInfo, NewGame, Collection, SortMode, AppCandidate, PartidaStatus, WindowsGameInfo, HardwareSummary, GameFgOverview, FrameGenPref, PreFlightReport, RestoreOutcome, OptiPackagesStatus, OptiDeployOutcome, UninstallReport, ReleaseItem, NewReleaseInput, UpdateReleaseInput, ReleaseCandidate, ReleaseDiscoverResult, ReleaseRefreshResult, SendToPendingResult } from './types';

export const IS_TAURI = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
/** La UI de escritorio corre dentro del APK de la tablet (el arranque de `mobile/` lo marca antes de cargarla): habla con el PC por HTTP. */
// En desarrollo, `?mock&tablet` simula la tablet en el navegador (para probar la interfaz táctil sin el APK).
export const IS_TABLET = typeof window !== 'undefined' && ((window as unknown as { __VISOR_TABLET__?: boolean }).__VISOR_TABLET__ === true ||
  (import.meta.env.DEV && new URLSearchParams(window.location.search).has('tablet')));
export const FORCE_MOCK = typeof window !== 'undefined' && (
  new URLSearchParams(window.location.search).has('mock') ||
  localStorage.getItem('visor_force_mock') === 'true'
);

/** Cola con concurrencia limitada para pedir miniaturas sin saturar el IPC. */
class Queue {
  private running = 0;
  private waiting: Array<() => void> = [];
  constructor(private max: number) {}
  run<T>(job: () => Promise<T>, signal?: AbortSignal): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      const start = () => {
        if (signal?.aborted) return reject(new DOMException('cancelado', 'AbortError'));
        this.running++;
        job().then(resolve, reject).finally(() => {
          this.running--;
          this.waiting.shift()?.();
        });
      };
      if (this.running < this.max) start();
      else this.waiting.push(start);
    });
  }
}

const IMG_EXT = ['png', 'jpg', 'jpeg', 'webp'];

/* Miniaturas ya resueltas (ruta → URL) y ya decodificadas: lo que ya se cargó una vez se pinta al instante, sin
 * esperar a la promesa ni pasar por el hueco vacío (al cambiar de pestaña, filtro, orden, página o tamaño).
 * Se acotan con política LRU (máx. 1500 entradas) para no acumular memoria indefinidamente en sesiones largas. */
class LruMap<K, V> extends Map<K, V> {
  constructor(private maxEntries: number) {
    super();
  }
  override get(key: K): V | undefined {
    if (!super.has(key)) return undefined;
    const val = super.get(key)!;
    super.delete(key);
    super.set(key, val);
    return val;
  }
  override set(key: K, value: V): this {
    if (super.has(key)) super.delete(key);
    super.set(key, value);
    if (this.size > this.maxEntries) {
      const first = this.keys().next().value;
      if (first !== undefined) this.delete(first);
    }
    return this;
  }
}

class LruSet<T> extends Set<T> {
  constructor(private maxEntries: number) {
    super();
  }
  override add(value: T): this {
    if (super.has(value)) super.delete(value);
    super.add(value);
    if (this.size > this.maxEntries) {
      const first = this.values().next().value;
      if (first !== undefined) this.delete(first);
    }
    return this;
  }
}

const thumbUrls = new LruMap<string, string>(1500);
const decoded = new LruSet<string>(1500);
const decoding = new Map<string, Promise<void>>();
let directThumbFn: ((path: string) => string | null) | null = null;
/** URL de la miniatura si ya se conoce (síncrono). */
export const thumbNow = (path: string) => thumbUrls.get(path) ?? directThumbFn?.(path) ?? undefined;
/** La URL ya se decodificó alguna vez: se puede pintar sin fundido. */
export const thumbReady = (url: string) => decoded.has(url);
/** Carga y decodifica una URL de imagen (una sola vez por URL); nunca falla. */
export function decodeImg(url: string): Promise<void> {
  if (!url || decoded.has(url)) return Promise.resolve();
  let p = decoding.get(url);
  if (!p) {
    const im = new Image();
    im.decoding = 'async';
    im.src = url;
    p = (im.decode ? im.decode() : new Promise<void>((ok) => { im.onload = im.onerror = () => ok(); }))
      .catch(() => {})
      .then(() => { decoded.add(url); decoding.delete(url); });
    decoding.set(url, p);
  }
  return p;
}

async function tauriBackend(): Promise<Backend> {
  const { invoke, invokeLocal, convertFileSrc, localConvertFileSrc, listen, ready, remoteThumbUrl, remotePreviewUrl, onEndpointChanged } = await import('./ipc');
  const { installedHere, isPendingShotPath, markLocal } = await import('./clientgames');
  await ready; // `convertFileSrc` cambia si este equipo es cliente de otro PC
  const isRemoteClient = !!remoteThumbUrl('x');
  directThumbFn = null;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  const q = new Queue(isRemoteClient ? 8 : 6);
  const bgQ = new Queue(2);
  const cache = thumbUrls;
  let artVer = 0;
  onEndpointChanged(() => {
    for (const [k, u] of [...cache.entries()]) {
      if (u.startsWith('http://') || u.startsWith('https://')) {
        cache.delete(k);
        decoded.delete(u);
        decoding.delete(u);
      }
    }
  });
  listen<{ src: string; thumb: string }>('thumb-ready', (e) => {
    if (!isRemoteClient) cache.set(e.payload.src, convertFileSrc(e.payload.thumb));
  });
  return {
    isTauri: true,
    loadConfig: () => invoke<Config>('get_config'),
    saveConfig: (config) => invoke('save_config', { config }),
    async pickFolder(title = 'Carpeta raíz de capturas') {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const r = await open({ directory: true, multiple: false, title });
      return typeof r === 'string' ? r : null;
    },
    scan: async () => (await markLocal(await invoke<Library>('scan_library')))!,
    cachedScan: async () => markLocal(await invoke<Library | null>('cached_library')),
    async thumb(path, signal) {
      const hit = cache.get(path);
      if (hit) return hit;
      // Captura local pendiente de subir en PC cliente: leer directamente del disco local (funciona offline).
      if (isRemoteClient && isPendingShotPath(path)) {
        const url = localConvertFileSrc(path);
        cache.set(path, url);
        return url;
      }
      // En modo PC cliente, usar espejo local por SHA-256 (<cache>/remote-thumbs): instantáneo offline e independiente de IP.
      if (isRemoteClient) {
        try {
          const localPath = await q.run(() => invoke<string>('client_thumb_mirror', { path }), signal);
          const url = localConvertFileSrc(localPath);
          cache.set(path, url);
          return url;
        } catch (e) {
          if (e instanceof DOMException && e.name === 'AbortError') throw e;
          const direct = remoteThumbUrl(path);
          if (direct) {
            cache.set(path, direct);
            return direct;
          }
          throw e;
        }
      }
      const p = await q.run(() => invoke<string>('get_thumb', { path }), signal);
      const url = convertFileSrc(p);
      cache.set(path, url);
      return url;
    },
    fullUrl: (path) => (isRemoteClient && isPendingShotPath(path) ? localConvertFileSrc(path) : convertFileSrc(path)),
    previewUrl: (path) => (isRemoteClient && isPendingShotPath(path) ? localConvertFileSrc(path) : (remotePreviewUrl(path) ?? convertFileSrc(path))),
    artUrl: (path) => { const u = convertFileSrc(path); return artVer ? u + (u.includes('?') ? '&' : '?') + `v=${artVer}` : u; },
    bustArt() { artVer = Date.now(); },
    prefetch(paths) {
      const todo = paths.filter((p) => !cache.has(p) && !(isRemoteClient && isPendingShotPath(p)));
      if (!todo.length) return;
      if (isRemoteClient) {
        // Rellena el espejo local en segundo plano con baja concurrencia (sin saturar la red ni la vista activa).
        for (const p of todo.slice(0, 24)) {
          void bgQ.run(() => invoke<string>('client_thumb_mirror', { path: p }))
            .then((localPath) => { cache.set(p, localConvertFileSrc(localPath)); })
            .catch(() => {});
        }
        return;
      }
      void invoke('prefetch_thumbs', { paths: todo });
    },
    getFavorites: () => invoke<string[]>('get_favorites'),
    setFavorite: (path, on) => invoke('set_favorite', { path, on }),
    toggleFullscreen: async () => {
      const w = getCurrentWindow();
      await w.setFullscreen(!(await w.isFullscreen()));
    },
    isFullscreen: () => getCurrentWindow().isFullscreen(),
    windowMonitor: () => invoke<string>('window_monitor'),
    nextMonitor: (dir: number) => invoke<string>('next_monitor', { dir }),
    exit: () => invoke('exit_app'),
    closeMain: () => invoke('close_main'),
    minimizeMain: () => invoke('minimize_main'),
    learnPad: (on: boolean) => invoke('learn_pad', { on }),
    suspendPc: () => invoke('suspend_pc'),
    pcMac: () => invoke<string | null>('pc_mac'),
    audioOutputs: () => invoke<AudioOutput[]>('audio_outputs'),
    setAudioOutput: (id: string) => invoke<AudioOutput[]>('set_audio_output', { id }),
    hotkeySuspend: (suspend: boolean) => invoke('hotkey_suspend', { suspend }),
    learnKey: (on: boolean) => invoke('learn_key', { on }),
    launch: (id) => invoke('launch_game', { id }),
    goalNotice: (id, at, text, days, key, sub = '') => invoke('goal_notice', { id, at, text, days, key, sub }),
    openFolder: (path) => invoke('open_folder', { path }),
    addGame: (game: NewGame) => invoke<AddReport>('add_game', { game }),
    scanGamesDir: (dir: string) => invoke<DirScan>('scan_games_dir', { dir }),
    setHidden: (e: HiddenEntry, hidden: boolean) => invoke('set_hidden', { id: e.id, name: e.name, platform: e.platform, hidden }),
    setAccentOverride: (id: string, color: string | null) => invoke('set_accent_override', { id, color }),
    setSortPref: (id: string, mode: SortMode) => invoke('set_sort_pref', { id, mode }),
    setMagpieMode: (id: string, mode: MagpieMode) =>
      (installedHere({ id }) ? invokeLocal('set_magpie_mode', { id, mode }) : invoke('set_magpie_mode', { id, mode })),
    setTitleStatus: (id: string, status: GameStatus, finishedMs?: number | null, rating?: number | null) => invoke('set_title_status', { id, status, finishedMs: finishedMs ?? null, rating: rating ?? null }),
    setReleaseDate: (id: string, d: { year: number; month: number | null; day: number | null } | null) =>
      invoke('set_release_date', { id, year: d?.year ?? null, month: d?.month ?? null, day: d?.day ?? null }),
    releasesList: () => invoke<ReleaseItem[]>('releases_list'),
    releasesAdd: (input: NewReleaseInput) => invoke<ReleaseItem>('releases_add', { input }),
    releasesUpdate: (input: UpdateReleaseInput) => invoke<ReleaseItem | null>('releases_update', { input }),
    releasesRemove: (id: number) => invoke<boolean>('releases_remove', { id }),
    releasesSearch: (query: string, source: string) => invoke<ReleaseCandidate[]>('releases_search', { query, source }),
    releasesDiscover: () => invoke<ReleaseDiscoverResult>('releases_discover'),
    releasesRefresh: (force: boolean) => invoke<ReleaseRefreshResult>('releases_refresh', { force }),
    releasesOpenUrl: (url: string) => invoke<void>('releases_open_url', { url }),
    releasesReorderWishlist: (cat: string, ids: number[]) => invoke<ReleaseItem[]>('releases_reorder_wishlist', { cat, ids }),
    releasesReconcileLibrary: (steamIds: string[], normNames: string[]) => invoke<ReleaseItem[]>('releases_reconcile_library', { steamIds, normNames }),
    releasesSendToPending: (id: number) => invoke<SendToPendingResult>('releases_send_to_pending', { id }),
    gameStats: (id: string) => invoke<GameStatsDb>('game_stats', { id }),
    setPendingOrder: (ids: string[]) => invoke('set_pending_order', { ids }),
    snoozeStalled: (ids: string[]) => invoke('snooze_stalled', { ids }),
    magpieStatus: () => invoke<MagpieStatus>('magpie_status'),
    partidaCandidates: () => invoke<AppCandidate[]>('partida_candidates'),
    partidaStatus: () => invoke<PartidaStatus>('partida_status'),
    windowsGameInfo: () => invoke<WindowsGameInfo>('windows_game_info'),
    openWindowsSetting: (uri: string) => invoke<void>('open_windows_setting', { uri }),
    fgHardwareInfo: () => invoke<HardwareSummary>('fg_hardware_info'),
    fgGameOverview: (id: string) => invoke<GameFgOverview>('fg_game_overview', { id }),
    fgSetPref: (id: string, pref: FrameGenPref) => invoke<void>('fg_set_pref', { id, pref }),
    fgPreflightCheck: () => invoke<PreFlightReport>('fg_preflight_check'),
    fgLosslessRestoreBackup: () => invoke<RestoreOutcome>('fg_lossless_restore_backup'),
    fgCreateLsTask: () => invoke<void>('fg_create_ls_task'),
    fgOptiPackagesStatus: () => invoke<OptiPackagesStatus>('fg_opti_packages_status'),
    fgOptiDownloadPackages: (includePatcher = false) => invoke<OptiPackagesStatus>('fg_opti_download_packages', { includePatcher }),
    fgOptiSyncCompat: () => invoke<OptiPackagesStatus>('fg_opti_sync_compat'),
    fgOptiRemovePackages: () => invoke<OptiPackagesStatus>('fg_opti_remove_packages'),
    fgOptiInstall: (id: string) => invoke<OptiDeployOutcome>('fg_opti_install', { id }),
    fgOptiRepair: (id: string) => invoke<OptiDeployOutcome>('fg_opti_repair', { id }),
    fgOptiUninstall: (id: string) => invoke<UninstallReport>('fg_opti_uninstall', { id }),
    streamAppStatus: () => invoke<StreamAppStatus>('stream_app_status'),
    streamAppInstall: () => invoke<StreamAppStatus>('stream_app_install'),
    remoteInfo: () => invoke<RemoteInfo>('remote_info'),
    devicesList: () => invoke<PairedDevice[]>('devices_list'),
    deviceRename: (id: string, name: string) => invoke<void>('device_rename', { id, name }),
    deviceRevoke: (id: string) => invoke<void>('device_revoke', { id }),
    setDeviceName: (name: string) => invoke<RemoteInfo>('set_device_name', { name }),
    pairPending: () => invoke<PairRequestInfo[]>('pair_pending'),
    pairApprove: (id: string) => invoke<void>('pair_approve', { id }),
    pairReject: (id: string) => invoke<void>('pair_reject', { id }),
    pairTicketNew: () => invoke<PairTicketInfo>('pair_ticket_new'),
    pairTicketCancel: () => invoke<void>('pair_ticket_cancel'),
    hostAddrs: () => invoke<string[]>('host_addrs'),
    apolloCredsSet: (user: string, pass: string) => invoke<ApolloWebInfo>('apollo_creds_set', { user, pass }),
    apolloCredsClear: () => invoke<ApolloWebInfo>('apollo_creds_clear'),
    apolloWebState: () => invoke<ApolloWebInfo>('apollo_web_state'),
    async pickSaveZip(defaultName: string) {
      const { save } = await import('@tauri-apps/plugin-dialog');
      return (await save({ title: 'Guardar copia de seguridad', defaultPath: defaultName, filters: [{ name: 'Copia de seguridad (.zip)', extensions: ['zip'] }] })) ?? null;
    },
    async pickZip() {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const r = await open({ multiple: false, title: 'Elige la copia de seguridad', filters: [{ name: 'Copia de seguridad (.zip)', extensions: ['zip'] }] });
      return typeof r === 'string' ? r : null;
    },
    backupCreate: (dest: string, includeMedia: boolean) => invoke<BackupResult>('backup_create', { dest, includeMedia }),
    restorePrepare: (zip: string) => invoke<RestorePreview>('restore_prepare', { zip }),
    restoreCancel: () => invoke('restore_cancel'),
    restoreApply: () => invoke('restore_apply'),
    startupNotices: () => invoke<StartupNotice[]>('startup_notices'),
    getCollections: () => invoke<Collection[]>('get_collections'),
    saveCollections: (collections: Collection[]) => invoke<Collection[]>('save_collections', { collections }),
    convertCollections: (platforms: Record<string, string>) => invoke<Collection[]>('convert_collections', { platforms }),
    async pickImages() {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const r = await open({ multiple: true, title: 'Elige capturas', filters: [{ name: 'Imágenes', extensions: IMG_EXT }] });
      return Array.isArray(r) ? r : typeof r === 'string' ? [r] : [];
    },
    async importShots(dir: string, paths: string[], onProgress: (done: number, total: number) => void) {
      const un = await listen<{ done: number; total: number }>('import-progress', (e) => onProgress(e.payload.done, e.payload.total));
      try { return await invoke<ImportReport>('import_shots', { dir, paths }); } finally { un(); }
    },
    moveShots: (paths: string[], targetDir: string) => invoke<MoveReport>('move_shots', { paths, targetDir }),
    trashShots: (paths: string[]) => invoke<TrashReport>('trash_shots', { paths }),
    quickmenuSetContext: (ctx: unknown) => invoke('quickmenu_set_context', { ctx }),
    reveal: (path: string) => invoke('reveal_in_explorer', { path }),
    onFilesDropped(cb: (paths: string[]) => void) {
      void getCurrentWebview().onDragDropEvent((e) => { if (e.payload.type === 'drop') cb(e.payload.paths); });
    },
    removeGame: (id) => invoke('remove_game', { id }),
    moveGamePlatform: (id, platform) => invoke('move_game_platform', { id, platform }),
    setGamePaths: (id, exe, workdir) => invoke('set_game_paths', { id, exe: exe ?? null, workdir: workdir ?? null }),
    setGameLaunch: ({ id, name, platform, folder, exe, viaSteam }) =>
      invoke<string>('set_game_launch', { id, name, platform, folder, exe, viaSteam }),
    async pickFile(kind) {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const r = await open({
        multiple: false,
        title: kind === 'exe' ? 'Elige el ejecutable' : kind === 'image' ? 'Elige la imagen' : 'Elige la ROM o el juego',
        filters: kind === 'exe' ? [{ name: 'Ejecutables', extensions: ['exe', 'bat', 'cmd'] }]
          : kind === 'image' ? [{ name: 'Imágenes', extensions: IMG_EXT }] : undefined,
      });
      return typeof r === 'string' ? r : null;
    },
    getGameAchievements: (gameId, appId) => invoke<Achievement[]>('get_game_achievements', { gameId, appId: appId ?? null }),
    getAchievementsSummary: (gameId, appId) => invoke<AchievementSummary | null>('get_achievements_summary', { gameId, appId: appId ?? null }),
    weekAchievements: (fromMs, toMs) => invoke<WeekAch[]>('week_achievements', { fromMs, toMs }),
    achievementsOverview: () => invoke<AchievementsOverview>('achievements_overview'),
    setAchievementsCardVariant: (gameId, variant) => invoke('set_achievements_card_variant', { gameId, variant }),
    getAchievementsCardVariant: (gameId) => invoke<number>('get_achievements_card_variant', { gameId }),
    detectGameSteamworks: (gameDir, exePath) => invoke<GameDetection>('detect_game_steamworks', { gameDir, exePath: exePath ?? null }),
    onEvent(cb) {
      void listen<{ path: string; name: string }>('capture-saved', (e) => cb({ type: 'capture-saved', name: e.payload.name }));
      void listen<string>('capture-error', (e) => cb({ type: 'capture-error', message: String(e.payload) }));
      void listen<number>('pending-shots-synced', (e) => cb({ type: 'pending-shots-synced', count: Number(e.payload) || 0 }));
      void listen<string[]>('shots-trashed', (e) => cb({ type: 'shots-trashed', paths: e.payload }));
      void listen<AudioOutput[]>('audio-outputs', (e) => cb({ type: 'audio-outputs', outputs: e.payload }));
      void listen<{ combo: string; connected: boolean; done: boolean }>('learn-pad', (e) => cb({ type: 'learn-pad', ...e.payload }));
      void listen<{ connected: boolean; focused: boolean; buttons: number; lx: number; ly: number; rx: number; ry: number }>('main-pad', (e) => cb({ type: 'main-pad', ...e.payload }));
      void listen<string>('learn-key', (e) => cb({ type: 'learn-key', key: String(e.payload) }));
      void listen<{ id: string; name: string }>('game-started', (e) => cb({ type: 'game-started', id: e.payload.id, name: e.payload.name }));
      void listen<{ id: string; name: string; seconds: number }>('game-exited', (e) =>
        cb({ type: 'game-exited', id: e.payload.id, name: e.payload.name, seconds: e.payload.seconds }));
      void listen<{ id: string; message: string; error: boolean }>('magpie-status', (e) => cb({ type: 'magpie-status', ...e.payload }));
      void listen<{ gameId: string; appId: string; achievement: Achievement }>('achievement-unlocked', (e) =>
        cb({ type: 'achievement-unlocked', gameId: e.payload.gameId, appId: e.payload.appId, achievement: e.payload.achievement }));

    },
  };
}

export async function createBackend(): Promise<Backend> {
  if (IS_TAURI && !FORCE_MOCK) return tauriBackend();
  const { mockBackend } = await import('./mock');
  return mockBackend();
}

export let backend: Backend;
export async function initBackend() {
  const b = await createBackend();
  // Toda miniatura resuelta queda en la caché síncrona (`thumbNow`), también en el modo navegador.
  const raw = b.thumb.bind(b);
  b.thumb = (path, signal) => {
    const hit = thumbUrls.get(path);
    if (hit) return Promise.resolve(hit);
    return raw(path, signal).then((u) => { thumbUrls.set(path, u); return u; });
  };
  backend = b;
  return backend;
}
