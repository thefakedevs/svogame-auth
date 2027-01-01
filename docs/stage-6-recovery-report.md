# Этап 6 — recovery: реальный LittleMice expiry и повтор после потери ответа

Дата проверки: 2027-01-01.  
Общий стенд не перезапускался, его credentials, адреса и данные не менялись. Production не использовался.

## 1. Результат

**PASS.** На уникальной одноразовой PostgreSQL БД запущен тот же `spawn_littlemice_expiry_worker`, что в `backend/src/app/bootstrap.rs`, с тестовыми `push_ttl=2s` и `expiry_check_interval=1s`. Статус истёкшей проверки изменён фоновым worker, **не прямым UPDATE**.

- Одноразовая БД сохранена для аудита: `stage6_recovery_c0c88273e8254b11afd63f4157e63843`.
- Report: `4dbcc9d3-e2ac-4a71-b3c0-a607402f9bfa`.
- Match: `19e31af0-9381-4d3c-b492-d4e6f51bb37a`.
- Recording: `663ae899-f97b-40bb-87a0-c2dd9f591910`.
- Успешная проверка reporter: `5e67f41b-d106-4aea-8032-4ae1b2e37ad0`.
- Нет ответившая проверка reported: `45c74b0b-a601-4cdb-8767-e0a51ef8fc52`.

Worker остановлен через сохранённый `JoinHandle` после проверок. Повторный запуск создаёт новую уникальную БД и не требует остановки общего стенда.

## 2. Фактическое истечение времени

| Событие | UTC |
|---|---|
| Reported check создан | `2027-01-01T16:28:02.726195600Z` |
| `pushExpiresAt` | `2027-01-01T16:28:04.729686000Z` |
| `completed_at`, установленный worker | `2027-01-01T16:28:05.603082000Z` |
| Статус впервые прочитан тестом | `2027-01-01T16:28:05.670685900Z` |
| Identical archive retry после потерянного ответа | `2027-01-01T16:28:05.841371300Z` |

Задержка после `pushExpiresAt` — **940 ms**; от создания проверки до наблюдения — примерно **2.944 s**. В БД независимо подтверждены `status=failed_timeout`, `failure_reason=push_timeout`, заполненный `completed_at` и очищенный `push_token_hash`.

### Карточка и список

| Роль | Delivery | Materials | LittleMice | Ссылки |
|---|---|---|---|---|
| Reporter | `ACCEPTED` | `READY` | `passed` | Собственный screenshot доступен, PNG decode PASS. |
| Reported | `ACCEPTED` | `FAILED` | `failed_timeout` | `materialsError=push_timeout`; `screenshotUrl`, `screenshot2Url`, `logUrl` — `null`. |

Compact list совпал с карточкой. В compact DTO нет `checkId`. `littlemiceUrl`, если присутствует, ведёт только на свой `reportedCheckId`; чужих материалов нет. Reporter PNG отдаётся admin с `200 image/png`, ordinary user получает **403**. Для reported screenshot admin получает **404**, ordinary — **403**. Карточка, список и ZIP для ordinary user также **403**.

## 3. Сохранность архива и повтор после потери ответа

До истечения срока через scoped uploader загружен реальный B6 ZIP. После имитации потери тела ответа **после успешного handler**:

- повтор тех же bytes и identifiers вернул **200 READY**;
- повторный JSON `PROCESSING` для подтверждённого READY вернул **409**;
- `archive_confirmed_at`, `archive_updated_at`, `updated_at`, SHA-256 и storage binding не изменились;
- объект остался один, downloaded bytes совпали с исходными;
- SHA-256: `68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38`, размер 155686 bytes;
- `archive_confirmed_at` остался `2027-01-01T16:28:02.850860000Z`.

Это доказательство идемпотентного повтора конкретного архива, **не exactly-once** и не разрешение перезаписи.

## 4. Общий стенд не изменён

Контрольный запрос к существующему общему report `b62ba988-b7dc-481f-90ce-0efe91f6f993` после теста вернул:

- reporter: `passed / READY`;
- reported: **`pending / PENDING`** — прежнее состояние сохранено;
- archive: **READY**, `updatedAt=2027-01-01T15:48:06.726425Z`.

Тест использовал отдельную БД и уникальный `reportId`; общий worker/process не перезапускался.

## 5. Изменения и повторяемость

- `backend/src/app/bootstrap.rs`: `spawn_littlemice_expiry_worker` теперь public и возвращает `JoinHandle`, чтобы test мог остановить именно тот же worker. Штатный запуск приложения по-прежнему detach-ит worker без изменения поведения.
- `backend/tests/stage6_live/support.rs`: optional recovery options для отдельной БД, коротких TTL/interval и управляемого worker lifecycle.
- `backend/tests/stage6_live/recovery.rs`: повторяемый opt-in сценарий с уникальной БД, двумя API-проверками, одним PNG push и одним намеренно не отвечающим client, реальным expiry worker и lost-response retry.

Команда:

```powershell
cargo test --test stage6_live recovery::real_lm_expiry_and_idempotent_archive_retry -- --ignored --exact --nocapture
```

Требуемые process variables: `SVO_STAGE6_RECOVERY_ADMIN_URL`, `SVO_STAGE6_DATABASE_URL`, `SVO_STAGE6_S3_ENDPOINT`, `SVO_STAGE6_S3_BUCKET`, `SVO_STAGE6_S3_ACCESS_KEY`, `SVO_STAGE6_S3_SECRET_KEY`, `SVO_STAGE6_JWT_SECRET`, `SVO_STAGE6_SCREENSHOT_DIR`, `SVO_STAGE6_B6_ZIP`, `SVO_STAGE6_RECOVERY_OUTPUT`. Значения берутся только из protected local files/process environment.

## 6. Дополнительные gates и evidence

- `cargo test --workspace`: **163 passed, 0 failed, 11 ignored**.
- `cargo build --workspace`: **PASS**.
- `rustfmt --check` и `git diff --check`: **PASS**.

| Evidence | SHA-256 |
|---|---|
| `docs/stage-6-artifacts/recovery-test.log` | `b2b74a16a50dfec2ed8bd8a551fc2c58f9e52950158d50a9a9a9d36ac7a348e8` |
| `docs/stage-6-artifacts/recovery-verification.json` | `f060acaefeec828967bb8a9a08c51e50a61e2d446c5199cdd709e0a074c38b43` |

Ограничения: короткие интервалы — тестовая конфигурация, PNG/B6 — тестовые материалы, не доказательство реального LM controller. Одноразовая БД сохранена для аудита и должна удаляться только отдельным явным cleanup после принятия evidence.
