# Как собрать LumaCue

Для Windows x64 нужны CPython 3.14 x64 с Tcl/Tk, .NET Framework 4.8 с компилятором csc.exe, WebView2 Runtime и доступ к PyPI и NuGet. Для проверки в браузере установи Chrome в стандартный каталог Windows.

Скачай исходники и запусти из корня проекта в PowerShell

~~~powershell
py -3.14 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements-dev.txt
.\.venv\Scripts\python.exe build_panel.py
.\.venv\Scripts\python.exe notices.py
.\.venv\Scripts\python.exe -m unittest discover -s tests -v
.\.venv\Scripts\python.exe -m PyInstaller --noconfirm lumacue.spec
.\.venv\Scripts\python.exe tests/tools/check_packaged.py
~~~

Для сборки двойным щелчком используй build.bat. Готовый файл появится в dist/LumaCue.exe. Для запуска из исходников после сборки панели используй launch.bat. Если LumaCue уже запущена, заверши её перед проверкой собранного EXE.

## Как устроен проект

- lumacue.pyw запускает локальный сервер, значок в трее и обработку очереди.
- media_catalog.py считывает сведения о воспроизведении из Windows. song_requests.py обрабатывает события и паузу.
- control_room.py и preferences.py отвечают за интерфейс и настройки.
- now-playing-lyrics.html отображает виджет OBS. Для проверки используй тестовые строки и собственные изображения.
- desktop/Panel.cs и TearinBridge/panel.js связывают приложение с панелью. desktop/Tray.cs отвечает за меню в трее.
- updater.py получает сведения о выпуске и загружает EXE. desktop/Upgrade.cs проверяет и заменяет файл после выхода.

При изменении кода приложи описание сценария, результат до и после правки и способ проверки. Не включай в коммит настройки, профили браузера или ключи ботов.

## Выпуск

Для своей сборки укажи собственный REPO в updater.py, чтобы последующие обновления приходили из твоего репозитория. Подними VERSION в формате X.Y.Z, обнови CHANGELOG.md, запусти тесты и собери EXE. Привяжи стабильный выпуск vX.Y.Z к проверенному коммиту. Загрузи файл под именем LumaCue.exe, контрольную сумму и уведомления о лицензиях. Перед публикацией сверь digest с локальной сборкой. Если приложение загрузило файл с ошибкой, обновление остановится до замены установленного EXE.
