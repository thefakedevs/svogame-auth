# Этап 6 — backend и интеграционный стенд

Дата: 2027-01-01.  
Область: раздел A, изолированный стенд и подготовка сборочного отчёта этапа 6.

## 1. Итоговый статус

| Работы | Статус | Фактическое доказательство |
|---|---|---|
| A0: публикация контракта | **PASS** | `docs/reports-api.md`, версия `2027-01-01/6-a0`, раздел 0.5 опубликован до реализации. |
| A0: фильтры, compact archive, navigation, history | **PASS** | 7 integration tests на 40 SQLite reports + live smoke на 35 PostgreSQL reports + focused unit test. |
| A1: B6 через обычный handler | **PASS** | Runtime fixture, mock-backed app test и тот же B6 в реальном PostgreSQL/RustFS scenario. |
| A2: реальные PostgreSQL и RustFS | **PASS** | 4/4 live tests на свежих изолированных ресурсах; migrations twice, multipart, races, lost response, history и lifecycle. |
| Provisioning для B/C | **PASS** | Два game UUID, superuser, ordinary user, owner token, scoped credential и два независимых LM checkId. |
| Browser data repair | **PASS** | 9 existing PNG + ZIP восстановлены; separate proof `00000100-6000-4000-8000-1a2b3c4d5e6f`; negative `00000099-6000-4000-8000-1a2b3c4d5e6f`; 11 distinct PNG hash, authorized GET/MIME/decode и ordinary 403. См. `docs/stage-6-browser-data-report.md`. |
| Recovery: real LM expiry + idempotent retry | **PASS** | Report `4dbcc9d3-e2ac-4a71-b3c0-a607402f9bfa`; real worker `failed_timeout/push_timeout`; card/list match; identical retry 200, PROCESSING retry 409, READY/binding/objectCount unchanged. Общий `b62ba988…` остался PENDING. См. `docs/stage-6-recovery-report.md`. |
| Persistent backend для B/C | **RUNNING / HEALTH PASS** | `http://127.0.0.1:63379`; health 200, admin list 200, navigation в OpenAPI. |
| Live game OkHttp driver | **PASS** | PROCESSING + два идентичных ZIP PUT; downloaded SHA-256 совпала, object count 1. |
| Общий прогон A+B+C | **NOT TESTED** | B playback и C automated checks независимы; общий реальный `/report`, Redis/LM stack и общий playback не выполнены. |
| Production sign-off | **NOT READY** | Нельзя отмечать готовность к production без общего прогона и отчётов B/C. Этап 7 не запускался. |

Production PostgreSQL, LibertyBans, RustFS, Redis, Pterodactyl, клиентские профили и старый стенд не использовались. Коммитов и deployment не было.

## 2. A0 — контракт и реализация

### Опубликованный контракт

До кода в `docs/reports-api.md` опубликована версия `2027-01-01/6-a0`:

- `q` — trim до 128 символов, case-insensitive substring по обоим никам и UUID, включая короткий prefix;
- `from` включительно, `to` исключительно, `from < to`;
- `sort=desc|asc` по `submittedAt`, вторичный `id` в том же направлении;
- `materials=all|ready|partial|unavailable` и `archiveStatus` с confirmed-only READY;
- все фильтры до `total`, `totalPages` и пагинации;
- compact `archive { status, ready, sizeBytes }` при сохранённом `archiveStatus`;
- `GET /api/admin/reports/{reportId}/navigation` с теми же фильтрами и human superuser;
- `reports` history получил независимые `status`/`message`.

Для navigation вне отфильтрованной выборки оба ID равны `null`; несуществующий репорт — 404, неверные параметры — 400. Legacy `page`/`perPage` clamps сохранены.

### Implementation points

- Общие `ReportListFilter`, parser и query builder используются list и navigation.
- Materials вычисляются correlated SQL `EXISTS` для двух ролей без карточек и чтения файлов. Проверяются report participant, report check owner, LittleMice player **и `service_system_name`**, `passed` и screenshot.
- SQLite UUID ищется через `LOWER(HEX(player_report.id))`, PostgreSQL — через `REPLACE(LOWER(CAST(id AS TEXT)), '-', '')`. Из `q` для ID удаляются дефисы; wildcard characters экранируются.
- `archiveStatus=READY` требует все поля `archive_binding_confirmed`; legacy READY исключён.
- Navigation использует keyset-границы. Для `previous` порядок разворачивается, чтобы `LIMIT 1` возвращал ближайшего, а не дальнего соседа.
- Compact DTO содержит только `status`, `ready`, nullable `sizeBytes`; storage key, SHA, signed URL и local path не сериализуются.
- Ошибка `reports` history преобразуется в `unavailable + message`, не отменяя `site`, LibertyBans и другую сторону.

### Проверка A0

- 40 deterministic reports на SQLite/mock: compatibility, global search и literal wildcards, даты и равные timestamps, combined filters/totals, materials ownership/mismatch/missing, confirmed/legacy archive, validation/auth, navigation через границы страниц.
- 35 reports на реальном PostgreSQL: те же SQL expressions, materials joins, compact archive, combined total, period boundaries и navigation.
- Focused unit test: отсутствующая `player_report` даёт `reports=unavailable`, пока site `unconfigured`, а LibertyBans остаётся `ok`.
- В процессе ревизии исправлены nearest-previous ordering и foreign LittleMice owner; тесты не ослаблялись.

## 3. A1 — реальный B6 artifact

Fixture загружается только через `SVO_STAGE6_B6_ZIP`, без `include_bytes` и обязательной compile-time зависимости на другой repository. При отсутствии переменной/файла тест даёт явное сообщение.

Проверено:

- размер **155 686 bytes**;
- SHA-256 `68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38`;
- 70 ticks и marker 1 с description `f350662d-1771-464e-81ef-83c9ad7e0d80`;
- match `89091488-8eb7-426c-b844-5073d12aefed`;
- recording `fae51006-bf1e-4f06-9b17-51fd6e460d0a`, tick 1.

Через обычные application APIs выполнены owner POST → separate scoped uploader → PROCESSING → ZIP PUT → immediate superuser GET → identical PUT/GET. Download bytes и SHA совпали, объект остался один. Покрыты guest/ordinary/service/scoped denial, foreign owner, recording/content conflict, rotation, revoke, missing object 404 и identical restoration.

Результаты:

- mock-backed `report_stage6_b6`: **1 passed**;
- real PostgreSQL/RustFS archive scenario: **PASS** в составе live suite.

## 4. A2 — реальные PostgreSQL и RustFS

### Инфраструктура

- Docker Desktop context `desktop-linux`, client/server **29.1.3**.
- `postgres:18.6-bookworm`.
- `rustfs/rustfs:1.0.4`, digest `sha256:ed9210d6411d77ffceb70d94b964a3cb7d225983368bc25bebe01e995293dcc2`.
- Отдельный Compose project `svogame-auth-stage6-a`, unique volumes/network, ephemeral loopback ports, `restart: no`.
- Private bucket `stage6-private-full`; anonymous list → **403**. Auto-create bucket в live harness запрещён.
- Существующий project `docker-compose.yml` не запускался: он может загрузить рабочий `.env` и external network.

Endpoints и protected paths приведены в разделах 4–5.

### Shared S3 client и checksum

`build_s3_client` теперь общий для bootstrap, mock и live tests. Явный `RequestChecksumCalculation::WhenRequired` убран: small PUT использует SDK default checksum, multipart parts сохраняют явный SHA-256. Таким образом live test идёт через тот же client construction, что application, а не через ослабленную конфигурацию.

### Migrations, types и tick sequence

Каждый `LiveApp::spawn` выполняет `run_migrations` и `ensure_system_assets` **дважды**. Проверены real `uuid`, `timestamp with time zone`, `bigint` и микросекунды `.123456`.

Сценарий `POST recordTick=null → PUT tick=42 → повтор POST null` успешен; повтор не создаёт duplicate и сохраняет tick 42.

### Archive и multipart

На реальных сервисах пройдены:

- B6 first/repeat download и object count;
- owner/scoped access matrix, foreign owner, rotation/revoke, missing restore и conflicts;
- valid ZIP **больше 8 MiB** с настоящим multipart;
- три одинаковые concurrent uploads — все успешны, один объект;
- две разные concurrent uploads — `200 + 409`, один победивший объект с правильным SHA-256;
- отсутствие лишних объектов и незавершённых parts после штатного завершения;
- controlled lost response **после успешного handler**: transport/body error, затем identical retry и правильный downloaded hash.

Checksum не отключался; ошибки не подменялись фиктивным успехом.

### History

Отдельная `stage6_history` содержит synthetic `reporting.player_history` и read-only `lb_history`:

- write через read-only role отклонён;
- reporter: active permanent BAN + expired MUTE;
- reported: revoked WARN + completed KICK;
- IP-only и unrelated rows не попадают в API;
- пустая история возвращает `ok + []`;
- `user.id = playerUuid` подтверждён на тестовых accounts, avatar/site restriction uses тот же ID;
- после `REVOKE SELECT` LibertyBans становится `unavailable`, जबकि `reports` и `site` остаются `ok`.

SELECT восстановлен после теста для persistent стенда.

### Lifecycle

Финальный успешный сценарий:

- default stale expiry остаётся **24h**;
- `RUSTFS_API_STALE_UPLOADS_CLEANUP_INTERVAL=1s` только в disposable container;
- test-only `RUSTFS_ILM_DEBUG_DAY_SECS=2`;
- rule `AbortIncompleteMultipartUpload.DaysAfterInitiation=1`, без `Expiration`;
- incomplete upload реально удалён scanner, completed object и его bytes сохранены.

Предыдущие негативные находки не скрыты: `DaysAfterInitiation=0` отклонён RustFS, а scanner cycle без stale cleanup interval не дал удаления за 30s. Финальный PASS достигнут только после настройки обеих механизмов.

**Рекомендация для future production:** abort incomplete multipart uploads через **1 день**, без правила удаления completed objects. Exact 86400-second ожидание не проверялось; перед внедрением повторить на целевом S3-compatible service. Debug day variable в production запрещена.

## 5. Provisioning и persistent стенд

Созданы и проверены:

- game reporter `30000000-0000-4000-8000-000000000001`;
- game reported `30000000-0000-4000-8000-000000000002`;
- human superuser `30000000-0000-4000-8000-000000000010`;
- ordinary user `30000000-0000-4000-8000-000000000011`;
- owner `stage6-shared-owner`, ordinary owner token и отдельный scoped `svca_…`;
- независимые reporter/reported LM checkId.

Persistent API: `http://127.0.0.1:63379` (PID 32416 на момент отчёта). Health 200, admin list 200, navigation documented. Process оставлен для B/C и должен быть остановлен после общего прогона.

После публикации endpoint реальный `OkHttpReportArchiveClient` чата B запущен в `SVO_STAGE6_MODE=live`: PROCESSING и два идентичных ZIP PUT завершились **PASS**. Для fixed B6 reportId A предварительно создал report через owner POST; это не реальный player `/report`. Superuser download вернул 155 686 bytes с SHA-256 `68939ae1…f33dc38`, object count равен 1, compact archive — `READY`, `ready=true`, `sizeBytes=155686`. Evidence: `live-game-driver.log` и `live-driver-verification.json`.

Секреты находятся только в protected catalog `C:\Users\baechka\AppData\Local\Temp\opencode\svogame-auth-stage6-secrets`; значения в отчёт не включены. Реальные Velocity/Redis/LM controller для общего матча чатом A не поднимались — их endpoints должен опубликовать чат B.

## 6. Команды и суммы по test binaries

| Binary / команда | Результат | Evidence |
|---|---|---|
| `cargo test --workspace` | **163 passed, 0 failed, 11 ignored** | `docs/stage-6-artifacts/workspace.log` |
| `cargo test --test report_flows` | **29 passed, 1 ignored** в workspace; B6 отдельно **1 passed** | `workspace.log`, `b6-mock.log` |
| `cargo test --test stage6_live -- --ignored --nocapture` | **4 passed, 0 failed** на свежих ресурсах | `live-suite.log` |
| `cargo test --test stage6_live provision::provision_shared_credentials -- --ignored --exact` | **1 passed** | `provision.log` |
| `cargo build --workspace` | **SUCCESS** | `cargo-build.log` |
| `python proxy/build.py --velocity4 --stage6-archive` с `SVO_STAGE6_MODE=live` | **PASS**, 3 requests; downloaded SHA и object count сверены | `live-game-driver.log`, `live-driver-verification.json` |
| One-off browser data repair (скрипт удалён после выполнения) | **PASS**, 9 PNG + ZIP repaired; 11 distinct PNG hash; authorized GET/MIME/decode и ordinary 403 | `browser-data-repair.log`, `browser-data-verification.json` |
| `cargo test --test stage6_live recovery::real_lm_expiry_and_idempotent_archive_retry -- --ignored --exact` | **PASS**, real expiry worker; identical retry 200, PROCESSING retry 409; binding unchanged | `recovery-test.log`, `recovery-verification.json` |
| `npm test` из `frontend` | **85 passed, 0 failed** | `frontend-tests.log` |
| TypeScript `--noEmit` | **PASS**, exit 0 | команда зафиксирована в `summary.json` |
| ESLint `.` | **PASS**, exit 0 | команда зафиксирована в `summary.json` |
| Vite production build | **PASS, 488 modules** | `frontend-build.log` |
| `rustfmt --check` для изменённых Rust files | **PASS** | команда зафиксирована в `summary.json` |
| `git diff --check` | **PASS**, только LF/CRLF notices | финальная проверка |

В live suite вошли `archive`, `directory`, `history`, `lifecycle`. После добавления provisioning текущий unfiltered `--ignored` включает также persistent `serve_shared_stand`; поэтому конечные live-сценарии запускаются отдельными explicit filters по именам из `ignored_in_default_workspace` в `docs/stage-6-artifacts/summary.json`.

### Ignored в default workspace — отдельно

1. Pre-existing LibertyBans live opt-in.
2. Pre-existing integrated metrics capture.
3. B6 runtime fixture — **запущен отдельно, PASS**.
4. Live archive — **PASS**.
5. Live directory — **PASS**.
6. Live history — **PASS**.
7. Live lifecycle — **PASS**.
8. Provision credentials — **PASS**.
9. Persistent serve — **запущен intentionally**, health/admin/OpenAPI проверены; это не завершённый test.
10. `browser_proof.rs` — текущие data созданы repair script и проверены (**PASS**); отдельный fresh-database opt-in не запускался, чтобы не дублировать report `#00000100`.
11. `recovery.rs` — **запущен отдельно на уникальной одноразовой БД, PASS**; реальный expiry worker и idempotent retry подтверждены.

Ignored не считаются failures, но и не засчитываются как автоматически пройденные без отдельного запуска.

## 7. Evidence и SHA-256

| Файл | SHA-256 |
|---|---|
| `docs/stage-6-artifacts/workspace.log` | `9f1c43dc376c2d28ddf11f6ac97c028baecb89916dddb04dac1363e19aaa54b2` |
| `docs/stage-6-artifacts/live-suite.log` | `46a5c307b3cc5b1b6a14dc5dd891eb5d0cad5c7dbeec687d6a3ad9026371c9b2` |
| `docs/stage-6-artifacts/b6-mock.log` | `db0a749767cb41be2af84ce768570ce25a7f939db02c1c23a77e6abea4d23907` |
| `docs/stage-6-artifacts/provision.log` | `ccba85427ea038a3303b88549eeecd7cfa3093d2da144312adfb63286f910987` |
| `docs/stage-6-artifacts/cargo-build.log` | `26ab16d9ac1bbcbfdce9477a5caa05c371b619d7f5bb5bf6643b677f3bf0a384` |
| `docs/stage-6-artifacts/frontend-tests.log` | `b3b907624316063a2c66fbc1e20e0110179b3af832d97e0c2a4966ad163eee13` |
| `docs/stage-6-artifacts/frontend-build.log` | `b54ef1b82acaf5d3fa821ff7b23d19d06d42378fceb167ecc82aa913aa42b2ae` |
| `docs/stage-6-artifacts/live-game-driver.log` | `c22bdb996fe5a5afb4d05ba0291f08f37313ca5b570fb9fd4936ecc1483efa5e` |
| `docs/stage-6-artifacts/live-driver-verification.json` | `4e0b19189f1e020d2eacd8b4c5df702031a97b9c1365872e87ef18a4232ffb90` |
| `docs/stage-6-artifacts/browser-data-repair.log` | `fb40613d5ba3e539d38f87fab1aa5a95b17f020fb749c5267ad464cb1afe3dfb` |
| `docs/stage-6-artifacts/browser-data-verification.json` | `df59962d9adef97448bf42ea9c4de5aa5af77116e1f4422d8c2525b8e768fa51` |
| `docs/stage-6-artifacts/recovery-test.log` | `b2b74a16a50dfec2ed8bd8a551fc2c58f9e52950158d50a9a9a9d36ac7a348e8` |
| `docs/stage-6-artifacts/recovery-verification.json` | `f060acaefeec828967bb8a9a08c51e50a61e2d446c5199cdd709e0a074c38b43` |

Машинный индекс с командами и ignored: `docs/stage-6-artifacts/summary.json`.

## 8. Проверенные final artifacts

Все значения совпали с закреплёнными версиями:

| Компонент | SHA-256 |
|---|---|
| B6 ZIP | `68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38` |
| Velocity final | `ed23caa30916b47d4dd601509b646e50ff19e79e0091011aee7aef6c534606ad` |
| Game final | `f14b54dad6bfa6760a2b46a150ab502fba9441eac60cb7ddf0cec603fac91f5d` |
| Runtime final | `1ae8254e4f6b2a92c73e64b8dea627541fe84a7bfe3eabc81c355c44f285b216` |
| Neoplay pinned `svo.5-all.jar` | `0cb7c20597c91415af14807e8949889c2e23323a667b526230e534031ca0f90f` |
| LM Controller pinned `-api.jar` | `b27faf88e75569ea5c9ea73446b241b7a5b4415d250e19a57ddc23c4f2f409b1` |

Старые `stage-4b-fix` копии не использовались.

## 9. Основные изменённые пути

- A0: `backend/src/services/reports.rs`, `backend/src/domains/admin/reports.rs`, `report_checks.rs`, `backend/src/domains/reports/types.rs`, `backend/src/domains/admin/mod.rs`, `backend/src/app/docs.rs`.
- Shared S3/history: `backend/src/app/bootstrap.rs`, `backend/src/services/libertybans.rs`, `backend/tests/common/mod.rs`.
- A0/A1 tests: `backend/tests/report_flows.rs`, `backend/tests/report_flows/report_directory_filters.rs`, `report_stage6_b6.rs`.
- Live harness: `backend/tests/stage6_live.rs`, `backend/tests/stage6_live/{support,archive,directory,history,lifecycle,provision,browser_proof,recovery}.rs`.
- Reproducible infrastructure: `backend/tests/stage6_live/docker-compose.yml`, `backend/tests/stage6_live/initdb/10-stage6-history.sh`.
- Documents/evidence: `docs/reports-api.md`, `docs/stage-4b-backend-report.md`, `docs/stage-6-backend-report.md`, `docs/stage-6-browser-data-report.md`, `docs/stage-6-recovery-report.md`, `docs/stage-6-artifacts/`.

## 10. Ограничения перед общей приёмкой

1. Получить оставшиеся результаты C и isolated endpoints реальных Velocity, Redis и LM controller. Отчёт B с playback и live driver уже получен; он не заменяет общий `/report`.
2. Провести реальный `/report` двух тестовых игроков, независимые LM checks, match не менее 2400 тиков до отметки и 1200 после неё.
3. Сверить reportId/matchId/recordingId/T/status, local/exported/stored/downloaded SHA-256 и открыть именно скачанный ZIP в Flashback.
4. Выполнить браузерную матрицу C на реальном API; demo должен быть выключен.
5. Повторить lifecycle на целевом S3-compatible service с production retention; accelerated debug day не является production evidence.
6. Только после этого обновить итоговый отчёт этапа и решать production sign-off. Сейчас он остаётся **NOT READY**.
