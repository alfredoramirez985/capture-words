---
title: Plan de implementación
created: 2026-12-11
updated: 2026-12-11
tags:
  - capture-words
  - roadmap
  - plan
---

# Plan de implementación

Plan para las mejoras pendientes de [[Visión del producto]]. Cada fase es una rama `feature/*` desde `develop`, con su PR, siguiendo gitflow. Las fases van en orden de dependencia: las primeras preparan lo que usan las siguientes.

> [!info] Punto de partida (develop, 2026-12-11)
> - Tablas: `sessions` (con `init_page`, `finish_page`, `is_favorite`), `phrases`, `translations`, `settings`.
> - Pantallas: inicio `/`, captura `/capture`, sesiones `/past-sessions`, configuración `/settings`.
> - Pruebas: Rust (`cargo test`) y Vitest, con CI en GitHub Actions.

## Resumen

| Fase | Rama | Mejora | Tamaño |
|---|---|---|---|
| 0 | `fix/capture-bugs` | Errores conocidos | S |
| 1 | `feature/edit-delete-phrases` | Editar y borrar frases y sesiones | S |
| 2 | `feature/session-pages` | Usar los campos de páginas | S |
| 3 | `feature/search` | Buscar en frases guardadas | M |
| 4 | `feature/ai-context` | Ejemplos, registro y explicación de la IA | M |
| 5 | `feature/review-mode` | Modo de repaso con repetición espaciada | L |
| 6 | `feature/export` | Exportar a CSV y Anki | S |

S = un día o menos, M = 2–3 días, L = una semana aprox.

---

## Fase 0 — Errores conocidos

Arreglar antes de construir encima. Encontrados al revisar `develop`.

- [ ] **Frase guardada dos veces:** si el temporizador de captura se dispara mientras un guardado con Enter sigue en curso, se guarda otra vez. Limpiar el temporizador *antes* del `await` y usar una bandera `saving` (`src/routes/capture/+page.svelte`).
- [ ] **Temporizador vivo al salir:** limpiarlo en `onDestroy` de la página de captura.
- [ ] **`updated_at` nunca cambia:** actualizarlo al guardar una frase en la sesión, para que "recientes" ordene por actividad (`repository.rs`).
- [ ] **"Back to Capture" lleva al inicio:** renombrar el botón o llevarlo a `/capture` si hay sesión activa.
- [ ] **Versiones de Tauri desalineadas:** actualizar `@tauri-apps/api`, `@tauri-apps/plugin-opener` y `@tauri-apps/plugin-log` a la versión de los crates.
- [ ] Pruebas: Rust para `updated_at`; Vitest para la lógica de captura si se extrae a un módulo.

## Fase 1 — Editar y borrar

- [ ] **Base de datos:** nada nuevo. Las claves foráneas ya tienen `ON DELETE CASCADE` y sqlx activa `foreign_keys`, así que borrar una frase borra sus traducciones.
- [ ] **Rust:** comandos `update_phrase(id, text)`, `delete_phrase(id)`, `update_session(id, name, description)`, `delete_session(id)`.
- [ ] **Editar una frase:** decidir si se vuelve a traducir. Recomendado: sí, borrar sus traducciones y lanzar la traducción de nuevo.
- [ ] **UI:** menú por frase en `/capture` (editar en línea, borrar con confirmación); editar y borrar sesiones en `/past-sessions`.
- [ ] **Pruebas:** borrar en cascada, editar, y que no se pueda borrar lo de otra sesión.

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

## Fase 5 — Modo de repaso

Lo que más distingue la app de Google Translate.

- [ ] **Algoritmo:** repetición espaciada **SM-2** (el de Anki clásico). Es simple, conocido y fácil de probar. Más adelante se puede cambiar a FSRS.
- [ ] **Base de datos:** tabla `reviews` (`phrase_id` único, `due_at`, `interval_days`, `ease`, `repetitions`, `last_reviewed_at`), creada al guardar cada frase.
- [ ] **Rust:**
  - `get_due_reviews(session_id?, limit)` y `grade_review(phrase_id, grade)` con notas 0–3 (Otra vez, Difícil, Bien, Fácil).
  - SM-2 como **función pura** (`next_review(state, grade, now) -> state`), probada a fondo sin base de datos.
- [ ] **UI:** ruta `/review` con tarjetas: muestra la frase, "Mostrar respuesta" revela la traducción (y los detalles de la fase 4), y cuatro botones para calificar. Atajos de teclado 1–4 y espacio.
- [ ] **Inicio:** "Tienes N frases para repasar hoy".
- [ ] **Opcional:** repasar en sentido inverso (de la traducción a la frase).
- [ ] **Pruebas:** SM-2 (intervalos crecientes, reinicio con "Otra vez", límite de `ease`), y frases pendientes por fecha y sesión.

## Fase 6 — Exportar

- [ ] **CSV:** columnas frase, traducción, idioma, sesión, página y fecha; codificado en UTF-8 y con el texto entre comillas correctamente.
- [ ] **Anki:** archivo de texto separado por tabuladores con encabezados `#separator:tab`, `#html:false` y `#deck:<sesión>`, que Anki importa directo. Mucho más simple que generar `.apkg`, y suficiente.
- [ ] **Tauri:** plugin `@tauri-apps/plugin-dialog` para elegir dónde guardar, y escribir el archivo desde Rust.
- [ ] **UI:** botón "Exportar" en cada sesión y en la búsqueda (exporta los resultados).
- [ ] **Pruebas:** comillas, comas, tabuladores, saltos de línea y acentos dentro de las frases.

---

## Después del plan

- [ ] Release `0.2.0`: rama `release/0.2.0` desde `develop`, fusión a `main` y etiqueta `v0.2.0`.
- [ ] Capturas de pantalla para el README.
- [ ] Publicación en Flathub: identificador `io.github.alfredoramirez985.CaptureWords`, `Cargo.lock` en git, metadatos AppStream y manifiesto de Flatpak.

> [!tip] Orden alternativo
> Si lo que más quieres es usarla para estudiar ya, se puede saltar de la fase 1 a la 5 (repaso). La búsqueda y los detalles de la IA mejoran el repaso, pero no son requisito.
