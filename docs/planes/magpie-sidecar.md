# Plan: Sidecar nativo de escalado sobre `Magpie.Core`

Plan cerrado el 2026-12-18 (revisado frente al código real del visor). Sustituye la dependencia obligatoria de `Magpie.exe` externo y la escritura/reinicio de `config.json` por un sidecar propio headless (`sidecar/visor-magpie/` → `VisorMagpie.exe`) sobre `Magpie.Core` (`ScalingRuntime.h`), controlado en vivo por Named Pipe, manteniendo `Magpie.exe` externo como modo de respaldo.

## Decisiones cerradas

1. **Modo externo de respaldo:** `VisorMagpie.exe` es el motor principal integrado; `Magpie.exe` (`magpieexe` en Ajustes) se conserva como respaldo explícito en Ajustes.
2. **Efectos completos:** se empaqueta la carpeta `effects/` completa de `Blinue/Magpie` en `sidecar/visor-magpie/dist/win-x64/effects/`.
3. **Sin conmutador en `QuickMenu`:** no se añaden controles nuevos de Magpie dentro del menú sobre el juego.
4. **Sin `TouchHelper.exe`:** `TouchSupportEnabled = false` siempre (el táctil en tablet sigue gestionado por `src-tauri/src/stream_touch.rs`).
5. **Sin parches invasivos en `CursorManager.cpp` de entrada:** se mantiene `CommonSharedConstants::SCALING_WINDOW_CLASS_NAME` para compatibilidad con `capture.rs`, `platform.rs` y `stream_touch.rs`.

## Fases

### Fase 1 — Cimientos C++ (`sidecar/visor-magpie`)
- Pin reproducible de `Blinue/Magpie` (`v0.13.0`, commit `1a6f6c60cbd448b0e303e704f1225f0a4f3254ce`) y compilación aislada de `Magpie.Core` + `Shared` sin WinUI/WinAppSDK (`MSBuild + NuGet CppWinRT/WIL + Conan`).
- Ejecutable `VisorMagpie.exe` (C++20, manifest `PerMonitorV2`, `ToolbarState::Off`, `--pipe`, `--cache-dir`, `--logs-dir`, `--parent-pid`) con hilo lector IPC separado del hilo `DispatcherQueue` de `ScalingRuntime` y correlación `gen` en eventos `ready`/`state`/`error`.
- Script `scripts/build-magpie-sidecar.ps1` copiando `VisorMagpie.exe` y `effects/` completo a `sidecar/visor-magpie/dist/win-x64/`.
- Verificación manual contra ventana 720p de prueba.

### Fase 2 — Núcleo y Rust (`visor-core` y `src-tauri`)
- `visor-core/src/magpie.rs`: tipos IPC (`SidecarCommand`, `SidecarEvent`, `SidecarStartOptions`) generados desde `Plan`; `visor-core/src/config.rs`: preferencia de respaldo externo; `visor-core/src/game_mode.rs`: añadir `"visormagpie.exe"` a intocables; `visor-core/src/capture.rs`: test de `VisorMagpie.exe`.
- `src-tauri/src/quiet.rs`: excluir `VisorMagpie.exe` de `set_children_low` (evitar `BELOW_NORMAL` + EcoQoS).
- `src-tauri/src/lib.rs`: llamar `magpie::shutdown()` en `RunEvent::Exit` y en `install_panic_hook`.
- `src-tauri/src/magpie.rs` + `launcher.rs` + `stream.rs`: `SidecarManager` por Named Pipe (con fallback a `Magpie.exe` externo si está seleccionado), espera a `display::follow_game` + `HWND` estable (>3 s), exclusión mutua estricta con Frame Generation, `stop` al cerrar juego/forzar cierre, actualización en vivo en `set_magpie_mode` y reconexión PC ↔ tablet (`stop` → comprobar/mover monitor → recalcular `Plan` → `start`), más fallback UAC si el juego tiene mayor *Integrity Level*.
- Verificación: `cargo test -p visor-core` y `cargo test --lib`.

### Fase 3 — Ajustes, empaquetado y CI
- Frontend (`controller.svelte.ts`, `Settings.svelte`, `GameSettings.svelte`, `ActionMenu.svelte`, `settingsmeta.ts`, `types.ts`, `mock.ts`, `SettingPreview.svelte`, `remote/core.ts`, `tests/settingsmeta.test.ts`): separar avisos transitorios de `t.magpieSummary`, conservar `magpieexe` como respaldo externo, añadir estado/selector de motor y actualizar textos cuando se usa el motor integrado.
- `src-tauri/tauri.conf.json`: incluir `"../sidecar/visor-magpie/dist/win-x64/": "magpie/"` en `bundle.resources`.
- `.github/workflows/build-windows.yml`: compilar `VisorMagpie` con `scripts/build-magpie-sidecar.ps1` (y caché Conan/NuGet) antes de `cargo test --lib`.
- Verificación final: `npm run check`, `node --test tests/settingsmeta.test.ts`, `cargo test -p visor-core`, `cargo test --lib` y pruebas reales en partida (capturas, `QuickMenu`, HUD nativo, tablet y respaldo externo).
