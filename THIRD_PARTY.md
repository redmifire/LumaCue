# Лицензии и происхождение

MIT в [LICENSE](LICENSE) применяется к собственному коду LumaCue. У компонентов Windows и библиотек свои условия. При публикации своей сборки приложи их уведомления.

## Версия 1.5.0

Версии Rust-библиотек зафиксированы в [Cargo.lock](Cargo.lock). Для окон используются tao и wry с Microsoft WebView2, для трея — tray-icon, для медиасессий — windows, для параллельной обработки — rayon. Зависимости и указанные авторами лицензии можно проверить через cargo metadata --locked --format-version 1. При сборке LLVM-MinGW загрузчик WebView2 берётся из webview2-com-sys и встраивается в EXE.

## Версии 1.4.x и их тесты

| Компонент | Назначение | Условия |
| --- | --- | --- |
| [CPython](https://docs.python.org/3/license.html), Tcl/Tk | Среда исполнения и интерфейс | PSF и лицензии Tcl/Tk |
| [PyWinRT](https://github.com/pywinrt/pywinrt) | Доступ к Windows Media Control | MIT |
| [Flask](https://github.com/pallets/flask), Werkzeug, Jinja, Click, ItsDangerous, MarkupSafe, Blinker | Сервер виджета | BSD |
| [Flask-CORS](docs/Flask-Cors-LICENSE.txt) | Доступ к виджету | MIT |
| [Certifi](https://github.com/certifi/python-certifi) | Корневые сертификаты Mozilla для проверки обновлений | MPL 2.0 |
| [Pillow](https://github.com/python-pillow/Pillow) | Иконка и шрифты | MIT-CMU и лицензии включённых библиотек |
| [Microsoft WebView2 SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2/) | Панель и предпросмотр | LICENSE.txt и NOTICE.txt из пакета Microsoft |
| [PyInstaller](https://pyinstaller.org/en/stable/license.html) | Сборка | GPL с исключением для собранных приложений |

Точные версии приведены в [requirements.txt](requirements.txt) и [requirements-dev.txt](requirements-dev.txt). Скрипт notices.py собирает тексты лицензий в build/edge/THIRD_PARTY.txt. Они входят в EXE и прилагаются к выпуску. Версию SDK и SHA-256 пакета можно проверить в [build_panel.py](build_panel.py).

## История проекта

В старых локальных версиях использовалась основа [smtc-bridge от nutty](https://github.com/nuttylmao/smtc-bridge). Для публичной версии 1.4.0 слой доступа к Windows, локальный сервер, настройки и запуск реализованы заново. В репозитории сохранён формат обмена данными для OBS. Старые сборки и код исходного моста исключены из дистрибутива.

## Сервисы

LumaCue обращается к Windows Media Control, Tearin Bot, Nightbot, LRCLIB и GitHub. Названия сервисов и товарные знаки принадлежат их владельцам. MIT распространяется на вклад авторов проекта. Условия использования сервисов, музыки, текстов, обложек и шрифтов определяют их правообладатели.
