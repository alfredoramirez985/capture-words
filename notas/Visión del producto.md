---
title: Visión del producto
created: 2026-12-11
updated: 2026-12-11
tags:
  - capture-words
  - producto
  - roadmap
aliases:
  - Historial de Google Translate mejorado
---

# Visión del producto

> [!quote] ¿Es un historial de Google Translate mejorado?
> Sí, es una buena forma de describirla, aunque por lo que se ve en el código apunta a algo un poco más específico: **un cuaderno de vocabulario para quien está leyendo o estudiando en otro idioma**.

## En qué se parece a Google Translate

Escribes una frase, se traduce y queda guardada.

## En qué ya es mejor

- **Sesiones:** las frases se agrupan por sesión, por ejemplo un libro, un curso o una clase. Google Translate guarda todo en una sola lista revuelta.
- **Captura automática:** si dejas de escribir unos segundos, la frase se guarda sola (el tiempo se ajusta en Settings). Así puedes capturar sin interrumpir la lectura.
- **Sesiones favoritas:** las marcadas con estrella aparecen primero.
- **Traducción con IA (Gemini o Claude):** con un modelo así se puede pedir más que una traducción literal.
- **Tus datos son tuyos:** todo queda en una base de datos en tu computadora, no en la cuenta de Google.

> [!note] La intención original
> La base de datos tiene campos de **página inicial** y **página final** para cada sesión, pero la pantalla no los pide. Parece pensada para registrar lo que lees en un libro.

## Lo que le falta para ser de verdad "mejorada"

- [ ] Buscar en las frases guardadas.
- [ ] Repasar, con tarjetas o un modo de práctica a partir de las frases guardadas. Es donde más valor tendría frente a Google.
- [ ] Más contexto de la IA: ejemplos de uso, nivel formal o informal, una explicación breve. Claude o Gemini lo darían en la misma llamada.
- [ ] Editar y borrar frases. Hoy no se puede.
- [ ] Exportar, por ejemplo a Anki o a un archivo CSV.
- [x] Guardar la configuración, incluidas las claves de API. ✅ 2026-12-11 (PRs #5 y #7: configuración en SQLite y claves en el llavero del sistema)
- [ ] Usar los campos de páginas que ya existen en la base de datos.

## Próximos pasos

Las opciones que más distinguen la app de Google Translate:

1. El **modo de repaso**.
2. La **explicación de la IA** junto a cada traducción.
