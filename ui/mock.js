// Fake backend used only when the UI is opened in a plain browser (no Tauri).
// Lets you preview the interface: `python -m http.server -d ui`, open the page.
// Add ?android to the URL to see the phone layout.
const H = {};
const emit = (ev, payload) => (H[ev] || []).forEach(f => f({ payload }));
const now = Date.now();
const m = 60e3;
let stage = 'phone';
let guest = false;
const dc = location.search.includes('discord')
  ? { has_token: true, state: 'ok', me: 'Online Eye Bot', guilds: 2, app_id: '1234567890123456' }
  : { has_token: false, state: 'no_token', me: null, guilds: 0, app_id: null };
const dpeople = [
  { id: 1, did: '412345678901234567', name: 'Nightfox', username: 'nightfox', status: { kind: 'online', d: 'online', since: now - 34 * m }, reg: now - 34 * m, notify: true },
  { id: 2, did: '398765432109876543', name: 'Мира', username: 'mira.exe', status: { kind: 'online', d: 'idle', since: now - 2 * 3600e3 }, reg: now - 2 * 3600e3, notify: true },
  { id: 3, did: '305551234567890123', name: 'Tom', username: 'tom_dev', status: { kind: 'offline', d: 'offline' }, reg: now - 50 * m, notify: false },
  { id: 4, did: '287777777777777777', name: 'Незнакомец', username: 'stranger', status: { kind: 'unknown', d: 'unknown' }, reg: null, notify: true }
];
const people = [
  { id: 101, name: 'Анна Смирнова', username: 'anna_s', status: { kind: 'online', since: now - 7 * m }, reg: now - 7 * m, notify: true },
  { id: 102, name: 'Дмитрий', username: 'dima', status: { kind: 'offline', last_seen: now - 23 * m }, reg: now - 23 * m, notify: true },
  { id: 103, name: 'Kate <b>', username: 'kate', status: { kind: 'hidden', hidden: 'recently' }, reg: now - 26 * 3600e3, notify: false }
];
function rnd(seed) {
  let x = seed;
  return () => ((x = (x * 1103515245 + 12345) % 2147483648) / 2147483648);
}
function fakeLog(seed, days = 75) {
  const r = rnd(seed), ev = [];
  let t = now - days * 86400e3;
  while (t < now - 40 * m) {
    const h = new Date(t).getHours();
    const night = h >= 1 && h < 8;
    t += (night ? 240 : 25 + r() * 160) * m;
    if (t > now - 30 * m) break;
    ev.push({ k: 'on', t });
    t += (1 + r() * (r() < 0.15 ? 70 : 18)) * m;
    ev.push({ k: 'off', t: Math.min(t, now - 25 * m) });
  }
  if (seed === 101) ev.push({ k: 'on', t: now - 7 * m });
  if (seed === 103) ev.push({ k: 'hidden', t: now - 26 * 3600e3 + 60e3, h: 'recently' });
  ev.push({ k: 'seen', t: now - 30 * 3600e3 });
  return ev.sort((a, b) => a.t - b.t);
}
const state = () => ({
  stage, guest, has_api: true, custom_sound: false,
  platform: location.search.includes('android') ? 'android' : 'desktop',
  me: stage === 'ready' && !guest ? { id: 1, name: 'Демо', username: 'demo_user' } : null,
  settings: { theme: localStorage.getItem('theme') || 'night', autostart: true, close_to_tray: true, fg_ms: 1000, bg_ms: 30000, notify: true, sound: 'drop', volume: 100, server_on: false, server_url: '', server_token: '', host_on: false, host_port: 8787, host_token: '' },
  version: '1.1.0', phone: '+79990000000'
});
const api = {
  get_state: state,
  set_api: () => null,
  send_code: () => null,
  sign_in: () => { stage = 'ready'; guest = false; return state(); },
  check_password: () => { stage = 'ready'; return state(); },
  enter_guest: () => { stage = 'ready'; guest = true; return state(); },
  list_targets: () => (guest ? [] : people),
  get_log: ({ id }) => fakeLog(id),
  get_contacts: () => [...people, { id: 104, name: 'Мама', username: null, status: { kind: 'offline', last_seen: now - 3 * 3600e3 } }],
  search_global: ({ query }) => [{ id: 900, name: 'Иван ' + query, username: query + '_1', status: { kind: 'hidden', hidden: 'recently' } }, { id: 901, name: query, username: query, status: { kind: 'offline', last_seen: now - 2 * 86400e3 } }],
  add_target: ({ query }) => ({ id: Math.floor(Math.random() * 1e6) * (guest ? -1 : 1), name: query.replace('@', ''), username: query.replace('@', ''), status: guest ? { kind: 'guest' } : { kind: 'offline', last_seen: now - 5 * m }, guest, bio: guest ? 'Тестовое описание профиля' : null, notify: true }),
  add_contact: ({ id }) => ({ id, name: 'Мама', username: null, status: { kind: 'offline', last_seen: now - 3 * 3600e3 }, notify: true }),
  list_logs: () => [
    ...people.map(p => ({ id: p.id, name: p.name, username: p.username, tracked: true, events: 300, sessions: 150, total_ms: 31 * 3600e3, first: now - 75 * 86400e3, reg: p.reg, status: p.status })),
    { id: 555, name: 'Старый знакомый', username: 'old_friend', tracked: false, events: 40, sessions: 20, total_ms: 3 * 3600e3, first: now - 200 * 86400e3, reg: now - 90 * 86400e3, status: null }
  ],
  get_sound: () => null,
  logout: () => { stage = 'phone'; guest = false; },
  reset_login: () => null,
  win_fullscreen: () => false,
  server_check: ({ url }) => { if (!url.includes('8787')) throw 'Сервер недоступен — проверьте адрес и что он запущен'; return { ok: true, version: '1.2.0', telegram: 'ok', me: { name: 'Демо' }, targets: 3 }; },
  server_sync: () => ({ last_ok: Date.now() }),
  server_status: () => ({ last_ok: Date.now() - 30000 }),
  host_info: () => ({ on: true, running: true, port: 8787, token: 'k7m4-p9x2-q3w8', error: null, addrs: [{ ip: '100.101.102.103', kind: 'tailscale' }, { ip: '192.168.1.40', kind: 'lan' }], code: 'http://100.101.102.103:8787#k7m4-p9x2-q3w8' }),
  host_new_token: () => null,
  send_to_saved: () => null,
  set_target_alert: ({ id, notify, sound, volume }) => { const p = people.find(x => x.id === id); if (p) Object.assign(p, { notify, sound, volume }); return null; },
  // Discord (add ?discord to the URL to start with a connected bot)
  discord_status: () => ({ ...dc, targets: dpeople.length }),
  discord_list: () => (dc.has_token ? dpeople : []),
  discord_set_token: ({ token }) => {
    if (token && token.length < 20) throw 'Discord не принял токен — скопируйте его заново (Bot → Reset Token)';
    Object.assign(dc, token ? { has_token: true, state: 'ok', me: 'Online Eye Bot', guilds: 2, app_id: '1234567890123456' } : { has_token: false, state: 'no_token', me: null, guilds: 0, app_id: null });
    setTimeout(() => emit('discord', { ...dc, targets: dpeople.length }), 50);
    return { ...dc, targets: dpeople.length };
  },
  discord_reconnect: () => ({ ...dc, targets: dpeople.length }),
  discord_add: ({ query }) => {
    const q = query.trim();
    if (!/^\d{15,20}$/.test(q)) throw 'Введите числовой ID пользователя. В Discord включите «Режим разработчика» (Настройки → Расширенные), затем правой кнопкой по человеку → «Копировать ID».';
    const t = { id: dpeople.length + 10, did: q, name: 'Игрок ' + q.slice(-3), username: 'player' + q.slice(-3), status: { kind: 'offline', d: 'offline' }, reg: null, notify: true };
    dpeople.push(t);
    return t;
  },
  discord_remove: ({ id }) => { const i = dpeople.findIndex(x => x.id === id); if (i >= 0) dpeople.splice(i, 1); return null; },
  discord_log: ({ id }) => fakeLog(200 + id, 30),
  discord_clear_log: () => null,
  discord_set_notify: ({ id, on }) => { const p = dpeople.find(x => x.id === id); if (p) p.notify = on; return null; }
};
export async function invoke(cmd, args = {}) {
  await new Promise(r => setTimeout(r, 200));
  return api[cmd] ? api[cmd](args) : null;
}
export async function listen(ev, f) {
  (H[ev] = H[ev] || []).push(f);
}
setInterval(() => {
  const p = people[1];
  const on = p.status.kind !== 'online';
  const t = Date.now();
  p.status = on ? { kind: 'online', since: t } : { kind: 'offline', last_seen: t };
  p.reg = t;
  emit('log', { id: p.id, event: { k: on ? 'on' : 'off', t } });
  emit('status', { id: p.id, status: p.status, reg: t });
}, 9000);

// Demo of the "Telegram asks for a pause" countdown: ?flood in the URL.
if (location.search.includes('flood')) setTimeout(function mockFlood() { emit('net', { connected: true, flood: 6, flood_until: Date.now() + 6000 }); }, 2500);
