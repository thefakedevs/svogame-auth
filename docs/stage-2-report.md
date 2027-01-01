# Отчёт по этапу 2 — 2027-01-01

## Итог

- **2.1 реализован и проверен на изолированном SQLite.** Добавлены миграция для PostgreSQL/SQLite, service-only создание и обновление, human-superuser чтение, идемпотентность, независимые проверки и архив, проверки принадлежности LittleMice-материалов.
- **2.2 в фактическом объёме переноса не выполнен:** нет подтверждённой версии/JAR LibertyBans, типа локального хранилища и согласованной копии. Изучена официальная процедура, подготовлен runbook и план отката. Реальные базы и рабочие сервисы не подключались.
- **2.3 реализован в доступном объёме.** История двух участников разделена на прежние репорты, ограничения сайта и LibertyBans; текущая жалоба исключена. `ok + []`, `unavailable` и `unconfigured` различаются. Продуктовый PostgreSQL-адаптер LibertyBans не включён до подтверждения версии и схемы.
- Исходники `LM`, Neoplay, `clients/neoplay-test`, `svo-game` и UI не редактировались, существующие базы не изменялись. Параллельно появившиеся изменения `frontend` не редактировались; frontend запускался только на чтение/сборку по требованию проверки.

## 2.1 — хранение жалобы и материалов

### Реализовано

- Таблицы `player_report` и `player_report_check` в миграции `m20270101_000001_create_player_report_tables`.
- Сохраняются stable `reportId`, `matchId`, UUID/ники/команды обоих участников, карта, режим, причина, `submittedAt` UTC и optional `recordTick`.
- `POST /api/reports` сохраняет жалобу и две проверки `NOT_REQUESTED` без материалов, контроллера и архива.
- `PUT /api/reports/{reportId}/record-tick` отдельно фиксирует первый ставший доступным тик; identical retry безопасен, conflicting tick получает `409`, а повтор исходного creation с `null` не очищает тик.
- Идемпотентность по `reportId`: идентичный повтор и параллельная доставка не создают дубли; изменённые immutable-поля получают `409`.
- Уникальны `(report_id, player_role)` и непустой `check_id`; первый delivery result фиксируется атомарно. Идентичный retry успешен, конфликтующий/опоздавший результат получает `409` и не затирает данные.
- `ACCEPTED` и `SEND_FAILED` требуют собственный `checkId`; `BUSY` его запрещает. Для post-ID ошибок ID сохраняется. Поддержаны статусы controller/wrapper из контракта 0.5.
- При связывании проверяется существование LittleMice check и совпадение его `playerUuid` с участником. Повторное использование ID в другой паре `(report, role)` запрещено.
- `GET /api/admin/reports/{reportId}` отдельно показывает `deliveryStatus` и фактический `materialsStatus`: `NOT_REQUESTED`, `PENDING`, `READY`, `FAILED`, `UNAVAILABLE`. `ACCEPTED` не считается готовностью материалов.
- Ссылки на LittleMice/скриншоты/лог выдаются только после повторной проверки принадлежности UUID. При mismatch материалы скрываются.
- `PUT /api/reports/{reportId}/archive` независимо хранит `PENDING`, `PROCESSING`, `READY`, `FAILED`, `UNAVAILABLE`, ошибку и внутренний `storageKey`. Ключ не возвращается в JSON. Endpoint скачивания оставлен этапу 4.1.
- Service endpoints требуют service token и проверяют `systemName`; admin endpoints требуют существующего активного human `superuser`. Service token к admin API не подходит.
- OpenAPI добавлен для всех новых маршрутов и схем.

Фактический транспорт и обезличенные примеры: **`docs/reports-api.md`**.

### Проверки 2.1

В `backend/tests/report_flows.rs` покрыты:

- создание без обеих проверок и материалов;
- позднее получение `recordTick`, identical retry, conflicting tick и повтор исходного creation с `null`;
- повторная доставка и конфликт immutable-полей;
- 8 одновременных идентичных запросов — одна жалоба и ровно две проверки;
- независимые `ACCEPTED`/`BUSY` для двух участников;
- идентичный retry и конфликтующий поздний результат;
- чужой service token;
- обязательность/запрет `checkId` по статусу;
- чужой player UUID и повторное связывание check ID;
- `SEND_FAILED` с сохранением собственного ID;
- независимый архив без утечки `storageKey`;
- независимая готовность материалов и сокрытие материалов при подмене UUID.

## 2.2 — LibertyBans rehearsal

**Статус: заблокирован входными данными, перенос не выполнялся.**

Подтверждено:

- в рабочем дереве не найдены JAR/copy локального хранилища/версия LibertyBans;
- `svo-game/neoforge-1.21.1/docs/DEPLOY-1211.md` называет плагин, но не подтверждает его версию и схему;
- официальная страница `Self-Importing-and-Standalone-Instance.md` получена 2027-01-01.

В **`docs/libertybans-rehearsal.md`** зафиксированы:

- официальные шаги backup → `import.yml` со старой БД → пустая новая БД в `sql.yml` → restart → `/libertybans import self` → ожидание без входа игроков;
- предупреждение не подключать standalone к HSQLDB работающего server;
- необходимые версия/JAR/SHA-256, схема именно установленной версии, согласованная copy и изолированная пустая PostgreSQL;
- разделение plugin/migration и site read-only учётных записей;
- сверка количеств по типам/статусам, UUID, причин, дат, активных/истёкших/снятых наказаний, перезапуск и отказ site role в записи;
- план возврата к прежней конфигурации и обработки дельты новых наказаний.

Не выполнялись: восстановление copy, импорт, замер длительности, сверка реальных данных, перезапуск LibertyBans и проверки DB roles. Синтетический provider в тестах **не является репетицией переноса**. Схема по неподтверждённой версии не выдумывалась.

## 2.3 — история двух игроков

### Реализовано

`GET /api/admin/reports/{reportId}/history` возвращает для `reporter` и `reported` независимые источники:

- `reports`: до 100 прежних жалоб по UUID с ролью, матчем, датой, картой, режимом, причиной и другим участником; текущий `reportId` исключён;
- `site`: активные `user_restriction` и audit-события выдачи/снятия, состояния `active`/`revoked`/`unknown`, причины и даты;
- `libertybans`: тип, состояние, причина и известные даты наказания, `source: "libertybans"`.

Добавлен `LibertyBansHistoryProvider` и default `UnconfiguredLibertyBansProvider`. Ошибка адаптера или timeout 5 секунд даёт `unavailable`; успешный пустой ответ — `ok` с `items: []`. Ошибка LibertyBans не удаляет репорт и остальные источники.

Проверены два разных участника и их разные роли в прежних жалобах, исключение текущей жалобы, пустые списки, активное и снятое ограничение сайта, синтетическое наказание, `unavailable` и `unconfigured`, запрет ordinary user/service token.

### Ограничения 2.3

1. Реальный LibertyBans PostgreSQL-адаптер не подключён: нужны подтверждённые версия и схема, затем read-only credentials. Сейчас production default — `unconfigured`.
2. Site lookup использует UUID участника как `user_restriction.user_id` и `audit_log.target_user_id`, как требуется контрактом. В существующей модели пользователя нет явного проверенного Minecraft UUID → site user ID mapping. Перед продуктовым включением нужно подтвердить совпадение UUID или реализовать проверенный маппинг; иначе пустой `site.items` нельзя считать полной историей.

## Изменённые и добавленные пути

### Изменены

- `backend/src/app/auth.rs`
- `backend/src/app/docs.rs`
- `backend/src/app/router.rs`
- `backend/src/app/state.rs`
- `backend/src/domains/admin/mod.rs`
- `backend/src/domains/mod.rs`
- `backend/src/entities/mod.rs`
- `backend/src/services/db.rs`
- `backend/src/services/migration.rs`
- `backend/src/services/mod.rs`
- `backend/tests/common/mod.rs`

### Добавлены

- `backend/src/domains/admin/reports.rs`
- `backend/src/domains/reports/mod.rs`
- `backend/src/domains/reports/common.rs`
- `backend/src/domains/reports/handlers.rs`
- `backend/src/domains/reports/types.rs`
- `backend/src/entities/player_report.rs`
- `backend/src/entities/player_report_check.rs`
- `backend/src/services/reports.rs`
- `backend/src/services/libertybans.rs`
- `backend/tests/report_flows.rs`
- `docs/reports-api.md`
- `docs/libertybans-rehearsal.md`
- `docs/stage-2-report.md`

Cargo manifest/lock менять не потребовалось.

## Команды и результаты

| Команда | Результат |
|---|---|
| `cargo test --test report_flows` | **10 passed, 0 failed**. |
| `cargo test player_report_migration_tests --lib` | **1 passed**; SQL creation проверен для PostgreSQL и SQLite. |
| `$env:SVO_METRICS_FIXTURES_DIR = $null; cargo test --workspace` | **142 passed, 0 failed, 1 ignored**. Real-metrics regression внутри теста сообщил skip, потому что fixtures dir специально не задан. Использовались только temporary SQLite/local mock S3/synthetic data. |
| `cargo build --workspace` | **Успешно**. Остались два существующих `dead_code` warning (`AssetDefinition` variants и `mutate_stackable`). |
| `npm run lint` из `frontend` | **Не запустил ESLint:** Windows CMD неправильно разобрал `&` в `mods&plugins&launcher&server`; ошибка `Cannot find module F:\projects\svocraft\eslint\bin\eslint.js`. |
| `node node_modules/eslint/bin/eslint.js .` из `frontend` | **Успешно**, тот же установленный ESLint, без ошибок. |
| `npm run build` из `frontend` | **Остановился на typecheck по той же проблеме пути:** `Cannot find module F:\projects\svocraft\typescript\bin\tsc`. |
| `node node_modules/typescript/bin/tsc -p tsconfig.app.json --noEmit` | **Успешно**. |
| `node ..\node_modules\vite\bin\vite.js build` | **Успешно:** 472 modules, production bundle создан. Единственное warning — existing `react-hot-toast` `"use client"` ignored. |
| `git diff --check -- backend docs` | **Успешно**. |
| `rustfmt --check` для новых файлов и изменённых small modules | **Успешно**. Глобальный `cargo fmt --all -- --check` остаётся неприменим как clean gate из-за pre-existing formatting diffs в старых файлах; новый блок миграции отформатирован, старые строки не переписывались. |

Попытка создать temporary junction без `&` через CMD также завершилась разбором пути и не создала junction. Проектные package files/dependencies для обхода не менялись. Dev server не запускался.

## Временные файлы и backup’ы

- После успешных проверок в двух очистках удалены **273** temporary SQLite-файлов текущего прогона (139 + 134) из `C:\Users\baechka\AppData\Local\Temp\svogame-auth-tests`; финальная проверка показала 0 файлов текущего прогона. Более ранние файлы не удалялись.
- Временные backup’ы кода не создавались; retained backups нет.
- Не удалялись pre-existing/user backup’ы и чужие файлы.

## Что передать этапу 3.2

1. Использовать **`docs/reports-api.md` как фактический контракт**, а не предполагать другой transport.
2. Сначала один раз назначить `reportId` и вызвать `POST /api/reports` с полным snapshot и `recordTick` (или `null`). При потере ответа повторить identical body. Если тик стал известен позже, отправить его на `/record-tick`, не задерживая creation.
3. Затем независимо вызвать LittleMice для обеих ролей и отправить каждый результат на свой `/checks/{role}/delivery`. Не ждать материалы для доступности карточки.
4. Сохранять exact own `checkId`; `BUSY` отправлять без ID; post-ID ошибку — с тем же ID. Не выбирать ID по времени/последней проверке.
5. Первый delivery result неизменяем: identical retry безопасен, конфликтующий late result получит `409` и не должен запускать замену/новую проверку для той же строки.
6. Материалы читать через admin detail; `ACCEPTED` не отображать как готовый screenshot. Архив обновлять отдельно.
7. Учитывать оставшиеся зависимости: живой изолированный PostgreSQL test, реальный LibertyBans adapter после 2.2 и подтверждение game UUID ↔ site user ID для полной site history.

---

# Дополнение: этапы 2.5, 4б и followup A1 — 2027-01-01

## Добавлено после исходного отчёта

- В `GET /api/admin/reports` добавлены пакетные compact `checks` для обеих ролей. Список и карточка используют общий mapper и различают результат проверки и наличие файла, включая `passed + UNAVAILABLE` и отсутствующую проверку.
- Добавлены nullable `siteAccountId`/`avatarUrl` и единый resolver строго по `user.id = playerUuid`, без поиска по нику. Ограничения сайта читаются только по подтверждённому аккаунту: `ok`, `unavailable` или `unconfigured`. История репортов по игровому UUID сохранена.
- Реализованы потоковая загрузка ZIP, action-level Flashback validation, conditional single/multipart upload, атомарный READY и authorized streaming download. Финализация и JSON-статус используют условные UPDATE, поэтому поздний статус не перезаписывает подтверждённый `READY` даже в гонке. Старый JSON PUT больше не назначает `READY` или storage key; legacy rows остаются сохранёнными, но не выдаются как подтверждённые.
- Добавлен scoped `svca_…` upload credential с серверной привязкой к `owner_system_name` и admin issue/rotate/revoke только для human superuser. Он принимается только двумя PUT архива и не работает как обычный service token. Пути и заголовки существующего игрового клиента сохранены.
- Большие ZIP передаются multipart частями по 8 MiB с SHA-256 каждой части, ограниченным retry, conditional complete и abort проигравшего. Весь файл не загружается в память целиком.

Актуальный контракт и настройки для чата B находятся в `docs/reports-api.md`, подробный отчёт — в `docs/stage-4b-backend-report.md`.

## Актуальные проверки дополнения

- `cargo test --test report_flows`: **22 passed**.
- `cargo test --workspace`: **155 passed, 0 failed, 2 ignored**.
- `cargo build --workspace`: успешно.
- `npm test` из `frontend`: **46 passed**.
- Прямые TypeScript, ESLint и Vite build: успешно, **474 modules**.

Проверки выполнены на изолированном SQLite, локальном HTTP и mock S3 с synthetic data. Живые PostgreSQL, реальный S3, Redis, Minecraft и Flashback playback не запускались. Для multipart после аварийного завершения процесса требуется S3 lifecycle cleanup.

## Уточнение по LibertyBans и аккаунтам

Предыдущий раздел об `unconfigured` описывает состояние без настроенного провайдера/DSN и тестовый `AppState::new`; он не отрицает параллельно добавленный production PostgreSQL provider. Его конфигурация описана в `docs/libertybans-production.md`. В этой задаче реальный DSN не использовался и перенос не выполнялся.

Resolver аккаунта теперь реализован по первичному ключу. Перед production включением всё равно нужно подтвердить, что игровой UUID действительно совпадает с `user.id`; при отсутствии связи API возвращает null/`unavailable`, а не чужую историю.
