const panelTests = (async () => {
  let transmitted;
  const chrome = {runtime:{
    sendMessage:async message => {
      if (message.type === "settings") return {fields:{}, connected:false};
      if (message.type === "connect") return true;
      transmitted = message.data;
      return "Подключено";
    },
    onMessage:{addListener:() => {}}
  }};
  /*panel*/
  await ready;
  function reloadPanel() {
    const lumaDesktop = true;
    /*panel*/
    return {action:window.lumaCue, save:connect, selected:fields, close:()=>closeWizard?.()};
  }
  const savedFields = {user:".current b",title:".current span",control:"button.pause",
    clock:"time",cover:".art",artist:"em",waiting:".queue li",pauseIcon:"icon"};
  const initial = reloadPanel();
  if (initial.action("restore")) throw Error("Connected without saved fields");
  await initial.save(savedFields);
  const restored = reloadPanel();
  if (!restored.action("restore") || JSON.stringify(restored.selected) !== JSON.stringify(savedFields))
    throw Error("Desktop fields lost on reload");
  restored.action("disconnect");
  const offline = reloadPanel();
  if (offline.action("restore") || !offline.action("connect")) throw Error("Disconnect lost settings");
  if (!reloadPanel().action("restore")) throw Error("Reconnect not persisted");
  localStorage.removeItem("lumacue.connected");
  if (!reloadPanel().action("restore")) throw Error("Legacy settings lost");
  const lists = document.createElement("section");
  lists.className = "queue-picker";
  lists.innerHTML = '<select name="queue"><option value="a">One</option><option value="b">Two</option></select>';
  document.body.append(lists);
  const choice = lists.querySelector("select");
  choice.value = "b";
  if (!reloadPanel().action("remember")) throw Error("Queue not saved");
  choice.value = "a";
  const fresh = reloadPanel();
  fresh.action("restore");
  fresh.action("read");
  if (choice.value !== "b" || fresh.selected.waiting !== savedFields.waiting)
    throw Error("Queue lost after reboot");
  choice.value = "a";
  fresh.action("read");
  if (choice.value !== "a") throw Error("Overrode manual queue change");
  choice.value = "b";
  fresh.action("remember");
  lists.remove();
  const delayed = reloadPanel();
  delayed.action("restore");
  if (delayed.action("read") !== null) throw Error("Polling default queue while page loads");
  choice.value = "a";
  document.body.append(lists);
  delayed.action("read");
  if (choice.value !== "b") throw Error("Late queue discarded");
  delayed.action("disconnect");
  choice.value = "a";
  const inactive = reloadPanel();
  if (inactive.action("restore") || inactive.action("read") || choice.value !== "a") throw Error("Disconnected queue restored");
  lists.remove();
  localStorage.removeItem(queueKey);
  localStorage.removeItem("lumacue.connected");
  localStorage.removeItem("lumacue.fields");
  delete window.lumaCue;
  const test = document.createElement("section");
  document.body.append(test);
  test.innerHTML = '<div class="current"><b>Заказал @Alice</b><span>First</span></div>' +
    '<ul class="queue"><li><span>Second</span></li><li><span>Third</span></li></ul>';
  const attach = Element.prototype.attachShadow;
  let ui;
  Element.prototype.attachShadow = function(options) { return ui = attach.call(this, options); };
  wizard();
  Element.prototype.attachShadow = attach;
  const click = selector => test.querySelector(selector).click();
  click("b");
  click("b");
  if (ui.querySelector("h2").textContent !== "Название трека") throw Error("Duplicate choice");
  click("span");
  ui.querySelector("#next").click();
  if (!ui.querySelector("output").textContent.includes("Без отслеживания")) throw Error("Skip queue");
  ui.querySelector("#back").click();
  click("li span");
  if (!ui.querySelector("output").textContent.includes("Second")) throw Error("Queue preview");
  await ui.querySelector("#next").onclick();
  if (!connected || transmitted.user !== "Alice" || !transmitted.waiting) throw Error("Pairing");
  connected = false;
  closeWizard();
  if (snapshot().user !== "Alice" || !snapshot().waiting || snapshot().title !== "First")
    throw Error("Tearin field selection");
  test.querySelector("ul").replaceChildren();
  test.querySelector("b").textContent = "Заказал Bob";
  if (snapshot().user !== "Bob" || snapshot().waiting) throw Error("Tearin queue update");
  const art = document.createElement("img");
  art.style.cssText = "width:80px;height:80px";
  Object.defineProperty(art, "currentSrc", {value:"https://example.org/album.jpg"});
  test.querySelector(".current").append(art);
  if (snapshot().cover !== art.currentSrc) throw Error("Missing request cover");
  const singer = document.createElement("em");
  singer.textContent = "Singer";
  test.querySelector(".current").append(singer);
  fields.artist = selector(singer);
  fields.cover = selector(art);
  if (snapshot().artist !== "Singer" || snapshot().cover !== art.currentSrc) throw Error("Selected artwork and artist");
  singer.textContent = "Second";
  if (snapshot().artist !== "Second") throw Error("Artist change");
  test.querySelector("ul").innerHTML = "<li><span>Очередь пуста</span></li>";
  const toggle = document.createElement("button");
  toggle.title = "Пауза";
  test.append(toggle);
  if (snapshot().playing !== true) throw Error("Tearin controls: play");
  toggle.title = "Продолжить";
  if (snapshot().playing !== false) throw Error("Tearin controls: pause without media");
  toggle.title = "";
  toggle.innerHTML = '<svg><path d="M0 0 H4 V8 Z"/></svg>';
  fields.control = selector(toggle);
  fields.pauseIcon = buttonIcon(toggle);
  if (snapshot().playing !== true) throw Error("Tearin selected pause icon");
  toggle.querySelector("path").setAttribute("d","M0 0 L8 4 L0 8 Z");
  if (snapshot().playing !== false) throw Error("Tearin selected play icon");
  toggle.remove();
  const timer = document.createElement("time");
  timer.textContent = "0:12 / 3:00";
  test.append(timer);
  fields.clock = selector(timer);
  snapshot();
  lastClock.since -= 3000;
  if (snapshot().playing !== false) throw Error("Frozen time");
  timer.textContent = "0:13 / 3:00";
  if (snapshot().playing !== true) throw Error("Clock restart");
  timer.remove();
  const media = document.createElement("audio");
  Object.defineProperties(media, {duration:{value:90,writable:true}, currentTime:{value:25,writable:true},
    ended:{value:false,writable:true}, paused:{value:false,writable:true}});
  test.append(media);
  if (!snapshot().playing) throw Error("Playing request missing");
  media.paused = true;
  if (snapshot().playing || !snapshot().user) throw Error("Pause lost the request");
  media.currentTime = 0;
  if (snapshot().user) throw Error("Stopped request still visible");
  if (snapshot().user) throw Error("Stopped request reappeared");
  media.paused = false;
  if (!snapshot().playing) throw Error("Restart lost");
  media.paused = true;
  media.duration = NaN;
  if (snapshot().user) throw Error("Unloaded request still visible");
  media.duration = 90;
  media.ended = true;
  if (snapshot().user || snapshot().waiting) throw Error("Finished request still visible");
  test.querySelector("li span").textContent = "Next track";
  if (!snapshot().waiting) throw Error("Lost next request");
  test.remove();

  // Run the desktop bridge with the periodic fallback disabled.
  const packets = [];
  window.ipc = {postMessage: packet => packets.push(JSON.parse(packet))};
  localStorage.setItem("lumacue.fields",JSON.stringify(savedFields));
  localStorage.setItem("lumacue.connected","1");
  localStorage.removeItem(queueKey);
  const block = document.createElement("section");
  block.innerHTML = '<ul class="queue"></ul><div class="current"><b></b><span></span></div>';
  document.body.append(block);
  {
    const setInterval = () => -1;
    /*desktop-panel*/
  }
  if (packets.length !== 1 || packets[0].waiting) throw Error("Initial desktop queue");
  const list = block.querySelector("ul");
  list.innerHTML = "<li><span>New request</span></li>";
  await Promise.resolve();
  if (!packets.at(-1).waiting) throw Error("No immediate enqueue notification");
  list.querySelector("span").firstChild.data = "Очередь пуста";
  await Promise.resolve();
  if (packets.at(-1).waiting) throw Error("Queue text change missed");
  block.querySelector("b").textContent = "@Alice";
  block.querySelector(".current span").textContent = "First";
  await Promise.resolve();
  if (packets.at(-1).user !== "Alice" || packets.at(-1).title !== "First")
    throw Error("No immediate playback notification");
  const firstId=packets.at(-1).play_id;
  const counter=document.createElement("time");
  counter.textContent="0:12 / 3:00";
  block.append(counter);
  await Promise.resolve();
  if(!packets.at(-1).coarse || !packets.at(-1).observed_ms || packets.at(-1).position!==12 || packets.at(-1).duration!==180)
    throw Error("Desktop clock missing");
  block.querySelector("b").textContent="@Bob";
  await Promise.resolve();
  if(!packets.at(-1).switching || packets.at(-1).title)throw Error("Mixed old title and new user");
  block.querySelector(".current span").textContent="Second";
  counter.textContent="0:01 / 2:00";
  await Promise.resolve();
  const second=packets.at(-1);
  if(second.user!=="Bob" || second.title!=="Second" || second.play_id===firstId || second.position!==1)
    throw Error("Split fields failed");
  media.ended=false;
  media.paused=false;
  media.playbackRate=1.25;
  media.currentTime=41;
  block.append(media);
  media.dispatchEvent(new Event("playing"));
  if(packets.at(-1).rate!==1.25 || packets.at(-1).position!==41 || packets.at(-1).duration!==90)
    throw Error("Clock overrode real media");
  media.currentTime=0;
  media.dispatchEvent(new Event("seeked"));
  if(packets.at(-1).play_id!==second.play_id || !packets.at(-1).seek)
    throw Error("Seek mistaken for new request");
  media.ended=true;
  media.dispatchEvent(new Event("ended"));
  if(!packets.at(-1).switching)throw Error("Missing end transition");
  media.ended=false;
  media.dispatchEvent(new Event("playing"));
  await new Promise(resolve=>setTimeout(resolve,510));
  if(packets.at(-1).play_id===second.play_id || packets.at(-1).title!=="Second")
    throw Error("Repeated request lost");
  media.paused=true;
  media.currentTime=20;
  media.dispatchEvent(new Event("pause"));
  if(packets.at(-1).playing!==false || packets.at(-1).finished)throw Error("Pause ended the queue");
  media.ended=true;
  media.dispatchEvent(new Event("ended"));
  await new Promise(resolve=>setTimeout(resolve,560));
  if(!packets.at(-1).finished || packets.at(-1).waiting)throw Error("Stale labels kept queue alive");
  media.remove();
  block.querySelector("b").textContent="@Carol";
  block.querySelector(".current span").textContent="Third";
  counter.textContent="1:59 / 2:00";
  await Promise.resolve();
  if(packets.at(-1).finished)throw Error("Clock finished early");
  counter.textContent="2:00 / 2:00";
  await Promise.resolve();
  await new Promise(resolve=>setTimeout(resolve,700));
  counter.textContent="2:00 / 2:00";
  await Promise.resolve();
  await new Promise(resolve=>setTimeout(resolve,530));
  if(!packets.at(-1).finished)throw Error("Clock-only end missed");
  counter.textContent="0:02 / 1:00";
  block.querySelector("b").textContent="@Next";
  block.querySelector(".current span").textContent="Fourth";
  list.querySelector("span").textContent="Next order";
  await Promise.resolve();
  media.ended=false;media.paused=false;
  block.append(media);
  media.dispatchEvent(new Event("playing"));
  media.ended=true;
  media.dispatchEvent(new Event("ended"));
  list.querySelector("span").textContent="Очередь пуста";
  block.querySelector("b").textContent="";
  await new Promise(resolve=>setTimeout(resolve,560));
  if(packets.at(-1).finished || !packets.at(-1).switching)
    throw Error("Loading the next order ended the queue");
  const countBeforeWake=packets.length;
  document.dispatchEvent(new Event("resume"));
  if(packets.length!==countBeforeWake+1 || !packets.at(-1).switching)
    throw Error("Missing snapshot after WebView resumes");
  block.remove();
})();
