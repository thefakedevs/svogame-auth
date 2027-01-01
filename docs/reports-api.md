# Player Reports API — фактический контракт этапов 2–6

Документ описывает endpoints backend'а `svogame-auth` для стыковки с этапами 3.2, 4b и 5. При изменении кода документ обновляется вместе с ним.

## 0. Публикация контрактов 4b+2.5, followup A1 и этапа 6 A0

**Версия контракта:** `2027-01-01/6-a0` (наследует `2027-01-01/4b+2.5-followup-a1`).  
**Статус:** раздел 0.5 реализован и проверен на SQLite/mock S3, реальных изолированных PostgreSQL 18.6 и RustFS 1.0.4. Прежний контракт архива и scoped credential сохранён. Общий Minecraft/Velocity/LM/browser-сценарий A+B+C ещё не выполнен; итоги и ограничения зафиксированы в `docs/stage-6-backend-report.md`.

### 0.1. Маршруты архива

| Метод | Доступ | Назначение |
|---|---|---|
| `PUT /api/reports/{reportId}/archive` | Service token владельца или scoped `svca_…` | Только `PROCESSING`, `FAILED`, `UNAVAILABLE` с `storageKey: null`. `PENDING` задаётся при создании. `READY` и непустой `storageKey` запрещены. |
| `PUT /api/reports/{reportId}/archive/content` | Service token владельца или scoped `svca_…` | Потоковая загрузка `application/zip`, проверка и атомарная привязка. Только бэкенд после неё устанавливает `READY`. |
| `GET /api/admin/reports/{reportId}/archive` | Активный пользователь-`superuser` | Потоковое скачивание подтверждённого ZIP конкретной жалобы. |

Для этих двух PUT принимаются два типа учётных данных:

- обычный service token владельца `service_system_name` с прежними правами;
- scoped `svca_…`-credential, привязанный сервером к `owner_system_name` и принятый **только** в `PUT /api/reports/{reportId}/archive` и `PUT /api/reports/{reportId}/archive/content`.

Scoped credential не подходит для создания репорта, record-tick, delivery, LittleMice, LibertyBans или любого admin API. Без активного настроенного credential доступ закрыт. Владелец берётся из серверной записи credential и существующей записи репорта, а не из тела запроса. Глобальная уникальность `systemName` не изменена, секрет Velocity не копируется на game и не передаётся через Redis.

### 0.1.1. Выдача и ротация scoped credential

Только активный пользователь-`superuser` может использовать:

| Метод | Назначение |
|---|---|
| `GET /api/admin/report-archive-uploaders` | Список метаданных без секретов. |
| `POST /api/admin/report-archive-uploaders` | Выдать credential для существующего `ownerSystemName`; открытый токен возвращается один раз. |
| `POST /api/admin/report-archive-uploaders/{uploaderId}/rotate` | Отключить старый секрет и выдать новый с тем же владельцем. |
| `POST /api/admin/report-archive-uploaders/{uploaderId}/revoke` | Отключить credential; повтор идемпотентен. |

Фиктивный пример настройки (это не действующий секрет):

```http
POST /api/admin/report-archive-uploaders
Authorization: Bearer <HUMAN_SUPERUSER_JWT>
Content-Type: application/json

{
  "ownerSystemName": "svo-game-reports",
  "description": "game host A",
  "expiresAt": "2027-02-01T00:00:00Z"
}
```

Ответ содержит `id`, `ownerSystemName`, метаданные и `plaintextToken` вида `svca_0123456789ab_fictional-only-not-a-real-token`. Его нужно записать в game-настройку `reportArchive.backendToken`; `reportArchive.backendBaseUrl` остаётся прежним. Bearer и все ZIP-заголовки клиента B не меняются. Прокси продолжает использовать обычный owner token для POST и статусов `FAILED`/`UNAVAILABLE`.

Ротация выполняется через `POST /api/admin/report-archive-uploaders/{uploaderId}/rotate` с `{"reason":"scheduled"}`. Старый секрет сразу получает `403`, новый работает для репортов того же владельца, включая созданные до ротации. Отзыв — `POST /api/admin/report-archive-uploaders/{uploaderId}/revoke` с `{"reason":"compromised"}`. Владелец должен существовать как service `systemName` на момент выдачи; последующая ротация обычного service token владельца не меняет привязку scoped credential.

### 0.2. Загрузка `PUT /api/reports/{reportId}/archive/content`

Обязательные заголовки:

```http
Authorization: Bearer <OWNER_SERVICE_TOKEN_OR_SVCA_CREDENTIAL>
Content-Type: application/zip
Content-Length: <фактический размер в байтах>
X-Match-Id: aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa
X-Recording-Id: dddddddd-dddd-4ddd-8ddd-dddddddddddd
X-Record-Tick: 10020
X-Archive-Sha256: <64 строчные hex-цифры>
```

- UUID — canonical lowercase. `X-Record-Tick` — десятичный неотрицательный `int64`; отсутствие сохранённого тика не заменяется нулём.
- До чтения файла бэкенд сверяет владельца, `matchId`, наличие сохранённого `recordTick`, а при уже заданном `recordingId` — его совпадение. Первый `recordingId` фиксируется только при успешной финализации.
- Лимиты: сжатый файл **не более 256 MiB**, общее время чтения **120 секунд**, непустое тело и обязательный точный `Content-Length`. Превышение размера — `413`, тайм-аут — `408`.
- Во время чтения вычисляются фактический размер и SHA-256. Несовпадение длины или hash — `400`; файл не публикуется.
- ZIP читается из изолированного временного файла, клиентские пути на диск не извлекаются. Проверяются CRC/целостность, не более 4096 записей, не более 1 GiB суммарного распакованного размера и 256 MiB на запись. Обязательны `metadata.json` (до 16 MiB) и объявленные `cN.flashback` chunks; `total_ticks` должно быть положительным и равным сумме `duration`. Пути записей сверяются с flat Flashback-форматом; traversal и внешние `distantHorizonPaths` отклоняются.
- Дополнительно по официальному формату проверяются magic, VarInt и action headers, known/optional action IDs, границы snapshot, отсутствие `NextTick` в snapshot, пустой payload `NextTick`, точное число ticks в каждом chunk и наличие referenced `level_chunk_caches/N` с корректными record sizes. Gameplay packet payload остаётся opaque: структурная проверка не заменяет открытие в совместимом Flashback-клиенте.
- Ключ формируется только бэкендом в закрытом пространстве `reports/{reportId}/{recordingId}/{sha256}.zip`. Клиентский ключ не принимается. Запись использует `If-None-Match: *`; победивший объект не перезаписывается.
- HTTP 412 для conditional PUT и 404 для GET распознаются по raw HTTP-ответу даже при пустом теле и отсутствующем service error code. Сам по себе 412 не подтверждает целостность: существующий объект обязательно читается и сверяется по фактическим размеру и SHA-256.
- Файлы до 8 MiB отправляются одним PUT. Большие файлы разбиваются на части по 8 MiB: каждая часть один раз читается из временного файла в ограниченный буфер, имеет собственный SHA-256 и до трёх попыток с ограниченной копией буфера при временных ошибках. `CompleteMultipartUpload` также использует `If-None-Match: *`; проигравший multipart abort’ится, а собственный проигравший unconfirmed объект удаляется после DB conflict. Весь ZIP не загружается в память целиком. После записи бэкенд повторно читает объект и сверяет размер и SHA-256. Если процесс завершился до abort, требуется штатный S3 lifecycle cleanup незавершённых multipart uploads.
- `READY` и `archive_confirmed_at` устанавливаются одной условной БД-операцией после успешной записи объекта. Download требует подтверждённые `recordingId`, hash, size, key и `archive_confirmed_at`.
- Идентичный повтор тех же байтов и идентификаторов возвращает `200` с `status: "READY"`, `ready: true`. Другой hash, recordingId, matchId или tick — `409`. При гонке один результат побеждает; проигравший unconfirmed объект удаляется, победивший не затирается. Подтверждённый объект перед повтором повторно проверяется по размеру и SHA-256: `Mismatch` даёт `409`, отсутствующий объект может быть восстановлен той же проверенной загрузкой.
- Потеря ответа позволяет повторить те же байты. Сбой БД после upload не даёт READY; повтор той же загрузки завершает привязку. Финализация и JSON-статус используют условные UPDATE: поздний `FAILED`/`PROCESSING` не может перезаписать подтверждённый `READY` даже в гонке и получает `409`.
- Устаревший `READY` без `archive_confirmed_at` не считается готовым: `ready: false`, download запрещён. Произвольный legacy key не перезаписывается молча; такая привязка требует ручной проверки.

Успешный ответ использует существующий `ReportArchiveResponse`:

```json
{
  "status": "READY",
  "ready": true,
  "error": null,
  "updatedAt": "2027-01-01T12:05:00Z"
}
```

### 0.3. Скачивание `GET /api/admin/reports/{reportId}/archive`

- Доступ проверяется на каждый запрос через существующую авторизацию human superuser. Гость, обычный пользователь и service token получают `401/403` без метаданных объекта.
- До подтверждённого READY — `409` без фиктивного ZIP. При пропаже уже подтверждённого объекта — `404`.
- Успех: `200`, `Content-Type: application/zip`, `Content-Disposition: attachment; filename="report-{reportId}.zip"`, `Cache-Control: private, no-store`, точный `Content-Length`. Тело стримится из закрытого хранилища; S3 key и local path не попадают в JSON, ошибки или логи.

Коды загрузки: `400` — некорректные заголовки/hash/length/ZIP; `401/403` — аутентификация/владелец/права; `404` — репорт не найден; `408` — тайм-аут; `409` — конфликт идентификаторов, legacy binding, гонка или откат READY; `413` — слишком большой файл; `415` — не `application/zip`; `500/503` — sanitized ошибка БД/хранилища.

### 0.4. Компактные проверки в списке и идентификация аккаунта (2.5)

`GET /api/admin/reports` сохраняет пагинацию и порядок, но каждый `items[]` дополнительно содержит:

```json
"checks": [
  {
    "role": "reporter",
    "playerUuid": "11111111-1111-4111-8111-111111111111",
    "deliveryStatus": "ACCEPTED",
    "materialsStatus": "PENDING",
    "littlemiceStatus": "pending"
  },
  {
    "role": "reported",
    "playerUuid": "22222222-2222-4222-8222-222222222222",
    "deliveryStatus": "BUSY",
    "materialsStatus": "UNAVAILABLE",
    "littlemiceStatus": null
  }
]
```

Для всей страницы выполняются пакетные запросы report checks, linked LittleMice checks и аккаунтов; N+1 по строкам запрещён. В compact DTO нет `checkId`, файлов, токенов, storage paths и полных ошибок. `deliveryStatus`, `materialsStatus`, `littlemiceStatus` вычисляются той же функцией, что и в карточке. Комбинация `littlemiceStatus: "passed"` и `materialsStatus: "UNAVAILABLE"` означает завершённую проверку без доступного screenshot и запрещена к отображению как готовый материал.

`reporter` и `reported` в списке, карточке и history получают nullable `siteAccountId` и `avatarUrl`. Связь устанавливается только resolver'ом по первичному ключу `user.id = playerUuid`, соответствующему существующей GamerVii/JWT цепочке; поиск по нику запрещён. При подтверждённом аккаунте возвращаются его ID и avatar. При отсутствии связи поля — `null`.

Для `site` в history используется тот же resolved `siteAccountId` в `user_restriction.user_id` и `audit_log.target_user_id`:

- `ok`, включая пустой `items`, — аккаунт разрешён и история успешно прочитана;
- `unavailable` — resolver настроен, но аккаунт не найден или источник недоступен;
- `unconfigured` — механизм сопоставления явно не настроен.

Без подтверждённой связи нельзя возвращать чужую историю или ложное «ограничений нет». История репортов и LibertyBans запрашиваются независимо по игровому UUID. Соответствие `user.id = playerUuid` подтверждено на рабочем входе и сверкой всех 46 UUID из LibertyBans; перенос повторно не выполняется. Для изолированного стенда этапа 6 правило отдельно проверяется на одноразовых тестовых аккаунтах. Сверка действующего сервера описана в `docs/libertybans-production.md`.

### 0.5. Публикация контракта этапа 6 A0 для чатов A/C

**Готовность:** контракт был опубликован до реализации и теперь реализован. Проверены 40 synthetic reports на SQLite/mock и 35 reports на реальном PostgreSQL, включая фильтры до пагинации, compact archive, navigation и независимость history. Общий A+B+C прогон остаётся отдельной непройденной приёмкой.

#### Фильтры, сортировка и пагинация `GET /api/admin/reports`

Все параметры необязательные; запрос только с `page`/`perPage` сохраняет прежний результат и порядок новых сверху.

| Параметр | Контракт |
|---|---|
| `q` | После trim — до 128 символов; пустая строка равна отсутствию фильтра. Case-insensitive substring по `reporter.name`, `reported.name` и текстовому UUID репорта, включая короткий префикс ID. |
| `from` | RFC 3339; `submittedAt >= from`, нижняя граница включительная. |
| `to` | RFC 3339; `submittedAt < to`, верхняя граница исключительная. Если заданы обе границы, требуется `from < to`. |
| `sort` | `desc` по умолчанию или `asc`; первичный ключ `submittedAt`, вторичный `id` в том же направлении. |
| `materials` | `all` по умолчанию, `ready`, `partial`, `unavailable`; см. правила ниже. |
| `archiveStatus` | `PENDING`, `PROCESSING`, `READY`, `FAILED`, `UNAVAILABLE`; отсутствие параметра не фильтрует. |
| `page`, `perPage` | Прежняя пагинация; `perPage` от 1 до 100. |

Все условия объединяются через `AND` и применяются к полной выборке **до** `total`, `totalPages` и пагинации. Неверные даты/диапазон/значения enum и `q` длиннее 128 символов дают `400`. Совпадения вне первой страницы не теряются.

Для `materials` доступность роли вычисляется тем же ownership/mapping правилом, что в карточке: связанный LittleMice check принадлежит участнику и владельцу, имеет `status=passed` и screenshot; файлы не читаются. Ошибка ownership/check not found не считается READY и не подменяется `NOT_REQUESTED`.

- `ready` — READY у обеих ролей;
- `partial` — READY ровно у одной роли;
- `unavailable` — READY ни у одной роли;
- `all` — без фильтра.

Для `archiveStatus=READY` требуются статус `READY` и полная подтверждённая привязка (`recordingId`, key, SHA-256, size, `archive_confirmed_at`); legacy READY исключается. Остальные значения фильтруют по сохранённому статусу.

#### Compact archive в `items[]`

Каждый элемент списка дополнительно возвращает следующий объект; прежний `archiveStatus` сохраняется:

```json
"archive": {
  "status": "READY",
  "ready": true,
  "sizeBytes": 155686
}
```

`ready` вычисляется той же функцией подтверждённой привязки, что в карточке; `sizeBytes` nullable. Storage key, signed URL и local path не возвращаются. Пропавший объект при download остаётся `404`, неготовность — `409`.

#### Navigation `GET /api/admin/reports/{reportId}/navigation`

Endpoint принимает те же `q`, `from`, `to`, `sort`, `materials`, `archiveStatus`, но не `page`/`perPage`, и требует той же human superuser авторизации. Ответ:

```json
{
  "previousId": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "nextId": null
}
```

Previous/next определяются в той же полной отфильтрованной и отсортированной выборке, что список. На границах сосед равен `null`. Если текущий репорт не входит в выборку, оба ID равны `null`; несуществующий `reportId` даёт `404`, неверные параметры — `400`.

#### Независимость history

У `reports` в history появляются те же `status`/`message`, что у `site` и `libertybans`: `ok` либо `unavailable`. Ошибка чтения одной истории или одной стороны не отменяет успешные данные других источников и другой стороны; `unavailable` никогда не отображается как пустая история.

## 1. Общие правила

- Все UUID в путях и JSON — canonical lowercase UUID с дефисами, например `bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb`.
- `submittedAt` — момент подачи команды в RFC 3339, сериализуется в UTC (`Z`). `recordTick` — необязательный неотрицательный `int64`; `null` означает, что тик записи недоступен.
- `map`, `mode`, `reason`, имена и команды участников сохраняются как снимок на момент жалобы.
- UUID автора и цели должны различаться.
- Service endpoints требуют `Authorization: Bearer <service token>`. Обычный JWT пользователя, даже `superuser`, получает `403`. Единственное исключение — scoped `svca_…` credential, который принимается только двумя PUT архива по правилам раздела 0.
- Admin endpoints требуют JWT существующего активного human `superuser`. Service token к ним не подходит. Группа LuckPerms `admin` здесь не проверяется и доступа не даёт.
- Service token авторизуется по своему `systemName`: повтор от rotated token той же службы допустим, чужой `systemName` получает `403`. В API не возвращаются `serviceTokenId`, сам токен, `pushUrl`, S3-ключ архива и stacktrace.
- Ошибки используют существующий формат backend'а:

```json
{
  "error": "краткое описание",
  "problem": {
    "status": 409,
    "title": "Conflict",
    "detail": "краткое описание"
  }
}
```

## 2. Сохранить жалобу до получения материалов

### `POST /api/reports`

Создание не требует LittleMice check ID, скриншотов, лога, контроллера или архива. Backend атомарно создаёт жалобу и две строки проверок со статусом `NOT_REQUESTED`.

Обезличенный пример (все данные синтетические):

```http
POST /api/reports
Authorization: Bearer <SERVICE_TOKEN>
Content-Type: application/json

{
  "reportId": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
  "matchId": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "reporter": {
    "uuid": "11111111-1111-4111-8111-111111111111",
    "name": "ReporterSyn",
    "team": "red"
  },
  "reported": {
    "uuid": "22222222-2222-4222-8222-222222222222",
    "name": "ReportedSyn",
    "team": "blue"
  },
  "map": "synthetic-arena",
  "mode": "synthetic-duel",
  "reason": "synthetic suspicion",
  "submittedAt": "2027-01-01T12:00:00Z",
  "recordTick": 10020
}
```

Ответ `200` (и для нового создания, и для идентичного повтора):

```json
{
  "id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
  "matchId": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "submittedAt": "2027-01-01T12:00:00Z",
  "recordTick": 10020,
  "archiveStatus": "PENDING",
  "checks": [
    {
      "role": "reporter",
      "playerUuid": "11111111-1111-4111-8111-111111111111",
      "checkId": null,
      "deliveryStatus": "NOT_REQUESTED",
      "failureReason": null,
      "updatedAt": "2027-01-01T12:00:01Z"
    },
    {
      "role": "reported",
      "playerUuid": "22222222-2222-4222-8222-222222222222",
      "checkId": null,
      "deliveryStatus": "NOT_REQUESTED",
      "failureReason": null,
      "updatedAt": "2027-01-01T12:00:01Z"
    }
  ]
}
```

Порядок элементов `checks` не является контрактом; клиент выбирает элемент по `role`.

### Идемпотентность

- `reportId` назначает плагин один раз и использует при всех повторах.
- Повтор с теми же неизменяемыми полями возвращает существующую жалобу и не создаёт проверки заново.
- Одновременные идентичные запросы также дают одну жалобу и ровно две строки проверок. Это обеспечено первичным ключом и `INSERT ... ON CONFLICT DO NOTHING` в транзакции.
- Тот же `reportId` с другим матчем, участником, ником, командой, картой, режимом, причиной или временем получает `409 Conflict`; исходная запись не перезаписывается. Отличающийся непустой `recordTick` также даёт `409`.
- Если creation был отправлен с `recordTick: null`, его повтор остаётся идемпотентным даже после отдельного сохранения тика и не очищает уже известный тик.
- Повтор не сбрасывает уже сохранённые delivery results и состояние архива.

### `PUT /api/reports/{reportId}/record-tick`

Позволяет сохранить тик, который стал доступен после обязательного раннего creation. Тело — `{"recordTick": 10020}` (неотрицательный `int64`), ответ — `reportId`, `recordTick`, `updatedAt`.

Первый non-null тик фиксируется атомарно. Идентичный retry возвращает `200`, другой тик — `409`. Endpoint не меняет участников, причину, delivery results или архив. Это позволяет не задерживать сохранение жалобы ради ответа игрового сервера о записи.

## 3. Зафиксировать результат проверки одного участника

### `PUT /api/reports/{reportId}/checks/{role}/delivery`

`role` — ровно `reporter` или `reported`. Вызовы для двух ролей независимы: ошибка одного не блокирует сохранение результата другого.

```http
PUT /api/reports/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb/checks/reporter/delivery
Authorization: Bearer <SERVICE_TOKEN>
Content-Type: application/json

{
  "status": "ACCEPTED",
  "checkId": "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
  "failureReason": null
}
```

Ответ `200` — `ReportCheckDeliveryResponse` с полями `role`, `playerUuid`, `checkId`, `deliveryStatus`, `failureReason`, `updatedAt`.

### Соответствие статусам API 0.5

| `status` | `checkId` | Семантика для этапа 3.2 |
|---|---|---|
| `ACCEPTED` | обязателен | Check создан и отправлен именно этому клиенту. Это **не** готовность материалов. |
| `BUSY` | запрещён | Текущий запрос не получил ID; чужой ID уже выполняющейся проверки нельзя сохранять. |
| `SEND_FAILED` | обязателен | ID своего запроса уже получен, но отправка клиенту завершилась ошибкой; сохранить тот же ID и причину. |
| `INVALID_PLAYER`, `PLAYER_NOT_FOUND`, `NOT_CONFIGURED`, `CONTROLLER_ABSENT` | запрещён | Проверка не создана/не отправлена; жалоба всё равно остаётся сохранённой. |
| `BACKEND_ERROR`, `INVALID_RESPONSE`, `PLAYER_LEFT`, `SHUTTING_DOWN`, `TIMEOUT`, `CONTROLLER_ERROR` | опционален | Указывать ID только если он уже получен именно для этого запроса; иначе `null`. |
| `PROTOCOL_ERROR` | опционален | Сохранить собственный ID, если wrapper его достоверно вернул; иначе `null`. Не подбирать ID по времени или последней проверке. |

Дополнительные гарантии backend'а:

- При непустом `checkId` запись LittleMice должна существовать, её `playerUuid` должен совпасть с участником этой роли, а сам ID может быть связан только с одной парой `(report, role)`.
- Первый non-`NOT_REQUESTED` результат фиксируется атомарно. Идентичный retry возвращает `200`.
- Конфликтующий или опоздавший результат после фиксации получает `409` и не затирает сохранённые `status`, `checkId` и `failureReason`.
- Нельзя изменить `BUSY` на поздний `ACCEPTED` той же строки. Если транспорту нужен новый запрос проверки, это отдельный жизненный цикл, а не молчаливая перезапись текущей жалобы.
- `failureReason` — короткое sanitized пояснение без токенов, ключей и stacktrace.

Пример ошибки после получения собственного ID:

```json
{
  "status": "SEND_FAILED",
  "checkId": "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
  "failureReason": "synthetic send failure"
}
```

## 4. Независимое состояние архива

### `PUT /api/reports/{reportId}/archive`

Этот JSON endpoint больше не назначает объект и не устанавливает `READY`. Он принимает только:

```json
{
  "status": "PROCESSING",
  "error": null,
  "storageKey": null
}
```

Допустимы `PROCESSING`, `FAILED` и `UNAVAILABLE` с `storageKey: null`. `PENDING` остаётся начальным состоянием при создании. `READY`, `PENDING` через этот PUT и любой непустой `storageKey` получают `400`. Подтверждённый `READY` нельзя откатить поздним `FAILED`/`PROCESSING` — `409`.

Загрузка файла, серверная генерация ключа, подтверждение `READY` и скачивание описаны в разделе 0. `ReportArchiveResponse.ready === true` возможен только при полной подтверждённой привязке. Legacy `READY` без `archive_confirmed_at` возвращается с `ready: false` и sanitized ошибкой привязки; его объект не выдаётся.

## 5. Admin-чтение жалобы и материалов

### `GET /api/admin/reports?page=1&perPage=20`

Возвращает `items`, `total`, `page`, `perPage`, `totalPages`. `perPage` ограничен диапазоном 1–100. Элемент содержит ID матча, время, карту, режим, причину, снимки обоих участников, `archiveStatus`, compact `archive` и compact `checks` для обеих ролей. Глобальные фильтры, сортировка и navigation опубликованы в разделе 0.5. Поля compact checks/archive и nullable `siteAccountId`/`avatarUrl` описаны в разделах 0.4–0.5. Статусы загружаются пакетно для всей страницы той же функцией, что и в карточке; файлы, storage keys и полные ошибки в список не входят.

### `GET /api/admin/reports/{reportId}`

Возвращает полную карточку `ReportResponse`: `id`, `matchId`, `submittedAt`, `recordTick`, `map`, `mode`, `reason`, `reporter`, `reported`, `checks`, `archive`, `createdAt`, `updatedAt`. Участники дополнительно содержат nullable `siteAccountId` и `avatarUrl`, заполненные только после подтверждённого resolve по `user.id = playerUuid`.

Для каждой проверки:

- `deliveryStatus` и `failureReason` — результат вызова 0.5, сохранённый этапом 3.2;
- `materialsStatus` — независимое фактическое состояние записи LittleMice;
- `littlemiceStatus` — текущий статус существующей записи LittleMice;
- `littlemiceUrl`, `screenshotUrl`, `screenshot2Url`, `logUrl` — относительные admin-ссылки только после проверки принадлежности.

Значения `materialsStatus`:

| Значение | Условие |
|---|---|
| `NOT_REQUESTED` | Ещё нет delivery result и нет `checkId`. |
| `PENDING` | Связанная запись LittleMice существует и ожидает материалы. |
| `READY` | LittleMice имеет статус `passed` и screenshot. |
| `FAILED` | LittleMice завершился ошибкой/timeout либо не произвел материалы. |
| `UNAVAILABLE` | Для терминального результата нет ID, запись не найдена, неполная либо принадлежит другому UUID. |

Backend повторно сверяет `playerUuid`-linked LittleMice check с участником репорта. При mismatch ссылки на материалы скрываются, а в `materialsError` появляется sanitized пояснение. Готовность не вычисляется из `ACCEPTED`.

## 6. История обоих участников

### `GET /api/admin/reports/{reportId}/history`

Ответ `ReportHistoryResponse`:

```json
{
  "reportId": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
  "reporter": {
    "player": {
      "uuid": "11111111-1111-4111-8111-111111111111",
      "name": "ReporterSyn",
      "team": "red",
      "role": "reporter",
      "siteAccountId": "11111111-1111-4111-8111-111111111111",
      "avatarUrl": "https://avatars.test/reporter.png"
    },
    "reports": {"status": "ok", "items": []},
    "site": {"status": "ok", "items": [], "message": "Site restriction history loaded"},
    "libertybans": {
      "status": "unconfigured",
      "items": [],
      "message": "LibertyBans provider is not configured; verify the installed version and schema before enabling it"
    }
  },
  "reported": {
    "player": {
      "uuid": "22222222-2222-4222-8222-222222222222",
      "name": "ReportedSyn",
      "team": "blue",
      "role": "reported",
      "siteAccountId": null,
      "avatarUrl": null
    },
    "reports": {"status": "ok", "items": []},
    "site": {"status": "unavailable", "items": [], "message": "Site account could not be resolved for this player UUID"},
    "libertybans": {
      "status": "unavailable",
      "items": [],
      "message": "LibertyBans history is temporarily unavailable"
    }
  }
}
```

Источники независимы:

- `reports.items` — до 100 прежних жалоб по UUID участника, отсортированных по `submittedAt` убыванию. Текущая жалоба исключается. Поля: `source: "report"`, `id`, `matchId`, `submittedAt`, `map`, `mode`, `reason`, `role`, `otherPlayerUuid`, `otherPlayerName`.
- `site.items` — ограничения сайта из `user_restriction`, дополненные событиями `admin.user.restriction_granted` и `admin.user.restriction_revoked` из audit log. Поля включают `restrictionKey`, `state` (`active`, `revoked`, `unknown`), `reason`, `grantedAt`, `revokedAt`, `revocationReason`. Активная таблица имеет приоритет для текущего состояния. Для выборки используется подтверждённый `siteAccountId`. При неразрешённом аккаунте источник не возвращает `ok`.
- `libertybans.items` — наказания провайдера с `source: "libertybans"`, `id`, `punishmentType`, `state`, `reason`, `createdAt`, `expiresAt`, `revokedAt`. Даты nullable, если источник их не знает.

Статус источника LibertyBans обязательно отличать от содержимого:

- `ok` + `items: []` — источник ответил, истории нет;
- `ok` + непустой `items` — источник ответил, есть записи;
- `unavailable` — источник настроен, но запрос завершился ошибкой или превысил 5 секунд; это не пустая история;
- `unconfigured` — провайдер LibertyBans не настроен.

Рабочий бэкенд выбирает PostgreSQL-провайдер при заданном `LIBERTYBANS_DATABASE_URL`. Без настройки источник имеет статус `unconfigured`. Чтение идёт через `reporting.player_history` в отдельной БД LibertyBans 1.2.0-M1, до 100 записей на UUID в порядке убывания времени и ID. Типы — BAN, MUTE, WARN и KICK. Состояния — `active`, `expired`, `revoked` и `completed` для кика. У бессрочных записей `expiresAt` равен null. Точный момент снятия в этом представлении отсутствует, поэтому `revokedAt` равен null. При прошедшем сроке отображается `expired`, даже если наказание могло быть снято раньше. Наказания только по IP не приписываются аккаунту. См. `docs/libertybans-production.md`.

## 7. Миграция и ограничения этапа 2

- Миграция `m20270101_000001_create_player_report_tables` создаёт `player_report` и `player_report_check` для PostgreSQL и SQLite.
- `m20270101_000002_add_player_report_archive_binding_columns` добавляет `recording_id`, `archive_sha256`, `archive_size_bytes` и `archive_confirmed_at`; `m20270101_000003_create_report_archive_uploader_table` создаёт scoped upload credentials с owner index и уникальным token prefix.
- Уникальны `player_report.id`, пара `(report_id, player_role)` и непустой `check_id`; добавлены индексы истории по обоим UUID, матчу и recording.
- SQLite проверен реальными интеграционными тестами. SQL создания сверено для PostgreSQL и SQLite unit-тестом; живой изолированный PostgreSQL на этапе 2 не поднимался.
- LibertyBans использует отдельный PostgreSQL-провайдер при заданном `LIBERTYBANS_DATABASE_URL`; без настройки источник остаётся `unconfigured`. Подключение и схема описаны в `docs/libertybans-production.md`.
