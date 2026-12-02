# Матрица паритета с апстримом

> Русский перевод `docs/upstream-parity.md`. Обновляйте вместе с английской версией.

Легенда: `—` не начато, `~` в работе, `x` готово.

Источник: [freelensapp/freelens](https://github.com/freelensapp/freelens). Обновляйте файл при
закрытии функции — это чек-лист «всех функций OpenLens».

## Кластеры и навигация

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| Поиск kubeconfig и список контекстов | `core/features/add-cluster`, cluster manager | x |
| Жизненный цикл connect/disconnect | main cluster manager | x |
| Cluster sidebar и статус | `cluster-sidebar`, `core/renderer/frames` | ~ (временный шелл) |
| Фильтрация по namespace | `core/features/namespace-filtering` | — |
| Поиск ресурсов и command palette | `command-pallet`, `search-store` | — |
| Hotbar и избранное | `hotbar`, `favorites` | — |
| Мультиоконность / deep links (`lens://`) | `protocol-handler` | — |

## Workloads

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| Список pod'ов, live-логи, выбор контейнера | `core/features/pod-logs`, `kube-object` | x |
| Панель деталей pod'а | `kube-object` | x |
| Терминал pod'а (exec/attach) | `pod-terminal`, `terminal` | x |
| Port-forward | `core/renderer/port-forward` | x |
| Deployments / ReplicaSets / StatefulSets / DaemonSets | `core/features/workloads` | — |
| Jobs и CronJobs | `core/features/workloads` | — |
| Read-only YAML (pod'ы) | resource actions | x |
| Scale, restart, delete, edit | resource actions | — |

## Конфигурация и хранилище

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| ConfigMaps и Secrets (маскированные, сводка сертификатов) | `kube-object`, `secret-certificates`, редактор | ~ |
| HPA, LimitRanges, ResourceQuotas, PDB | реестры ресурсов | — |
| PersistentVolumes / Claims / StorageClasses | `persistent-storage` | — |
| Namespaces и Nodes | реестры ресурсов | — |

## Сеть и доступ

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| Services, Endpoints, EndpointSlices | реестры ресурсов | — |
| Ingresses и NetworkPolicies | реестры ресурсов | — |
| ServiceAccounts, Roles, Bindings | реестры ресурсов | — |
| CRD и кастомные ресурсы | `custom-resources` | — |
| Events | реестры ресурсов | — |

## Операции

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| Helm-релизы и чарты | `core/features/helm-releases`, `helm-charts` | ~ (релизы: список, детали, значения, история; чарты и операции записи — нет) |
| Метрики (Prometheus) и дашборды | `metrics`, `core/features/metrics` | ~ (экраны показывают штатное «метрики недоступны»; клиента Prometheus пока нет) |
| Каталог (шаблоны/приложения) | `catalog` | — |
| Логи в файл / debug-контейнеры | `population-of-logs-to-a-file`, `debug-containers` | — |
| Shell sync и standalone terminal | `shell-sync`, `standalone-terminal` | ~ (шеллы работают; sync/resume — нет) |

## Платформа

| Функция | Область апстрима | Статус |
| --- | --- | --- |
| Настройки | `core/features/preferences` | — |
| Темы | `theme`, `docs/themes.md` | — |
| Status bar | `status-bar` | — |
| Добавление/удаление/объединение kubeconfig | `add-cluster`, main | — |
| SSO/OIDC и прокси | `resolve-system-proxy`, main auth | — |
| Расширения (JS API и каталог) | `core/extensions`, `extensions` | — |
| Автообновление и уведомления | main | — |
| Трей, меню, жизненный цикл | `application-menu`, `quitting-and-restarting-the-app` | — |

## Нефункциональные цели

| Цель | Статус |
| --- | --- |
| Простой < 150 МБ RSS | — (замер после этапа 2) |
| Подключён, 5 тыс. pod'ов < 400 МБ RSS | — |
| Холодный старт < 1.5 с | — |
| Без polling; событийные watch | ~ (правило проектирования) |
