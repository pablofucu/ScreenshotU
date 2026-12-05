# Capturas de Switch por cable USB

Rama de Unificador: **CDS**. Sigue a [archivo/album-nintendo.md](../archivo/album-nintendo.md).

## Por qué

El álbum de la app de Nintendo guarda como mucho 100 ficheros de los últimos 30 días: la primera vuelta trajo 99
y lo anterior se queda en la consola. La persona eligió el cable USB directo (no microSD ni copiar a mano).

## Decisiones

- **Vía:** «Ajustes › Gestión de datos › Capturas y vídeos › Copiar al PC por USB» en la consola. Windows la ve como
  dispositivo MTP (no es una carpeta con letra), así que se lee con Windows Portable Devices (`IPortableDevice*`,
  feature `Win32_Devices_PortableDevices` del crate `windows`), en `src-tauri/src/nintendo/usb.rs`.
- **Destino:** el mismo que el álbum: `Raiz/<carpeta de Switch>/<Juego>`, con `album::target_folder` y el nombre
  `album::file_name` (hora local). Las categorías no cambian.
- **Sin repetidas:** una captura se salta si ya está traída:
  1. por el álbum: misma hora de captura (al segundo) y mismo juego que una fila de `switch_album`;
  2. por un USB anterior: tabla nueva `switch_usb` (migración nueva al final de `db.rs`) con el nombre del fichero
     en la consola, que ya lleva fecha, índice y juego;
  3. último recurso: si el fichero de destino ya existe con el mismo tamaño, no se escribe.
- **Lógica pura en `visor-core`** (leer el nombre del fichero, decidir qué se salta), con pruebas; la app solo lista y copia.
- **Interfaz:** «Importar por USB» junto a «Traer ahora», con progreso (n de m) y el mismo aviso de resultado.

## Por confirmar con la consola

- Carpetas y nombres de fichero que enseña la Switch 2 por MTP (en Switch 1 son carpetas por juego y
  `AAAAMMDDHHMMSSii-<hash>.jpg|mp4`).
- Si el juego sale del nombre de la carpeta, del `<hash>` o de los dos, y cómo casa con el `nx_id` del álbum.
- Precisión de `captured_ms` del álbum frente a la hora del nombre (segundo, zona horaria).

## Pasos

Ver `python .unificador/uni.py status` (rama CDS).
