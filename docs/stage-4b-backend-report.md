# Этап 4б — backend: повторная загрузка и скачивание Flashback ZIP

Дата: 2027-01-01.

> **Раздел A завершён.** Повторная загрузка больше не зависит от строкового service error code и не подтверждает объект вслепую. Стандартный checksum и diagnostic-режим проверены отдельно на свежих бинарниках: **10/10**, **22/22** и **73/73 тестов PASS**. Живые PostgreSQL, S3/RustFS, браузер и production-деплой не использовались.

## 1. Первопричины и исправления

1. **Штатный checksum был замаскирован тестовой конфигурацией.** В общей версии test client появился принудительный `WhenRequired`, из-за чего первый успешный прогон не был стандартным. Принудительность убрана: обычные тесты снова используют настройки SDK по умолчанию. `WHEN_REQUIRED` применялся только в отдельном diagnostic-процессе.
2. **Streaming body вызывал `aws-chunked` с trailer и зависал в mock.** Диагностика показала `checksum=true` и wire size 72 928 вместо 72 875. Для небольших файлов используется in-memory `ByteStream`: SDK сохраняет default checksum header, но не добавляет `aws-chunked` framing. Входной HTTP body по-прежнему потоково пишется во temporary file с проверками размера, времени, SHA-256 и структуры ZIP. Актуальный multipart path для больших файлов сохранён и проверен отдельно.
3. **Пустой HTTP 412 не содержит service code.** Conditional PUT теперь классифицируется по raw HTTP status, а service code используется только как дополнительный сигнал. Для GET missing object аналогично учитывается raw 404. Диагностика пишет только stage, HTTP status и `service_code_present`, без URI, ключей и тел.
4. **412 сам по себе не доказывает целостность.** После PUT/412 backend обязательно читает объект потоком, ограничивает чтение ожидаемым размером + 1 и сверяет фактические length и SHA-256 до финализации БД.
5. **Подтверждённый повтор использует существующую привязку.** При совпадающих owner/match/tick/recordingId/hash/key и remote size/SHA-256 backend возвращает текущий READY result без повторного PUT. При missing object тот же проверенный conditional PUT восстанавливает объект. При mismatch возвращается 409; победивший объект не перезаписывается и не удаляется. Cleanup выполняется только для собственного проигравшего unconfirmed object.
6. **Первый GET не зависит от повтора.** Тест отдельно выполняет admin GET сразу после первого успешного PUT и проверяет длину 72 875 и SHA-256 `67694ecd48a81bed11aa46f28149ca74388b20eb051da70e3ee72af674a6a2ec`, затем повторяет PUT и GET.
7. **Synthetic ZIP приведён к актуальному формату.** Fixture содержит magic, action table, empty snapshot, payload и ровно `total_ticks` пустых `NextTick`. Усиленный валидатор не ослаблен.
8. **Транспортный retry тестового client ограничен.** Для ZIP PUT используются существующие до 10 попыток с 25 ms только при network error. HTTP 4xx/5xx не повторяются. Production retry policy не менялась.

Во время работы параллельно обновлялись scoped uploader, multipart и структурная валидация ZIP. Эти изменения сохранены; финальные команды запускались через Cargo на общей актуальной версии, а не на сохранённом старом exe.

## 2. Команды и результаты

| Команда | Результат | Evidence |
|---|---|---|
| `cargo test --test report_flows report_archive_flows:: -- --test-threads=1` | **10/10 PASS**, 14.72 s | `docs/stage-4b-artifacts/archive-standard.log` |
| `AWS_REQUEST_CHECKSUM_CALCULATION=WHEN_REQUIRED AWS_MAX_ATTEMPTS=1 AWS_EC2_METADATA_DISABLED=true cargo test --test report_flows report_archive_flows:: -- --test-threads=1` | **10/10 PASS**, 13.35 s | `docs/stage-4b-artifacts/archive-diagnostic.log` |
| `cargo test --test report_flows` | **22/22 PASS**, 25.41 s | `docs/stage-4b-artifacts/report-flows-standard.log` |
| `cargo test --workspace` | **73/73 PASS**, 45.91 s; doc-tests 0 | `docs/stage-4b-artifacts/workspace-standard.log` |
| `cargo build --workspace` | **SUCCESS**, финальный повтор 0.62 s | результат команды в этом отчёте |
| `rustfmt --edition 2024 --check` для изменённых Rust-файлов | **PASS** | изменённые файлы отформатированы |

Diagnostic variables задавались только процессу теста. Глобальное окружение и рабочие параметры не изменялись. Diagnostic запуск не заменяет стандартный прогон.

`cargo fmt --all -- --check` также показал пре-existing formatting diffs в unrelated файлах. Их массово не форматировали; отдельный `rustfmt --check` для изменённых файлов проходит.

## 3. Протокол и повторная загрузка

### Raw SDK и checksum

- В стандартном режиме mock подтвердил CRC32 тела (`checksumValidated=true`).
- Повторный conditional PUT вернул пустой **412**, raw SDK status = 412, `service_code_present=false`.
- GET отсутствующего объекта вернул пустой **404**, raw SDK status = 404; в этом прогоне code присутствовал, но решение не зависит от него.
- В diagnostic режиме `checksum=false` ожидаем, raw 412/404 повторно проверены. Ошибки 503 в failure-path завершаются без долгого ожидания; `AWS_MAX_ATTEMPTS=1` действует только на этот процесс.

### Функциональная матрица

- Первый PUT → немедленный GET: точные bytes, length и SHA-256 совпали.
- Идентичный подтверждённый повтор: успех без дополнительного PUT (`putAttempts` остаётся 1).
- Восемь одновременных одинаковых PUT: все успешны, один объект; пустые 412 обрабатываются после независимой проверки remote object.
- Разное содержимое или recordingId: 409, победивший файл сохранён.
- Объект с тем же размером, но другим SHA-256: 409, corrupted object не удалён и не заменён.
- Пропавший объект: идентичный повтор восстанавливает его; скачанные length/SHA-256 совпали с оригиналом.
- S3/DB failures: ограниченный retry завершает привязку, READY не откатывается поздним статусом.
- Актуальные large multipart race/repeat и scoped uploader rotation/revocation/owner checks также прошли в финальных 10 тестах.

## 4. Изменённые файлы

- `backend/src/services/report_archives.rs` — raw status classification, remote size/SHA-256 verification, confirmed repeat/missing restore, safe stage diagnostics и checksum-compatible small-body upload. Актуальные multipart и ZIP validation сохранены.
- `backend/src/domains/admin/report_archives.rs` — missing object определяется и по raw HTTP 404.
- `backend/tests/common/mod.rs` — default SDK mode, безопасные mock logs, CRC32 validation, PUT stats и ограниченный transport retry.
- `backend/tests/report_flows.rs` — валидный Flashback fixture и network-only retry для ZIP PUT.
- `backend/tests/report_flows/report_archive_flows.rs` — raw 412/404, first GET, repeat integrity/missing restore и putAttempt assertions.
- `docs/reports-api.md` — явное правило raw 412/404 и обязательной проверки remote object.
- `docs/stage-4b-backend-report.md` — этот отчёт.
- `docs/stage-4b-artifacts/` — финальные логи и `summary.json`.

Модули остаются в `backend/tests/report_flows/`; в корень интеграционных тестов их не возвращали. Frontend и внедрённый источник LibertyBans этим заданием не изменялись.

## 5. Artifacts и SHA-256

| Файл | SHA-256 |
|---|---|
| `docs/stage-4b-artifacts/archive-standard.log` | `7b310071bf2ea9e511757827d6e383285fa6b991e57c73416951c2442390ccc1` |
| `docs/stage-4b-artifacts/archive-diagnostic.log` | `21a22dda32ef9e64915482b6b1f5f05b2f6bad12d1f48d28acda2c00b8db7ba1` |
| `docs/stage-4b-artifacts/report-flows-standard.log` | `47283b4621f74f2e77b8a7866f7f6edf6220e5e1a3120f96549aef501de67a61` |
| `docs/stage-4b-artifacts/workspace-standard.log` | `95756d693ba67763b8db254edd0003438913a11a73c9c04d8d0b5b43d9c8b8ce` |

## 6. Ограничения и очистка

- Проверены изолированные SQLite и mock S3, не живые PostgreSQL/S3/RustFS. Mock покрывает использованные PUT/GET/DELETE, conditional requests, CRC32 и актуальные multipart-сценарии, но не является полной реализацией S3.
- Сквозной сценарий с реальным game server, сайтом, браузером и production credentials не выполнялся. Structured ZIP validation не заменяет открытие в совместимом Flashback-клиенте.
- Checksum не отключался в рабочем окружении; `WHEN_REQUIRED` использовался только для отдельного diagnostic process.
- Собственные зависшие test processes `36840`, `15332` и `25536` вместе с дочерними процессами остановлены. Другие процессы не трогались. Финальная проверка не оставила cargo/report_flows процессов.
- Веб-сервер разработки не запускался, сайт не публиковался, deployment и изменения LibertyBans не выполнялись.

---

# Итоговое дополнение: этап 2.5, раздел A и followup A1

> Вышестоящий diagnostic-отчёт параллельного исполнителя сохранён без отката. Его результат **73/73** относится к тогдашнему набору тестов. Ниже зафиксирован финальный прогон объединённого дерева: **155 passed, 0 failed, 2 ignored**. Временные diagnostic-сообщения из функциональных тестов удалены; проверки raw HTTP status и checksum сохранены как assertions.

## 7. Область и границы финальной реализации

Реализованы backend-раздел A этапа 4б, раздел «Чат этапа 2» из `stage-2-5-integration.md` и followup A1, включая пункт 4 об ограничении памяти. Контракт: `2027-01-01/4b+2.5-followup-a1` в `docs/reports-api.md`.

Проверены изолированные SQLite, локальные HTTP-приложения и mock S3 с synthetic IDs. **Живые PostgreSQL, реальный S3/RustFS, Redis, Minecraft, браузер и сквозной Flashback playback не запускались.** Отчёт не является разрешением на deployment и не доказывает production end-to-end. Коммит и deployment не выполнялись.

Параллельные изменения frontend, LibertyBans production provider и game/Neoplay сохранены. Исходники `frontend`, `LM`, `Neoplay` и `svo-game` в этой backend-задаче не редактировались; рабочие БД, секреты и бакеты не изменялись.

## 8. ZIP и атомарность

- Старый `PUT /api/reports/{reportId}/archive` принимает только `PROCESSING`, `FAILED`, `UNAVAILABLE` с `storageKey: null`. Клиентские `READY`, `PENDING` и storage key отклоняются.
- Legacy `READY` без `archive_confirmed_at` сохранён в БД, но получает `ready: false` и не скачивается. Произвольный legacy key требует ручной проверки.
- `PUT /api/reports/{reportId}/archive/content` сохраняет прежние маршрут, Bearer и заголовки `ReportArchiveClient.kt`. Body стримится в изолированный `NamedTempFile` с лимитом 256 MiB и deadline 120 секунд; фактические length и SHA-256 обязаны совпасть с заголовками.
- Проверяются owner, `matchId`, сохранённый `recordTick`, `recordingId`, CRC и размеры ZIP, traversal, limits entries/metadata, `metadata.json`, declared chunks и `total_ticks = sum(duration)`. Дополнительно проверены official magic/VarInt/action headers, known/optional actions, snapshot boundaries, `NextTick`, referenced cache indices/groups и запрет external `distantHorizonPaths`.
- Gameplay payload остаётся opaque. Структурная проверка не заменяет открытие и перемотку в совместимом Flashback-клиенте.
- Файлы до 8 MiB отправляются одним conditional PUT. Большие — multipart частями по 8 MiB; одновременно ограничены текущий буфер и его retry copy, а не весь ZIP. Каждая часть имеет SHA-256 и до трёх попыток при временных ошибках.
- `CompleteMultipartUpload` использует `If-None-Match: *`; проигравший multipart abort’ится. После записи объект повторно читается потоком и сверяется по размеру и SHA-256. Подтверждённый repeat различает `Present`/`Missing`/`Mismatch`: missing можно восстановить, mismatch даёт `409`.
- Новые поля `recording_id`, `archive_sha256`, `archive_size_bytes`, `archive_confirmed_at` заполняются условным UPDATE только после записи и verify. Идентичный retry безопасен; другой hash/recordingId/matchId/tick получает `409`.
- Финализация и старый JSON-статус используют условные UPDATE. Поэтому поздний `FAILED`/`PROCESSING` не может перезаписать подтверждённый `READY` даже при гонке чтение/запись.
- `GET /api/admin/reports/{reportId}/archive` требует активного human `superuser` на каждый запрос. Успех стримится с `application/zip`, безопасным attachment, `private, no-store` и точным `Content-Length`; missing object даёт `404`. S3 keys и local paths не раскрываются.

Аварийное завершение процесса до abort может оставить multipart parts. Для production требуется S3 lifecycle rule для незавершённых multipart uploads; best-effort abort его не заменяет.

## 9. Followup A1 — scoped game uploader

Добавлены таблица `report_archive_uploader` и отдельный `svca_…` credential:

- `owner_system_name` назначается сервером и должен существовать как service `systemName` на момент выдачи;
- хеш секрета использует отдельный domain separator; хранятся activity, expiry, `lastUsedAt`, `createdByUserId` и `rotatedFromId`;
- глобальная уникальность service `systemName` не изменена;
- `require_archive_owner` применяется только в двух PUT архива. Обычный owner service token продолжает работать.

Scoped credential отклоняется creation, record-tick, delivery, LittleMice, LibertyBans и всеми admin routes. Авторизованный proxy сохраняет возможность выставлять `FAILED` и `UNAVAILABLE` своему репорту.

Только human `superuser` может вызывать:

- `GET /api/admin/report-archive-uploaders`;
- `POST /api/admin/report-archive-uploaders`;
- `POST /api/admin/report-archive-uploaders/{uploaderId}/rotate`;
- `POST /api/admin/report-archive-uploaders/{uploaderId}/revoke`.

Plaintext возвращается один раз при issue/rotate. Ротация отключает старый секрет и сохраняет owner; revoke идемпотентен. Фиктивные примеры issue/rotate/revoke без настоящих секретов находятся в `docs/reports-api.md`, раздел 0.1.1.

### Настройки для чата B

1. Прокси оставляет существующий обычный owner token для `POST /api/reports`, record-tick, delivery и статусов.
2. В game `reportArchive.backendBaseUrl` указывает тот же бэкенд.
3. В `reportArchive.backendToken` записывается новый `svca_…` credential, чей `ownerSystemName` совпадает с владельцем репортов прокси.
4. Bearer, routes и ZIP-заголовки существующего `OkHttpReportArchiveClient` не меняются. Секрет не передаётся через Redis и не копируется из Velocity.
5. При ротации admin вызывает rotate и обновляет только game `backendToken`; старый credential сразу получает `403`.
6. Для private bucket нужны закрытый доступ и lifecycle cleanup незавершённых multipart uploads.

Внешние изменения относительно `4b+2.5` — scoped auth, новые admin routes и multipart. Пути и headers игрового HTTP-клиента не изменились.

## 10. Этап 2.5 — compact list и account mapping

`GET /api/admin/reports` возвращает compact `checks` для `reporter` и `reported`: `role`, `playerUuid`, `deliveryStatus`, `materialsStatus`, `littlemiceStatus`. CheckId, файлы, storage paths, токены и полные ошибки в список не входят.

Report checks, linked LittleMice checks и аккаунты загружаются пакетно для всей страницы. Список и карточка используют общий mapper `report_checks`, включая `passed + UNAVAILABLE`, missing check и ownership mismatch; N+1 по строкам нет.

`siteAccountId` и `avatarUrl` nullable. Resolver использует только `user.id = playerUuid`, без поиска по нику. Тот же resolved ID используется для профиля, `user_restriction.user_id` и `audit_log.target_user_id`.

- `site: ok` — аккаунт разрешён и история прочитана, включая пустой список;
- `unavailable` — аккаунт не найден или resolver/источник недоступен;
- `unconfigured` — mapping явно не настроен.

Без подтверждённой связи профиль остаётся null, чужая история и ложное «ограничений нет» не возвращаются. История репортов по игровому UUID сохранена. LibertyBans остаётся независимым источником; параллельный production provider не откатывался.

## 11. Финальные команды и результаты

Отдельный `CARGO_TARGET_DIR=C:\Users\baechka\AppData\Local\Temp\opencode\svogame-auth-stage4b-target` использовался, чтобы не блокировать чужие test binaries. `LIBERTYBANS_DATABASE_URL`, `SVO_METRICS_FIXTURES_DIR` и diagnostic AWS-переменные снимались только для процессов проверок.

| Команда | Результат |
|---|---|
| `cargo test --test report_flows --quiet` | **22 passed, 0 failed**, финальный отдельный прогон 29.21 s. |
| `cargo test --workspace --quiet` | **155 passed, 0 failed, 2 ignored**, exit code 0. Ignored: opt-in LibertyBans live и integrated metrics capture. |
| `cargo build --workspace` | **Успешно**, финальный повтор 0.53 s. В library остаются два pre-existing `dead_code` warnings; test targets также показывают unused-code warnings общей test utilities. |
| `npm test` из `frontend` | **46 passed, 0 failed**. |
| `node node_modules/typescript/bin/tsc -p tsconfig.app.json --noEmit` | **Успешно**. |
| `node node_modules/eslint/bin/eslint.js .` | **Успешно**. |
| `node ../node_modules/vite/bin/vite.js build` | **Успешно, 474 modules**. Сохранено existing `react-hot-toast` `use client` warning. |
| `git diff --check` | **Успешно**; вывода только о предстоящей смене LF/CRLF от Git. |

Dev server не запускался. Frontend проверялся без редактирования его исходников; живая браузерная проверка не выполнялась.

Покрыты old PUT restrictions и legacy READY; owner/scoped/guest/user/service access matrix; foreign owner и malformed/expired/revoked credential; match/tick/recording mismatch; empty/damaged/oversized/invalid action/cache ZIP; repeat и identical/different-content races; multipart complete/abort и per-part checksum; S3/DB failures и retry; missing/mismatch/recovery; download headers и uploaded === downloaded SHA-256; compact list/detail; confirmed/missing/unconfigured/failing account resolver и запрет nickname mapping; scoped rotation/revoke; сохранность LittleMice/LibertyBans authorization.

Положительный ZIP использует копию `Neoplay/stage-1-artifacts/long-10200.zip`. Large multipart ZIP синтезирован в valid action format с payload больше 8 MiB. Это локальные integration tests, не live S3 и не Flashback playback.

## 12. Основные пути финального дополнения

- Archive: `backend/src/services/report_archives.rs`, `backend/src/services/reports.rs`, `backend/src/domains/reports/handlers.rs`, `backend/src/domains/admin/report_archives.rs`.
- Scoped credentials: `backend/src/services/report_archive_uploaders.rs`, `backend/src/domains/admin/report_archive_uploaders.rs`, `backend/src/entities/report_archive_uploader.rs`, `backend/src/app/auth.rs`.
- List/account mapping: `backend/src/domains/admin/reports.rs`, `backend/src/domains/admin/report_checks.rs`, `backend/src/domains/reports/types.rs`, `backend/src/services/site_accounts.rs`, `backend/src/app/state.rs`.
- Schema/registration: `backend/src/entities/player_report.rs`, `backend/src/entities/mod.rs`, `backend/src/services/migration.rs`, `backend/src/services/db.rs`, `backend/src/services/mod.rs`, `backend/src/app/{bootstrap,docs,router,state}.rs`, `backend/Cargo.toml`, `Cargo.lock`.
- Tests: `backend/tests/common/mod.rs`, `backend/tests/report_flows.rs`, `backend/tests/report_flows/report_archive_flows.rs`, `backend/tests/report_flows/report_directory_flows.rs`. Модули остаются в `backend/tests/report_flows/`, не возвращаются в корень.
- Documents: `docs/reports-api.md`, `docs/stage-2-report.md`, `docs/stage-4b-backend-report.md`.

## 13. Ограничения перед интеграцией

1. Провести изолированный живой PostgreSQL migration test и проверить реальный S3-совместимый service: multipart, conditional complete, checksum, retry и lifecycle cleanup.
2. Повторить путь B: owner POST → game scoped PUT → human superuser GET → SHA-256 → открытие и метка в Flashback. Mock-результаты нельзя выдавать за этот сценарий.
3. Соответствие игрового `playerUuid` и `user.id` уже подтверждено на рабочем входе и сверкой LibertyBans (40/40 различных UUID в 77 проверках LittleMice, 46/46 UUID в `names` и все 3 punished UUID); повторный перенос не требуется. Для этапа 6 правило отдельно проверяется только на изолированных тестовых аккаунтах. При отсутствии связи resolver по-прежнему возвращает `unavailable`, а не чужой профиль.
4. Для production multipart обязателен lifecycle rule для aborted/orphaned uploads.
5. LibertyBans production provider, появившийся параллельно, сохранён, но в этой задаче не изменялся и не проверялся с реальным DSN.
