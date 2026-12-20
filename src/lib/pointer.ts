// Ayudas del ratón compartidas por las pantallas.

/**
 * Devuelve una función `moved(e)` que dice si el ratón se ha movido de verdad desde la última vez que se llamó.
 * Al abrir un menú o desplazar una lista el navegador lanza `mouseenter` bajo un cursor quieto; sin esta
 * comprobación el ratón robaría el foco a las flechas / al mando. Cada pantalla crea la suya.
 */
export function makeMoved() {
  let lastX: number | null = null;
  let lastY: number | null = null;
  return (e: MouseEvent): boolean => {
    if (lastX === null || lastY === null) {
      lastX = e.clientX;
      lastY = e.clientY;
      return false;
    }
    if (Math.hypot(e.clientX - lastX, e.clientY - lastY) < 4) return false;
    lastX = e.clientX;
    lastY = e.clientY;
    return true;
  };
}
