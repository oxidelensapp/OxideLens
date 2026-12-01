# Релизы

> Русский перевод `docs/releasing.md`. Обновляйте вместе с английской версией.

OxideLens выпускает только стабильные SemVer-релизы. Сборка идёт локально на macOS
(arm64); CI-пайплайны пока отложены, поэтому те же проверки выполняются перед каждым
коммитом, а релиз собирается и публикуется с машины разработчика.

## Правила

- Теги строго вида `vMAJOR.MINOR.PATCH` (`v0.2.0`). Суффиксы pre-release и
  build отклоняются.
- Тег валиден, только если указывает на коммит в `main`.
- Версия тега должна совпадать с версией workspace в корневом `Cargo.toml` и
  версией рендерера в `apps/desktop/ui/package.json`. Оба правила проверяет
  `scripts/verify-release-tag.mjs`.

## Выпуск релиза

1. Убедитесь, что `main` чистый, а локальные проверки проходят (см. `AGENTS.md` §8).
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

4. Закоммитьте через короткоживущую ветку и влейте в `main`:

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

6. Соберите бандлы локально:

   ```sh
   cd apps/desktop
   cargo tauri build
   ```

   Артефакты появляются в целевом каталоге workspace:

   - `target/release/bundle/macos/OxideLens.app` — бандл приложения;
   - `target/release/bundle/dmg/OxideLens_<version>_aarch64.dmg` — установочный образ.

7. Заархивируйте бандл приложения и опубликуйте релиз:

   ```sh
   cd ../..
   ditto -c -k --keepParent target/release/bundle/macos/OxideLens.app \
     "OxideLens-v0.2.0-aarch64.app.zip"

   gh release create v0.2.0 \
     "target/release/bundle/dmg/OxideLens_0.2.0_aarch64.dmg" \
     "OxideLens-v0.2.0-aarch64.app.zip" \
     --title "OxideLens v0.2.0" --generate-notes
   ```

   Без `gh` загрузите те же файлы через страницу Releases.

## Подпись

Релизы пока не подписаны и не нотаризованы. При первом запуске приложение
открывается через правый клик → Open. Подпись и нотаризация будут добавлены
отдельным изменением; локальная сборка уже выдаёт те же артефакты, которые они
потребляют.

## Пересборка

Неудачная локальная сборка ничего не публикует: исправьте проблему, пересоберите
и пересоздайте тег, если он уже был запушен (`git tag -f v0.2.0`, затем
`git push --force origin v0.2.0`). Никогда не загружайте артефакты, собранные из
тега, который не указывает на коммит в `main`.

[releases]: https://github.com/tox1koman/OxideLens/releases
