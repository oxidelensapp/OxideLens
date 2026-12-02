# Роадмап

> Русский перевод `docs/roadmap.md`. Обновляйте вместе с английской версией.

Этапы упорядочены по зависимостям, а не по «маркетинговой ценности». Каждый этап выходит в
короткоживущих ветках, влитых в `main`. Этап завершён только когда выполнены критерии выхода и
обновлена матрица паритета.

## Этап 0 — Bootstrap репозитория (готово)

- [x] MIT-лицензия с атрибуцией апстрима (`LICENSE`, `NOTICE`)
- [x] Соглашения `AGENTS.md` / `AGENTS_RU.md`
- [x] Зафиксированный тулчейн Rust, политика форматирования и линтов
- [x] Архитектура, роадмап, матрица паритета (EN + RU)

## Этап 1 — Фундамент и первый вертикальный срез (в работе)

- [x] Cargo workspace: `oxidelens-core`, `oxidelens-kube`, `oxidelens-app`, `apps/desktop`
- [x] Tauri-шелл: запускается, загружает рендерер, отдаёт типизированные команды
- [x] Поиск kubeconfig (`$KUBECONFIG`, `~/.kube/config`) и список контекстов
- [x] Жизненный цикл connect/disconnect с типизированным состоянием
- [x] Список namespace'ов и pod'ов по namespace
- [x] Стриминг логов pod'а с отменой
- [x] Read-only просмотр YAML pod'а
- [x] Панель деталей pod'а: контейнеры, условия, события, владелец, метки
- [x] Opt-in live smoke-тест: namespaces, pod'ы, поток логов, манифест
- [x] Временный UI-шелл: sidebar с контекстами, cluster frame, таблица ресурсов
- [x] Локальный набор проверок (fmt, clippy, тесты, сборка рендерера) перед каждым коммитом
- [x] Локальные релизные сборки по строгим SemVer-тегам (`vX.Y.Z`)
- [ ] CI-пайплайны и автоматические GitHub Releases (отложено; пока всё собирается локально)
- [ ] Юнит/интеграционные тесты на фикстурах; `fmt`, `clippy -D warnings`, `cargo test` зелёные

Критерий выхода: приложение запускается против реального кластера, показывает namespace'ы и
pod'ы, открывает логи и read-only манифест — без Electron и без Node-процесса в рантайме.

## Этап 2 — Паритет рендерера

- [x] Вендоринг рендерера Freelens на зафиксированном коммите (`vendor/freelens`, v2.1.0)
- [x] Сборка рендерера под webview с шимами Electron и Node
- [x] Запуск root frame через Tauri IPC-мост (`freelens_ipc_invoke` / `freelens:ipc`)
- [x] Каталог из контекстов kubeconfig и заполнение cluster store рендерера
- [x] Connect/disconnect кластеров через Rust с живой синхронизацией состояния
- [x] Same-origin cluster frames (sidebar, overview) в webview
- [x] Полный UI cluster frame: IPC-мост для iframe и WebKit-полифиллы
- [x] Проксирование Kubernetes API из cluster frame через Rust, включая watch-потоки
- [x] Доступность кластера: discovery API и проверки прав в Rust
- [x] Фирменные шрифты: Inter для интерфейса, JetBrains Mono для кода и логов
- [x] Читаемый масштаб интерфейса: крупнее ступени шрифта, целые заголовки таблиц, без вечных спиннеров метрик
- [x] Внешний вид Lens: системная светлая/тёмная тема, палитра Lens, рамки таблиц и строки 39px, хром вкладок и сайдбара
- [ ] Покрытие остальных main-каналов (расширения, оставшийся persistence)
- [ ] Паритет темы, раскладки, навигации и клавиатуры
- [ ] Удаление временного шелла после подтверждённого паритета

Критерий выхода: попиксельное сравнение скриншотов ключевых экранов; рендерер работает без
изменений, кроме транспортного адаптера.

## Этап 3 — Покрытие ресурсов

- [ ] Workloads: Deployments, StatefulSets, DaemonSets, Jobs, CronJobs, ReplicaSets, Pods
- [ ] Config: ConfigMaps, HPA, LimitRanges, ResourceQuotas, PDB
- [x] Secrets: маскированные данные, сводка сертификатов в Rust, секция Docker config
- [ ] Network: Services, Endpoints, Ingresses, NetworkPolicies, EndpointSlices
- [ ] Storage: PV, PVC, StorageClasses
- [ ] Access: ServiceAccounts, Roles, RoleBindings, ClusterRoles, ClusterRoleBindings
- [ ] CRD и кастомные ресурсы; Events; Nodes; Namespaces
- [ ] Действия: scale, restart, delete, cordon/drain, редактирование YAML

## Этап 4 — Кластерные сценарии

- [x] Локальные терминалы и терминалы pod'ов по PTY-протоколу (`exec`/`attach`)
- [ ] Node shell и терминалы debug-контейнеров
- [x] Port-forward с управлением жизненным циклом (pod'ы и сервисы, `kubectl`)
- [x] Helm-релизы: список, детали, значения, история (читаются из объектов релизов в кластере)
- [ ] Helm-чарты и репозитории; install, upgrade, rollback, delete
- [ ] Метрики (Prometheus), дашборды кластера и workload'ов
- [ ] Каталог шаблонов/приложений
- [ ] Multi-cluster workspace и переключение кластеров

## Этап 5 — Платформенные функции

- [ ] Настройки, hotbar, избранное, status bar
- [ ] Управление kubeconfig (добавление/удаление контекстов, объединение путей)
- [ ] Прокси и SSO/OIDC
- [ ] Deep links (`lens://`), трей, меню, мультиоконность
- [ ] Уведомления и проверка обновлений

## Этап 6 — Расширения и стабилизация

- [ ] Слой совместимости хоста расширений (Node sidecar), версионируемый протокол
- [ ] Бенчмарки против бюджетов из `AGENTS.md`
- [ ] Упаковка, подпись, нотаризация; сборки под Windows и Linux
- [ ] Аудит безопасности (capabilities, CSP, работа с учётными данными)
