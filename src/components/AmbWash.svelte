<script lang="ts">
  // Velo ambiental de color con doble búfer a 1/4 de resolución (escalado ×4 en GPU):
  // evita repintar 3840×2160 cada fotograma al animar --p1/--p2; solo cruza opacidad en GPU.
  import { untrack } from 'svelte';

  let { style = '' }: { style?: string } = $props();

  let bufs = $state<[string, string]>(['', '']);
  let active = $state<0 | 1>(0);
  let last = '';

  $effect(() => {
    const next = style;
    if (!next || next === last) return;
    if (!last) {
      last = next;
      bufs = [next, next];
      active = 0;
      return;
    }
    last = next;
    const nxt: 0 | 1 = untrack(() => (active === 0 ? 1 : 0));
    bufs[nxt] = next;
    active = nxt;
  });
</script>

<div class="ambwash-host" aria-hidden="true">
  <div class="ambwash-buf" class:on={active === 0} style={bufs[0]}></div>
  <div class="ambwash-buf" class:on={active === 1} style={bufs[1]}></div>
</div>
