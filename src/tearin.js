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
  // React in the same event loop turn, even when WebView2 throttles timers.
  // Observe the chosen clock, but not continuous progress-bar style changes.
  const queueObserver = new MutationObserver(records => {
    const selector = [fields.waiting, fields.user, fields.title, fields.clock].filter(Boolean).join(",");
    if (!selector || !interval) return;
    for (const change of records) {
      const target = change.target.nodeType === 1 ? change.target : change.target.parentElement;
      if (target?.closest(selector)) return report();
      for (const node of change.addedNodes) {
        if (node.nodeType === 1 && (node.matches(selector) || node.querySelector(selector)))
          return report();
      }
      if (change.type === "attributes" && target.querySelector(selector)) return report();
    }
  });
  const playbackEvents = ["play","playing","pause","ended","loadedmetadata","seeked","ratechange","durationchange"];
  function startReporting(){
    if(!interval){
      interval=setInterval(report,750);
      queueObserver.observe(document.body,{subtree:true,childList:true,characterData:true,
        attributes:true,attributeFilter:["hidden","class"]});
      for(const type of playbackEvents)document.addEventListener(type,report,true);
    }
    report();
  }
  function action(label,fn){
    const button=document.createElement("button");
    button.textContent=label;
    button.onclick=fn;
    buttons.append(button);
  }
  let current=null, pending=null, boundary=false, serial=0, settleTimer, endedAt=null;
  let expectingNext=false;
  function report(event){
    const value=window.lumaCue("read");
    if(!value)return;
    if(event?.target instanceof HTMLMediaElement && lastPlayer && event.target!==lastPlayer)return;
    const now=performance.now();
    const src=lastPlayer?.currentSrc || "";
    if(value.finished || (event?.type==="ended" && event.target===lastPlayer) ||
       (endedAt!==null && !value.user && !value.title)){
      boundary=true;
      if(endedAt===null){
        endedAt=now;
        expectingNext=!!current?.waiting;
      }
      expectingNext ||= value.waiting;
      // Let the next player start before deciding that an empty row is final.
      if(expectingNext || now-endedAt<500){
        if(!expectingNext){
          clearTimeout(settleTimer);
          settleTimer=setTimeout(report,Math.ceil(501-(now-endedAt)));
        }
        publish({user:"",title:"",waiting:value.waiting,switching:true});
      }else{
        publish({user:"",title:"",waiting:false,finished:true});
      }
      return;
    }
    endedAt=null;
    if(current && (event?.type==="ended" || (src && current.src && current.src!==src)))boundary=true;
    if(event?.type==="seeked" && event.target===lastPlayer)value.seek=true;
    const complete=value.user && value.title;
    if(!complete && current && !value.waiting && lastPlayer?.isConnected && !lastPlayer.ended &&
       (!lastPlayer.paused || lastPlayer.currentTime>0)){
      publish({user:"",title:"",waiting:false,uncertain:true});
      return;
    }
    const userChanged=current && value.user!==current.user;
    const titleChanged=current && value.title!==current.title;
    // Tearin can replace the two labels in separate DOM updates. Give a
    // single changed field a short settling window; never publish both halves.
    const partial=complete && current && userChanged!==titleChanged;
    const repeated=complete && boundary && !userChanged && !titleChanged;
    let hold=false;
    if(partial || repeated){
      const key=JSON.stringify([value.user,value.title]);
      if(pending?.key!==key){
        pending={key,until:now+(partial?180:450)};
        clearTimeout(settleTimer);
        settleTimer=setTimeout(report,pending.until-now+1);
      }
      hold=now<pending.until;
    }else pending=null;
    if(hold || !complete){
      if(current && (boundary || partial)){
        publish({user:"",title:"",waiting:value.waiting,switching:true});
        return;
      }
    }else{
      if(!current || userChanged || titleChanged || boundary)serial++;
      current={user:value.user,title:value.title,src,waiting:value.waiting};
      boundary=false;
      value.play_id=String(serial);
    }
    publish(value);
  }
  function publish(value){
    const packet=JSON.stringify(value);
    if(packet===previous&&performance.now()-heartbeat<5000)return;
    previous=packet;
    heartbeat=performance.now();
    if (Number.isFinite(value.position)) value.observed_ms=Date.now();
    window.ipc.postMessage(JSON.stringify(value));
    if(status.textContent!==" Подключено")status.textContent=" Подключено";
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
    clearTimeout(settleTimer);
    pending=current=null;
    endedAt=null;
    boundary=false;
    clearInterval(interval);
    queueObserver.disconnect();
    for(const type of playbackEvents)document.removeEventListener(type,report,true);
    interval=null;
    previous="";
    window.lumaCue("disconnect");
    window.ipc.postMessage('{"disconnect":true}');
    status.textContent=" Отключено";
  });
  action("☰",()=>{for(const child of buttons.children)if(child.textContent!=="☰")child.hidden=!child.hidden});
  buttons.append(status);
  function restoreReporting(){
    if(!interval)return;
    previous="";
    report();
  }
  window.addEventListener("pageshow",restoreReporting);
  document.addEventListener("resume",restoreReporting);
  window.addEventListener("online",restoreReporting);
  document.addEventListener("visibilitychange",()=>{
    window.lumaCue(document.hidden?"background":"foreground");
    restoreReporting();
  });
  if(document.hidden)window.lumaCue("background");
  if(window.lumaCue(/*startup*/))startReporting();
})()
