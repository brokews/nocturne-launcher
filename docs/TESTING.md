# Отчёт о тестировании

Документ фиксирует, что действительно проверено, а что нет. Он обновляется по мере
проверок; ничего здесь не заявлено «пройденным» без фактического запуска.

## Окружение проверки

Разработка велась без локального Windows-компьютера и без возможности запустить Rust или
Java. Поэтому проверки разделены на те, что выполнимы автоматически (CI на `windows-latest`
и сборка интерфейса), и те, что требуют запуска на машине с Windows.

## Выполнено

| Проверка | Способ | Результат |
| --- | --- | --- |
| Сборка интерфейса (TypeScript strict + Vite) | `npm run build` в среде публикации превью | Успешно |
| Установка зависимостей | `npm install` / `npm ci` | Успешно |
| Генерация иконки из SVG | `npm run icons` | Успешно в CI до сборки |
| Сборка Rust и Tauri (release, NSIS) | `npm run tauri build` в GitHub Actions, job 143592853804 | Успешно, 12 мин 55 с |
| Установщик NSIS | `tauri_bundler` → `bundle/nsis/NOCTURNE_0.1.0_x64-setup.exe` | Собран, 2 607 831 байт |
| Артефакт `nocturne-windows` | `actions/upload-artifact@v4` | Загружен, 2 файла, 5 870 776 байт |

Ссылка на успешный запуск: `github.com/brokews/nocturne-launcher/actions/runs/46918440836`.
Внутри артефакта `nocturne-windows.zip`: `NOCTURNE_0.1.0_x64-setup.exe` и `nocturne.exe`.

## История сборок и причины падений

| Запуск | Итог | Настоящая причина | Что исправлено |
| --- | --- | --- | --- |
| 56ea018 | Ошибка на шаге «Install Node» | `setup-node` с `cache: npm` требует lockfile, а `package-lock.json` в репозитории нет | Шаг кеширования npm убран |
| b848bcb | Ошибка в «Build NOCTURNE», 8 мин 05 с | Ошибки компиляции Rust: `E0308` (stdout и stderr в одном массиве кортежей в `mc/launch.rs`), `E0599` (`App::manage` без импорта `tauri::Manager` в `lib.rs`), `E0382` | Обобщённая функция `pump_pipe` вместо массива, импорт `Manager`, копия пути в `spawn_blocking` |
| 750968d | Ошибка в «Build NOCTURNE», 7 мин 38 с | `E0382`: `target` перемещался в замыкание `spawn_blocking`, а затем использовался в `InstallResult` (`mc/install.rs`) | Путь клонируется перед замыканием; убран неиспользуемый импорт в `mods.rs` |
| 0468714 | Успешно, 12 мин 55 с | — | Версии зависимостей закреплены, установка `npm ci`/`npm install` по наличию lockfile |

## Не проверено (требует Windows-машины с запуском)

Эти пункты помечены как непроверенные намеренно: утверждать обратное было бы неправдой.

- Запуск приложения и отрисовка окна (WebView2, drag-region, размеры).
- Реальная установка версии Minecraft и запуск игры.
- Вход Microsoft (нужен client id и ваша учётная запись).
- Установка Forge/NeoForge через их installer.
- Загрузка и применение скина.
- Резервное копирование и восстановление на реальных мирах.
- Поведение при отмене загрузки в середине установки.

## Как проверить самому

1. Скачайте артефакт сборки и запустите `NOCTURNE_0.1.0_x64-setup.exe`.
2. Главная: нажмите **Играть**. Лаунчер предложит создать профиль, затем скачает версию.
3. Прогресс должен идти рядом с кнопкой **Играть**; отмена — кнопка в разделе «Версии».
4. После установки **Играть** запускает игру, консоль появляется в разделе «Логи».
5. «Настройки → Java»: список найденных рантаймов; при отсутствии — установка от Mojang.
6. «Версии → Проверить файлы»: должно показать `0` повреждённых на свежей установке.
7. «Резервные копии → Создать копию», затем «Восстановить» (файлы не перезаписываются).

Если что-то расходится с ожиданием — приложите лог из раздела «Логи» и опишите шаги.


## Проверки после аудита

### Сборки

Все проверки выполняются только в GitHub Actions на `windows-latest`: в среде разработки нет
ни Rust, ни Java, ни Windows. Каждый пакет правок отправлялся в `main`, чтобы проверить именно
его, а не предыдущее состояние.

| Коммит | Итог | Что показал прогон |
| --- | --- | --- |
| `05c89b9` | Ошибка, 2 мин 50 с | `E0277` и `E0597`: асинхронная команда `java_requirement` возвращала `u32`, а Tauri 2 требует `Result`. Исправлено в следующем коммите |
| `8de713b` | Успешно, 7 мин 54 с | `cargo test --lib` (35 тестов), `npm run build` (`tsc --noEmit` + Vite), `tauri build` с NSIS, артефакт загружен |
| `8955db5` | Ошибка, 2 мин 58 с | 37 тестов прошли, 2 моих собственных теста в `secrets.rs` упали на неверных ожиданиях (`assert` про число разделителей). Исправлено в следующем коммите |

### Автоматические тесты

Добавлены вместе с исправлениями; запускаются шагом «Run Rust unit tests» в каждой сборке.

| Файл | Тест | Что проверяет |
| --- | --- | --- |
| `paths.rs` | `keeps_unicode_spaces_and_dots_in_file_names` | «Мод с пробелом.jar» сохраняет имя |
| `paths.rs` | `refuses_names_that_are_really_paths` | `..`, `mods/x.jar`, `C:\...`, NUL отклоняются |
| `paths.rs` | `sanitizes_characters_windows_forbids` | `?<>` заменяются, хвостовая точка убирается, `CON.jar` префиксуется |
| `paths.rs` | `refuses_to_leave_the_managed_directory` | `..` и `mods/../../x` не выходят из каталога |
| `paths.rs` | `recovers_the_last_good_copy_after_corruption` | испорченный JSON восстанавливается из `.bak`, порча отодвигается |
| `paths.rs` | `reports_a_missing_file_instead_of_inventing_one` | отсутствующий файл — ошибка, а не пустые данные |
| `mc/install.rs` | `keeps_one_download_per_destination_and_prefers_checksums` | одна загрузка на путь, приоритет у записи с SHA-1 |
| `mc/install.rs` | `loader_version_uses_the_inherited_minecraft_jar` | Fabric-версия берёт jar родителя |
| `mc/install.rs` | `own_jar_wins_over_the_parent_jar` | собственный jar важнее родительского |
| `mc/install.rs` | `metadata_without_a_jar_is_not_an_installation` | JSON без jar → `complete = false` |
| `mc/install.rs` | `installed_jar_follows_inherits_from_without_the_network` | jar находится по цепочке на диске |
| `mc/install.rs` | `natives_are_extracted_into_the_target_directory` | распаковка нативов |
| `mc/install.rs` | `natives_respect_extraction_exclusions` | `extract.exclude` соблюдается |
| `mc/install.rs` | `recognises_loader_ids_in_both_layouts` | `1.20.1-forge-47.2.0`, `fabric-loader-0.16.9-1.21.4`, OptiFine |
| `mc/launch.rs` | `prepared_loader_launch_uses_the_parent_jar` | classpath с jar родителя, главный класс загрузчика, отказ при отсутствующей библиотеке |
| `mc/launch.rs` | `substitutes_placeholders_and_strips_duplicate_memory_flags` | `${auth_player_name}`, вычищение `-Xmx/-Xms` из пользовательских аргументов |
| `mc/launch.rs` | `splits_legacy_arguments_with_quotes` | кавычки в `minecraftArguments` |
| `mc/launch.rs` | `windows_command_line_length_is_checked` | порог 32 000 символов |
| `backup.rs` | `backup_and_restore_round_trip` | копия с Unicode-именем, список, восстановление, манифест |
| `backup.rs` | `restore_keeps_existing_files_unless_overwrite_is_asked_for` | без перезаписи файл цел, с перезаписью заменяется |
| `backup.rs` | `refuses_archives_that_are_not_nocturne_backups` | архив без манифеста отклоняется |
| `backup.rs` | `pruning_keeps_the_newest_backups_per_profile` | очистка оставляет заданное число |
| `java.rs` | `picks_the_closest_runtime_that_is_new_enough` | ближайшая версия не ниже требуемой |
| `java.rs` | `chooses_java_from_minecraft_generation` | Java 8/17/21/25 для поколений версий |
| `secrets.rs` | `target_names_are_unique_per_account_and_kind` | имена в хранилище уникальны |
| `secrets.rs` | `target_names_cannot_escape_the_store_namespace` | имя не является путём |
| `updater.rs` | `compares_versions_numerically` | сравнение версий |
| `updater.rs` | `refuses_plain_http_sources` | HTTP и `file://` отклоняются |
| `updater.rs` | `refuses_a_manifest_without_a_usable_checksum` | пустая и неверная SHA-256 отклоняются |

### Чего эти тесты не проверяют

Тесты работают на логике и на временных каталогах. Они не запускают Java, не ходят в сеть и не
открывают окно, поэтому по-прежнему непроверенным остаётся:

- реальная установка версии Minecraft и запуск игры (в том числе 1.21.x и старая 1.7.10);
- установка Forge и NeoForge их установщиком;
- вход Microsoft (нужен Azure client id) и вход Ely.by (нужна учётная запись);
- запись и чтение токенов в Windows Credential Manager на живой машине;
- восстановление резервной копии на реальном мире;
- отмена загрузки в середине установки.

Проверить это можно только на Windows-компьютере; шаги — в разделе «Как проверить самому» выше.
