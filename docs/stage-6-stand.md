# Этап 6 — параметры изолированного стенда

Дата: 2027-01-01.  
Для чатов A/B/C. Здесь только несекретные адреса, версии, UUID и команды. Токены, DSN с паролями и Authorization headers здесь запрещены.

## 1. Текущий статус

- **A0/A1/A2: PASS** на изолированных ресурсах; см. `docs/stage-6-backend-report.md` и `docs/stage-6-artifacts/summary.json`.
- **Persistent backend API: RUNNING** на `http://127.0.0.1:63379`, health и admin list проверены HTTP 200.
- **Live game OkHttp driver: PASS** — PROCESSING + два идентичных ZIP PUT, downloaded SHA-256 совпала, object count 1; evidence `docs/stage-6-artifacts/live-game-driver.log` и `live-driver-verification.json`.
- **Browser data repair: PASS** — 9 existing PNG и ZIP `#00000008` восстановлены; positive proof `#00000100`, separate negative `#00000099`; все 11 PNG authorized GET/MIME/decode и ordinary 403 проверены. ID и источники: `docs/stage-6-browser-data-report.md`.
- **Backend recovery: PASS** — реальный `spawn_littlemice_expiry_worker` на отдельной одноразовой БД `stage6_recovery_c0c88273e8254b11afd63f4157e63843`; reported стал `failed_timeout/push_timeout`, reporter и ZIP сохранены. Identical retry — 200 READY, PROCESSING retry — 409, binding/objectCount неизменны. Общий `b62ba988…` остался PENDING. Отчёт: `docs/stage-6-recovery-report.md`.
- **Общий реальный A+B матч: PASS для основного flow.** Два клиента участвовали в реальном матче через Velocity/NeoForge/Neoplay; клиент reporter один раз отправил `/report`, backend создал жалобу, реальный LM Controller завершил две независимые проверки, game экспортировал ZIP после остановки, admin download совпал с local/stored SHA-256, скачанный ZIP открыт в новом isolated Flashback client. Report ID: `c1e014ef-10d2-4257-8eaa-8aad1ff0c2d6`.
- **Общий статус B и этапа 6: PARTIAL, NOT READY для production.** Главные LM screenshots различны и валидны, но оба AWT `screenshot2` чёрные и идентичные; полная modded registry/content fidelity, edge matrix, restart recovery и совместная browser-приёмка C не подтверждены.
- Реальные isolated session provider, Redis, Velocity, LuckPerms, LM Controller, NeoForge game/lobby и Neoplay Both подняты чатом B. Endpoints опубликованы ниже. Общий стенд и backend/PostgreSQL/RustFS **оставлены запущенными до завершения интеграции A/C**; cleanup ещё не выполнялся.
- Оставшиеся проверки B завершены со статусом **PARTIAL**: clean edge series, short clipping, LM BUSY/missing recording и real incomplete-export interrupt сохранены в `svo-game/neoforge-1.21.1/build/stage-6/common-proof/edge-summary.json`. Два активных матча, exact real 180.000, terminal LM timeout, automatic recovery/exactly-once и причина `screenshot2` остаются ограничениями.

### Short match для frontend — опубликован ДО finish

- **Report ID: `9cac8d11-fb91-46b7-ac2a-9f46b9828797`**; match ID: `d7f01edf-243a-4cd5-bf6a-57fd3dc7a8ea`.
- Опубликовано at `2027-01-01T15:04:52.069545Z`, когда `recordTick=1134`, archive был **PENDING / ready=false**, а `svo match finish` ещё **не выполнялся**. Frontend может следить за переходом archive в **READY** по этому ID.
- Reason `stage6 edge admin` у этой accepted жалобы **не доказывает admin rejection**: команда `lp` не существовала, группа не менялась. Правильный Velocity alias — `lpv`; отдельный admin case будет отмечен только по фактическому результату.
- Proof: `svo-game/neoforge-1.21.1/build/stage-6/common-proof/short-match-frontier.json` и `short-report-pre-finish.json`. После finish archive стал **READY** at `2027-01-01T15:05:23.061182Z`; transition PENDING → READY подтверждён (`short-report-ready.json`).
- **Второй short report до finish: `1d70e732-0d55-4479-a7d9-e3c2ebb19786`**, match `712b1a6f-5b4d-435d-8ab5-2726d62b198f`, `recordTick=324`. Опубликован at `2027-01-01T15:11:36.923891Z` с archive **PENDING**, до `svo match finish blue`. Его reason `stage6 edge admin two` тоже accepted, не admin rejection: LP сообщил, что группа `admin` ещё не существует. Proof: `short2-match-frontier.json`, `short2-report-pre-finish.json`.
- Второй transition зафиксирован как **PENDING → PROCESSING** at `2027-01-01T15:11:54.928899Z` → **READY** at `2027-01-01T15:12:00.242176Z` (`short2-report-ready.json`). Sidecar/download: `start=0`, `end=sourceTotal=1360`, `marker=324`, duration `1360`; обе границы обрезаны. SHA-256 `15d5cc0611bf576ca67ae3155d0e60eef691c1a697fa55befa9ba9380b776a5a`, local/download byte-equal, CRC PASS (`short2/zip-window-verification.json`, `short2/download-verification.json`).

## 2. Текущие несекретные endpoints

| Ресурс | Адрес / идентификатор | Проверка |
|---|---|---|
| Backend API | `http://127.0.0.1:63379` | `/api/health` → 200; admin list → 200; navigation есть в OpenAPI. |
| Isolated session provider | `http://127.0.0.1:53254` | `/health` → 200; join/hasJoined self-test PASS; только test identities. |
| Redis | `127.0.0.1:53255` | Loopback only, protected mode; реальный матч B использовал этот instance. |
| Velocity | `127.0.0.1:53256` | Real proxy, online-mode=true, modern forwarding; общий матч PASS. |
| NeoForge game | `127.0.0.1:53257` | Pinned Game/Runtime/Neoplay, real CTF match and archive export. |
| NeoForge lobby | `127.0.0.1:53258` | Isolated lobby; archive token отсутствует. |
| LM Controller / LuckPerms | Plugins на Velocity выше | LM `0.5-api`, LuckPerms `5.5.0`; два реальных checkId завершены. |
| PostgreSQL | `127.0.0.1:52323` | `postgres:18.6-bookworm`, healthy. |
| Site DB | `stage6_site` на PostgreSQL выше | Текущие migrations применены дважды в каждом live harness. |
| History DB | `stage6_history` на PostgreSQL выше | Synthetic `reporting.player_history`, read-only `lb_history`. |
| RustFS S3 | `http://127.0.0.1:52322` | `rustfs/rustfs:1.0.4`, image digest `sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2`. |
| Private bucket | `stage6-private-full` | Anonymous `ListObjectsV2` → 403; public access block включён. |
| Docker project | `svogame-auth-stage6-a` | Только ресурсы, созданные чатом A. |
| Persistent API process | PID `32416` на момент публикации | Останавливать только после завершения B/C. |

Docker Desktop используется только через контекст `desktop-linux`, client/server **29.1.3**. Переключения на другой/рабочий Docker не было.

## 3. Protected local files (значения не копировать в отчёты)

Каталог `C:\Users\baechka\AppData\Local\Temp\opencode\svogame-auth-stage6-secrets` доступен только текущему пользователю:

- `stage6.env` — infrastructure credentials для Compose и live tests;
- `shared-credentials.json` — admin/ordinary/game JWT, owner service token, scoped `svca_…`, uploader ID и LM checkId;
- `stage6-address.txt` — только несекретный backend URL.

Runtime B находится в `C:\Users\baechka\AppData\Local\Temp\opencode\stage6-b-common`. Его каталог `protected/` содержит disposable session clients, stop token и фактические launch argv. Secret-bearing application configs остаются на требуемых приложениями путях:

- `game/svo_game_config.json` — только `gameScopedToken`;
- `game/config/proxy-compatible-forge.toml` и `lobby/config/proxy-compatible-forge.toml` — forwarding secret;
- `velocity/svo-velocity-config.json` и `velocity/plugins/littlemicecontroller/config.json` — только owner credential для Velocity/LM;
- `velocity/forwarding.secret` — proxy forwarding secret.

Для всех 25 protected paths проверен explicit current-user-only DACL, inheritance disabled; содержимое configs и running processes при установке ACL не менялись. Role separation и admin JWT absence в runtime configs проверены автоматически. Несекретный inventory: `svo-game/neoforge-1.21.1/build/stage-6/common-proof/secret-protection.json`. Финальный scan proof/log/docs не должен содержать значения секретов, signed URLs или storage keys.

Эти файлы сохранены, потому что интеграция A/C ещё не завершена. После неё их нужно удалить вместе с изолированными ресурсами. В Git они не входят.

## 4. Тестовые identities и независимые LM checks

| Назначение | Несекретное значение |
|---|---|
| Owner `systemName` | `stage6-shared-owner` |
| Human superuser | `30000000-0000-4000-8000-000000000010` |
| Ordinary user | `30000000-0000-4000-8000-000000000011` |
| Game reporter | `30000000-0000-4000-8000-000000000001` |
| Game reported | `30000000-0000-4000-8000-000000000002` |
| Additional edge target `Stage6EdgeThree` | `30000000-0000-4000-8000-000000000003` |
| Reporter LM checkId (фактический common run) | `2f4cba4c-b8ff-4317-ba6f-48e5e1b9aec8` |
| Reported LM checkId (фактический common run) | `b6db7914-02ea-43bf-917a-0b620f717388` |

Velocity/proxy и LM получают `ownerServiceToken` из protected JSON только по своему назначению. Game получает только `gameScopedToken` (`svca_…`) с тем же owner. Admin JWT используется только для protected download. Не копировать owner token на game и не передавать секреты через Redis. LM checkId использовать только для своего участника; `ACCEPTED` не означает готовность материалов. Ранее preprovisioned LM ID в общем матче не использовались.

### Фактические identifiers общего матча B

- Match ID: `be04ed1a-aa25-44f0-b10a-c83c9fd1c20f`; recording ID: `2357494f-32e5-4c66-a8ab-2a5d882850db`.
- Reporter `Stage6Reporter` / attack / UUID `30000000-0000-4000-8000-000000000001`; reported `Stage6Reported` / defense / UUID `30000000-0000-4000-8000-000000000002`.
- `/report Stage6Reported stage6 common match multi word reason` отправлен реальным reporter client один раз через client command connection по инициативе KubeJS driver; Redis/API-подмены не было. Это automated client action, не человеческий ввод.
- `recordTick=4965`; pre-finish probe `6419` (`+1454` ticks); source total `7044`; export window `2565..6165`, marker `2400`, duration `3600` ticks. ZIP до report и до finish отсутствовал.
- Обе проверки: `ACCEPTED`, `materialsStatus=READY`, `littlemiceStatus=passed`; archive стал `READY` at `2027-01-01T14:11:32.537985Z`.
- ZIP: 6 664 780 bytes, SHA-256 `2e136566e653fb72bab1d2a386dd7d134255b4b540bf9faa3915575fc19e7a6c`. Local export, directly read RustFS object и admin download byte-equal; CRC/metadata PASS.
- Именно `downloads/common-downloaded.zip` открыт в новом full-mod isolated Flashback client: first `0`, marker `2400`, back `0`, end `3599`, natural report crossing включает source `4965`, natural end sentinel local/source `3600/6165`, last content source `6164`.
- Proof: `svo-game/neoforge-1.21.1/build/stage-6/common-proof/common-summary.json`, `report-initial.json`, `report-ready.json`, `pre-finish-verification.json`, `stored-object-verification.json`, `zip-window-verification.json`, `playback-scenario-r2.json`, `playback-natural-end.json` и sanitized `logs/`.
- Два первых матча (`18926583-a2e5-4643-bf87-90660983c2e0`, `6469987e-dee9-4805-b87b-950be85d621f`) завершились technical victory из-за отсутствующего flag stand и в PASS не засчитаны. Установка stand в успешном матче была driver-assisted: console teleport `tp Stage6Reported 250.5 4.0 -20.5`, затем client `placeFlagStand`; game подтвердил координаты `250,4,-20`.

## 5. Контракт и артефакты

- API: `docs/reports-api.md`, версия `2027-01-01/6-a0`, раздел 0.5 — **реализован и проверен**.
- B6 fixture: `svo-game/neoforge-1.21.1/build/stage-4b-final/both-proof/f350662d-1771-464e-81ef-83c9ad7e0d80.zip`.
- B6: 155 686 bytes, SHA-256 `68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38`, 70 ticks, marker 1.
- B6 identifiers: match `89091488-8eb7-426c-b844-5073d12aefed`, recording `fae51006-bf1e-4f06-9b17-51fd6e460d0a`, tick 1.
- Все обязательные Velocity/Game/Runtime/Neoplay/LM artifacts сверены с SHA-256 из handoff; таблица — в `docs/stage-6-backend-report.md`.

Версионные предостережения:

- Использовать pinned Neoplay `svo.5-all.jar`; текущий `gradle.properties` со `svo.6` не разрешает подмену.
- Использовать pinned LM `-api.jar`; `-all.jar` из старого README не считается взаимозаменяемым.
- Историческая формулировка game report про ordinary dedicated token устарела: для этапа 6 game использует scoped `svca_…`.
- Playback старого Neoplay fragment не засчитывать как B6 playback.

## 6. Фактические `reportArchive` настройки общего run B

Использован новый isolated runtime каталог, не существующий профиль. Ниже несекретная структура фактической конфигурации (секрет не выводится):

```json
"reportArchive": {
  "enabled": true,
  "backendBaseUrl": "http://127.0.0.1:63379",
  "backendToken": "<redacted: gameScopedToken из protected JSON>",
  "workDir": "C:\\Users\\baechka\\AppData\\Local\\Temp\\opencode\\stage6-b-common\\reports\\exports",
  "queueCapacity": 4,
  "exportTimeoutSeconds": 300,
  "uploadTimeoutSeconds": 60,
  "uploadAttempts": 3,
  "captureRetentionSeconds": 600,
  "resultRetentionSeconds": 3600,
  "maxCaptures": 256
}
```

Это фактические значения завершённого общего run; доказательства — в `common-proof/`. CTF preset успешного матча: `flagStandSupply=ALWAYS`, `preparationSeconds=300`. Перед любым повторением нужен новый nonexistent runtime root и повторная проверка gameDir, JVM args, KubeJS, логов и всех путей записи по incident 4a; текущий gameDir повторно не использовать.

## 7. Воспроизводимый запуск

Compose и init-скрипт:

- `backend/tests/stage6_live/docker-compose.yml`
- `backend/tests/stage6_live/initdb/10-stage6-history.sh`

Базовый запуск инфраструктуры (подставить фактический protected env path):

```powershell
docker --context desktop-linux compose --env-file <PROTECTED_ENV> -f backend/tests/stage6_live/docker-compose.yml -p svogame-auth-stage6-a up -d
docker --context desktop-linux compose -p svogame-auth-stage6-a port postgres 5432
docker --context desktop-linux compose -p svogame-auth-stage6-a port rustfs 9000
```

Ports эпемерные; после каждого `up`/recreate сверять фактические значения. Bucket должен быть создан заранее и оставаться приватным. Live harness специально отклоняет non-loopback DSN/endpoints и не делает auto-create bucket.

Переменные для test processes: `SVO_STAGE6_DATABASE_URL`, `SVO_STAGE6_HISTORY_DATABASE_URL`, `SVO_STAGE6_HISTORY_ADMIN_URL`, `SVO_STAGE6_S3_ENDPOINT`, `SVO_STAGE6_S3_BUCKET`, `SVO_STAGE6_S3_ACCESS_KEY`, `SVO_STAGE6_S3_SECRET_KEY`, `SVO_STAGE6_JWT_SECRET`, `SVO_STAGE6_B6_ZIP`, `SVO_STAGE6_SCREENSHOT_DIR`, `SVO_STAGE6_RECOVERY_ADMIN_URL`, `SVO_STAGE6_RECOVERY_OUTPUT`. Их значения брать только из protected files/process environment. Recovery test создаёт новую уникальную одноразовую БД и сохраняет её для аудита; общий стенд не перезапускается.

Команды проверок:

```powershell
cargo test --workspace
cargo test --test report_flows
cargo test --test report_flows report_stage6_b6::stage6_b6_real_fixture_through_mock_backed_app_apis -- --ignored --exact --nocapture
cargo test --test stage6_live archive::real_b6_multipart_races_and_lost_response -- --ignored --exact --nocapture
cargo test --test stage6_live directory::real_postgres_directory_filters_and_navigation -- --ignored --exact --nocapture
cargo test --test stage6_live history::real_history_is_read_only_empty_and_independent -- --ignored --exact --nocapture
cargo test --test stage6_live lifecycle::lifecycle_aborts_only_incomplete_multipart -- --ignored --exact --nocapture
cargo test --test stage6_live provision::provision_shared_credentials -- --ignored --exact --nocapture
cargo test --test stage6_live provision::serve_shared_stand -- --ignored --exact --nocapture
cargo test --test stage6_live recovery::real_lm_expiry_and_idempotent_archive_retry -- --ignored --exact --nocapture
```

**Не запускать немодифицированный `cargo test --test stage6_live -- --ignored` на текущем наборе:** он включает persistent `serve_shared_stand`. Четыре конечных live сценария запускать explicit filters выше. Для repeat provisioning нужны свежие DB и новые `SVO_STAGE6_CREDENTIALS_OUT` / `SVO_STAGE6_OWNER_NAME`, чтобы не перезаписать секреты и не нарушить unique systemName.

Дополнительные persistent parameters: `SVO_STAGE6_BIND_ADDR`, `SVO_STAGE6_ADDRESS_OUT`, `SVO_STAGE6_CREDENTIALS_OUT`, `SVO_STAGE6_OWNER_NAME`.

## 8. Lifecycle settings и ограничение доказательства

В disposable RustFS включены:

- `RUSTFS_ILM_DEBUG_DAY_SECS=2` — один lifecycle day равен двум секундам **только для теста**;
- `RUSTFS_API_STALE_UPLOADS_CLEANUP_INTERVAL=1s`;
- default stale expiry остаётся 24h.

Правило `AbortIncompleteMultipartUpload.DaysAfterInitiation=1` реально удалило incomplete upload, completed object сохранён. Exact 86400-second ожидание не проверялось. Для future production рекомендуется retention **1 день** только для незавершённых multipart uploads, без `Expiration` для completed objects; перед внедрением повторить на целевом S3-compatible service. Debug day variable нельзя переносить в production.

## 9. Очистка после B/C — СЕЙЧАС НЕ ВЫПОЛНЯТЬ

Общий стенд необходим для оставшейся интеграции A/C, поэтому на момент обновления этого документа cleanup не выполнялся. Reporter, reported, playback, edge-reporter, edge-reported и edge-three clients остановлены; session provider, Redis, Velocity, game, lobby, supervisor, backend, PostgreSQL и RustFS оставлены запущенными.

После явного завершения A/C:

1. Сохранить необходимые несекретные доказательства в `docs/stage-6-artifacts/`, `common-proof/` и отчёты B/C; повторить secret scan после последнего collected log.
2. Остановить только owned B processes через их process records/`stage6_b_ctl.py`, затем persistent API PID `32416` (или фактический process из `serve_shared_stand`).
3. Выполнить `docker --context desktop-linux compose -p svogame-auth-stage6-a down -v` — удалятся только containers/network/volumes этого project.
4. Удалить protected secrets catalog и isolated B runtime только после подтверждения, что они больше не нужны. Не удалять чужие processes, containers, volumes, профили, backups и старые стенды.
