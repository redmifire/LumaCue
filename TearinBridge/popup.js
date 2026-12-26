const el = id => document.getElementById(id);
function show(text, ok = false) {
  el("state").textContent = text;
  el("state").classList.toggle("ok", ok);
}
async function init() {
  const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
  const session = await chrome.storage.session.get(["tabId","status","updated"]);
  const active = session.tabId === tab.id;
  el("stop").hidden = session.tabId == null;
  el("stop").onclick = async () => {
    el("stop").disabled = true;
    const result = await chrome.runtime.sendMessage({type:"stop"});
    if (result === "Отключено") location.reload();
    else show(result);
  };
  const panel = type => chrome.tabs.sendMessage(tab.id,{type});
  let preview;
  try { preview = await panel("preview"); }
  catch {
    el("heading").textContent = "Откройте очередь";
    el("help").textContent = "Перейдите в панель Tearin Bot и нажмите на значок расширения там. Если панель уже открыта, обновите страницу.";
    el("open").hidden = false;
    el("open").onclick = () => chrome.tabs.create({url:"https://tearin-bot.ru/"});
    if (session.tabId != null) show("Подключена другая вкладка");
    return;
  }
  const saved = await chrome.storage.local.get(["key","port"]);
  const mapped = !!(preview.fields.user && preview.fields.title);
  el("key").value = saved.key || "";
  el("port").value = saved.port || 5000;
  el("settings").open = !saved.key;
  el("heading").textContent = active ? "Ваша трансляция" : mapped ? "Поля сохранены" : "Свяжите приложение";
  el("help").textContent = active ? "Оставьте вкладку с очередью открытой." : mapped ?
    "Проверьте данные ниже и подключите эту вкладку." :
    "В приложении выберите Tearin Bot, нажмите SAVE и скопируйте ключ. Для настройки дождитесь первого заказа.";
  document.querySelector("main").hidden = false;
  document.querySelector("dl").hidden = !mapped;
  el("edit").hidden = !mapped;
  if (mapped) {
    el("start").textContent = active ? "Проверить подключение" : "Подключить эту вкладку";
    const refresh = async () => {
      const {values,fields} = await panel("preview");
      el("nick").textContent = values.user || "Нет заказа";
      el("song").textContent = values.title || "—";
      el("queue").textContent = !fields.waiting ? "Без отслеживания" : values.waiting || "Пусто";
    };
    await refresh();
    setInterval(() => refresh().catch(() => show("Обновите страницу Tearin Bot")),1500);
  }
  if (active) show(Date.now()-session.updated > 15000 ? "Нет свежих данных" : session.status || "Проверка…", Date.now()-session.updated < 15000 && session.status?.startsWith("Подключено"));
  else if (session.tabId != null) show("Подключена другая вкладка. Отключите её перед сменой.");
  async function connect(wizard) {
    const key = el("key").value.trim(), port = Number(el("port").value);
    if (!key || !Number.isInteger(port) || port < 1 || port > 65535) {
      el("settings").open = true;
      return show("Вставьте ключ и проверьте порт.");
    }
    if (!active && session.tabId != null) return show("Сначала отключите другую вкладку.");
    el("start").disabled = el("edit").disabled = true;
    show("Проверяем связь с приложением…");
    try {
      const response = await fetch("http://127.0.0.1:" + port + "/tearin", {
        method:"POST", redirect:"error", signal:AbortSignal.timeout(4000),
        headers:{"Authorization":"Bearer " + key,"Content-Type":"application/json"},
        body:JSON.stringify({check:true})
      });
      if (!response.ok || (await response.json()).bridge !== "tearin") {
        el("settings").open = true;
        return show(response.status === 403 ? "Включите приём реквестов в режиме Tearin Bot, сохраните настройки и проверьте ключ." : "Обновите приложение и проверьте порт.");
      }
      await chrome.storage.local.set({key, port});
      if (wizard) {
        await panel("wizard");
        window.close();
      } else {
        const status = await panel("connect");
        if (status.startsWith("Подключено")) location.reload();
        else show(status);
      }
    } catch { show("Запустите приложение, проверьте порт и обновите страницу Tearin Bot."); }
    finally { el("start").disabled = el("edit").disabled = false; }
  }
  el("start").onclick = () => connect(!mapped);
  el("edit").onclick = () => connect(true);
}
init().catch(() => show("Обновите страницу и снова откройте расширение."));
