---
name: codex-imagegen
description: Generate or edit raster images through Codex's built-in image tool from Claude Code. Use when the user asks to create, generate, draw, or edit a bitmap image, photo, illustration, mockup, or icon, and the output should be a PNG file rather than SVG/HTML/CSS. Do not trigger for usage-limit questions or browser/computer automation.
---

# Codex ImageGen

Use `mcp__codex-imagegen__generate` and `mcp__codex-imagegen__edit`. The plugin drives the installed `codex` CLI under the user's ChatGPT login — no `OPENAI_API_KEY` needed. Each call spawns one non-interactive Codex session on an image-capable model (default `gpt-5.6-sol`), so it consumes Codex usage like any other exec.

## Tools

- `generate`: new image from a text prompt.
- `edit`: transform existing image(s); pass absolute `image_paths`.

Both return the saved PNG path. Pass an absolute `dest_path` when the asset belongs in the project; otherwise a timestamped tmp file is used.

## Prompting

- Shape vague requests into a concrete spec (subject, style/medium, composition, lighting, constraints) before calling.
- For edits, state invariants explicitly: change only X, keep Y unchanged.
- Never promise vector/SVG output — the tool always returns a raster PNG.

## Notes

- Generation takes ~1-3 minutes per image; the tool waits for completion by default (`timeout_sec` up to 1200).
- If the CLI reports the model is unsupported with the ChatGPT account, retry with another image-capable model via the `model` argument.
- `codex exec` requires network access and the sandbox policy it inherits; saves land under `~/.codex/generated_images/<thread>/` first, then are copied to `dest_path`.
