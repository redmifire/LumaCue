// Only the explicitly selected tab sends data. No cookies or widget URLs are read.
const desktop = typeof lumaDesktop !== "undefined" && lumaDesktop;
const send = message => {
  if (!desktop) return chrome.runtime.sendMessage(message);
  if (message.type === "settings") {
    let saved = {};
    try { saved = JSON.parse(localStorage.getItem("lumacue.fields")) || {}; } catch {}
    let enabled = false;
    try { enabled = localStorage.getItem("lumacue.connected") !== "0"; } catch {}
    return {fields:saved, connected:!!(enabled && saved.user && saved.title)};
  }
  if (message.type === "connect") {
    try {
      localStorage.setItem("lumacue.fields", JSON.stringify(message.fields));
      localStorage.setItem("lumacue.connected", "1");
    } catch { return false; }
    return true;
  }
  return "Подключено";
};
let fields = {}, connected = false, busy = false, last = "", sentAt = 0;
function applySettings(settings) {
  fields = settings.fields;
  connected = settings.connected;
}
const settings = send({type:"settings"});
const ready = desktop ? applySettings(settings) : settings.then(applySettings);

// WebView2 keeps this per Tearin profile, independently of the EXE filename.
// Only keep a relative queue route. Avoid persisting signed widget and login URLs.
const queueKey = "lumacue.queue.v1";
function queueRoute(page = location) {
  const {pathname, hash, search} = page;
  if (/auth|login|logout|token|password|callback|widget|embed|secret|reset/i.test(pathname + hash)) return "";
  if (!/^\/(?!\/)[\w/.-]*$/.test(pathname) || !/^#?[\w/.-]*$/.test(hash)) return "";
  const query = new URLSearchParams(search);
  for (const [name, value] of query) {
    if (!/^(?:queue|queue_?id|tab|section|page|playlist|playlist_?id|list|list_?id)$/i.test(name)
        || !/^[\p{L}\p{N} _.-]{1,80}$/u.test(value)) return "";
  }
  return pathname + search + hash;
}

function isQueueList(node) {
  return /очеред|реквест|queue|playlist|плейлист|request/i.test(
    [node.id,node.name,node.className,node.getAttribute("aria-label")].join(" "));
}

function currentChoice() {
  const controls = [...document.querySelectorAll('select,[role="tab"][aria-selected="true"]')];
  const lists = controls.filter(node => node.getClientRects().length && isQueueList(node));
  return lists.length === 1 ? queueChoice(lists[0]) : null;
}

function queueChoice(node) {
  if (!node || !node.isConnected) return null;
  if (node instanceof HTMLSelectElement && !node.multiple && node.selectedIndex >= 0) {
    const option = node.selectedOptions[0];
    if (!option.disabled && option.label.trim())
      return {path:selector(node), label:option.label.trim().slice(0,120), value:option.value.slice(0,128)};
  }
  if (node.matches('[role="tab"][aria-selected="true"]') && node.textContent.trim()) {
    return {path:selector(node.parentElement), label:node.textContent.trim().slice(0,120), tab:true};
  }
  return null;
}

let savedQueue = null;
let restoring = false;
let restoreDeadline = 0;
function saveQueue(choice) {
  const route = queueRoute();
  if (!desktop || !route) return false;
  try {
    const data = {route,choice};
    localStorage.setItem(queueKey,JSON.stringify(data));
    savedQueue = data;
    restoring = false;
    return true;
  } catch { return false; }
}

function restoreChoice() {
  if (!restoring) return true;
  if (performance.now() > restoreDeadline) {
    restoring = false;
    return true;
  }
  const choice = savedQueue.choice;
  let container;
  try { container = fieldNode("choice",{choice:choice.path}); }
  catch { restoring = false; return true; }
  if (!container) return false;
  if (choice.tab) {
    const tabs = [...container.querySelectorAll('[role="tab"]')].filter(tab =>
      tab.textContent.trim() === choice.label && !tab.matches(':disabled,[aria-disabled="true"]'));
    if (tabs.length !== 1) return false;
    restoring = false;
    if (tabs[0].getAttribute("aria-selected") === "true") return true;
    tabs[0].click();
  } else {
    if (!(container instanceof HTMLSelectElement) || container.disabled) return false;
    const matches = [...container.options].filter(o => !o.disabled && o.label.trim() === choice.label &&
      (!o.hasAttribute("value") || o.value === choice.value));
    if (matches.length !== 1) return false;
    restoring = false;
    if (container.selectedOptions[0] === matches[0]) return true;
    container.selectedIndex = matches[0].index;
    for (const name of ["input","change"]) container.dispatchEvent(new Event(name,{bubbles:true}));
  }
  // Give the site a poll cycle to render the selected queue.
  return false;
}

function selector(node) {
  const path = [];
  for (let item = node; item && item !== document.body; item = item.parentElement) {
    let part = item.localName;
    const classes = [...item.classList].filter(c => !/^(active|playing|selected|show|disabled|is-|play$|pause$|paused$)/.test(c));
    if (classes.length) part += classes.map(c => "." + CSS.escape(c)).join("");
    const siblings = [...item.parentElement.children].filter(other => other.matches(part));
    if (siblings.length > 1) {
      const n = [...item.parentElement.children].filter(other => other.localName === item.localName).indexOf(item);
      part += ":nth-of-type(" + (n + 1) + ")";
    }
    path.unshift(part);
    if (path.length >= 2 && document.querySelectorAll(path.join(" > ")).length === 1 &&
        path.some(s => s.includes("."))) break;
  }
  return path.join(" > ");
}

function fieldNode(field, mapping = fields) {
  if (!mapping[field]) return null;
  for (const node of document.querySelectorAll(mapping[field])) {
    if (node.getClientRects().length && getComputedStyle(node).visibility !== "hidden") return node;
  }
  return null;
}

function read(field, mapping = fields, node = fieldNode(field, mapping)) {
  if (field === "control") return playbackControl(mapping)?.localName || "";
  if (!node) return "";
  if (field === "cover") return imageUrl(node);
  const value = node.innerText.trim().replace(/\s+/g," ").slice(0,256);
  if (field !== "user") return value;
  const nick = value.replace(/^(?:заказал[аи]?|заказчик|requested by)\s*[:·]?\s*/i,"").replace(/^@/,"");
  if (/^(заказал[аи]?|заказчик|нет|плейлист|playlist|none|[-—]+)$/i.test(nick)) return "";
  return /^[\p{L}\p{N}_-]{1,48}$/u.test(nick) ? nick : "";
}

function imageUrl(node) {
  const image = node.matches("img,video") ? node : node.querySelector("img,video");
  const source = image?.poster || image?.currentSrc || image?.src;
  if (source?.startsWith("https://")) return source;
  return getComputedStyle(node).backgroundImage.match(/url\("(https:\/\/[^"]+)"\)/)?.[1] || "";
}

function requestCover(title, player, titleNode, next) {
  const selected = read("cover");
  if (selected) return selected;
  const metadata = navigator.mediaSession?.metadata;
  if (metadata?.title && title.toLowerCase().includes(metadata.title.toLowerCase())) {
    const art = [...metadata.artwork].reverse().find(a => a.src.startsWith("https://"));
    if (art) return art.src;
  }
  if (player?.poster?.startsWith("https://")) return player.poster;
  let box = titleNode;
  for (let depth = 0; box && box !== document.body && depth < 5; depth++, box = box.parentElement) {
    if (next && box.contains(next)) break;
    const background = box.querySelector('[class*="cover" i], [class*="artwork" i], [class*="poster" i]');
    const url = background && imageUrl(background);
    if (url) return url;
    const covers = [...box.querySelectorAll("img")].filter(img =>
      img.clientWidth >= 40 && img.clientHeight >= 40 &&
      !/avatar|profile|аватар/i.test(img.className + " " + img.alt + " " + img.src) &&
      (img.currentSrc || img.src).startsWith("https://"));
    if (covers.length === 1) return covers[0].currentSrc || covers[0].src;
    if (covers.length > 1) break;
  }
  return "";
}

let lastPlayer = null;
let lastRequest = "";
let lastClock = null;

function playbackControl(mapping) {
  if (mapping.control) return fieldNode("control", mapping);
  const buttons = [...document.querySelectorAll('button,[role="button"]')].filter(b =>
    b.getClientRects().length && controlState(b) !== undefined);
  return buttons.length === 1 ? buttons[0] : null;
}

function controlState(button) {
  if (!button) return;
  const icon = button.querySelector('svg,use,[data-icon],i');
  const label = [button.getAttribute("aria-label"), button.title, button.textContent,
    button.className, icon?.getAttribute("class"), icon?.getAttribute("href"),
    icon?.getAttribute("data-icon"), icon?.getAttribute("aria-label")].join(" ");
  const pause = /(?:^|[\s_#-])(?:pause|пауза|приостановить|поставить на паузу)(?=$|[\s_-])/i.test(label);
  const play = /(?:^|[\s_#-])(?:play|воспроизвести|продолжить|играть|запустить)(?=$|[\s_-])/i.test(label);
  if (pause !== play) return pause;
}

function buttonIcon(button) {
  if (!button) return "";
  const paths = [...button.querySelectorAll("svg path")].map(path => path.getAttribute("d")).join(" ");
  return (paths || button.querySelector("use")?.getAttribute("href") ||
    button.querySelector("img")?.src || button.innerText?.trim() || "").slice(0,1024);
}

function readPlayback(result) {
  const button = playbackControl(fields);
  let action = controlState(button);
  if (action === undefined && fields.pauseIcon && buttonIcon(button))
    action = buttonIcon(button) === fields.pauseIcon;
  if (action !== undefined) result.playing = action;
  else if (navigator.mediaSession?.playbackState === "paused") result.playing = false;
  else if (navigator.mediaSession?.playbackState === "playing") result.playing = true;
  const clock = read("clock");
  const times = [...clock.matchAll(/\b(?:(\d{1,2}):)?(\d{1,2}):(\d{2})\b/g)]
    .map(m => Number(m[1] || 0)*3600 + Number(m[2])*60 + Number(m[3]));
  if (!times.length || /^\s*[-−]/.test(clock)) return;
  const [value, duration] = times;
  if (desktop) {
    result.position = value;
    result.coarse = true;
    if (duration > 0 && duration >= value) result.duration = duration;
  }
  const now = performance.now();
  const resetAtEnd = value===0 && duration>0 && lastClock?.value>=duration-1 && result.playing===false;
  if (!lastClock || lastClock.value !== value) {
    if (lastClock && action === undefined && !resetAtEnd) result.playing = true;
    lastClock = {value, since:now, resetAtEnd};
  } else if (action === undefined && now - lastClock.since >= 2600) {
    result.playing = false;
  }
  if (desktop) {
    if (lastClock.resetAtEnd || (duration>0 && value===duration &&
        (result.playing===false || now-lastClock.since>=650))) result.finished=true;
    else if(action===undefined && now-lastClock.since>=5000)result.uncertain=true;
  }
}
function snapshot() {
  const user = read("user");
  const next = fieldNode("waiting");
  const queue = read("waiting", fields, next);
  const waiting = !!queue && !/^(?:очередь пуста|нет (?:заказов|треков|реквестов)|пусто|empty queue|queue is empty|[-—]+)[.!]?$/i.test(queue);
  const titleNode = user ? fieldNode("title") : null;
  const result = {user, title:read("title", fields, titleNode), waiting};
  const key = JSON.stringify([user, result.title]);
  if (key !== lastRequest) {
    lastRequest = key;
    lastPlayer = null;
    lastClock = null;
  }
  if (!user) return result;
  const media = [...document.querySelectorAll("audio, video")].filter(m => Number.isFinite(m.duration) && m.duration > 0);
  const playing = media.filter(m => !m.paused && !m.ended);
  const player = playing.length === 1 ? playing[0] : lastPlayer && media.includes(lastPlayer) ? lastPlayer :
    media.length === 1 ? media[0] : null;
  if (player && Number.isFinite(player.currentTime)) {
    // Tearin may keep the last request's labels visible after playback ends.
    if (player.ended && desktop) return {user:"",title:"",waiting,finished:true};
    if (player.ended || (player.paused && player.currentTime === 0 && lastPlayer === player))
      return {user:"", title:"", waiting};
    if (!player.paused || player.currentTime > 0) lastPlayer = player;
    result.position = player.currentTime;
    if (desktop && player.playbackRate>0) result.rate = player.playbackRate;
    result.duration = player.duration;
    result.playing = !player.paused && !player.ended;
  } else if (lastPlayer && (!lastPlayer.isConnected || lastPlayer.ended ||
             (lastPlayer.paused && lastPlayer.readyState === 0))) {
    return {user:"", title:"", waiting};
  }
  if (result.title && !player) readPlayback(result);
  if (result.title) {
    const metadata = navigator.mediaSession?.metadata;
    result.artist = read("artist");
    if (!result.artist && metadata?.title && result.title.toLowerCase().includes(metadata.title.toLowerCase()))
      result.artist = metadata.artist;
    if (!result.artist) {
      let box = titleNode?.parentElement;
      for (let i = 0; box && box !== document.body && i < 3; i++, box = box.parentElement) {
        const names = box.querySelectorAll('[class*="artist" i], [class*="performer" i], [data-artist]');
        if (names.length === 1 && names[0].innerText?.trim()) {
          result.artist = names[0].innerText.trim().slice(0,256);
          break;
        }
      }
    }
    if (!result.artist) {
      const parts = result.title.match(/^(.+?)\s+[-–—]\s+(.+)$/);
      if (parts) [, result.artist, result.title] = parts;
    }
    const cover = requestCover(result.title, player, titleNode, next);
    if (cover && cover.length <= 2048) result.cover = cover;
  }
  return result;
}

async function update(force = false) {
  if (!connected || !fields.user || !fields.title || busy) return;
  const data = snapshot();
  const signature = JSON.stringify(data);
  if (!force && signature === last && Date.now() - sentAt < 2000) return;
  busy = true;
  try {
    const status = await send({type:"snapshot", data});
    last = signature;
    sentAt = Date.now();
    if (status === "Вкладка не подключена") connected = false;
    return status;
  } finally { busy = false; }
}

let closeWizard;
async function connect(selected) {
  const ok = await send({type:"connect",fields:selected});
  if (ok !== true) return "Не удалось сохранить поля";
  fields = selected;
  connected = true;
  if (desktop) saveQueue(selected.queueChoice || currentChoice());
  if (desktop && typeof startReporting === "function") startReporting();
  return await update(true) || "Подключение…";
}

function wizard() {
  closeWizard?.();
  const host = document.createElement("div");
  host.style.cssText = "all:initial;position:fixed;top:18px;right:18px;z-index:2147483647";
  const ui = host.attachShadow({mode:"closed"});
  ui.innerHTML = `<style>
    *{box-sizing:border-box}
    aside{width:min(330px,90vw);border:1px solid #47403c;border-radius:18px;padding:18px;color:#faf6f0;background:#18181b;font:14px/1.45 "Segoe UI",sans-serif;box-shadow:0 12px 44px #0006}
    header,footer,nav{display:flex;align-items:center;gap:6px}
    header{font-weight:600;color:#fbc5a7}header span{flex:1}
    h2{font-size:19px;margin:12px 0 6px}p{margin:0 0 12px;color:#c3bdb9}
    nav{margin-top:12px}i{height:3px;border-radius:4px;flex:1;background:#474347}i.on{background:#fbc5a7}
    button{font:inherit;background:#303035;color:inherit;cursor:pointer;border:none;border-radius:8px;padding:8px 11px}
    button:hover{filter:brightness(1.25)}button:disabled{opacity:.5}
    header button{padding:3px 8px}footer{margin-top:14px;justify-content:space-between}
    #next{background:#fbc5a7;color:#20191a;font-weight:600}
    output{display:block;white-space:pre-line;overflow-wrap:anywhere;background:#222227;padding:10px;border-radius:8px}
    #mark{position:fixed;outline:2px solid #faad80;background:#ffbc9226;pointer-events:none;border-radius:4px}
    [hidden]{display:none}
  </style>
  <div id="mark" hidden></div>
  <aside><header><span>Tearin Bridge</span><button id="move" title="Перенести панель">⇆</button><button id="cancel" title="Отмена (Esc)">✕</button></header>
  <nav><i></i><i></i><i></i><i></i></nav>
  <h2></h2><p></p><output></output>
  <footer><button id="back">Назад</button><button id="next"></button></footer></aside>`;
  document.body.append(host);
  const get = s => ui.querySelector(s);
  if (desktop) get("header span").textContent = "LumaCue";
  const steps = [
    ["user","Ник заказчика","Нажмите на ник зрителя, чей заказ играет сейчас."],
    ["title","Название трека","Нажмите на название песни этого зрителя."],
    ["waiting","Первый в очереди","Нажмите на название ожидающего заказа. Если пропустить, пауза сработает при старте трека."],
    ...(desktop ? [
      ["artist","Исполнитель","Нажмите на имя исполнителя текущего трека. Если его нет, пропустите шаг."],
      ["cover","Обложка","Нажмите на обложку текущего трека. Если её нет, пропустите шаг."],
      ["control","Кнопка паузы","Во время реквеста выберите кнопку паузы текущего трека. Для автоопределения пропустите шаг."],
      ["clock","Время воспроизведения","Выберите счётчик прошедшего времени текущего реквеста, например 0:42. Если его нет, пропустите шаг."]
    ] : []),
    [null,"Всё верно?",desktop ? "Проверьте поля и нажмите «Подключить»." : "После подключения держите эту вкладку открытой."]
  ];
  if (desktop) steps.splice(steps.length - 1, 0,
    ["queueChoice","Список реквестов","Выберите нужную очередь в Tearin заранее. Здесь нажмите на её выпадающий список или активную вкладку. Если список один, пропустите шаг."]);
  const confirmStep = steps.length - 1;
  while (get("nav").children.length < steps.length) get("nav").append(document.createElement("i"));
  const draft = desktop ? {...fields} : {};
  if (desktop && savedQueue?.choice) draft.queueChoice = savedQueue.choice;
  let step = 0, saving = false;
  const events = new AbortController();
  const opts = {capture:true,signal:events.signal};
  const mark = get("#mark"), next = get("#next"), back = get("#back"), output = get("output");
  const keep = document.createElement("button");
  keep.textContent = "Оставить";
  next.before(keep);
  keep.onclick = () => { step++; render(); };
  const close = () => { events.abort(); host.remove(); closeWizard = null; };
  closeWizard = close;
  function render() {
    mark.hidden = true;
    const [,heading,help] = steps[step];
    get("h2").textContent = heading;
    get("p").textContent = help;
    ui.querySelectorAll("i").forEach((el,i) => el.classList.toggle("on",i<=step));
    next.hidden = step < 2;
    keep.hidden = !draft[steps[step][0]];
    next.textContent = step < confirmStep ? "Пропустить" : "Подключить";
    back.textContent = step ? "Назад" : "Отмена";
    output.textContent = step === confirmStep ?
      "Заказчик · " + read("user",draft) + "\nТрек · " + read("title",draft) +
      (desktop ? "\nИсполнитель · " + (read("artist",draft) || "Автопоиск") +
       "\nОбложка · " + (read("cover",draft) ? "Выбрана" : "Автопоиск") +
       "\nПауза · " + (draft.control ? "Кнопка выбрана" : "Автопоиск") +
       "\nСписок реквестов · " + (draft.queueChoice?.label || "Текущая страница") +
       "\nСчётчик · " + (read("clock",draft) || "Пропущен") : "") +
      "\nОчередь · " + (draft.waiting ? read("waiting",draft) || "Пусто" : "Без отслеживания")
      : !keep.hidden ? "Поле сохранено. Нажмите «Оставить» или выберите другое поле." : "Наведите курсор на текст";
  }
  get("#move").onclick = () => {
    const left = host.style.right === "18px";
    host.style.right = left ? "auto" : "18px";
    host.style.left = left ? "18px" : "auto";
  };
  get("#cancel").onclick = close;
  back.onclick = () => { if (!step) close(); else { step--; render(); } };
  next.onclick = async () => {
    if (step < confirmStep) {
      if (steps[step][0] === "control") delete draft.pauseIcon;
      delete draft[steps[step][0]];
      step++;
      render();
      return;
    }
    saving = true;
    next.disabled = back.disabled = true;
    try {
      const status = await connect({...draft});
      output.textContent = status;
      if (status.startsWith("Подключено")) {
        get("h2").textContent = "Готово";
        get("footer").hidden = true;
        setTimeout(close,2200);
      }
    } finally { saving = false; next.disabled = back.disabled = false; }
  };
  const outside = e => e.target !== host && step < confirmStep && !saving;
  window.addEventListener("keydown", e => { if (e.key === "Escape") close(); }, opts);
  window.addEventListener("mouseover", e => {
    mark.hidden = true;
    if (!outside(e) || !(e.target instanceof HTMLElement)) return;
    const rect = e.target.getBoundingClientRect();
    Object.assign(mark.style,{left:rect.left+"px",top:rect.top+"px",width:rect.width+"px",height:rect.height+"px"});
    mark.hidden = false;
    output.textContent = steps[step][0] === "cover" ? "Выберите обложку" : e.target.innerText.trim().slice(0,90) || "Выберите текст";
  },opts);
  window.addEventListener("click", e => {
    if (!outside(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (steps[step][0] === "queueChoice") {
      const selected = queueChoice(e.target.closest('select,[role="tab"]'));
      if (!selected) {
        output.textContent = "Нажмите на список или выбранную вкладку очереди";
        return;
      }
      draft.queueChoice = selected;
      step++;
      render();
      return;
    }
    let node = e.target;
    if (steps[step][0] === "control") node = node.closest("button,[role=button]") || node;
    if (!(node instanceof HTMLElement) || node.closest("input,textarea,[contenteditable=true],body > script") ||
        node === document.body || !document.body.contains(node)) return;
    const field = steps[step][0];
    if (field === "clock" && !/\d+:\d{2}/.test(node.innerText)) {
      output.textContent = "Выберите время, например 0:42";
      return;
    }
    if (field === "cover") {
      for (let i = 0; i < 3 && !imageUrl(node) && node.parentElement !== document.body; i++) node = node.parentElement;
      if (!imageUrl(node)) { output.textContent = "Выберите изображение или пропустите шаг"; return; }
    }
    const path = selector(node);
    if (!path || !read(field,{[field]:path}) || steps.slice(0,step).some(([key]) => draft[key] === path)) {
      output.textContent = "Выберите другой элемент с текстом";
      return;
    }
    if (field === "control") draft.pauseIcon = buttonIcon(node);
    draft[field] = path;
    step++;
    render();
  },opts);
  render();
}

if (desktop) {
  // Only decorative loops are paused. One-shot transitions can signal completion
  // to the site, and the media clock must keep running in the tray.
  let suspended = new WeakSet();
  let backgrounded=false;
  function pauseLoops(event) {
    const animations = event ? event.target.getAnimations() : document.getAnimations();
    for (const animation of animations) {
      if (animation.playState === "running" && animation.effect?.getTiming().iterations === Infinity) {
        animation.pause();
        suspended.add(animation);
      }
    }
  }
  function setBackground(hidden) {
    if (hidden===backgrounded)return;
    backgrounded=hidden;
    if (hidden) {
      pauseLoops();
      document.addEventListener("animationstart", pauseLoops, true);
    } else {
      document.removeEventListener("animationstart", pauseLoops, true);
      for (const animation of document.getAnimations()) {
        if (suspended.has(animation) && animation.playState === "paused") animation.play();
      }
      suspended = new WeakSet();
    }
  }
  document.addEventListener("change", event => {
    const node = event.target;
    if (!connected || !event.isTrusted || !(node instanceof HTMLSelectElement)) return;
    if (isQueueList(node) || (savedQueue?.choice?.path && node.matches(savedQueue.choice.path))) {
      const choice = queueChoice(node);
      if (choice) saveQueue(choice);
    }
  },true);
  window.lumaCue = action => {
    if (action === "restore" || action === "startup") {
      if (!connected) return false;
      try { savedQueue = JSON.parse(localStorage.getItem(queueKey)); } catch {}
      if (savedQueue?.route && savedQueue.route !== queueRoute()) {
        if (action === "startup" && location.pathname === "/" && !location.search && !location.hash) {
          try {
            const url = new URL(savedQueue.route, location.origin);
            if (url.origin === location.origin && !url.username && !url.password &&
                queueRoute(url) === savedQueue.route) {
              location.replace(url.href);
              return false;
            }
          } catch {}
        }
      } else if (savedQueue?.choice) {
        restoring = true;
        restoreDeadline = performance.now() + 15000;
      }
      return true;
    }
    if (action === "remember") {
      return saveQueue(currentChoice() || (savedQueue?.route === queueRoute() ? savedQueue.choice : null));
    }
    if (action === "background" || action === "foreground") {
      setBackground(action === "background");
      return true;
    }
    if (action === "wizard") { wizard(); return true; }
    if (action === "disconnect") {
      restoring = false;
      connected = false;
      closeWizard?.();
      try { localStorage.setItem("lumacue.connected", "0"); } catch {}
      return true;
    }
    if (action === "connect") {
      if (!fields.user || !fields.title) return false;
      try { localStorage.setItem("lumacue.connected", "1"); } catch {}
      connected = true;
      if (fieldNode("user") || fieldNode("title") || fieldNode("waiting"))
        saveQueue(currentChoice() || (savedQueue?.route === queueRoute() ? savedQueue.choice : fields.queueChoice || null));
    }
    if (!connected || !restoreChoice()) return null;
    if (savedQueue?.route !== queueRoute() && (fieldNode("user") || fieldNode("waiting") || fieldNode("title")))
      saveQueue(currentChoice());
    return snapshot();
  };
} else {
chrome.runtime.onMessage.addListener((message,sender,respond) => {
  ready.then(async () => {
    if (message.type === "preview") {
      return {fields, values:{user:read("user"),title:read("title"),waiting:read("waiting")}};
    }
    if (message.type === "wizard") wizard();
    if (message.type === "connect") return connect(fields);
    if (message.type === "disconnect") { connected = false; closeWizard?.(); }
    return true;
  }).then(respond);
  return true;
});
let debounce;
new MutationObserver(() => {
  if (!connected || debounce) return;
  debounce = setTimeout(() => { debounce = null; update(); }, 150);
}).observe(document.body,{subtree:true, childList:true, characterData:true, attributes:true,
                        attributeFilter:["hidden","class"]});
setInterval(() => update(), 1000);
}
