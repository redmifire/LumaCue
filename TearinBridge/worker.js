chrome.storage.local.setAccessLevel({accessLevel:"TRUSTED_CONTEXTS"});
let chain = Promise.resolve();
async function relay(message, sender) {
  const {tabId} = await chrome.storage.session.get("tabId");
  if (sender.origin === "https://tearin-bot.ru" && sender.tab) {
    if (message.type === "settings") {
      const {fields} = await chrome.storage.local.get("fields");
      return {fields:fields || {}, connected:tabId === sender.tab.id};
    }
    if (message.type === "connect") {
      await chrome.storage.local.set({fields:message.fields});
      await chrome.storage.session.set({tabId:sender.tab.id});
      return true;
    }
  }
  const stop = message.type === "stop" && !sender.tab;
  if (!stop && (message.type !== "snapshot" || sender.tab?.id !== tabId ||
                sender.origin !== "https://tearin-bot.ru")) return "Вкладка не подключена";
  const {key, port} = await chrome.storage.local.get(["key","port"]);
  if (stop) {
    await chrome.storage.session.remove("tabId");
    if (tabId != null) chrome.tabs.sendMessage(tabId,{type:"disconnect"}).catch(() => {});
  }
  let status;
  try {
    const response = await fetch("http://127.0.0.1:" + port + "/tearin", {
      method:"POST", redirect:"error", signal:AbortSignal.timeout(4000),
      headers:{"Authorization":"Bearer " + key,"Content-Type":"application/json"},
      body:JSON.stringify(stop ? {disconnect:true} : message.data)
    });
    status = response.ok ? (stop ? "Отключено" : "Подключено · " + (message.data.user || "ожидание"))
      : response.status === 403 ? "Проверьте ключ и режим Tearin Bot" : "Ошибка HTTP " + response.status;
  } catch { status = "Нет связи с приложением. Проверьте порт и запуск EXE."; }
  await chrome.storage.session.set({status,updated:Date.now()});
  return status;
}
chrome.runtime.onMessage.addListener((message,sender,respond) => {
  chain = chain.then(() => relay(message,sender)).catch(() => "Ошибка связи");
  chain.then(respond);
  return true;
});
chrome.tabs.onRemoved.addListener(async id => {
  const {tabId} = await chrome.storage.session.get("tabId");
  if (id === tabId) chain = chain.then(() => relay({type:"stop"},{})).catch(() => {});
});
