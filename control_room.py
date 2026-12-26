"""LumaCue settings, OBS preview and manual update flow."""
from copy import deepcopy
from pathlib import Path
import os
import secrets
import sys
import threading
import tkinter as tk
from tkinter import ttk, filedialog, messagebox, colorchooser
import webbrowser
import winreg
import subprocess

from preferences import THEMES, SECTIONS, defaults
import updater

RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"


def startup():
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
        try:
            return winreg.QueryValueEx(key, "LumaCue")[0]
        except FileNotFoundError:
            return ""


def set_startup(enabled):
    command = [sys.executable]
    if not getattr(sys, "frozen", False):
        command.append(str(Path(sys.argv[0]).resolve()))
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
        if enabled:
            winreg.SetValueEx(key, "LumaCue", 0, winreg.REG_SZ, subprocess.list2cmdline(command + ["--tray"]))
        elif startup():
            winreg.DeleteValue(key, "LumaCue")


class ControlRoom:
    def __init__(self, root, profile, panels, bot, sources, url, resources):
        self.root, self.profile, self.panels = root, profile, panels
        self.bot, self.sources, self.url = bot, sources, url
        self.resources = resources
        self.update_busy = False
        self.overlay = None
        self.vars = {}
        self.tabset = None
        self.status = tk.StringVar()
        self.release = tk.StringVar(value="Проверка обновлений запускается вручную.")
        self.autorun = tk.BooleanVar(value=bool(startup()))
        root.title("LumaCue  ·  Управление эфиром")
        root.protocol("WM_DELETE_WINDOW", root.withdraw)
        root.geometry(f"820x{min(760,root.winfo_screenheight()-80)}")
        root.minsize(720,580)
        root.configure(bg="#101115")
        root.iconbitmap(str(resources / "edge" / "LumaCue.ico"))
        style = ttk.Style(root)
        style.theme_use("clam")
        style.configure(".", background="#191b21", foreground="#fff4e9", font=("Segoe UI",10),
                        bordercolor="#353840", lightcolor="#353840", darkcolor="#353840",
                        fieldbackground="#282a32", insertcolor="white", arrowcolor="white")
        style.configure("TButton", padding=(11,6), background="#30323b")
        style.configure("Primary.TButton", background="#ffc39f", foreground="#16171a",font=("Segoe UI",10,"bold"))
        style.map("TButton", background=[("active","#484b56")])
        style.map("Primary.TButton", background=[("active","#ffdfca")])
        style.map("TCombobox",fieldbackground=[("readonly","#282a32")],foreground=[("readonly","white")])
        style.map("TCheckbutton",background=[("active","#252830")],indicatorbackground=[("selected","#ff9c75")])
        style.configure("TNotebook.Tab", padding=(10,8))
        style.map("TNotebook.Tab",background=[("selected","#313641")], foreground=[("selected","#ffcca7")])
        style.configure("Heading.TLabel",font=("Segoe UI",16,"bold"),foreground="#ffc39f")
        style.configure("Hint.TLabel",foreground="#bcbfcb",wraplength=620)
        root.option_add("*TCombobox*Listbox.background","#282a32")
        root.option_add("*TCombobox*Listbox.foreground","white")
        self.construct()

    def copy(self, value):
        self.root.clipboard_clear()
        self.root.clipboard_append(value)
        self.status.set("Скопировано")

    def copy_url(self):
        self.copy(self.url)

    def show(self):
        self.root.deiconify()
        self.root.lift()
        self.root.focus_force()

    def about(self):
        self.show()
        self.tabset.select(self.info)

    def tearin(self):
        self.panels.open()

    def page(self, title):
        frame = ttk.Frame(self.tabset, padding=(22,14))
        frame.columnconfigure(1, weight=1)
        self.tabset.add(frame, text=title)
        return frame

    def button(self, parent, title, action, primary=False):
        button = ttk.Button(parent, text=title, command=action, style="Primary.TButton" if primary else "TButton")
        button.pack(side="left", padx=4)
        return button

    def controls(self, page, entries, section="WIDGET"):
        row = page.grid_size()[1]
        for name, caption, *details in entries:
            value = SECTIONS[section][name]
            key = section, name
            var = tk.BooleanVar() if isinstance(value,bool) else tk.StringVar()
            self.vars[key] = var
            opts = dict(row=row, sticky="ew", pady=4)
            if isinstance(value,bool):
                ttk.Checkbutton(page,text=caption,variable=var).grid(column=0,columnspan=3,**opts)
            else:
                ttk.Label(page,text=caption).grid(row=row,column=0,sticky="w",padx=(0,15))
                if details and details[0] == "player":
                    widget = ttk.Combobox(page,textvariable=var)
                    widget.configure(postcommand=lambda w=widget: w.configure(values=[""] + self.sources()))
                elif details and details[0] == "font":
                    widget = ttk.Combobox(page,textvariable=var,values=self.profile.names())
                    self.font_box = widget
                    ttk.Button(page,text="+ Добавить",command=self.add_font).grid(row=row,column=2,padx=5)
                elif details and isinstance(details[0],list):
                    widget = ttk.Combobox(page,textvariable=var,values=details[0],state="readonly")
                elif details and isinstance(details[0],tuple):
                    low, high, step = details[0]
                    widget = ttk.Spinbox(page,from_=low,to=high,increment=step,textvariable=var)
                else:
                    widget = ttk.Entry(page,textvariable=var,show="*" if "token" in name else "")
                    if isinstance(value,str) and value.startswith("#"):
                        ttk.Button(page,text="Цвет",command=lambda v=var:self.pick_color(v)).grid(row=row,column=2)
                widget.grid(column=1, **opts)
            row += 1

    def pick_color(self, var):
        color = colorchooser.askcolor(parent=self.root,color=var.get())[1]
        if color:
            var.set(color)

    def add_font(self):
        source = filedialog.askopenfilename(parent=self.root,filetypes=[("Шрифты","*.ttf *.otf *.woff *.woff2")])
        if source:
            try:
                name = self.profile.add_font(source)
                self.font_box.configure(values=self.profile.names())
                self.font_box.set(name)
            except (OSError,ValueError) as err:
                messagebox.showerror("Шрифт",str(err),parent=self.root)

    def construct(self):
        bar = ttk.Frame(self.root,padding=14)
        bar.pack(fill="x")
        ttk.Label(bar,text="LumaCue",style="Heading.TLabel").pack(side="left",padx=(0,18))
        ttk.Label(bar,text=self.url,style="Hint.TLabel").pack(side="left",expand=True)
        self.button(bar,"Скопировать URL",self.copy_url)
        self.button(bar,"Просмотр",lambda:self.panels.open(True))
        footer = ttk.Frame(self.root,padding=12)
        footer.pack(side="bottom",fill="x")
        ttk.Label(footer,textvariable=self.status,style="Hint.TLabel",wraplength=380).pack(side="left",expand=True)
        self.button(footer,"Сбросить",lambda:self.fill(defaults()))
        self.button(footer,"Сохранить",self.save,True)
        self.tabset = ttk.Notebook(self.root)
        self.tabset.pack(fill="both",expand=True,padx=12,pady=8)
        general = self.page("01 Основное")
        self.controls(general,[("source","Приоритет плееров","player"),("exclude_sources","Исключить через запятую"),
            ("show_while_paused","Показывать на паузе"),("auto_hide","Скрывать после смены трека"),
            ("display_duration","Время показа, с",(1,600,1)),("show_animation","Появление",["fade-in","slide-in-from-bottom","slide-in-from-top","slide-in-from-left","slide-in-from-right","scale"]),
            ("hide_animation","Скрытие",["fade-out","slide-out-bottom","slide-out-top","slide-out-left","slide-out-right","scale"]),
            ("anim_duration","Анимация, мс",(0,5000,50))])
        self.controls(general,[("host","Адрес сервера"),("port","Порт",(1,65535,1))],"SERVER")
        ttk.Checkbutton(general,text="Запускать вместе с Windows",variable=self.autorun).grid(row=10,column=0,columnspan=2,sticky="w")
        self.controls(self.page("02 Вид"),[
            ("theme","Тема",list(THEMES.values())),("vertical_alignment","Положение",["align-to-top","align-to-center","align-to-bottom"]),
            ("max_width","Максимальная ширина, 0 — авто",(0,8192,10)),("corner_radius","Скругление",(0,100,1)),
            ("shadow","Тень"),("shadow_opacity","Плотность тени",(0,1,.05)),("shadow_blur","Размытие",(0,80,1)),
            ("tilt","Наклон"),("rotate_x","Угол X",(-60,60,1)),("rotate_y","Угол Y",(-60,60,1)),("rotate_z","Угол Z",(-60,60,1)),
            ("sway","Покачивание"),("sway_intensity","Амплитуда",(0,2.5,.1)),("sway_speed","Скорость",(.1,3,.1)),
            ("dim","Затемнение",(0,1,.05)),("show_art","Обложка"),("show_progress","Прогресс")])
        scale = (.5,3,.05)
        self.controls(self.page("03 Текст"),[("font","Шрифт","font"),("title_scale","Размер названия",scale),
            ("font_scale","Размер исполнителя и ника",scale),("lyrics_scale","Размер текста песни",scale),
            ("text_align","Выравнивание",["left","center","right"]),("swap_artist_title","Поменять название и исполнителя местами"),
            ("show_title","Показывать название"),("show_artist","Показывать исполнителя"),("auto_accent","Брать акцент с обложки"),
            ("use_custom_colors","Свои цвета"),("text_color","Название"),("artist_color","Исполнитель"),("accent","Акцент")])
        self.controls(self.page("04 Lyrics"),[("show_lyrics","Показывать слова песни"),
            ("opacity","Непрозрачность",(0,1,.05)),("offset","Сдвиг синхронизации, мс",(-30000,30000,50))])
        bot = self.page("05 Twitch")
        self.controls(bot,[("enabled","Принимать реквесты"),("mode","Сервис",["Tearin Bot","HTTP","Chat + SMTC","Nightbot"]),
            ("player","Музыка стримера","player"),("request_player","Плеер заказа (необязательно)","player"),
            ("pause_on_enqueue","Ставить на паузу при добавлении в очередь"),
            ("nightbot_token","Токен Nightbot"),("token","Ключ для бота")],"REQUESTS")
        group = ttk.Frame(bot)
        group.grid(row=7,column=0,columnspan=2,sticky="w",pady=8)
        self.button(group,"Сохранить и подключить Tearin Bot",self.connect,True)
        self.button(group,"Копировать ключ",lambda:self.copy(self.vars["REQUESTS","token"].get()))
        self.button(group,"Сбросить очередь",self.bot.clear)
        status = ttk.Label(bot,style="Hint.TLabel")
        status.grid(row=8,column=0,columnspan=2,sticky="w",pady=8)
        def refresh():
            if self.root.state() == "normal" and status.cget("text") != self.bot.status:
                status.configure(text=self.bot.status)
            self.root.after(1000,refresh)
        refresh()
        self.info = self.page("Информация")
        self.information()
        self.fill(self.profile.read())

    def connect(self):
        self.vars["REQUESTS","mode"].set("Tearin Bot")
        self.vars["REQUESTS","enabled"].set(True)
        if self.save():
            self.tearin()

    def fill(self, config):
        for (section,name),var in self.vars.items():
            value = config[section][name]
            if name == "theme":
                value = THEMES.get(value, value)
            if name == "token" and not value:
                value = self.profile.read()["REQUESTS"]["token"] or secrets.token_urlsafe(24)
            var.set(value)

    def save(self):
        cfg = deepcopy(self.profile.read())
        try:
            for (section,name),var in self.vars.items():
                value = str(var.get()).strip()
                if name == "theme":
                    value = next((k for k,label in THEMES.items() if label == value),value)
                default = SECTIONS[section][name]
                if type(default) in (float,int):
                    value = str(type(default)(value.replace(",",".")))
                cfg[section][name] = value
            server, bot = cfg["SERVER"], cfg["REQUESTS"]
            if not 0 < server.getint("port") <= 65535:
                raise ValueError("Порт должен быть от 1 до 65535")
            if bot.getboolean("enabled"):
                if not bot["player"] or bot["player"] == bot["request_player"]:
                    raise ValueError("Выберите отдельный плеер стримера")
                if bot["mode"] == "Chat + SMTC" and not bot["request_player"]:
                    raise ValueError("Укажите плеер реквестов")
                if bot["mode"] == "Nightbot" and not bot["nightbot_token"]:
                    raise ValueError("Укажите токен Nightbot")
            with self.bot.lock:
                old = self.profile.read()
                self.profile.write(cfg)
                if old["REQUESTS"] != bot:
                    self.bot.clear()
            if self.autorun.get() != bool(startup()):
                set_startup(self.autorun.get())
            self.status.set("Перезапусти LumaCue для смены адреса" if old["SERVER"] != server else "Настройки сохранены")
            return True
        except (ValueError,OSError) as exc:
            messagebox.showerror("Настройки", str(exc), parent=self.root)
            return False

    def information(self):
        tab = self.info
        def label(text, style="Card.TLabel"):
            ttk.Label(tab,text=text,style=style,wraplength=640).pack(anchor="w",pady=6)
        label("LumaCue   ·   " + updater.VERSION, "Heading.TLabel")
        label("Виджет для OBS  ·  Windows x64  ·  стабильные выпуски")
        label("Обновление проверяет SHA-256, создаёт резервную копию EXE и перезапускает приложение. Сохрани изменения перед установкой.", "Hint.TLabel")
        bar = ttk.Frame(tab)
        bar.pack(anchor="w",pady=10)
        self.update = self.button(bar,"Обновить",self.check_update,True)
        self.button(bar,"Что нового",self.whats_new)
        self.button(bar,"История версий",lambda:webbrowser.open(updater.HOME + "/releases"))
        ttk.Label(tab,textvariable=self.release,style="Hint.TLabel",wraplength=620).pack(anchor="w",pady=(0,20))
        label("Открытый исходный код   ·   MIT", "Heading.TLabel")
        label(updater.HOME)
        links = ttk.Frame(tab)
        links.pack(anchor="w",pady=8)
        for name,suffix in [("GitHub",""),("Сообщить об ошибке","/issues/new"),("Лицензии","/blob/main/THIRD_PARTY.md")]:
            self.button(links,name,lambda s=suffix:webbrowser.open(updater.HOME+s))
        label("Настройки, шрифты и резервная копия", "Heading.TLabel")
        label(str(self.profile.path.parent),"Hint.TLabel")
        self.button(tab,"Открыть папку",lambda:os.startfile(self.profile.path.parent))

    def popup(self, title, action=None, proceed=None):
        previous = self.root.focus_get()
        shade = tk.Frame(self.root, bg="#101115")
        self.overlay = shade
        shade.place(x=0, y=0, relwidth=1, relheight=1)
        win = ttk.Frame(shade, borderwidth=1, relief="solid")
        win.place(relx=.5, rely=.5, anchor="center", relwidth=.88, relheight=.78)
        win.columnconfigure(0, weight=1)
        win.rowconfigure(1, weight=1)

        def close(accepted=False):
            self.root.unbind("<Escape>", escape)
            shade.grab_release()
            shade.destroy()
            self.overlay = None
            if previous and previous.winfo_exists():
                previous.focus_set()
            if proceed:
                proceed(accepted)

        header = ttk.Frame(win, padding=(18, 12))
        header.grid(row=0, column=0, sticky="ew")
        ttk.Label(header, text=title, style="Heading.TLabel").pack(side="left")
        cross = ttk.Button(header, text="✕", width=3, command=close)
        cross.pack(side="right")
        body = ttk.Frame(win, padding=(18, 0))
        body.grid(row=1, column=0, sticky="nsew")
        bar = ttk.Frame(win, padding=14)
        bar.grid(row=2, column=0, sticky="ew")
        if action:
            accept = self.button(bar, action, lambda:close(True), True)
            accept.pack(side="right")
        cancel = self.button(bar, "Позже" if action else "Закрыть", close)
        cancel.pack(side="right")
        def cycle(widget):
            widget.focus_set()
            return "break"
        cross.bind("<Shift-Tab>", lambda event:cycle(cancel))
        cancel.bind("<Tab>", lambda event:cycle(cross))
        escape = self.root.bind("<Escape>", lambda event:close(), add="+")
        shade.bind("<Button-1>", lambda event:close() if event.widget == shade else None)
        shade.grab_set()
        cancel.focus_set()
        return body, bar

    def whats_new(self, release=None, proceed=None):
        if self.overlay is not None:
            return
        tag = release[0] if release else "v" + updater.VERSION
        if release:
            description = release[4]
        else:
            history = self.resources / "CHANGELOG.md"
            if not history.exists():
                history = Path(__file__).with_name("CHANGELOG.md")
            try:
                entry = history.read_text(encoding="utf-8").split("## [" + updater.VERSION + "]",1)[1]
                description = updater.notes(entry.split("\n",1)[1].split("\n## [",1)[0])
            except (OSError,IndexError):
                description = "Открой описание версии на GitHub."

        body, bar = self.popup("Что нового  ·  LumaCue " + tag,
                               "Скачать обновление" if proceed else None, proceed)
        if release:
            ttk.Label(body,text=f"Установлена {updater.VERSION}   ·   {release[2]/1048576:.1f} МБ",
                      style="Hint.TLabel").pack(anchor="w",pady=(0,10))
        scroll = ttk.Scrollbar(body)
        scroll.pack(side="right",fill="y")
        view = tk.Text(body,wrap="word",background="#202228",foreground="#fff4e9",font=("Segoe UI",11),
                       padx=14,pady=12,spacing3=5,relief="flat",yscrollcommand=scroll.set)
        scroll.configure(command=view.yview)
        view.pack(fill="both",expand=True)
        view.insert("1.0",description)
        view.configure(state="disabled")
        self.button(bar,"Выпуск на GitHub",lambda:webbrowser.open(updater.HOME+"/releases/tag/"+tag))

    def check_update(self):
        if self.update_busy:
            return
        self.update_busy = True
        self.update.state(["disabled"])
        self.release.set("Проверяю стабильный выпуск на GitHub…")
        def finish(text):
            self.release.set(text)
            self.update.state(["!disabled"])
            self.update_busy = False

        def check():
            try:
                release = updater.latest()
                if not release:
                    self.root.after(0,finish,"Установлена актуальная версия " + updater.VERSION)
                    return
                if not getattr(sys,"frozen",False):
                    self.root.after(0,finish,"Доступна " + release[0] + ". Для обновления открой «История версий».")
                    return
                self.root.after(0,preview,release)
            except Exception as exc:
                self.root.after(0,finish,"Проверка прервана. " + str(exc))

        def preview(release):
            if self.overlay is not None:
                self.root.after(250,preview,release)
                return
            self.about()
            self.release.set("Доступна " + release[0])
            def decide(accepted):
                if accepted:
                    self.release.set("Загружаю и проверяю " + release[0] + "…")
                    threading.Thread(target=download,args=(release,),daemon=True).start()
                else:
                    finish("Обновление отложено · доступна " + release[0])
            self.whats_new(release,decide)

        def download(release):
            try:
                target = Path(sys.executable)
                staged = updater.download(release,target.parent)
                self.root.after(0,confirm,release,target,staged)
            except Exception as exc:
                self.root.after(0,finish,"Обновление прервано. " + str(exc))

        def confirm(release,target,staged):
            if self.overlay is not None:
                self.root.after(250,confirm,release,target,staged)
                return
            self.show()
            body, _ = self.popup("Установить " + release[0] + "?", "Установить и перезапустить",
                                 lambda accepted:install(accepted,target,staged,release[3]))
            ttk.Label(body,text="LumaCue перезапустится. Панель Tearin закроется. Несохранённые изменения будут потеряны.",
                      wraplength=480).pack(anchor="w",pady=12)

        def install(accepted,target,staged,digest):
            if not accepted:
                staged.unlink(missing_ok=True)
                finish("Установка отменена")
                return
            try:
                updater.install(self.resources / "edge" / "Upgrade.exe",target,staged,digest)
                self.root.quit()
            except OSError as exc:
                staged.unlink(missing_ok=True)
                finish("Не удалось запустить обновление. " + str(exc))
        threading.Thread(target=check,daemon=True).start()
