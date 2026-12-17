---
title: Plan de implementación
created: 2026-12-11
updated: 2026-12-16
tags:
  - capture-words
  - roadmap
  - plan
---

# Plan de implementación

Plan para las mejoras pendientes de [[Visión del producto]]. Cada fase es una rama `feature/*` desde `develop`, con su PR, siguiendo gitflow. Las fases van en orden de dependencia: las primeras preparan lo que usan las siguientes.

> [!info] Estado actual (develop, 2026-12-16, versión 0.2.0)
> - Tablas: `sessions` (con `init_page`, `finish_page`, `is_favorite`, `finished_at`), `phrases` (con `translation_error`, `position`), `translations`, `settings`, `study_guides`.
> - Pantallas: inicio `/`, captura `/capture`, sesiones `/past-sessions`, repaso de sesión `/review`, configuración `/settings`.
> - Proveedores: Gemini y Claude (Haiku 5.5), elegibles en Settings o en la captura. Claves en el llavero del sistema.
> - Pruebas: Rust (`cargo test`) y Vitest, con CI en GitHub Actions.

## Resumen

| Fase | Rama | Mejora | Tamaño | Estado |
|---|---|---|---|---|
| 0 | `fix/capture-bugs` | Errores conocidos | S | ✅ PR #10 |
| 1 | `feature/edit-delete` | Editar y borrar frases y sesiones | S | ✅ PR #17 |
| 2 | `feature/session-pages` | Usar los campos de páginas | S | ⏳ |
| 3 | `feature/search` | Buscar en frases guardadas | M | ⏳ |
| 4 | `feature/ai-context` | Ejemplos, registro y explicación de la IA | M | ⏳ |
| 5 | `feature/review-mode` | Modo de repaso con repetición espaciada | L | ✅ (PR #14 y `feature/spaced-repetition`) |
| 6 | `feature/export` | Exportar a CSV y Anki | S | ⏳ |

Fuera del plan original también se hicieron: botón "Continue With the Last Session" (PR #11), manejo de errores de traducción con Retry (PR #12), selector de proveedor en la captura (PR #13), el repaso de sesión con guía de estudio (PR #14) los idiomas recordados por sesión (PR #18) y el contexto de la frase (PR #19).

S = un día o menos, M = 2–3 días, L = una semana aprox.

---

## Fase 0 — Errores conocidos ✅

Arreglar antes de construir encima. Encontrados al revisar `develop`.

- [x] **Frase guardada dos veces:** si el temporizador de captura se dispara mientras un guardado con Enter sigue en curso, se guarda otra vez. Limpiar el temporizador *antes* del `await` y usar una bandera `saving` (`src/routes/capture/+page.svelte`).
- [x] **Temporizador vivo al salir:** limpiarlo en `onDestroy` de la página de captura.
- [x] **`updated_at` nunca cambia:** actualizarlo al guardar una frase en la sesión, para que "recientes" ordene por actividad (`repository.rs`).
- [x] **"Back to Capture" lleva al inicio:** renombrar el botón o llevarlo a `/capture` si hay sesión activa.
- [x] **Versiones de Tauri desalineadas:** actualizar `@tauri-apps/api`, `@tauri-apps/plugin-opener` y `@tauri-apps/plugin-log` a la versión de los crates.
- [x] Pruebas: Rust para `updated_at`; Vitest para la lógica de captura si se extrae a un módulo.

> [!success] Hecha en PR #10 (`fix/capture-bugs`). La lógica de captura quedó en `src/lib/capture.ts`, con pruebas en Vitest.

## Fase 1 — Editar y borrar ✅

- [x] **Base de datos:** nada nuevo. Las claves foráneas ya tienen `ON DELETE CASCADE` y sqlx activa `foreign_keys`, así que borrar una frase borra sus traducciones.
- [x] **Rust:** comandos `update_phrase(id, text)`, `delete_phrase(id)`, `update_session(id, name, description)`, `delete_session(id)`.
- [x] **Editar una frase:** decidir si se vuelve a traducir. Recomendado: sí, borrar sus traducciones y lanzar la traducción de nuevo.
- [x] **UI:** menú por frase en `/capture` (editar en línea, borrar con confirmación); editar y borrar sesiones en `/past-sessions`.
- [x] **Pruebas:** borrar en cascada, editar, y que no se pueda borrar lo de otra sesión.

> [!success] Hecha en PR #17 (`feature/edit-delete`)
> - Editar una frase borra sus traducciones y su error, y la vuelve a traducir con los idiomas y el proveedor actuales. Si una traducción vieja llega después de editar o borrar, se descarta.
> - Borrar una sesión borra también sus frases, traducciones y guía de estudio, y olvida "la última sesión" si era esa.
> - La confirmación para borrar es en línea (sin ventanas emergentes), en la frase o en la tarjeta de la sesión.

## Siguientes mejoras para estudiar

Prioridades acordadas después de la fase 1, para que la app pase de registro de lectura a herramienta de estudio:

1. [x] **Recordar los idiomas de cada sesión** (PR #18). Cada sesión guarda su "From" y "To"; una sesión nueva empieza con los idiomas de la más reciente.
2. [x] **Contexto de la frase** (PR #19). Campo opcional de hasta 500 caracteres (una o dos oraciones), guardado solo en local; la IA lo usa para elegir el sentido y traduce solo la frase. El límite y la nota de derechos de autor del README dejan claro que es para citas breves de estudio personal.
3. [x] **Repetición espaciada** (fase 5, `feature/spaced-repetition`).
4. [ ] **Exportar a Anki** (fase 6), que además sirve de respaldo.

## Fase 2 — Páginas del libro

- [ ] **UI:** campos opcionales "página inicial" y "página final" al crear o editar una sesión. Los comandos ya los aceptan.
- [ ] **Opcional:** campo `page` en cada frase (migración `ALTER TABLE phrases ADD COLUMN page INTEGER`), para saber en qué página apareció. Se puede llenar con la última página usada.
- [ ] Mostrar el rango de páginas en la tarjeta de la sesión.
- [ ] **Pruebas:** guardar y leer las páginas.

## Fase 3 — Búsqueda

- [ ] **Base de datos:** tabla virtual **FTS5** sobre frases y traducciones, mantenida con triggers. Búsqueda rápida, sin distinguir mayúsculas e ignorando acentos con `tokenize = 'unicode61 remove_diacritics 2'`. Verificar que el SQLite que trae sqlx incluya FTS5 (el empaquetado sí).
- [ ] **Rust:** `search_phrases(query, session_id?)`, que devuelve frases con su sesión y traducción, ordenadas por relevancia (`bm25`).
- [ ] **UI:** caja de búsqueda global (nueva ruta `/search` o en el inicio) y un filtro dentro de cada sesión. Resaltar coincidencias con `highlight()`.
- [ ] **Pruebas:** buscar por frase, por traducción, con y sin acentos, y limitado a una sesión.

## Fase 4 — Más contexto de la IA

- [ ] **Respuesta estructurada:** pedir a la IA un JSON en vez de solo texto:
  ```json
  { "translation": "...", "register": "formal | neutral | informal",
    "examples": ["...", "..."], "explanation": "..." }
  ```
  - Claude: *structured outputs* con `output_config.format` (JSON schema), así la respuesta siempre es válida.
  - Gemini: `responseMimeType: application/json` y `responseSchema`.
- [ ] **Base de datos:** columna `details TEXT` (JSON) en `translations`, con una migración. Las traducciones viejas quedan sin detalles.
- [ ] **Rust:** actualizar `parse_claude_response` y `parse_gemini_response`, y aceptar respuestas sin detalles.
- [ ] **UI:** la traducción se ve igual que hoy, con un botón "más" que despliega registro, ejemplos y explicación.
- [ ] **Configuración:** interruptor "Traducción detallada", para quien prefiera respuestas cortas y más baratas.
- [ ] **Costo:** con Claude Haiku 5.5 sigue siendo una fracción de centavo por frase. Medir los tokens reales con `usage` de la respuesta.
- [ ] **Pruebas:** análisis del JSON correcto, del JSON incompleto y de la respuesta sin detalles.

## Fase 5 — Modo de repaso ✅

Lo que más distingue la app de Google Translate.

> [!note] Avance (PR #14)
> Ya existe `/review`: repaso **por sesión** con pestañas Reading (orden de lectura arrastrable), Cards (tarjetas simples, en orden o mezcladas) y Study guide (formas de usar cada frase y temas de estudio, generados por la IA). Falta la repetición espaciada. Al hacerla, integrarla en esa misma pantalla (por ejemplo una pestaña "Spaced review") y agregar una vista global para "lo que toca hoy" de todas las sesiones, en vez de crear otra ruta `/review`.

- [x] **Algoritmo:** repetición espaciada **SM-2** (el de Anki clásico). Es simple, conocido y fácil de probar. Más adelante se puede cambiar a FSRS.
- [x] **Base de datos:** tabla `reviews` (`phrase_id` único, `due_at`, `interval_days`, `ease`, `repetitions`, `last_reviewed_at`), creada al guardar cada frase.
- [x] **Rust:**
  - `get_due_reviews(session_id?, limit)` y `grade_review(phrase_id, grade)` con notas 0–3 (Otra vez, Difícil, Bien, Fácil).
  - SM-2 como **función pura** (`next_review(state, grade, now) -> state`), probada a fondo sin base de datos.
- [x] **UI:** tarjetas en `/review` (ya hay tarjetas simples; agregar calificación): muestra la frase, "Mostrar respuesta" revela la traducción (y los detalles de la fase 4), y cuatro botones para calificar. Atajos de teclado 1–4 y espacio.
- [x] **Inicio:** "Tienes N frases para repasar hoy".
- [ ] **Opcional:** repasar en sentido inverso (de la traducción a la frase).

> [!success] Hecha en `feature/spaced-repetition`
> - SM-2 en `spaced.rs` como función pura: Otra vez reinicia y deja la frase para hoy; luego 1, 6 y después intervalo × facilidad (Difícil +20 %, Fácil +30 % sobre Bien). Facilidad inicial 2.5, mínima 1.3, intervalo máximo 10 años.
> - Cambio respecto al plan: la fila de `reviews` no se crea al guardar la frase sino al calificarla por primera vez. Una frase sin fila es nueva y está pendiente en cuanto tiene traducción, así las frases que ya existían entran solas al repaso. Editar una frase borra su fila (vuelve a ser nueva).
> - Las fechas son días locales (`due_on`, `YYYY-MM-DD`), no horas: lo que vence hoy sale en cualquier momento del día.
> - UI: pestaña "Spaced review" en `/review` para una sesión, y "Review now" en el inicio abre `/review?scope=all` con lo pendiente de todas las sesiones. Cada botón muestra cuándo volverá la frase. Espacio o Enter muestra la respuesta; 1–4 califica. Lo calificado "Again" vuelve al final de la fila.
> - Pendiente: límite diario de frases nuevas (como Anki) si llegan a ser demasiadas, y el repaso inverso.
- [x] **Pruebas:** SM-2 (intervalos crecientes, reinicio con "Otra vez", límite de `ease`), y frases pendientes por fecha y sesión.

## Fase 6 — Exportar

- [ ] **CSV:** columnas frase, traducción, idioma, sesión, página y fecha; codificado en UTF-8 y con el texto entre comillas correctamente.
- [ ] **Anki:** archivo de texto separado por tabuladores con encabezados `#separator:tab`, `#html:false` y `#deck:<sesión>`, que Anki importa directo. Mucho más simple que generar `.apkg`, y suficiente.
- [ ] **Tauri:** plugin `@tauri-apps/plugin-dialog` para elegir dónde guardar, y escribir el archivo desde Rust.
- [ ] **UI:** botón "Exportar" en cada sesión y en la búsqueda (exporta los resultados).
- [ ] **Pruebas:** comillas, comas, tabuladores, saltos de línea y acentos dentro de las frases.

---

## Después del plan

- [x] Release `0.2.0`: rama `release/0.2.0` desde `develop`, fusión a `main` y etiqueta `v0.2.0` (PR #15, de regreso a `develop` en PR #16). [Release en GitHub](https://github.com/alfredoramirez985/capture-words/releases/tag/v0.2.0).
- [ ] Workflow que compile los instaladores (AppImage, `.deb`, `.rpm`) al crear una etiqueta y los adjunte al release.
- [ ] Capturas de pantalla para el README.
- [ ] Publicación en Flathub: identificador `io.github.alfredoramirez985.CaptureWords`, `Cargo.lock` en git, metadatos AppStream y manifiesto de Flatpak.

> [!tip] Orden alternativo
> Si lo que más quieres es usarla para estudiar ya, se puede saltar de la fase 1 a la 5 (repetición espaciada), que ya tiene la base de tarjetas. La búsqueda y los detalles de la IA mejoran el repaso, pero no son requisito.
