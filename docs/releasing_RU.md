# Релизы

> Русский перевод `docs/releasing.md`. Обновляйте вместе с английской версией.

OxideLens выпускает только стабильные SemVer-релизы. Каждый релиз собирается в
GitHub Actions на macOS (arm64) и публикуется на странице [Releases][releases].

## Правила

- Теги строго вида `vMAJOR.MINOR.PATCH` (`v0.2.0`). Суффиксы pre-release и
  build отклоняются.
- Тег валиден, только если указывает на коммит в `main`.
- Версия тега должна совпадать с версией workspace в корневом `Cargo.toml` и
  версией рендерера в `apps/desktop/ui/package.json`. Иначе workflow падает.

## Выпуск релиза

1. Убедитесь, что `main` зелёный в CI, а рабочее дерево чистое.
2. Обновите версии (замените `0.2.0` на новую):

   ```sh
   # Версия workspace (Cargo.toml -> [workspace.package].version)
   # apps/desktop/ui/package.json и package-lock.json
   npm --prefix apps/desktop/ui version 0.2.0 --no-git-tag-version
   ```

   Вручную поправьте `Cargo.toml`: `[workspace.package].version = "0.2.0"`.
3. Проверьте входные данные релиза локально:

   ```sh
   GITHUB_REF_NAME=v0.2.0 node scripts/verify-release-tag.mjs
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   npm --prefix apps/desktop/ui run build
   ```

4. Коммит — через короткоживущую ветку, слияние в `main`:

   ```sh
   git checkout -b chore/release-v0.2.0
   git add Cargo.toml apps/desktop/ui/package.json apps/desktop/ui/package-lock.json
   git commit -m "chore(release): v0.2.0"
   git checkout main
   git merge --no-ff chore/release-v0.2.0 -m "Merge branch 'chore/release-v0.2.0'"
   ```

5. Создайте аннотированный тег и запушьте `main` и тег:

   ```sh
   git tag -a v0.2.0 -m "OxideLens v0.2.0"
   git push origin main
   git push origin v0.2.0
   ```

6. Workflow `Release` проверит тег, прогонит тесты, соберёт бандлы Tauri и
   создаст GitHub Release с файлами:

   - `OxideLens_<version>_aarch64.dmg` — установочный образ;
   - `OxideLens-v<version>-aarch64.app.zip` — архив приложения.

## Подпись

Релизы пока не подписаны и не нотаризованы. При первом запуске приложение
открывается через правый клик → Open. Подпись, нотаризация и соответствующие
секреты репозитория будут добавлены отдельным изменением; workflow уже собирает
те же артефакты, которые будет потреблять подпись.

## Повторные запуски

Workflow запускается только по push тега. Если job упал, перезапустите упавшие
job'ы из интерфейса Actions; тег и релиз не трогаются до успешной сборки. Тег
не-SemVer, тег не из `main` или рассинхрон версий падают до начала сборки.

[releases]: https://github.com/tox1koman/OxideLens/releases
