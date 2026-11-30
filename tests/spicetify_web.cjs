const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const crypto = require('node:crypto');
const root = path.resolve(__dirname, '../vendor/spectra');
const extension = path.join(root, 'extension');
function core() {
  const context = { URL };
  vm.runInNewContext(fs.readFileSync(path.join(extension, 'shared/core.js'), 'utf8'), context);
  return context.SpectraCore;
}

test('Spicetify extension code passes through without translation', () => {
  const Core = core();
  const code = 'Spicetify.Player.addEventListener("songchange", () => Spicetify.showNotification("Changed"));';
  const state = Core.normalizeState({ extensions: [{id:'community',name:'Community extension',code,enabled:true}] });
  const payload = Core.compilePayload(state, { scripts:[{id:'server',code:'throw new Error("unrequested")'}] }, {platform:'web',allowRemoteScripts:false});
  assert.equal(payload.scripts.length,1);
  assert.equal(payload.scripts[0].code,code);
});
test('colour.ini schemes become Spicetify CSS variables', () => {
  const Core=core();
  const schemes=Core.parseColorIni('[Nord]\nmain=2e3440\nbutton=88c0d0\ntext=eceff4\n');
  const payload=Core.compilePayload({theme:{name:'Nord',schemes},scheme:'Nord'},null,{platform:'web',allowRemoteScripts:false});
  assert.match(payload.colorsCSS,/--spice-main:\s*#2e3440/);
  assert.match(payload.colorsCSS,/--spice-rgb-button:\s*136,192,208/);
});
test('GitHub credentials are excluded from the player payload', () => {
  const payload=core().compilePayload({options:{githubToken:'do-not-send-this-token'}},null,{platform:'web',allowRemoteScripts:false});
  assert.ok(!JSON.stringify(payload).includes('do-not-send-this-token'));
});
test('disabled and remotely blocked extensions are not injected', () => {
  const payload=core().compilePayload({extensions:[
    {id:'off',name:'Off',code:'one()',enabled:false},
    {id:'blocked',name:'Blocked',code:'two()',enabled:true}
  ]},{blockedExtensions:['blocked']},{platform:'web',allowRemoteScripts:false});
  assert.equal(payload.scripts.length,0);
});
test('extension identity is stable and matches the bundled public key', () => {
  const manifest=JSON.parse(fs.readFileSync(path.join(extension,'manifest.json'),'utf8'));
  const bytes=crypto.createHash('sha256').update(Buffer.from(manifest.key,'base64')).digest().subarray(0,16);
  const id=[...bytes].map(b=>String.fromCharCode(97+(b>>4),97+(b&15))).join('');
  assert.equal(id,fs.readFileSync(path.join(root,'EXTENSION_ID'),'utf8').trim());
  assert.match(fs.readFileSync(path.join(extension,'LICENSE.MIT'),'utf8'),/Copyright \(c\) 2026 Spectra contributors/);
});
test('every bundled JavaScript asset parses and automatic server scripts stay disabled', () => {
  function inspect(dir) {
    for(const item of fs.readdirSync(dir,{withFileTypes:true})) {
      const full=path.join(dir,item.name);
      if(item.isDirectory())inspect(full);
      else if(item.name.endsWith('.js'))new vm.Script(fs.readFileSync(full,'utf8'),{filename:full});
    }
  }
  inspect(extension);
  assert.match(fs.readFileSync(path.join(extension,'bridge.js'),'utf8'),/allowRemoteScripts:\s*false/);
});

test('installation opens no extra tabs; dashboard opens only when requested', async () => {
  let installed, message;
  const opened=[];
  const api={
    storage:{local:{get:async()=>({}),set:async()=>{}}},
    runtime:{
      onInstalled:{addListener:fn=>{installed=fn;}},
      onStartup:{addListener:()=>{}},
      onMessage:{addListener:fn=>{message=fn;}},
      getURL:p=>'chrome-extension://test/'+p
    },
    tabs:{create:async value=>{opened.push(value);}}
  };
  vm.runInNewContext(fs.readFileSync(path.join(extension,'background.js'),'utf8'),{
    chrome:api,SpectraCore:core(),fetch:async()=>({ok:true,json:async()=>({})}),console
  });
  await installed({reason:'install'});
  assert.equal(opened.length,0);
  message({type:'openDashboard'},{},()=>{});
  assert.deepEqual(opened.map(t=>t.url),['chrome-extension://test/dashboard/index.html']);
});
