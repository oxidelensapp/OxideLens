# OxideLens

[![CI](https://github.com/tox1koman/OxideLens/actions/workflows/ci.yml/badge.svg)](https://github.com/tox1koman/OxideLens/actions/workflows/ci.yml)
[![Release](https://github.com/tox1koman/OxideLens/actions/workflows/release.yml/badge.svg)](https://github.com/tox1koman/OxideLens/actions/workflows/release.yml)

OxideLens — переписывание [Freelens](https://github.com/freelensapp/freelens) (Kubernetes IDE,
поддерживаемый форк OpenLens) на Rust. Цель — полный функциональный паритет с тем же
интерфейсом, но с Rust-ядром и оболочкой Tauri вместо Electron и Node.js.

Статус: ранний фундамент. См. [`docs/roadmap_RU.md`](docs/roadmap_RU.md).

## Зачем

Electron тащит полноценный Chromium и Node.js на каждое окно; Kubernetes IDE с множеством
watch-подписок многократно усиливает эти затраты. OxideLens сохраняет веб-интерфейс
(системный WebView через Tauri), а Kubernetes-клиент, жизненный цикл кластеров и обработку
данных переносит в Rust.

## Архитектура

```
apps/desktop            Tauri-шелл (src-tauri) + React-рендерер (ui)
crates/oxidelens-app    прикладные сервисы (сценарии)
crates/oxidelens-core   доменная модель, порты, ошибки (без I/O)
crates/oxidelens-kube   адаптеры kube-rs (kubeconfig, клиенты, чтение)
```

Зависимости направлены внутрь; слой Tauri — тонкий адаптер. См.
[`docs/architecture_RU.md`](docs/architecture_RU.md) и [`AGENTS_RU.md`](AGENTS_RU.md).

## Требования

- Rust 1.100.1 (через rustup; зафиксирован в `rust-toolchain.toml`)
- Node.js 22+ и npm
- macOS с Xcode Command Line Tools (поддержка Windows/Linux запланирована)
- kubeconfig в `$KUBECONFIG` или `~/.kube/config`

## Разработка

```sh
# Проверки Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Приложение (Tauri + Vite). Два терминала:
cd apps/desktop/ui && npm install && npm run dev
cargo run -p oxidelens-desktop
```

Debug-сборка загружает dev-сервер Vite (`http://localhost:5173`), поэтому сначала запустите
его. Release-сборка встраивает `apps/desktop/ui/dist`; выполните `npm run build` перед
`cargo build --release`.

## Релизы

Стабильные сборки под macOS публикуются по SemVer-тегам (`vX.Y.Z`) на странице
[GitHub Releases](https://github.com/tox1koman/OxideLens/releases). Правила
тегов и версий — в [`docs/releasing_RU.md`](docs/releasing_RU.md).

## Лицензия и авторство

MIT. OxideLens — независимый проект, но переиспользует UI-код и дизайн Freelens/OpenLens;
их копирайты сохранены в [`NOTICE`](NOTICE).
