<script lang="ts">
  // Baldosa de salida: cerrar el juego pide una segunda pulsación; mover el foco la desarma.
  let { onClose }: { onClose: () => void } = $props();

  const ARM_MS = 3500;
  let armed = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function press() {
    clearTimeout(timer);
    if (armed) {
      armed = false;
      onClose();
      return;
    }
    armed = true;
    timer = setTimeout(() => { armed = false; }, ARM_MS);
  }

  function disarm() {
    clearTimeout(timer);
    armed = false;
  }
</script>

<div class="glass tile t-pow" style="--i:6">
  <div class="lbl">
    <svg class="i" viewBox="0 0 24 24"><path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/></svg>
    Salir del juego
    <em>la sesión se guarda igual</em>
  </div>
  <div class="powrow">
    <div
      class="ctl pbtn close"
      data-f
      data-id="close"
      onclick={press}
      onblur={disarm}
      onkeydown={(e) => {
        // El atajo global de Enter también pulsaría: así una sola tecla no arma y confirma a la vez.
        if (e.key === 'Enter') { e.stopPropagation(); press(); }
      }}
      role="button"
      tabindex="0"
    >
      <span class="powi">
        <svg class="i" viewBox="0 0 24 24"><path d="M12 3v8"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/></svg>
      </span>
      <span>
        <b>{armed ? 'Pulsa otra vez para cerrar el juego' : 'Cerrar juego'}</b>
        <small>{armed ? 'Mueve el foco para cancelar' : 'Cierre inmediato del juego'}</small>
      </span>
    </div>
  </div>
</div>
