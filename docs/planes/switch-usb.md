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

## Lo que enseña la consola (visto el 5-dic, CDS-1)

- En Explorador sale «Nintendo Switch 2» (Cámara digital, `usb#vid_057e&pid_2061`) con una sola carpeta `Album` y
  dentro una carpeta por juego con su nombre tal cual (con `:`, `–`, tildes); las capturas sin juego van a
  «Otra carpeta». Ficheros: `AAAAMMDDHHMMSSii_c.jpg|mp4`, sin hash del juego.
- La hora del nombre es la hora local y casa al segundo con `captured_ms` del álbum: las 99 del álbum estaban
  todas en la consola. Así que una captura ya traída se reconoce por **carpeta de destino + segundo**, sin `nx_id`.
- Por MTP el tamaño sale 0 en la lista. Copiar con `Shell.Application.CopyHere` fichero a fichero va (unas 12/s);
  copiar la carpeta entera de una vez se queda parado sin copiar nada.
- Primera importación a mano (5-dic, script): 2.113 fotos, 2.014 nuevas, 99 saltadas (las del álbum), 73 vídeos
  sin copiar. «Otra carpeta» → `Nintendo Switch`.
- Esa primera vez salieron juegos dobles y demos sueltas, arreglado a mano renombrando carpetas. El importador
  debe hacerlo solo (CDS-3):
  - **Quitar « – Nintendo Switch 2 Edition»** del nombre de la consola antes de buscar la ficha: Silksong, Mina the
    Hollower y Xenoblade X tienen ficha sin ese sufijo y salieron repetidos.
  - **Demos al juego:** quitar « Demo», « Debut Demo», « Prologue Demo», « (Demo)», « Trial Version»,
    « versión de prueba»… Con ficha del juego completo van a ella (Yoshi Demo → Yoshi and the Mysterious Book);
    sin ella, todas las demos de un juego a una carpeta con su nombre base (las dos de Elliot →
    `The Adventures of Elliot`, quitando también el subtítulo « - The Millennium Tales …»). Elegido por la persona:
    juntar, no borrar.
  - Con la ficha encontrada, la carpeta es la de la ficha (`folder` o su nombre saneado), no el nombre de la consola.

## Pasos

Ver `python .unificador/uni.py status` (rama CDS).
