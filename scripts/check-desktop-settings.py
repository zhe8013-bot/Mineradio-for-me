"""Run the shared UI in a clean Chromium context with offline, simulated Tauri IPC.

Requires Python Playwright and Chromium. No Windows, account or music data is used.
Pass --inventory FILE to write the per-entry checklist as Markdown.
"""
import argparse
import json
import os
import re
import runpy
import shutil
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "public"
ORIGIN = "http://127.0.0.1:38761"

INIT = """
const add = EventTarget.prototype.addEventListener;
window.testHooks = new WeakMap();
EventTarget.prototype.addEventListener = function(type, fn, ...rest) {
  if (!testHooks.has(this)) testHooks.set(this, new Set());
  testHooks.get(this).add(type);
  return add.call(this,type,fn,...rest);
};
window.testCalls = [];
window.testVisible = true;
window.testEmbedded = false;
if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = async () => {
  window.testCameraDenied = true;
  throw new DOMException('Test', 'NotAllowedError');
};
window.__MINERADIO_INITIAL_CLOSE_BEHAVIOR__ = 'tray';
window.__TAURI_INTERNALS__ = {invoke: async (cmd, args) => {
  testCalls.push([cmd, args]);
  switch (cmd) {
    case 'global_hotkeys': return {ok:true, results:args.bindings.map(b => ({...b, ok:true}))};
    case 'desktop_window_set_close_behavior': return args.behavior;
    case 'desktop_window_get_state': return {isVisible:testVisible,isFocused:testVisible,isDesktopEmbedded:testEmbedded};
    case 'wallpaper_mode_set': testEmbedded=args.enabled;
    case 'wallpaper_mode_status': {
      const status = {enabled:testEmbedded, active:testEmbedded, interactive:testEmbedded,
        supported:true, attaching:false, bounds:{x:0,y:0,width:1280,height:720},
        workArea:{x:0,y:0,width:1280,height:680}};
      return cmd==='wallpaper_mode_set'?{ok:true,enabled:testEmbedded,status}:status;
    }
    case 'wallpaper_library': return {ok:true, projects:[], manualRoots:[]};
    case 'memory_configure': return {ok:true,auto:args.config,systemPurgeAvailable:true,systemPurgeEnabled:true};
    case 'fx_autosave_save': window.testMirror=args.payload; return {ok:true};
    default: return {ok:true};
  }
}};
"""

INSPECT = r"""() => {
  // Crop dialogs normally install their handlers on first use.
  bindCoverCropModal();
  bindCustomBackgroundCropModal();
  const selector = 'button,input,select,textarea,a[href],[role=button],.fx-toggle,' +
    '[onclick],[onchange],[oninput],[onmousedown],[ondblclick],[onmousemove],[onmouseleave],[onkeydown]';
  const handlers = new Set();
  const elements = [...document.querySelectorAll(selector)].map((el,i) => {
    const events = [...testHooks.get(el)||[]];
    const inline = el.getAttributeNames().filter(n=>n.startsWith('on')).map(n=>el.getAttribute(n));
    for (const body of inline) {
      for (const [,name] of body.matchAll(/(?<![.\w])(\w+)\(/g)) {
        if (name==='if') continue;
        if (typeof window[name]!=='function') throw Error('Missing inline handler '+name);
        handlers.add(name);
      }
    }
    let parent = '';
    for (let node=el.parentElement; node && node!==document.body; node=node.parentElement) {
      if (testHooks.get(node)?.has('click')) {parent=node.id||node.className||node.tagName; break;}
    }
    const title = el.id || el.getAttribute('aria-label') || el.textContent.trim().replace(/\s+/g,' ').slice(0,45)
      || el.getAttribute('title') || el.tagName;
    const handler = inline.join(' ') || events.join(', ') || (parent && '上级 click · '+parent);
    return [i+1,title,handler];
  });
  saveLyricLayout({syncDisk:true,user:true,reason:'archiveApply'});
  const saved = readCurrentFxAutosaveRaw(), restored = readSavedLyricLayout();
  const archived = normalizeFxArchiveSnapshot(fx);
  const keys = Object.keys(fxDefaults);
  const expected = {...fx};
  if (startupVisualPreviewActive && !playing && currentIdx<0) expected.preset=playbackVisualPreset;
  return {elements, keys, handlers:[...handlers].sort(), api:Object.keys(desktopWindow),
    missing:keys.filter(k=>!(k in saved) || !(k in restored) ||
      JSON.stringify(expected[k])!==JSON.stringify(restored[k])),
    excluded:keys.filter(k=>!(k in archived))};
}"""

EXERCISE = r"""async () => {
  const id = k => document.getElementById(k);
  const click = selector => document.querySelector(selector).click();
  const test = (ok, key) => {if (!ok) throw Error(key);};
  const input = (el,value) => { el.value=value; el.dispatchEvent(new Event('input',{bubbles:true})); };
  const range = [], toggles = [], segments = [], resets = [];
  const readExternal = {
    'wallpaper-engine-opacity':()=>wallpaperEngineSelection.visualOpacity,
    'wallpaper-engine-position-x':()=>wallpaperEngineSelection.visualPositionX,
    'wallpaper-engine-position-y':()=>wallpaperEngineSelection.visualPositionY,
    'wallpaper-engine-scale':()=>wallpaperEngineSelection.visualScale,
    'fade-in-slider':()=>AUDIO_FADE_IN_MS, 'fade-out-slider':()=>AUDIO_FADE_OUT_MS,
    'volume-slider':()=>targetVolume, 'color-lab-hue':()=>colorLabState.h,
    'cover-crop-zoom':()=>coverCropState.scaleFactor,
    'background-crop-zoom':()=>customBackgroundCropSnapshot().zoom
  };
  coverCropState={img:document.createElement('canvas'),naturalW:100,naturalH:100,
    stageSize:100,baseScale:1,scaleFactor:1,x:0,y:0};
  customBackgroundCropModalState={};
  for (const el of document.querySelectorAll('input[type=range]')) {
    const read=readExternal[el.id], old=el.value, before=read ? read() : {...fx};
    input(el, el.id==='color-lab-hue' ? (before===.5 ? 90 : 180) : (el.value===el.max ? el.min : el.max));
    if (read) {
      test(before!==read(), 'Slider did not change '+el.id);
      range.push([el.id,'独立状态']);
    } else {
      const changes=Object.keys(fxDefaults).filter(k=>before[k]!==fx[k]);
      test(changes.length, 'No change '+el.id);
      flushLyricLayoutSave();
      const restored=readSavedLyricLayout();
      for (const k of changes) test(restored[k]===fx[k],el.id+' did not restore '+k);
      range.push([el.id,changes.join(', ')]);
      const reset = el.parentElement.querySelector('.fx-reset-one');
      if (reset) {
        reset.click();
        flushLyricLayoutSave();
        const saved=readSavedLyricLayout();
        for (const k of changes) test(saved[k]===fx[k],el.id+' reset did not restore '+k);
        resets.push(el.id);
      }
    }
    input(el,old);
  }
  coverCropState=customBackgroundCropModalState=null;
  for (const el of document.querySelectorAll('.fx-toggle[id^=t-]')) {
    const key=el.id.slice(2).replace(/^float$/,'floatLayer');
    if (key==='wallpaperMode') continue;
    const startup={startupAutoplay:STARTUP_AUTOPLAY_STORE_KEY,startupFastSkip:STARTUP_FAST_SKIP_STORE_KEY}[key];
    const before=startup ? el.classList.contains('on') : fx[key];
    el.click();
    flushLyricLayoutSave();
    const value=startup ? readBooleanPreference(startup,before) : readSavedLyricLayout()[key];
    test(value!==before && el.classList.contains('on')===value,'Toggle '+key);
    if (key==='floatLayer') test(!!floatGroup===value && !!uniforms.uFloatAlpha.value===value,'Particle layer');
    el.click();
    toggles.push(key);
  }
  for (const [attr,key] of Object.entries({
    'sonic-workshop-theme':'sonicWorkshopTheme',mode:'lyricDisplayMode',translation:'lyricTranslationMode',
    motion:'lyricMotionStyle','lyric-texture-clarity':'lyricTextureClarity','desktop-lyrics-fps':'desktopLyricsFps',
    'wallpaper-fps':'wallpaperFps',shelf:'shelf','shelf-camera':'shelfCameraMode','shelf-presence':'shelfPresence',
    'gesture-sensitivity':'gestureSensitivity','performance-background':'performanceBackground',
    'performance-quality':'performanceQuality','foreground-fps':'foregroundFpsMode'
  })) {
    const buttons=document.querySelectorAll('.fx-seg button[data-'+attr+']');
    test(buttons.length,attr);
    for (const btn of buttons) {
      const expected=btn.getAttribute('data-'+attr);
      btn.click();
      flushLyricLayoutSave();
      const next=readSavedLyricLayout()[key];
      test(String(fx[key])===expected && String(next)===expected,
        key+' expected '+expected+' actual '+fx[key]+' restored '+next);
      if (key==='foregroundFpsMode') test(getAdaptiveRenderFps(performance.now())===(Number(expected)||0),key);
      if (key==='performanceQuality') test(renderer.getPixelRatio()===getRenderPixelRatio(),key);
      segments.push([key,expected]);
    }
  }
  test(closeBehaviorPreference==='tray','Initial native tray setting lost');
  for (const value of ['exit','tray']) {
    click('[data-close-behavior='+value+']');
    await new Promise(r=>setTimeout(r,0));
    test(readCloseBehaviorPreference()===value && testCalls.filter(c=>c[0]==='desktop_window_set_close_behavior').at(-1)[1].behavior===value,value);
    segments.push(['closeBehavior',value]);
  }
  for (const value of ['restart','resume']) {
    click('[data-startup-resume-mode='+value+']');
    test(startupResumeSecondsFromSnapshot({currentTime:45})===(value==='restart'?0:45),value);
    segments.push(['startupResumeMode',value]);
  }
  for (const btn of document.querySelectorAll('[data-memory-mask]')) {
    const prev=fx.memorySystemMask, bit=MEMORY_REDUCT_MASK_BITS[btn.dataset.memoryMask];
    btn.click();
    test(fx.memorySystemMask===(prev^bit),btn.dataset.memoryMask);
    btn.click();
    segments.push(['memorySystemMask',btn.dataset.memoryMask]);
  }
  input(id('fx-lyricweight'),700);
  input(id('fx-lyricscale'),1.1);
  setPerformanceQualityMode('ultra',true);
  const restored=readSavedLyricLayout();
  test(restored.lyricWeight===700 && restored.lyricScale===1.1 && restored.performanceQuality==='ultra','Rapid saves');
  click('[data-cam=gesture]');
  await new Promise(r=>setTimeout(r,50));
  test(window.testCameraDenied && fx.cam==='off' && readSavedLyricLayout().cam==='off','Camera denial');
  click('[data-cam=off]');
  segments.push(['cam','gesture (模拟拒绝授权)'],['cam','off']);
  currentLocalSong={type:'local',localKey:'fixture',name:'Fixture'};
  const key=songCustomLyricKey(currentLocalSong);
  customLyricMap[key]={text:'Fixture'};
  click('#lyric-source-custom');
  test(lyricSourceMode==='custom','custom lyrics');
  click('#lyric-source-original');
  test(lyricSourceMode==='original','original lyrics');
  segments.push(['lyricSourceMode','custom'],['lyricSourceMode','original']);
  currentLocalSong=null;
  fx.desktopLyrics=false;
  setPerformanceBackgroundMode('auto',true);
  window.testVisible=false;
  dispatchEvent(new Event('mineradio:native-window-changed'));
  return {range,toggles,segments,resets};
}"""


def serve(route):
    url = route.request.url.split("?")[0]
    if not url.startswith(ORIGIN + "/"):
        return route.fulfill(body="")
    name = url[len(ORIGIN)+1:] or "index.html"
    path = (PUBLIC / name).resolve()
    if path.is_relative_to(PUBLIC) and path.is_file():
        return route.fulfill(path=path)
    return route.fulfill(json={})


def exercise(page):
    page.route("**/*", serve)
    page.add_init_script(INIT)
    page.add_init_script(path=ROOT / "src-tauri/src/bridge.js")
    page.goto(ORIGIN, wait_until="domcontentloaded")
    page.wait_for_function("globalHotkeyListenerBound && hotkeyGlobalStatus?.togglePlay?.ok")
    inventory = page.evaluate(INSPECT)
    assert not inventory["missing"], inventory["missing"]
    assert set(inventory["excluded"]) == {"backgroundImage", "backgroundMedia", "wallpaperMode",
                                          "wallpaperOpacity", "wallpaperFps"}
    assert all(row[2] for row in inventory["elements"]), [row for row in inventory["elements"] if not row[2]]
    inventory.update(page.evaluate(EXERCISE))
    page.wait_for_function("isDeepBackgroundMode() && renderPowerState.width===4 && mainLoopBackgroundDelayMs()===1000")
    assert page.evaluate("""() => {
      setPerformanceBackgroundMode('release',true);
      return mainLoopBackgroundDelayMs()===1500 && mainLoopAnimationId===null;
    }""")
    page.evaluate("""() => {
      document.getElementById('t-liveBackgroundKeep').click();
      window.testStart=uniforms.uTime.value;
    }""")
    page.wait_for_function("""!isDeepBackgroundMode() && mainLoopBackgroundTimer && mainLoopAnimationId===null
      && uniforms.uTime.value>testStart && renderPowerState.width===innerWidth""")
    assert page.evaluate("""() => {
      const config=testCalls.filter(c=>c[0]==='memory_configure').at(-1)[1].config;
      return !config.backgroundTrimEnabled && !config.enabled;
    }""")
    page.evaluate("""() => {
      window.testVisible=true;
      dispatchEvent(new Event('mineradio:native-window-changed'));
    }""")
    page.wait_for_function("desktopRuntimeState.visible && !mainLoopBackgroundTimer && mainLoopAnimationId!==null")
    page.wait_for_function("window.testMirror?.performanceBackground==='keep'")
    page.evaluate("document.getElementById('t-wallpaperMode').click()")
    page.wait_for_function("testEmbedded && fx.wallpaperMode && desktopWindowState.isDesktopEmbedded")
    page.keyboard.press("Escape")
    page.wait_for_function("!testEmbedded && !fx.wallpaperMode && !desktopWindowState.isDesktopEmbedded")
    inventory["toggles"].append("wallpaperMode")
    page.reload(wait_until="domcontentloaded")
    page.wait_for_function("globalHotkeyListenerBound && hotkeyGlobalStatus?.togglePlay?.ok")
    assert page.evaluate("""fx.performanceBackground==='keep' && fx.liveBackgroundKeep &&
      fx.performanceQuality==='ultra' && fx.lyricWeight===700 && fx.lyricScale===1.1 && !fx.wallpaperMode""")
    assert page.evaluate("""() => {
      document.getElementById('t-float').click();
      fx.backCover=true;
      createBackCoverLayer();
      resetFx();
      return !floatGroup && !backCoverGroup && lyricsVisible===fxDefaults.particleLyrics &&
        readSavedLyricLayout().performanceBackground===fxDefaults.performanceBackground &&
        testCalls.filter(c=>c[0]==='memory_configure').at(-1)[1].config.backgroundTrimEnabled;
    }""")
    return inventory


def references(keys):
    # Locate code outside the field lists, save/load schemas and control labels.
    hits = {}
    sources = [*PUBLIC.glob("sonic-*.js"), *(PUBLIC / "js/modules").rglob("*.js")]
    for file in sorted(sources):
        if file.name.startswith(("04-fx-defaults", "00-preset-archive", "05-fx-panel", "09-console")):
            continue
        start = {"04-visual-settings-persistence.js": "function scheduleLyricLayoutSave",
                 "07-bindings-shelf-immersive.js": "function setShelfMode"}.get(file.name)
        for number, line in enumerate(file.read_text(encoding="utf-8").splitlines(), 1):
            if start and start not in line:
                continue
            start = None
            if line.lstrip().startswith("//"):
                continue
            for key in set(re.findall(r"\b\w+\b", line)).intersection(keys):
                direct = "fx." + key in line or "'" + key + "'" in line
                if key not in hits or direct and not hits[key][0]:
                    hits[key] = (direct, f"{file.relative_to(PUBLIC)}:{number}")
    assert not set(keys) - hits.keys(), set(keys) - hits.keys()
    return {key: hits[key][1] for key in keys}


def checklist(data, path):
    parity = runpy.run_path(str(ROOT / "scripts/check-rust-parity.py"))
    cases = {"/api/" + case.lstrip("+").split("?")[0] for case, _ in parity["cases"]()}
    preload = (ROOT / "desktop/preload.js").read_text()
    api = re.findall(r"^  (\w+):", preload, re.M)
    exceptions = {"exportLoginCookie":"Rust 未提供", "importLocalMusicFiles":"原生选择器和拖放",
                  "prepareWallpaperEngineGlassCapture":"原生 DWM"}
    assert set(api) - set(data["api"]) == exceptions.keys()
    routes = parity["ROUTES"]
    assert all(r in parity["PORTS"] or r.startswith("/api/spotify/") for r in routes)
    tauri = ROOT / "src-tauri"
    commands = re.findall(r'"([a-z_]+)",', (tauri / "build.rs").read_text(encoding="utf-8"))
    permissions = {file.stem: json.loads(file.read_text(encoding="utf-8"))["permissions"]
                   for file in (tauri / "capabilities").glob("*.json")}
    callers = {file.name: file.read_text(encoding="utf-8") for file in sorted((tauri / "src").glob("*.js"))}
    handlers = (tauri / "src/lib.rs").read_text(encoding="utf-8").split("tauri::generate_handler![")[1].split("]")[0]
    native = []
    for name in commands:
        sources = [file for file, text in callers.items() if f"'{name}'" in text]
        scopes = [file for file, items in permissions.items() if "allow-" + name.replace("_", "-") in items]
        assert sources and scopes and name + "," in handlers, name
        native.append((name, ", ".join(sources), ", ".join(scopes)))
    rows = ["# Electron 与 Rust 桌面检查明细", "",
            "隔离 Chromium 页面，使用模拟的 Tauri 响应。控件列表记录初始页面的事件绑定线索，"
            "上级监听、同名接口或路由存在均不能证明功能已执行。原生窗口、外部账号和设备另验。"]
    def table(title, columns, values):
        values = list(values)
        print(title, len(values))
        rows.extend(["", f"## {title}（{len(values)}）", "", "| " + " | ".join(columns) + " |",
                     "|" + "---|" * len(columns)])
        for row in values:
            rows.append("| " + " | ".join(str(v).replace("|", r"\|").replace("\n", " ") for v in row) + " |")
    refs = references(data["keys"])
    table("设置字段", ["字段", "首次保存与回读", "可分享存档", "代码引用线索（相对 public）"], (
        (k, "值一致", "排除" if k in data["excluded"] else "字段存在", refs[k]) for k in data["keys"]))
    table("滑块输入", ["控件", "发生变化的设置或状态"], data["range"])
    table("单项恢复", ["控件", "检查"], ((k, "点击后回读") for k in data["resets"]))
    table("开关", ["设置", "检查"], (
        (k, "模拟嵌入并按 Esc 退出" if k == "wallpaperMode" else "切换并回读") for k in data["toggles"]))
    table("分组选项", ["字段", "已操作的值"], data["segments"])
    table("初始页面控件", ["序号", "控件", "内联或注册事件线索"], data["elements"])
    table("内联事件函数", ["名称", "加载状态"], ((k, "可调用") for k in data["handlers"]))
    table("桌面桥接", ["Electron 成员", "Rust 对应"], (
        (k, exceptions.get(k, "同名")) for k in api))
    table("原生命令", ["注册名称", "前端引用", "权限配置"], native)
    table("服务路径", ["Electron 路径", "Rust 对应"], (
        (r, "已停用，核对 404" if r.startswith("/api/spotify") else "离线请求对照" if r in cases else "双端实际请求（空参、未登录或断网）")
        for r in sorted(routes)))
    if path:
        path.write_text("\n".join(rows) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", type=Path)
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM") or shutil.which("chromium"),
                                     args=["--enable-unsafe-swiftshader", "--autoplay-policy=no-user-gesture-required"])
        page = browser.new_page(viewport={"width": 800, "height": 480}, service_workers="block")
        errors = []
        page.on("pageerror", lambda exc: errors.append(str(exc)))
        try:
            data = exercise(page)
            assert not errors, errors
            checklist(data, args.inventory)
        finally:
            browser.close()
