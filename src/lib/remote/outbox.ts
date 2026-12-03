/** Qué hacer con un cambio del buzón según la respuesta del PC: solo un rechazo de validación lo borra; lo demás se reintenta. */
export function outboxDrops(status: number): boolean {
  return status === 400 || status === 404 || status === 409 || status === 410 || status === 413 || status === 422;
}
