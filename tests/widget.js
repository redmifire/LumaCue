// Use the widget's real layout, font endpoint and poller with simulated SMTC data.
(async () => {
  function check(condition, message) {
    if (!condition) throw new Error(message);
  }
  await panelTests;
  await loadServerConfig();
  await document.fonts.ready;
  for (let i = 0; !customFace && i < 100; i++) {
    await new Promise(resolve => setTimeout(resolve, 10));
  }
  check(customFace?.status === "loaded", "font did not load");
  check(getComputedStyle(els.artist).fontFamily.includes("WidgetFont"), "font not applied");
  CONFIG.font = "Inter";
  CONFIG.fontUrl = null;
  await applyFont();
  check(!customFace && !document.fonts.size, "custom font not released");

  const swatch = document.createElement("canvas");
  swatch.width = swatch.height = 40;
  const ctx = swatch.getContext("2d");
  ctx.fillStyle = "#111";
  ctx.fillRect(0,0,40,40);
  check(!coverColor(swatch), "monochrome fallback");
  ctx.fillStyle = "#ff4020";
  ctx.fillRect(0,0,20,20);
  state.lastThumb = swatch.toDataURL();
  updateCover();
  await els.coverBg.decode();
  await new Promise(resolve => setTimeout(resolve, 50));
  const accent = () => document.documentElement.style.getPropertyValue("--accent");
  check(accent().startsWith("rgb(255,") && accent() === coverColor(swatch), "cover accent");
  CONFIG.autoAccent = false;
  applyVisualConfig();
  check(accent() === CONFIG.accentColor, "manual override");
  CONFIG.autoAccent = true;
  state.lastThumb = "";
  updateCover();
  check(accent() === CONFIG.accentColor, "missing cover");
  renderLyricsLines("plain", ["test"]);
  const size = element => parseFloat(getComputedStyle(element).fontSize);
  const titleSize = size(els.titleTrack), lineSize = size(state.lineEls[0]);
  const frame = document.createElement("iframe");
  frame.style.cssText = "position:fixed;left:0;top:0;border:0";
  document.body.append(frame);
  const doc = frame.contentDocument;
  doc.head.append(document.querySelector("style").cloneNode(true));
  doc.body.append(els.cardAnim.cloneNode(true));
  const savedConfig = {...CONFIG};
  CONFIG.tilt = CONFIG.sway = false;
  for (const [width, height] of [[512,512],[1000,1000],[1280,720],[1920,1080],[3840,2160]]) {
    frame.width = width;
    frame.height = height;
    void frame.offsetHeight;
    sizeCard(frame.contentWindow);
    const side = doc.querySelector(".card").clientWidth;
    check(side === Math.round(height - 2 * Math.min(34,height*.06)), "card dimensions " + height + " got " + side);
    for (const [selector, ratio] of [[".title-track",.06],[".lyric-line",.068],[".artist",.045],[".requester",.04]]) {
      check(Math.abs(size(doc.querySelector(selector)) - side*ratio) < .1, selector + " at " + height);
    }
  }
  CONFIG.tilt = CONFIG.sway = true;
  const wrap = doc.querySelector(".card-wrap");
  for (const [width,height] of [[1000,1000],[600,900],[1920,1080],[3840,2160]]) {
    frame.width = width;
    frame.height = height;
    void frame.offsetHeight;
    for (const intensity of [1,2.5]) {
      CONFIG.swayIntensity = intensity;
      sizeCard(frame.contentWindow);
      for (let t=0; t<100; t+=.5) {
        wrap.style.setProperty("--sway-transform",swayTransform(t,wrap.clientWidth));
        const rect = wrap.getBoundingClientRect();
        check(rect.left >= 0 && rect.top >= 0 && rect.right <= width && rect.bottom <= height,
              "card clipped at " + width + " x " + height + " time " + t);
      }
    }
  }
  doc.body.classList.add("crew","theme-crew-dark");
  frame.width = 1000;
  frame.height = 400;
  void frame.offsetHeight;
  sizeCard(frame.contentWindow);
  check(wrap.clientWidth > wrap.clientHeight * 3, "crew aspect ratio");
  for (let t=0; t<100; t+=.5) {
    wrap.style.setProperty("--sway-transform",swayTransform(t,wrap.clientWidth));
    const r = wrap.getBoundingClientRect();
    check(r.left >= 0 && r.top >= 0 && r.right <= 1000 && r.bottom <= 400, "crew motion");
  }
  Object.assign(CONFIG, savedConfig);
  frame.remove();
  CONFIG.titleScale = 1.4;
  applyVisualConfig();
  check(size(els.titleTrack) > titleSize && size(state.lineEls[0]) === lineSize, "title only");
  CONFIG.lyricsScale = 0.7;
  applyVisualConfig();
  check(size(els.titleTrack) > titleSize && size(state.lineEls[0]) < lineSize, "lyrics only");
  CONFIG.titleScale = CONFIG.fontScale = CONFIG.lyricsScale = 3;
  els.requester.hidden = false;
  els.requester.textContent = "Заказал @Test";
  state.lineEls[0].textContent = "Проверка длинной строки при максимальном увеличении текста";
  applyVisualConfig();
  updateLyricScroll(0);
  check(els.lyricsWrap.offsetHeight > 0 && state.lineEls[0].offsetHeight <= els.lyricsWrap.offsetHeight*.75, "fit large lyrics");
  check(els.lyricsWrap.offsetTop >= els.requester.offsetTop + els.requester.offsetHeight, "requester overlap");
  check(els.lyricsWrap.offsetTop + els.lyricsWrap.offsetHeight <= els.meta.offsetTop, "metadata overlap");
  CONFIG.titleScale = CONFIG.fontScale = CONFIG.lyricsScale = 1;
  applyVisualConfig();
  renderLyricsLines("plain", ["Previous", "Очень длинная строка для проверки переноса слов в карточке", "X".repeat(90), "End"]);
  for (const index of [1, 2, 0]) {
    updateLyricScroll(index);
    centerLyrics(index, true);
    const mid = els.lyricsWrap.clientHeight / 2;
    const shift = new DOMMatrix(getComputedStyle(els.lyricsTrack).transform).m42;
    check(state.lineEls[index].classList.contains("in-frame"), "missing current line");
    for (const line of state.lineEls.filter(el => el.classList.contains("in-frame"))) {
      const top = mid + shift + line.offsetTop;
      check(top >= 0 && top + line.offsetHeight <= 2 * mid, "partial neighbour");
      check(line.scrollWidth <= els.lyricsWrap.clientWidth, "horizontal lyric overflow");
    }
  }
  renderLyricsLines("plain", ["test"]);
  els.requester.hidden = true;
  CONFIG.titleScale = CONFIG.fontScale = CONFIG.lyricsScale = 1;
  els.titleTrack.textContent = "Test";
  els.artist.textContent = "Artist";
  els.requester.hidden = false;
  els.clock.textContent = "1:23 / 3:21";
  for (const theme of ["Crew Dark","Crew Light"]) {
    CONFIG.theme = theme;
    CONFIG.titleScale = CONFIG.fontScale = 1.6;
    CONFIG.lyricsScale = 1.36;
    applyVisualConfig();
    check(els.meta.scrollHeight <= els.meta.clientHeight + 1, "crew metadata clipped");
    const art = els.coverPlaceholder;
    check(art.offsetWidth > 0 && art.offsetLeft + art.offsetWidth < els.meta.offsetLeft,"cover and metadata");
    check(els.meta.offsetTop + els.meta.offsetHeight <= els.lyricsWrap.offsetTop, "crew lyrics position");
    check(els.progressBar.offsetTop > els.lyricsWrap.offsetTop && els.clock.offsetTop > els.progressBar.offsetTop, "crew progress");
    check(els.clock.offsetTop + els.clock.offsetHeight < els.card.clientHeight, "crew time clipped");
    check(els.card.clientWidth > 3*els.card.clientHeight, "crew layout");
  }
  CONFIG.theme = "cassette";
  applyVisualConfig();
  const tape = els.card.querySelector(".tape");
  check(tape.clientWidth > els.card.clientWidth*.55 && tape.querySelectorAll(".reel").length === 2, "cassette reels");
  check(els.meta.offsetTop + els.meta.offsetHeight <= tape.offsetTop, "cassette title overlaps reels");
  check(tape.offsetTop + tape.offsetHeight <= els.lyricsWrap.offsetTop, "cassette text overlaps reels");
  check(els.card.clientWidth / els.card.clientHeight > 1.57 && els.card.clientWidth / els.card.clientHeight < 1.61, "cassette aspect");
  check(els.clock.offsetTop + els.clock.offsetHeight <= els.card.clientHeight, "cassette time");
  CONFIG.theme = savedConfig.theme;
  CONFIG.titleScale = CONFIG.fontScale = CONFIG.lyricsScale = 1;
  els.requester.hidden = true;
  applyVisualConfig();
  check(!document.body.classList.contains("crew") && getComputedStyle(els.clock).display==="none","theme reset");

  let now = Date.now();
  Date.now = () => now;
  window.requestAnimationFrame = () => {};
  const session = {
    source_app_id: "test",
    playback_info: { PlaybackStatus: 4 },
    media_properties: { Title: "A" },
    timeline_properties: {},
  };
  function mockPlayer(snapshot) {
    return async url => {
      if (url === API_URL) return {ok:true, json:async () => snapshot()};
      const title = session.media_properties.Title;
      const syncedLyrics = [10,20,50,80].map(s =>
        "[" + Math.floor(s/60) + ":" + String(s%60).padStart(2,"0") + "]" + title + s*1000).join("\n");
      return {ok:true, json:async () => ({syncedLyrics})};
    };
  }
  window.fetch = mockPlayer(() => ({sessions:[session]}));
  async function poll(title, position, stamp, duration = 100000) {
    session.media_properties.Title = title;
    session.timeline_properties = {
      Position: position, EndTime: duration, LastUpdatedTime: stamp ? new Date(stamp).toISOString() : null,
    };
    await pollSmtc();
    animationLoop(performance.now());
  }
  const previous = now;
  for (const isRequest of [false, true]) {
    const sample = (position, changed) => updateTimeline({
      Position:position, EndTime:180000, LastUpdatedTime:new Date(now).toISOString()
    }, {PlaybackStatus:4}, changed, true, isRequest);
    sample(130000, true);
    for (let i=0; i<7; i++) {
      now += 750;
      const actual = 7000 + i*750;
      sample(actual, i===0);
      check(currentPosition(now)===actual, "late start stayed behind playback");
    }
  }
  now = previous;
  await poll("A", 99000, previous);
  CONFIG.theme = "cassette";
  applyVisualConfig();
  animationLoop(performance.now());
  const reel = els.card.querySelector(".reel");
  check(getComputedStyle(reel).animationPlayState === "running", "reel movement");
  check(parseFloat(els.card.style.getPropertyValue("--takeup")) > 35, "reel progress");
  CONFIG.theme = savedConfig.theme;
  applyVisualConfig();
  check(state.activeIndex === 3, "initial mid-track sync");
  now += 1000;
  await poll("B", 99000, previous);
  check(cachedLyrics?.trackKey === state.trackKey && cachedLyrics.rows === state.lyricRows,
    "previous lyrics retained");
  check(state.activeIndex === 0 && els.progressFill.style.transform === "scaleX(0)", "old progress");
  check(els.lyricsTrack.querySelector(".active.in-frame")?.textContent === "B10000", "missing intro line");
  check(document.querySelectorAll(".outgoing").length === 1, "missing fade");
  const key = state.trackKey;
  now += 750;
  await poll("B", 100000, now, 100000);
  check(state.activeIndex === 0, "old end reported again");
  now += 750;
  await poll("B", 0, previous - 200000, 120000);
  check(state.trackKey === key && state.activeIndex === 0, "late duration or stale timestamp");
  now += 8000;
  await poll("B", 0, previous - 200000, 120000);
  check(currentPosition(now) === 9500 && state.activeIndex === 0, "intro clock");
  now += 500;
  await poll("B", 10000, now, 120000);
  check(state.activeIndex === 0, "first line");
  await poll("B", 20000, now, 120000);
  check(state.activeIndex === 1, "second line timestamp");
  await poll("B", 65000, now, 120000);
  check(state.activeIndex === 2, "seek");
  now += 500;
  await poll("B", 65000, now, 120000);
  check(currentPosition(now)===65500,"backward jitter");
  now += 500;
  check(currentPosition(now)>65500 && currentPosition(now)<66000,"soft clock correction");
  await poll("B", 64000, now-1500, 120000);
  check(currentPosition(now)>65500,"late sample was applied");
  await poll("B", 15000, now, 120000);
  check(state.activeIndex===0 && currentPosition(now)===15000,"seek backwards");
  await poll("B", 65000, now, 120000);
  session.playback_info.PlaybackStatus = 5;
  await poll("B", 65000, now, 120000);
  now += 5000;
  check(currentPosition(now) === 65000, "pause");
  session.playback_info.PlaybackStatus = 4;
  await poll("B", 65000, now, 120000);
  await poll("C", 0, null);
  const interrupted = outgoingFade;
  await poll("D", 0, null);
  check(interrupted?.playState === "idle", "previous fade still running");
  check(document.querySelectorAll(".outgoing").length === 1, "stacked transitions");
  now += 3000;
  await poll("D", 0, null);
  check(currentPosition(now) === 3000, "no timestamp");
  document.querySelector(".outgoing").getAnimations()[0].finish();
  await new Promise(resolve => setTimeout(resolve, 100));
  check(!document.querySelector(".outgoing"), "fade not removed");
  const request = { ...session, requester: "Тест", request_id: "17" };
  window.fetch = mockPlayer(() => ({sessions:[], song_request:request}));
  await pollSmtc();
  check(!els.requester.hidden && els.requester.textContent.includes("@Тест"), "missing requester");
  await els.coverBg.decode();
  check(els.coverBg.naturalWidth === 640, "missing request fallback");
  request.media_properties = {...session.media_properties, Thumbnail:swatch.toDataURL()};
  await pollSmtc();
  await els.coverBg.decode();
  check(els.coverBg.naturalWidth === 40, "late request cover");
  check(!requestArt.fallback, "fallback retained after cover loaded");
  request.media_properties.Thumbnail = "data:image/png;base64,AAAA";
  await pollSmtc();
  await new Promise(resolve => setTimeout(resolve, 100));
  await pollSmtc();
  await els.coverBg.decode();
  check(els.coverBg.naturalWidth === 640, "broken request cover");
  CONFIG.showWhilePaused = true;
  request.playback_info = {PlaybackStatus: 5};
  await pollSmtc();
  check(!isCurrentlyVisible, "paused request visible");
  check(cachedLyrics?.trackKey === state.trackKey, "pause dropped current lyrics");
  request.playback_info.PlaybackStatus = 4;
  await pollSmtc();
  check(isCurrentlyVisible, "resumed request hidden");
  let gap = {sessions: [], request_idle:true};
  window.fetch = mockPlayer(() => gap);
  const beforeGap = state.trackKey;
  await pollSmtc();
  const timer = loadingTimer;
  const frozen = currentPosition(now);
  now += 1500;
  gap = {song_request:{...request,request_id:"18",playback_info:{PlaybackStatus:5}}};
  await pollSmtc();
  check(timer !== null && loadingTimer === timer && isCurrentlyVisible, "request gap restarted timeout");
  check(currentPosition(now) === frozen && state.trackKey === beforeGap, "loading advanced old song");
  check(timelineTimer === null, "timeline running between requests");
  check(!els.card.classList.contains("switching"),"buffering caused blur");
  gap={request_switching:true,sessions:[]};
  await pollSmtc();
  check(els.card.classList.contains("switching") && isCurrentlyVisible,"missing request transition");
  const repeatedRequest={...request,request_id:"19", timeline_properties:{Position:21200,EndTime:100000,LastUpdatedTime:new Date(now).toISOString()}};
  gap={song_request:repeatedRequest};
  await pollSmtc();
  await new Promise(resolve => setTimeout(resolve, 0));
  check(!els.card.classList.contains("switching") && currentPosition(now)===21200 && state.activeIndex===1,"late request sync");
  check(timelineTimer !== null, "timeline did not resume");
  repeatedRequest.media_properties={...request.media_properties,Artist:"Late artist"};
  const stable=state.trackKey;
  await pollSmtc();
  check(state.trackKey===stable && currentPosition(now)===21200 && els.artist.textContent==="Late artist","late artist clock reset");
  gap = {song_request:request};
  await pollSmtc();
  check(isCurrentlyVisible && state.isPlaying && loadingTimer === null, "request failed to resume");
  const paused = {...session, playback_info:{PlaybackStatus:5}};
  check(!pickSession({sessions:[paused], request_idle:true}), "streamer flashed between requests");
  check(pickSession({sessions:[paused]}) === paused, "normal pause preference lost");
  window.fetch = mockPlayer(() => ({sessions:[session]}));
  await pollSmtc();
  check(els.requester.hidden, "requester after queue");
  const previousKey = state.trackKey;
  const normalFetch = window.fetch;
  const nativeTimeout = window.setTimeout;
  let expire;
  window.setTimeout = (callback, delay, ...args) => {
    if (delay !== 5000) return nativeTimeout(callback, delay, ...args);
    expire = callback;
    return -1;
  };
  for (const sample of [null, {PlaybackStatus:0}, {PlaybackStatus:2}, {PlaybackStatus:3}]) {
    const sessions = sample ? [{...session, playback_info:sample}] : [];
    window.fetch = async () => ({ok:true,json:async () => ({sessions})});
    await pollSmtc();
    check(isCurrentlyVisible && state.trackKey === previousKey && loadingTimer !== null, "loading hid card");
  }
  window.setTimeout = nativeTimeout;
  check(typeof expire === "function", "missing five-second timeout");
  expire();
  check(!isCurrentlyVisible && !state.hasSession, "idle card stayed visible");
  check(!cachedLyrics && !state.lyricRows.length && !state.lineEls.length &&
    !lyricRequest && !requestArt && !state.lastThumb && !els.coverBg.hasAttribute("src") &&
    !outgoingFade && !lyricsFade && timelineTimer === null, "idle track resources retained");
  window.fetch = normalFetch;
  await pollSmtc();
  check(loadingTimer === null && isCurrentlyVisible && state.isPlaying, "stale hide after loading");
  const rows = Array.from({length:1200}, (_,i) => "Synthetic row " + i);
  renderLyricsLines("plain", rows);
  for (const index of [0, 7, 8, 9, 10, 11, 12, 598, 599, 1199, 70, 2, -1, 0]) {
    updateLyricScroll(index);
    check(els.lyricsTrack.childElementCount <= 17, "offscreen lyrics accumulated");
    const active = els.lyricsTrack.querySelector(".active");
    check(index < 0 ? !active : active?.textContent === rows[index], "wrong line after seek");
    if (active) check(active.classList.contains("in-frame"), "seek outside frame");
  }
  let pendingSignal;
  window.fetch = (url, opts) => new Promise((resolve,reject) => {
    pendingSignal = opts.signal;
    pendingSignal.addEventListener("abort", () => reject(new DOMException("cancelled","AbortError")));
  });
  const slow = loadLyrics(state.trackKey,"Test","","",160000);
  check(pendingSignal, "lookup did not start");
  window.fetch = normalFetch;
  await loadLyrics(state.trackKey, "D","","",0);
  check(pendingSignal.aborted, "old lookup still running after replacement");
  await Promise.race([slow, new Promise((_,reject) =>
    setTimeout(() => reject(new Error("cancelled lookup hung")), 300))]);
  check(cachedLyrics?.trackKey === state.trackKey, "replacement lookup missing");
  const song = "Synthetic 154", author = "zhanulka";
  const synced = Array.from({length: 100},(_,i) =>
    "["+String(Math.floor(i/60)).padStart(2,"0")+":"+String(i%60).padStart(2,"0")+".00]Row "+i).join("\n");
  const candidate = {trackName:song,artistName:author,duration:100,syncedLyrics:synced};
  const keyForTest = state.trackKey;
  const responses=[];
  window.fetch = async url => {
    responses.push(url);
    return {ok:true, json:async()=>url.includes("/get?") ? {plainLyrics:"untimed"} :
      [{...candidate,duration:132,syncedLyrics:"[00:00]Other version"},
        {...candidate,artistName:"Different",syncedLyrics:"[00:00]Unrelated"},candidate]};
  };
  cachedLyrics = null;
  await loadLyrics(keyForTest,author+" — "+song,"","",100000);
  check(responses.length===2 && decodeURIComponent(responses[0]).includes("artist_name=zhanulka"),
    "request metadata was not split");
  check(state.lyricsMode==="synced" && state.lyricRows.length===100,"matched different version");
  check(parseLrc("[offset:+250]\n[00:03.50]Demo")[0].timeMs===3250,"lrc offset");
  for (const limit of [3,4,5,6,7]) {
    CONFIG.lyricsLines=limit;
    for(const theme of ["album-art","crew-dark","cassette"]){
      CONFIG.theme=theme;
      applyVisualConfig();
      renderLyricsLines("synced",parseLrc(synced));
      for(const index of [0,1,24,55,54,99,31]){
        updateLyricScroll(index);
        centerLyrics(index,true);
        const shown=els.lyricsTrack.querySelectorAll(".in-frame");
        const above=Math.floor((limit-1)/2), below=limit-above-1;
        check(shown.length===1+Math.min(index,above)+Math.min(99-index,below),"context rows "+limit);
        check(state.lineEls.length<=limit+2 && state.lineEls[index-state.firstRow].textContent==="Row "+index,"windowed seek");
        const wrap=els.lyricsWrap.getBoundingClientRect();
        for(const node of shown){
          const box=node.getBoundingClientRect();
          check(box.top>=wrap.top-1 && box.bottom<=wrap.bottom+1,"clipped "+theme+" "+limit);
          check(getComputedStyle(node).color!=="rgba(0, 0, 0, 0)","invisible neighbours");
        }
      }
    }
  }
  window.fetch=async()=>({ok:true,json:async()=>({plainLyrics:"unmarked"})});
  await loadLyrics(keyForTest,song,author,"",140000);
  check(!els.lyricsTrack.childElementCount && state.lyricsMode==="none","unsynced lyrics were rendered");
  cachedLyrics = null;
  window.fetch=async()=>({ok:true,json:async()=>({...candidate,duration:140})});
  await loadLyrics(keyForTest,song,author,"",140000);
  check(state.lyricsMode==="synced","timed version missing after retry");
  // Mock all data locally, including Cyrillic titles, alternate edits and no timestamps.
  for(const [number, seconds] of [109,147,189].entries()){
    const name="Тест "+number;
    const versions=[{...candidate,trackName:name,duration:seconds+25},
      {...candidate,trackName:name,duration:seconds}];
    window.fetch=async()=>({ok:true,json:async()=>versions});
    const id=state.trackKey="fixture"+number;
    await loadLyrics(id,name,author,"",0);
    await loadLyrics(id,name,author,"",seconds*1000);
    check(cachedLyrics.trackKey===id && cachedLyrics.durationSec===seconds && state.lyricsMode==="synced","late duration ignored");
    check(pickBestSearchMatch(versions,seconds,lyricCandidates(name,author))===versions[1],"wrong performance");
    check(pickBestSearchMatch(versions,seconds+60,lyricCandidates(name,author))===null,"wrong length accepted");
  }
  const advance = (p,rate,status,seek=false)=>updateTimeline(
    {Position:p,EndTime:180000,LastUpdatedTime:new Date(now).toISOString()},
    {PlaybackStatus:status,PlaybackRate:rate,Seek:seek},false,true,true);
  advance(42000,1.5,4,true);
  now+=2000;
  check(currentPosition(now)===45000,"wrong playback rate");
  advance(45000,1.5,5);
  now+=7000;
  check(currentPosition(now)===45000,"pause drift");
  advance(3000,1,4,true);
  check(currentPosition(now)===3000,"request rewind");
  for (const request of [true,false]){
    for (let i=0;i<16;i++){
      const expected=10000+i*750;
      now+=750;
      updateTimeline({Position:Math.floor(expected/1000)*1000,EndTime:190000,
        LastUpdatedTime:new Date(now).toISOString()},
        {PlaybackStatus:4,Coarse:true},!i,false,request);
      check(currentPosition(now)===expected,"seconds-only clock drift");
    }
  }
  document.body.removeAttribute("class");
  document.body.textContent = "PASS";
})().catch(error => { document.body.textContent = error.stack; });
