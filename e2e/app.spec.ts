import { test, expect } from '@playwright/test';

test.describe('Visor de capturas — modo navegador (mock 1280x720)', () => {
  test('Inicio carga sin errores y muestra categorías y foco inicial', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));
    page.on('console', (msg) => {
      if (msg.type() === 'error') errors.push(msg.text());
    });

    await page.goto('/', { waitUntil: 'domcontentloaded' });

    const stage = page.locator('#stage');
    await expect(stage).toBeVisible();
    await expect(page.locator('#screen')).toBeVisible();

    // Categorías del dataset mock
    await expect(page.locator('#screen').getByText('Juegos PC')).toBeVisible();
    await expect(page.locator('#screen').getByText('Juegos Switch')).toBeVisible();
    await expect(page.locator('#screen').getByText('Novelas visuales')).toBeVisible();
    await expect(page.locator('#screen').getByText('Seguir jugando')).toBeVisible();

    // Foco inicial activo para mando/teclado
    await expect(page.locator('#screen .fx.f')).toHaveCount(1);

    expect(errors).toEqual([]);
  });

  test('Biblioteca y ficha de juego: abrir Juegos PC -> Elden Ring y volver', async ({ page }) => {
    await page.goto('/', { waitUntil: 'domcontentloaded' });
    await expect(page.locator('#screen').getByText('Juegos PC')).toBeVisible();

    await page.locator('#screen [data-act="plat:0"]').click();
    await expect(page.locator('#screen').getByText('Elden Ring')).toBeVisible();

    // Abrir ficha del juego
    await page.locator('#screen').getByText('Elden Ring').first().click();
    await expect(page.locator('#screen').getByText('Elden Ring')).toBeVisible();
    await expect(page.locator('#screen').getByText('Capturas', { exact: false }).first()).toBeVisible();

    // Volver atrás con Escape (botón B)
    await page.keyboard.press('Escape');
    await expect(page.locator('#screen').getByRole('button', { name: 'Mi lista' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('#screen').getByText('Seguir jugando')).toBeVisible();
  });

  test('Ajustes: abrir menú, entrar a Ajustes y alternar tema Claro / Noche ahumada', async ({ page }) => {
    await page.goto('/', { waitUntil: 'domcontentloaded' });
    const stage = page.locator('#stage');
    await expect(stage).toBeVisible();

    const initialTheme = await stage.getAttribute('data-theme');
    expect(initialTheme === 'light' || initialTheme === 'dark').toBeTruthy();

    // Abrir Menú desde el hint de Start/Menú
    await page.locator('[data-hact="menu"]').click();
    await expect(page.locator('.ov-host')).toBeVisible();
    await page.locator('.ov-host').getByText('Ajustes').click();

    // Alternar Tema en Ajustes
    const themeRow = page.locator('.ov-host').getByRole('button', { name: /^Tema\b/ });
    await expect(themeRow).toBeVisible();
    await themeRow.click();

    const toggledTheme = await stage.getAttribute('data-theme');
    expect(toggledTheme).not.toBe(initialTheme);

    // Restaurar tema inicial y cerrar (1er Escape vuelve al riel, 2º cierra Ajustes)
    await themeRow.click();
    await expect(stage).toHaveAttribute('data-theme', initialTheme!);
    await page.keyboard.press('Escape');
    if (await page.locator('.ov-host').count()) {
      await page.keyboard.press('Escape');
    }
    await expect(page.locator('.ov-host')).toHaveCount(0);
  });

  test('Espacios y búsqueda: abrir Estadísticas y Buscar desde Inicio', async ({ page }) => {
    await page.goto('/', { waitUntil: 'domcontentloaded' });
    await expect(page.locator('#screen').getByText('Estadísticas')).toBeVisible();

    // Entrar a Estadísticas y volver
    await page.locator('#screen [data-act="space:stats"]').click();
    await expect(page.locator('#screen').getByText('Esta semana', { exact: true })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('#screen').getByText('Seguir jugando')).toBeVisible();

    // Abrir Buscar desde el dock inferior
    await page.locator('#screen [data-k="dock0"]').click();
    await expect(page.locator('.ov-host')).toBeVisible();
    await page.keyboard.press('Escape');
    if (await page.locator('.ov-host').count()) {
      await page.keyboard.press('Escape');
    }
    await expect(page.locator('.ov-host')).toHaveCount(0);
  });
});
