# Как собрать LumaCue

Для Windows x64 установи стабильный Rust, инструменты сборки MSVC с Windows SDK либо LLVM-MinGW с целью x86_64-pc-windows-gnullvm. Для окон нужен Microsoft Edge WebView2 Runtime.

Из корня проекта запусти **build.bat**. Он проверит Rust-тесты и соберёт один файл dist/LumaCue.exe. Перед заменой работающей сборки закрой её через трей. **launch.bat** собирает и запускает приложение с профилем из dist.

~~~powershell
cargo test --locked --release
cargo build --locked --release
~~~

## Как устроен проект

- src/main.rs и src/server.rs запускают сервер OBS и принимают сообщения ботов.
- src/media.rs читает Windows SMTC в фоне. src/queue.rs управляет очередью, паузой и возвратом музыки.
- src/profile.rs читает settings.ini. src/defaults.json и src/controls.json задают параметры и элементы управления.
- src/desktop.rs отвечает за трей и окна WebView2. src/settings.html содержит интерфейс. src/tearin.js подключает TearinBridge/panel.js к встроенной панели.
- now-playing-lyrics.html отображает виджет OBS. src/update.rs загружает и устанавливает релизы.

Python и C# в корне и desktop относятся к версии 1.4.x и её тестам. Тесты браузерного виджета в tests/widget.js и tests/tearin.js используют старый тестовый сервер. Для них нужны зависимости из requirements-dev.txt и Chrome.

При изменении кода приложи описание сценария, результат до и после правки и способ проверки. Не включай в коммит настройки, профили браузера или ключи ботов.

## Выпуск

Для своей сборки укажи свой адрес репозитория в src/main.rs и адрес API в src/update.rs, чтобы последующие обновления приходили из твоего репозитория. Подними version в Cargo.toml и обнови Cargo.lock в формате X.Y.Z, обнови CHANGELOG.md, запусти тесты и собери EXE. Привяжи стабильный выпуск vX.Y.Z к проверенному коммиту. Загрузи файл под именем LumaCue.exe, контрольную сумму и уведомления о лицензиях. Перед публикацией сверь digest с локальной сборкой. Если приложение загрузило файл с ошибкой, обновление остановится до замены установленного EXE.
