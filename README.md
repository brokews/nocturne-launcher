# NOCTURNE

Minecraft Java Edition launcher в эстетике тёмного готического фэнтези.
Rust + Tauri 2 в основе, React + TypeScript в интерфейсе. Windows 10 и Windows 11.

---

## Что это

NOCTURNE — самостоятельный лаунчер, а не оболочка над официальным. Вся системная работа
выполняется в Rust: загрузка метаданных Mojang, установка версий и библиотек, проверка
контрольных сумм, распаковка native-библиотек, поиск Java, сборка командной строки JVM,
запуск игры и потоковая передача её консоли, аккаунты, профили, моды, резервные копии, логи.

React-слой отвечает только за отображение и взаимодействие и общается с Rust через
типизированный набор команд Tauri (`src-tauri/src/commands.rs` ↔ `src/lib/ipc.ts`).

---

## Состояние проекта

Проект в разработке. Ниже — честное разделение того, что реализовано в коде, и того,
что требует действий с вашей стороны или ещё не готово.

### Реализовано в коде

| Область | Что сделано |
| --- | --- |
| Метаданные | Официальный `version_manifest_v2.json`, кэш на 30 минут, офлайн-фолбэк |
| Установка | Клиент, библиотеки, native-библиотеки, asset index и все объекты ассетов |
| Проверка | SHA-1 каждого файла, полная проверка установленной версии, восстановление |
| Загрузка | Параллельные загрузки, повторы, отмена задачи, прогресс и скорость в событиях |
| Загрузчики | Vanilla, Fabric, Quilt (meta API), Forge, NeoForge (официальный installer через Java) |
| Запуск | Полная подстановка аргументов, classpath, log4j config, `-Xmx/-Xms`, JVM-аргументы профиля |
| Java | Поиск установленных рантаймов, проверка версии, установка официального рантайма Mojang |
| Аккаунты | Microsoft (device code → XBL → XSTS → Minecraft Services), offline-профили |
| Профили | Изолированные папки игры, клонирование, индивидуальные RAM/JVM/аргументы |
| Моды | Чтение метаданных из jar (`fabric.mod.json`, `mods.toml`, `mcmod.info`), вкл/выкл, импорт |
| Modrinth | Поиск модов/паков/шейдеров, фильтры по версии и загрузчику, установка с зависимостями |
| Скины | Локальный предпросмотр (3D на canvas), импорт PNG, официальная загрузка скина |
| Резервные копии | ZIP-архивы профиля, хранение с лимитом, восстановление без перезаписи |
| Логи | Живая консоль, файлы сессий, фильтр, экспорт, редакция токенов |
| Error Helper | Разбор распространённых ошибок: Java, память, моды, mixin, драйвер, сессия, сеть |
| Фоны | Своё изображение или GIF, масштаб, режим, затемнение, размытие, сброс |
| Звуки | Синтез через Web Audio, громкость, отключение |
| Настройки | Все параметры сохраняются в `settings.json` и применяются сразу |

### Требует вашего действия

- **Microsoft-вход.** Нужен бесплатный Azure-приложение (публичный клиент). Инструкция ниже.
- **Сборка.** Готовый установщик собирается в GitHub Actions (см. ниже): Windows-сборку
  невозможно выполнить на телефоне.
- **Обновления.** Механизм готов, но манифест обновлений вы размещаете сами: до этого
  раздел показывает «источник не настроен».

### Осознанно не реализовано

- **Experimental Clients** (альтернативный клиент Minecraft на Rust) — исследование в
  `docs/EXPERIMENTAL-CLIENTS.md`. Ничего не установлено и не заявлено как работающее.
- **Заявка на официальный лицензионный вход без Azure-приложения** невозможна: Microsoft
  требует client id приложения, которое вы регистрируете сами.

---

## Требования

- Windows 10 x64 или Windows 11
- WebView2 (есть в Windows 11; в Windows 10 установщик его подтянет)
- Java — NOCTURNE найдёт установленную или поставит официальный рантайм Mojang
- Для сборки из исходников: Rust (stable) и Node.js 20+

---

## Сборка

### Вариант 1. GitHub Actions (рекомендуется)

Workflow `.github/workflows/build.yml` собирает приложение на `windows-latest` при каждом
push в `main`, а также вручную (`workflow_dispatch`).

1. Откройте вкладку **Actions** → **build** → последний запуск.
2. Скачайте артефакт **nocturne-windows**.
3. Внутри: `NOCTURNE_0.1.0_x64-setup.exe` (установщик NSIS) и `nocturne.exe`.

Иконка приложения генерируется из `assets/branding/app-icon.svg` шагом `npm run icons`,
поэтому в репозитории не нужны бинарные файлы. Зависимости ставятся через `npm ci`, если
в репозитории есть `package-lock.json`, иначе через `npm install`; версии в `package.json`
закреплены точно, чтобы сборка не зависела от момента запуска.

Последняя проверенная сборка — запуск `46918440836` (job `143592853804`, 12 мин 55 с):
артефакт `nocturne-windows` содержит `NOCTURNE_0.1.0_x64-setup.exe` и `nocturne.exe`.
История запусков и разбор падений — в [TESTING.md](docs/TESTING.md).

### Вариант 2. Локально на Windows

```powershell
npm install
npm run icons        # создаёт src-tauri/icons из SVG
npm run tauri build  # установщик в src-tauri/target/release/bundle/nsis
```

Режим разработки: `npm run tauri dev`.

---

## Microsoft-вход: настройка

NOCTURNE не спрашивает пароль Microsoft и не хранит его. Используется официальный
device-code flow, для которого нужно ваше собственное Azure-приложение:

1. Откройте <https://portal.azure.com> → **Microsoft Entra ID** → **App registrations** → **New registration**.
2. Имя: `NOCTURNE`. Supported account types: **Personal Microsoft accounts** (или «accounts in any
   organizational directory and personal accounts»).
3. Redirect URI не нужен. После создания скопируйте **Application (client) ID**.
4. **Authentication** → **Allow public client flows** → **Yes** → Save.
5. В лаунчере: **Аккаунты** → вставьте client id → **Сохранить** → **Войти через Microsoft**.

Client secret **не нужен** и не должен создаваться. Client id не является секретом, но не
публикуйте его в чужих сборках. Пароль Microsoft лаунчер не увидит никогда.

---

## Где хранятся данные

| Что | Путь |
| --- | --- |
| Настройки, профили, аккаунты | `%APPDATA%\app.nocturne.launcher\` |
| Изолированные папки профилей | `%APPDATA%\app.nocturne.launcher\profiles\` |
| Логи | `%APPDATA%\app.nocturne.launcher\logs\` |
| Резервные копии | `%APPDATA%\app.nocturne.launcher\backups\` |
| Minecraft | по умолчанию `%APPDATA%\.minecraft` (меняется в настройках) |

---

## Структура проекта

```
src/                 React + TypeScript
  components/        дизайн-система: панели, кнопки, поля, скин-рисульщик, фон
  pages/             девять экранов лаунчера
  lib/               ipc.ts (мост к Rust), типы, i18n, звук, форматирование
  state/             единое состояние приложения
  styles/            токены и глобальные стили
src-tauri/           Rust
  src/mc/            метаданные, загрузка, установка, запуск, загрузчики
  src/*.rs           java, accounts, profiles, mods, modrinth, backup, logs, diagnostics, skins, updater
  capabilities/      разрешения окна
assets/              брендинг и ресурсы
docs/                архитектура, безопасность, ограничения, исследование
```

---

## Документация

- [**Как запустить на компьютере: пошаговый гайд**](docs/RUN-GUIDE.md)
- [Архитектура](docs/ARCHITECTURE.md)
- [Безопасность](docs/SECURITY.md)
- [Ограничения и планы](docs/LIMITATIONS.md)
- [Experimental Clients: исследование](docs/EXPERIMENTAL-CLIENTS.md)
- [Отчёт о тестировании](docs/TESTING.md)
- [Участие в разработке](CONTRIBUTING.md)

---

## Лицензия

MIT. См. [LICENSE](LICENSE).

NOCTURNE не связан с Mojang Studios или Microsoft. Minecraft — торговая марка Mojang Studios.
Лаунчер не обходит лицензирование и не распространяет файлы игры: всё загружается с
официальных серверов Mojang в вашу собственную установку.
