# Этап 6 — исправление данных браузерной приёмки

Дата: 2027-01-01.  
Стенд не пересоздавался. Существующие репорты не удалялись, credentials и адреса не менялись. Owner/player/service ownership не ослаблялся.

## 1. Результат

- Восстановлены **9 отсутствующих PNG** в существующем приватном `stage6-private-full` bucket.
- Для каждого объекта проверены read-back, `image/png`, декодирование и совпадение bytes.
- У всех rows заполнены `screenshot_content_type`, `screenshot_size_bytes`, `received_at`/`completed_at`; push token consumed.
- `#00000008` теперь имеет реальный ZIP: **155686 bytes**, SHA-256 `68939ae1b27f481068a0797367a2b173743f0dba57f8ad32332b2e3fef33dc38`.
- Создан отдельный positive report с двумя независимыми LM проверками через owner POST → LM create → report delivery → `pushUrl` multipart.
- Негативный confirmed missing-object сценарий вынесен в отдельный report вне `q=Live` browser data.
- Внешний `avatars.test` удалён из `history.rs` и текущей БД: avatar теперь `null`.

**Все 11 PNG имеют разные content hash.** Authorized admin GET для каждого — `200 image/png` и успешный PNG decode. Ordinary user для каждого — **403**. Это тестовые изображения из Flashback proof, **не доказательство работы реального LM controller**.

## 2. ID репортов и проверок для frontend

| Report ID | Роль | Check ID | Результат |
|---|---|---|---|
| `00000014-6000-4000-8000-1a2b3c4d5e6f` (`#00000014`) | reporter | `2e80f46f-b4d4-41bd-9525-38b4aa1f54c6` | PNG 200 / ordinary 403 |
| `00000014-6000-4000-8000-1a2b3c4d5e6f` | reported | `3d05028c-83d7-40e8-bd7a-b65716695e26` | PNG 200 / ordinary 403 |
| `00000015-6000-4000-8000-1a2b3c4d5e6f` (`#00000015`) | reporter | `9d42c4cf-0205-4061-a2cb-7707fd22c949` | PNG 200 / ordinary 403 |
| `00000015-6000-4000-8000-1a2b3c4d5e6f` | reported | `fd5721c4-f590-43e8-ac5d-e02257578c53` | PNG 200 / ordinary 403 |
| `00000016-6000-4000-8000-1a2b3c4d5e6f` (`#00000016`) | reporter | `3706823c-cf4e-42db-aec2-b07b0d70d583` | PNG 200 / ordinary 403 |
| `00000016-6000-4000-8000-1a2b3c4d5e6f` | reported | `391e3180-2c72-4257-900b-85b48e8d441b` | PNG 200 / ordinary 403 |
| `00000017-6000-4000-8000-1a2b3c4d5e6f` (`#00000017`) | reporter | `52ccef3f-edd2-45a3-a343-9e99dabb185a` | PNG 200 / ordinary 403 |
| `00000017-6000-4000-8000-1a2b3c4d5e6f` | reported | `035d5011-3fc1-4631-afc5-c9a65050abc9` | PNG 200 / ordinary 403 |
| `00000018-6000-4000-8000-1a2b3c4d5e6f` (`#00000018`) | reporter | `d634f10b-2e21-44ed-80ab-6b2834fcf8d1` | PNG 200 / ordinary 403; partial materials |
| `00000100-6000-4000-8000-1a2b3c4d5e6f` (`#00000100`) | reporter | `670393af-ff8d-4a17-bb6b-d18d725ff510` | независимая проверка, READY, PNG 200 / ordinary 403 |
| `00000100-6000-4000-8000-1a2b3c4d5e6f` | reported | `d320ba49-a550-4f80-a075-664e7a1dc95d` | независимая проверка, READY, PNG 200 / ordinary 403 |

Для `#00000100` обе роли имеют `materialsStatus=READY`, `littlemiceStatus=passed`, различные checkId и доступные `screenshotUrl`.

## 3. ZIP и отдельные негативные сценарии

| Report ID | Состояние | Ожидаемый результат |
|---|---|---|
| `00000008-6000-4000-8000-1a2b3c4d5e6f` (`#00000008`) | confirmed READY, real ZIP в `private/stage6/8.zip` | Admin GET `200 application/zip`, SHA совпала; ordinary 403. |
| `00000099-6000-4000-8000-1a2b3c4d5e6f` (`#00000099`) | confirmed binding, object намеренно отсутствует; отдельный `q=NegativeMissing` | Admin GET **404**, ordinary 403. Не входит в `q=Live` browser data. |
| `00000009-6000-4000-8000-1a2b3c4d5e6f` (`#00000009`) | изменён на PENDING, binding очищен; репорт не удалён | Admin GET **409**, ZIP не ожидается. |

## 4. Источники изображений

Оригиналы взяты из:

`F:\projects\svocraft\mods&plugins&launcher&server\svo-game\neoforge-1.21.1\build\stage-6\flashback-client-proof\client\screenshots\`

Для uncropped файлов используются оригинальные bytes. Два повторяющихся long frame преобразованы lossless crop, чтобы все content hash были различны:

- `s6b-long-final-5999.png`: `(x=0, y=0, width=334, height=426)`;
- `s6b-long-final-6000.png`: `(x=335, y=0, width=334, height=426)`;
- для второго checks в `#00000100`: `s6b-long-final-back.png`, `(x=167, y=107, width=335, height=213)`.

Оригиналы не изменялись. Полные source paths, crop parameters, dimensions и SHA-256 каждого downloaded image сохранены в `docs/stage-6-artifacts/browser-data-verification.json`.

## 5. Изменения кода и повторение

- `backend/tests/stage6_live/support.rs`: runtime PNG loading, decode, crop, PUT и read-back.
- `backend/tests/stage6_live/directory.rs`: перед установкой `screenshot_s3_key` реально загружает PNG; заполняет MIME/size; загружает real ZIP и реальный hash; проверяет authorized GET и ordinary 403; negative missing-object отделён.
- `backend/tests/stage6_live/browser_proof.rs`: отдельный report с двумя независимыми проверками через штатный delivery/push flow.
- `backend/tests/stage6_live/history.rs`: avatar только `null`, без external URL.
- Одноразовый repair текущих записей выполнен отдельным скриптом без удаления репортов и без duplicate proof report; после завершения этапа скрипт удалён. Он использовал protected credentials и текущие endpoints, не выводил секреты и не пересоздавал стенд.
