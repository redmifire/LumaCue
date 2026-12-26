(() => {
  if (location.origin !== "https://tearin-bot.ru" || window.lumaCue) return;
  const lumaDesktop = true;
  /*bridge*/
  const dock = document.createElement("div");
  dock.style.cssText="position:fixed;top:6px;right:10px;z-index:2147483645";
  const bar=dock.attachShadow({mode:"closed"});
  bar.innerHTML='<style>div{background:#202127;color:#ffd2af;box-shadow:0 2px 12px #0005;padding:6px;border-radius:8px;font:14px Segoe UI}button{background:#393b44;border:none;color:white;padding:7px;cursor:pointer;border-radius:5px;margin:2px}button:hover{background:#555869}</style>';
  const buttons=document.createElement("div");
  const status=document.createElement("span");
  bar.append(buttons);
  document.body.append(dock);
  let previous="",heartbeat=0;
  let interval;
  function startReporting(){
    if(!interval)interval=setInterval(report,750);
    report();
  }
  function action(label,fn){
    const button=document.createElement("button");
    button.textContent=label;
    button.onclick=fn;
    buttons.append(button);
  }
  function report(){
    const value=window.lumaCue("read");
    if(!value)return;
    const packet=JSON.stringify(value);
    if(packet===previous&&performance.now()-heartbeat<5000)return;
    previous=packet;
    heartbeat=performance.now();
    window.ipc.postMessage(packet);
    status.textContent=" Подключено";
  }
  action("Назад",()=>history.back());
  action("Обновить",()=>location.reload());
  action("Выбрать поля",()=>window.lumaCue("wizard"));
  action("Запомнить очередь",()=>status.textContent=window.lumaCue("remember")?" Сохранено":" Открой очередь");
  action("Подключить",()=>{
    if(!window.lumaCue("connect")){status.textContent=" Выбери поля";return}
    startReporting();
  });
  action("Отключить",()=>{
    clearInterval(interval);
    interval=null;
    previous="";
    window.lumaCue("disconnect");
    window.ipc.postMessage('{"disconnect":true}');
    status.textContent=" Отключено";
  });
  action("☰",()=>{for(const child of buttons.children)if(child.textContent!=="☰")child.hidden=!child.hidden});
  buttons.append(status);
  document.addEventListener("visibilitychange",()=>window.lumaCue(document.hidden?"background":"foreground"));
  if(document.hidden)window.lumaCue("background");
  if(window.lumaCue(/*startup*/))startReporting();
})()
