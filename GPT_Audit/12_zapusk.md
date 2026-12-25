# 12 — Запуск и гейт проверок

Документ создан этапом 5 Security Foundation (контракт — `11_security_foundation.md`,
этап 5; в контракте документ назван `04_zapusk.md`, но нумерация 00–11 уже занята —
открыт как 12).

## Одна команда

```powershell
powershell -ExecutionPolicy Bypass -File scripts\check.ps1
```

`-ExecutionPolicy Bypass` нужен на системах с политикой Restricted/AllSigned
(локальный запуск одного скрипта не меняет политику системы). На pwsh 7:
`pwsh -File scripts\check.ps1`. Из каталога `scripts\` —
`powershell -ExecutionPolicy Bypass -File check.ps1`. Скрипт сам находит корень
репозитория по своему местоположению, поэтому запуск из любого каталога корректен.

**Exit 0** — все проверки пройдены. **Exit 1** — есть проваленные шаги; все шаги
выполняются до конца, в конце печатается сводка (`gate: проваленные шаги (N): ...`),
каждый упавший шаг помечен `FAIL` со своим кодом возврата.

Предусловия (проверяются в preflight с понятным сообщением):

- установлен `cargo audit` (`cargo install cargo-audit`);
- установлены зависимости ui (`npm install` в каталоге `ui\`).

## Состав гейта (10 шагов)

| # | Шаг | Каталог |
|---|-----|---------|
| 1 | `cargo fmt --all --check` | корень (workspace `harness`) |
| 2 | `cargo fmt --all --check` | `src-tauri\` (отдельный workspace) |
| 3 | `cargo clippy --workspace --all-targets -- -D warnings` | корень |
| 4 | `cargo clippy --workspace --all-targets -- -D warnings` | `src-tauri\` |
| 5 | `cargo test --workspace` | корень |
| 6 | `cargo test` | `src-tauri\` |
| 7 | `npm test` (vitest) | `ui\` |
| 8 | `npx tsc --noEmit` | `ui\` |
| 9 | `cargo audit --ignore RUSTSEC-2026-0543` | корень (Cargo.lock) |
| 10 | `cargo audit --ignore RUSTSEC-2026-0543` | `src-tauri\` (Cargo.lock) |

Порядок: от дешёвых к дорогим (форматирование → линт → тесты → аудит), но шаги
не обрывают выполнение: если упал fmt, clippy и тесты всё равно выполнятся, и
сводка покажет все проблемы за один прогон.

## Исключения cargo audit

- **RUSTSEC-2026-0543** (chrono 0.4.44–0.4.45, unmaintained): фикса в advisory-db
  нет, исключение зашито в команды гейта (`--ignore`). Когда фикс выйдет,
  `--ignore` можно убрать — cargo audit только предупредит, что исключение
  не понадобилось, но не упадёт.
- В `src-tauri\` остаётся 11 неблокирующих предупреждений (yanked/unmaintained:
  `proc-macro-error`, `rustls-pemfile`, `zbus_names`, `zvariant*`; unsound-в
  `glib` 0.18.5 — это Linux-зависимости tauri, на Windows не исполняются).
  Уязвимостей (exit ≠ 0) нет: `serde_json` поднят с 1.0.154 до 1.0.157
  (RUSTSEC-2026-0649 / -0650 / -0659) на этапе 5.

## CI

`.github/workflows/ci.yml` — тонкий workflow: ставит тулчейн, cargo-audit и
зависимости ui, затем выполняет ту же команду `pwsh scripts/check.ps1`.
Локальный гейт и CI — одна и та же команда (требование контракта).

## Открытые вопросы (не блокируют гейт)

- В `ui\` лежат два менеджера: `package-lock.json` и `pnpm-lock.yaml`.
  Гейт и CI используют npm (`npm ci` в CI). Какой менеджер оставить — решение
  за владельцем репозитория.