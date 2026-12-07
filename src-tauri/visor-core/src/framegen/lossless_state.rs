//! Maquina de estados determinista para una sesion de Lossless Scaling.
//!
//! Vive en `visor-core` (sin Win32 ni hilos) para poder verificarse exhaustivamente con pruebas unitarias:
//! - Respeta el tiempo de estabilizacion del foco del juego (`delay_secs`).
//! - Se pausa si el menu sobre el juego (`quickmenu::is_open()`) esta abierto (jamas envia teclas con el menu delante).
//! - Bloquea el disparo si detecta pantalla completa exclusiva real (FSE) o bloqueo UAC/UIPI.
//! - Nunca vuelve a disparar el atajo si el overlay de Lossless Scaling ya esta activo (evita apagarlo por accidente).
//! - Gestiona reintentos acotados con timeout y permite reintento/conmutacion manual desde el menu sobre el juego.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LsSessionPhase {
    Idle,
    WaitingFocus,
    PausedQuickMenu,
    BlockedFse,
    BlockedUipi,
    Triggering,
    Active,
    Failed,
    Stopping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LsTickInput {
    pub now_ms: u64,
    pub game_alive: bool,
    pub game_foreground: bool,
    pub quickmenu_open: bool,
    pub ls_overlay_active: bool,
    pub exclusive_fullscreen: bool,
    pub uipi_blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LsAction {
    None,
    DispatchHotkey,
    Notify { message: String, error: bool },
    CleanupAndRestore,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LsSessionSnapshot {
    pub phase: LsSessionPhase,
    pub attempts: u32,
    pub max_attempts: u32,
    pub overlay_active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LsSessionMachine {
    phase: LsSessionPhase,
    delay_ms: u64,
    trigger_confirm_ms: u64,
    max_attempts: u32,
    attempts: u32,
    focus_since_ms: Option<u64>,
    trigger_sent_ms: Option<u64>,
    overlay_active: bool,
    last_message: Option<String>,
    notified_fse: bool,
    notified_uipi: bool,
    manual_toggle_pending: bool,
    manual_retry_pending: bool,
}

impl LsSessionMachine {
    pub fn new(delay_secs: u32) -> Self {
        Self {
            phase: LsSessionPhase::WaitingFocus,
            delay_ms: (delay_secs.clamp(2, 15) as u64) * 1000,
            trigger_confirm_ms: 3_500,
            max_attempts: 3,
            attempts: 0,
            focus_since_ms: None,
            trigger_sent_ms: None,
            overlay_active: false,
            last_message: None,
            notified_fse: false,
            notified_uipi: false,
            manual_toggle_pending: false,
            manual_retry_pending: false,
        }
    }

    pub fn phase(&self) -> LsSessionPhase {
        self.phase
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn snapshot(&self) -> LsSessionSnapshot {
        LsSessionSnapshot {
            phase: self.phase,
            attempts: self.attempts,
            max_attempts: self.max_attempts,
            overlay_active: self.overlay_active,
            last_message: self.last_message.clone(),
        }
    }

    /// Solicita un reintento manual (p. ej. desde el menu sobre el juego): reinicia intentos y vuelve a esperar foco.
    pub fn request_retry(&mut self) {
        self.attempts = 0;
        self.focus_since_ms = None;
        self.trigger_sent_ms = None;
        self.notified_fse = false;
        self.notified_uipi = false;
        self.manual_retry_pending = true;
        if self.phase != LsSessionPhase::Stopping && self.phase != LsSessionPhase::Idle {
            self.phase = LsSessionPhase::WaitingFocus;
        }
    }

    /// Solicita conmutar (activar/desactivar) Lossless Scaling en cuanto el juego recupere el foco y cierre el menu.
    pub fn request_manual_toggle(&mut self) {
        self.manual_toggle_pending = true;
    }

    /// Avanza un paso de la maquina de estados con la fotografia actual de ventanas/foco.
    pub fn tick(&mut self, inp: LsTickInput) -> Vec<LsAction> {
        let mut actions = Vec::new();
        self.overlay_active = inp.ls_overlay_active;

        if self.phase == LsSessionPhase::Idle || self.phase == LsSessionPhase::Stopping {
            return actions;
        }

        // 1) Si el juego termino -> transicion inmediata a Stopping y limpieza/restauracion.
        if !inp.game_alive {
            self.phase = LsSessionPhase::Stopping;
            self.focus_since_ms = None;
            self.trigger_sent_ms = None;
            actions.push(LsAction::CleanupAndRestore);
            return actions;
        }

        // 2) Menu sobre el juego abierto -> pausa absoluta (jamas enviar atajos mientras esta abierto).
        if inp.quickmenu_open {
            self.focus_since_ms = None;
            if self.phase != LsSessionPhase::Active && self.phase != LsSessionPhase::Failed {
                self.phase = LsSessionPhase::PausedQuickMenu;
            }
            return actions;
        }

        // Si acabamos de salir de PausedQuickMenu, volver a WaitingFocus (o Active si el overlay sigue vivo).
        if self.phase == LsSessionPhase::PausedQuickMenu {
            self.phase = if inp.ls_overlay_active {
                LsSessionPhase::Active
            } else {
                LsSessionPhase::WaitingFocus
            };
        }

        // 3) Si hay bloqueo UIPI (Lossless Scaling elevado y visor no elevado), no tiene sentido enviar SendInput.
        if inp.uipi_blocked && !inp.ls_overlay_active {
            self.phase = LsSessionPhase::BlockedUipi;
            self.focus_since_ms = None;
            if !self.notified_uipi {
                self.notified_uipi = true;
                let msg = "Lossless Scaling corre como administrador y Windows bloquea el atajo automatico (UIPI). Quita 'Iniciar como administrador' en Lossless Scaling o activa la tarea elevada.".to_string();
                self.last_message = Some(msg.clone());
                actions.push(LsAction::Notify { message: msg, error: true });
            }
            return actions;
        }

        // 4) Conmutacion manual pendiente (cuando el usuario pulsa conmutar desde el menu y vuelve al juego).
        if self.manual_toggle_pending && inp.game_foreground {
            self.manual_toggle_pending = false;
            if inp.exclusive_fullscreen && !inp.ls_overlay_active {
                let msg = "No se puede activar Lossless Scaling en pantalla completa exclusiva. Cambia el juego a ventana sin bordes.".to_string();
                self.last_message = Some(msg.clone());
                self.phase = LsSessionPhase::BlockedFse;
                actions.push(LsAction::Notify { message: msg, error: true });
                return actions;
            }
            self.trigger_sent_ms = Some(inp.now_ms);
            if !inp.ls_overlay_active {
                self.phase = LsSessionPhase::Triggering;
            }
            actions.push(LsAction::DispatchHotkey);
            return actions;
        }

        // 5) Si el overlay de LS esta activo -> estado Active y nunca volver a disparar el atajo.
        if inp.ls_overlay_active {
            let newly_active = self.phase != LsSessionPhase::Active;
            self.phase = LsSessionPhase::Active;
            self.focus_since_ms = None;
            self.trigger_sent_ms = None;
            self.manual_retry_pending = false;
            self.notified_fse = false;
            if newly_active {
                let msg = "Lossless Scaling activo.".to_string();
                self.last_message = Some(msg.clone());
                actions.push(LsAction::Notify { message: msg, error: false });
            }
            return actions;
        }

        // Si estaba activo y el usuario hizo Alt+Tab (perdio overlay al perder foco), esperar a que vuelva a primer plano.
        if self.phase == LsSessionPhase::Active {
            self.phase = LsSessionPhase::WaitingFocus;
            self.focus_since_ms = None;
            self.attempts = 0;
        }

        // 6) Pantalla completa exclusiva real (sin overlay LS) -> avisar y no disparar atajo a ciegas.
        if inp.exclusive_fullscreen && inp.game_foreground {
            self.phase = LsSessionPhase::BlockedFse;
            self.focus_since_ms = None;
            if !self.notified_fse {
                self.notified_fse = true;
                let msg = "Juego en pantalla completa exclusiva: Lossless Scaling necesita modo ventana o ventana sin bordes.".to_string();
                self.last_message = Some(msg.clone());
                actions.push(LsAction::Notify { message: msg, error: true });
            }
            return actions;
        } else if self.phase == LsSessionPhase::BlockedFse && !inp.exclusive_fullscreen {
            // El usuario cambio el juego a sin bordes: reanudar automaticamente.
            self.phase = LsSessionPhase::WaitingFocus;
            self.notified_fse = false;
        }

        // 7) En espera de confirmacion tras haber disparado el atajo.
        if self.phase == LsSessionPhase::Triggering {
            if let Some(sent) = self.trigger_sent_ms {
                if inp.now_ms.saturating_sub(sent) >= self.trigger_confirm_ms {
                    self.trigger_sent_ms = None;
                    if self.attempts >= self.max_attempts {
                        self.phase = LsSessionPhase::Failed;
                        let msg = "Lossless Scaling no se activo tras varios intentos. Comprueba que el juego esta en ventana sin bordes y el atajo en Lossless Scaling.".to_string();
                        self.last_message = Some(msg.clone());
                        actions.push(LsAction::Notify { message: msg, error: true });
                    } else {
                        self.phase = LsSessionPhase::WaitingFocus;
                        self.focus_since_ms = None;
                    }
                }
            }
            return actions;
        }

        if self.phase == LsSessionPhase::Failed {
            return actions;
        }

        // 8) Esperando foco estable del juego durante `delay_ms` (o 600 ms si es reintento manual).
        if !inp.game_foreground {
            self.focus_since_ms = None;
            return actions;
        }

        let needed_ms = if self.manual_retry_pending { 600 } else { self.delay_ms };
        let since = *self.focus_since_ms.get_or_insert(inp.now_ms);
        if inp.now_ms.saturating_sub(since) >= needed_ms {
            self.attempts += 1;
            self.focus_since_ms = None;
            self.trigger_sent_ms = Some(inp.now_ms);
            self.manual_retry_pending = false;
            self.phase = LsSessionPhase::Triggering;
            actions.push(LsAction::DispatchHotkey);
        }

        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick_input(now_ms: u64) -> LsTickInput {
        LsTickInput {
            now_ms,
            game_alive: true,
            game_foreground: true,
            quickmenu_open: false,
            ls_overlay_active: false,
            exclusive_fullscreen: false,
            uipi_blocked: false,
        }
    }

    #[test]
    fn focus_stabilization_trigger_and_never_double_toggle_when_active() {
        let mut sm = LsSessionMachine::new(5); // 5000 ms
        assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);

        // 0..4900 ms: espera estabilizacion de foco.
        assert!(sm.tick(tick_input(0)).is_empty());
        assert!(sm.tick(tick_input(4_900)).is_empty());
        assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);

        // Si pierde foco un instante, el contador de estabilizacion se reinicia.
        let mut lost = tick_input(4_950);
        lost.game_foreground = false;
        assert!(sm.tick(lost).is_empty());

        assert!(sm.tick(tick_input(5_000)).is_empty());
        assert!(sm.tick(tick_input(9_500)).is_empty());

        // A los 5000 ms estables (10_000 ms) dispara exactamente una vez.
        let acts = sm.tick(tick_input(10_000));
        assert_eq!(acts, vec![LsAction::DispatchHotkey]);
        assert_eq!(sm.phase(), LsSessionPhase::Triggering);
        assert_eq!(sm.attempts(), 1);

        // El overlay aparece -> pasa a Active y notifica una vez; despues jamas vuelve a disparar.
        let mut active_inp = tick_input(10_500);
        active_inp.ls_overlay_active = true;
        let acts = sm.tick(active_inp);
        assert_eq!(sm.phase(), LsSessionPhase::Active);
        assert!(matches!(acts.as_slice(), [LsAction::Notify { error: false, .. }]));

        let mut still_active = tick_input(20_000);
        still_active.ls_overlay_active = true;
        assert!(sm.tick(still_active).is_empty(), "No debe re-enviar el atajo con LS ya activo");
    }

    #[test]
    fn quickmenu_pauses_dispatch_and_resets_timer() {
        let mut sm = LsSessionMachine::new(3);
        assert!(sm.tick(tick_input(0)).is_empty());
        assert!(sm.tick(tick_input(2_500)).is_empty());

        // Se abre el menu sobre el juego -> pasa a PausedQuickMenu y jamas dispara aunque pasen > 3 s.
        let mut qm = tick_input(2_800);
        qm.quickmenu_open = true;
        assert!(sm.tick(qm).is_empty());
        assert_eq!(sm.phase(), LsSessionPhase::PausedQuickMenu);

        let mut qm_later = tick_input(10_000);
        qm_later.quickmenu_open = true;
        assert!(sm.tick(qm_later).is_empty());

        // Se cierra el menu: vuelve a WaitingFocus con temporizador limpio.
        assert!(sm.tick(tick_input(10_200)).is_empty());
        assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);
        assert!(sm.tick(tick_input(12_000)).is_empty());
        assert_eq!(sm.tick(tick_input(13_200)), vec![LsAction::DispatchHotkey]);
    }

    #[test]
    fn fse_and_uipi_block_safely_and_fse_recovers_on_borderless() {
        let mut sm = LsSessionMachine::new(2);
        let mut fse = tick_input(0);
        fse.exclusive_fullscreen = true;
        let a1 = sm.tick(fse);
        assert_eq!(sm.phase(), LsSessionPhase::BlockedFse);
        assert!(matches!(a1.as_slice(), [LsAction::Notify { error: true, .. }]));
        // No spamea notificaciones repetidas.
        let mut fse2 = tick_input(5_000);
        fse2.exclusive_fullscreen = true;
        assert!(sm.tick(fse2).is_empty());

        // El jugador cambia a ventana sin bordes -> reanuda y dispara tras delay_secs (2 s).
        assert!(sm.tick(tick_input(6_000)).is_empty());
        assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);
        assert_eq!(sm.tick(tick_input(8_000)), vec![LsAction::DispatchHotkey]);

        // Caso UIPI bloqueado.
        let mut sm_uipi = LsSessionMachine::new(2);
        let mut uipi = tick_input(0);
        uipi.uipi_blocked = true;
        let u1 = sm_uipi.tick(uipi);
        assert_eq!(sm_uipi.phase(), LsSessionPhase::BlockedUipi);
        assert!(matches!(u1.as_slice(), [LsAction::Notify { error: true, .. }]));
        let mut uipi2 = tick_input(5_000);
        uipi2.uipi_blocked = true;
        assert!(sm_uipi.tick(uipi2).is_empty());
    }

    #[test]
    fn retries_fail_cleanly_support_manual_retry_toggle_and_exit_cleanup() {
        let mut sm = LsSessionMachine::new(2); // 2000 ms delay, 3500 ms confirm, 3 attempts
        let mut t = 0u64;
        for expected_attempt in 1..=3 {
            assert!(sm.tick(tick_input(t)).is_empty());
            t += 2_000;
            assert_eq!(sm.tick(tick_input(t)), vec![LsAction::DispatchHotkey]);
            assert_eq!(sm.attempts(), expected_attempt);
            t += 3_500;
            let post = sm.tick(tick_input(t));
            if expected_attempt < 3 {
                assert!(post.is_empty());
                assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);
            } else {
                assert_eq!(sm.phase(), LsSessionPhase::Failed);
                assert!(matches!(post.as_slice(), [LsAction::Notify { error: true, .. }]));
            }
            t += 100;
        }

        // Reintento manual desde el menu sobre el juego.
        sm.request_retry();
        assert_eq!(sm.phase(), LsSessionPhase::WaitingFocus);
        assert_eq!(sm.attempts(), 0);
        assert!(sm.tick(tick_input(t)).is_empty());
        assert_eq!(sm.tick(tick_input(t + 600)), vec![LsAction::DispatchHotkey]);

        // Conmutacion manual cuando LS esta activo (apagarlo desde menu al volver al juego).
        let mut on = tick_input(t + 1_000);
        on.ls_overlay_active = true;
        let _ = sm.tick(on);
        assert_eq!(sm.phase(), LsSessionPhase::Active);

        sm.request_manual_toggle();
        let mut qm = tick_input(t + 1_200);
        qm.quickmenu_open = true;
        qm.ls_overlay_active = true;
        assert!(sm.tick(qm).is_empty(), "Espera a cerrar el menu para conmutar");

        let mut back = tick_input(t + 1_500);
        back.ls_overlay_active = true;
        assert_eq!(sm.tick(back), vec![LsAction::DispatchHotkey]);

        // Cierre del juego -> CleanupAndRestore inmediato.
        let mut exit = tick_input(t + 2_000);
        exit.game_alive = false;
        assert_eq!(sm.tick(exit), vec![LsAction::CleanupAndRestore]);
        assert_eq!(sm.phase(), LsSessionPhase::Stopping);
    }
}
